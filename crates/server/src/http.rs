//! HTTP + WebSocket routes.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use axum::Router;
use axum::extract::ws::{CloseFrame, Message, WebSocketUpgrade};
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use futures_util::{Sink, SinkExt, Stream, StreamExt};
use serde::{Deserialize, Serialize};
use skylander_core::{
    Event, FigureId, GameLaunched, GameSerial, PublicFigure, SLOT_COUNT, SlotIndex, SlotState,
    UnlockedProfile,
};
use tokio::sync::broadcast;
use tracing::{debug, info, warn};

use skylander_core::InstalledGame;

use crate::firmware::{self, Firmware};
use crate::holder::{Holder, ProfileId};
use crate::pairing::{self, DeviceId, Pairing};
use crate::phone_words::{self, Failed};
use crate::profiles::{LockoutCheck, MAX_PROFILES, PublicProfile, RegistrationOutcome, SessionId};
use crate::rpcs3_config::{ConfigLayout, FOLDER_MISSING_AT_LAUNCH};
use crate::state::{AppState, Booter, DriverJob};

/// Short git hash (+ `-dirty`) baked in by `build.rs`. Surfaced via
/// `GET /api/version` so the phone can detect it's running a stale
/// wasm bundle against a newer server. See `build.rs` for how the
/// value is computed.
pub const BUILD_TOKEN: &str = env!("BUILD_TOKEN");

/// Axum extractor that validates the HMAC signature on a mutating request
/// and hands back the raw body bytes. Each `X-Skyportal-Sig` is
/// `HMAC-SHA256(key, "{ts}.{method}.{path}.{body_bytes}")` hex-encoded, and
/// each `X-Skyportal-Timestamp` is unix-ms — rejected outside a ±30s window
/// to keep replay costs bounded. See PLAN 3.13.
///
/// Dev builds (`dev-tools` feature on) allow *unsigned* requests so the e2e
/// harness keeps working without scraping the key from server logs. When the
/// phone does send a signature in dev, it's still validated. Release builds
/// reject anything unsigned with 401.
///
/// Handlers that used to take `Json<T>` now take `Signed` + deserialize the
/// bytes themselves with `serde_json::from_slice`. Slightly more code at the
/// call site than a fancy `SignedJson<T>` wrapper, but keeps the extractor
/// simple and lets callers surface good error messages on malformed JSON.
pub struct Signed(pub axum::body::Bytes);

const SIG_TIMESTAMP_HEADER: &str = "x-skyportal-timestamp";
const SIG_SIG_HEADER: &str = "x-skyportal-sig";
const SIG_MAX_SKEW: Duration = Duration::from_secs(30);

#[async_trait::async_trait]
impl axum::extract::FromRequest<Arc<AppState>> for Signed {
    type Rejection = Response;

    async fn from_request(
        req: axum::extract::Request,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let method = req.method().clone();
        // Path AND query: the phone signs `path_of(url)` which includes
        // the query string, so e.g. POST /api/quit?switch=true is a
        // different signed payload than POST /api/quit. Before this
        // fix, 4.15.9's switch-intent quit returned `bad signature` on
        // every HOLD TO SWITCH GAMES fire because the server was
        // hashing only `/api/quit`. PLAN 4.15.9 follow-up 2026-04-24.
        let path = req
            .uri()
            .path_and_query()
            .map(|pq| pq.as_str().to_string())
            .unwrap_or_else(|| req.uri().path().to_string());
        let headers = req.headers().clone();
        let body = axum::body::to_bytes(req.into_body(), usize::MAX)
            .await
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("read body: {e}")).into_response())?;

        let sig_hdr = headers.get(SIG_SIG_HEADER);
        let ts_hdr = headers.get(SIG_TIMESTAMP_HEADER);

        // Dev bypass: unsigned requests are allowed when `dev-tools` is on.
        // Present signatures are still validated (catches typos / key drift
        // in the test harness before they become production issues).
        #[cfg(feature = "dev-tools")]
        {
            if sig_hdr.is_none() && ts_hdr.is_none() {
                return Ok(Signed(body));
            }
        }

        let sig = sig_hdr
            .ok_or_else(|| {
                warn!(%method, %path, "signed request rejected: missing X-Skyportal-Sig header");
                (StatusCode::UNAUTHORIZED, "missing X-Skyportal-Sig header").into_response()
            })?
            .to_str()
            .map_err(|_| (StatusCode::BAD_REQUEST, "X-Skyportal-Sig not ASCII").into_response())?;
        let ts = ts_hdr
            .ok_or_else(|| {
                warn!(%method, %path, "signed request rejected: missing X-Skyportal-Timestamp header");
                (
                    StatusCode::UNAUTHORIZED,
                    "missing X-Skyportal-Timestamp header",
                )
                    .into_response()
            })?
            .to_str()
            .map_err(|_| {
                (StatusCode::BAD_REQUEST, "X-Skyportal-Timestamp not ASCII").into_response()
            })?;

        let ts_ms: u64 = ts.parse().map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "X-Skyportal-Timestamp not a unix-ms integer",
            )
                .into_response()
        })?;
        let now_ms = now_unix_ms();
        let diff_ms = now_ms.abs_diff(ts_ms);
        if diff_ms > SIG_MAX_SKEW.as_millis() as u64 {
            warn!(
                %method, %path, diff_ms,
                window_ms = SIG_MAX_SKEW.as_millis() as u64,
                "signed request rejected: timestamp skew exceeds window",
            );
            return Err((
                StatusCode::UNAUTHORIZED,
                format!(
                    "timestamp skew {}ms exceeds {}ms window",
                    diff_ms,
                    SIG_MAX_SKEW.as_millis()
                ),
            )
                .into_response());
        }

        let expected = compute_hmac(&state.hmac_key, ts_ms, method.as_str(), &path, &body);
        let provided = hex::decode(sig)
            .map_err(|_| (StatusCode::BAD_REQUEST, "X-Skyportal-Sig not hex").into_response())?;
        // Constant-time compare — `subtle::ConstantTimeEq` returns a `Choice`.
        use subtle::ConstantTimeEq;
        if expected.ct_eq(&provided).unwrap_u8() != 1 {
            warn!(
                %method, %path, body_len = body.len(), ts_ms,
                "signed request rejected: bad signature (key mismatch or corruption)",
            );
            return Err((StatusCode::UNAUTHORIZED, "bad signature").into_response());
        }
        Ok(Signed(body))
    }
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn compute_hmac(key: &[u8], ts_ms: u64, method: &str, path: &str, body: &[u8]) -> Vec<u8> {
    use hmac::{Hmac, Mac};
    type HmacSha256 = Hmac<sha2::Sha256>;
    let mut mac =
        HmacSha256::new_from_slice(key).expect("HMAC accepts any key length; 32 bytes fine");
    // Domain-separated framing: ts.method.path.bodyLen.body — the bodyLen
    // prevents a body-suffix-matching path confusion attack.
    mac.update(ts_ms.to_string().as_bytes());
    mac.update(b".");
    mac.update(method.as_bytes());
    mac.update(b".");
    mac.update(path.as_bytes());
    mac.update(b".");
    mac.update(body.len().to_string().as_bytes());
    mac.update(b".");
    mac.update(body);
    mac.finalize().into_bytes().to_vec()
}

/// Kaos taunt catchphrases (text-only — we can't bundle voice lines
/// without stepping on Activision's IP per SPEC §text-only-kaos).
/// Lines are paraphrased in Kaos-voice rather than quoted verbatim
/// from the games. Used by the session-takeover broadcast so the
/// evicted phone's Kaos overlay reads as a taunt, not the literal
/// string "Kaos". PLAN 4.12.3 follow-up 2026-04-24.
const KAOS_TAUNTS: &[&str] = &[
    "Behold my magnificent wickedness!",
    "Another worthless minion bends to my rule!",
    "Your puny phone is MINE now!",
    "Hahahaha! The portal kneels before Kaos!",
    "You snooze, you lose, imbecile!",
    "DOOM! DESTRUCTION! DETHRONEMENT!",
    "I have won! Again! As always!",
    "Your Skylanders are no match for my ultimate genius!",
    "Welcome to the Kaosphere, peasant!",
    "This is just the beginning of my EVIL MASTER PLAN!",
];

fn random_kaos_taunt() -> &'static str {
    use rand_core::RngCore;
    let idx = (rand_core::OsRng.next_u32() as usize) % KAOS_TAUNTS.len();
    KAOS_TAUNTS[idx]
}

/// Axum extractor that pulls the caller's session id from the `X-Session-Id`
/// request header. The phone receives its session id in the initial `Welcome`
/// WS event and attaches it to every REST call so the server can route
/// per-session state correctly. Rejects with 400 if the header is missing
/// or malformed.
pub struct CurrentSession(pub SessionId);

#[async_trait::async_trait]
impl<S> axum::extract::FromRequestParts<S> for CurrentSession
where
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        let Some(raw) = parts.headers.get("x-session-id") else {
            return Err((
                StatusCode::BAD_REQUEST,
                "missing X-Session-Id header — connect WS and read Event::Welcome first",
            )
                .into_response());
        };
        let s = raw
            .to_str()
            .map_err(|_| (StatusCode::BAD_REQUEST, "X-Session-Id not ASCII").into_response())?;
        let id = s
            .parse::<u64>()
            .map_err(|_| (StatusCode::BAD_REQUEST, "X-Session-Id not a u64").into_response())?;
        Ok(CurrentSession(SessionId(id)))
    }
}

pub fn router(state: Arc<AppState>, _phone_dist: std::path::PathBuf) -> Router {
    // `_phone_dist` was the live filesystem path the SPA was served
    // from before PLAN 7.1 baked the bundle into the exe via
    // `rust-embed`. Kept for now as a no-op param so the wizard +
    // config plumbing doesn't churn just to remove it; will drop in
    // a follow-up cleanup once the dust settles on the embedded path.
    #[allow(unused_mut)]
    let mut api = Router::new()
        .route("/api/figures", get(list_figures))
        .route("/api/figures/:id/image", get(figure_image))
        .route("/api/games/:serial/image", get(game_image))
        .route("/api/join-qr.png", get(join_qr))
        .route("/api/portal", get(get_portal))
        .route("/api/portal/slot/:n/load", post(load_slot))
        .route("/api/portal/slot/:n/clear", post(clear_slot))
        .route("/api/portal/slot/:n/reset", post(reset_slot))
        .route("/api/portal/refresh", post(refresh_portal))
        .route("/api/games", get(list_games))
        .route("/api/status", get(get_status))
        .route("/api/launch", post(launch_game))
        .route("/api/quit", post(quit_game))
        .route("/api/shutdown", post(shutdown_launcher))
        .route("/api/rpcs3/settings", post(open_rpcs3_settings))
        // PLAN 20.6 — GET current window mode (admin toggle state) + POST to
        // change it (rewrites config.json; restart-to-apply).
        .route(
            "/api/launcher/window-mode",
            get(get_window_mode).post(set_window_mode),
        )
        // PLAN S — GET current 2× render setting (admin toggle state) + POST to
        // change it (rewrites config.json; restart-to-apply).
        .route(
            "/api/launcher/render-2x",
            get(get_render_2x).post(set_render_2x),
        )
        .route("/api/profiles", get(list_profiles).post(create_profile))
        .route("/api/profiles/:id", axum::routing::delete(delete_profile))
        .route("/api/profiles/:id/unlock", post(unlock_profile))
        .route("/api/profiles/:id/lock", post(lock_profile))
        .route("/api/profiles/:id/reset_pin", post(reset_pin))
        .route("/api/profiles/:id/clear_resume", post(clear_resume))
        .route("/api/profiles/:id/kaos", post(set_kaos_enabled))
        .route("/api/version", get(get_version))
        .route("/ws", get(ws_handler));

    #[cfg(feature = "sky-stats")]
    {
        api = api
            .route(
                "/api/profiles/:profile_id/figures/:figure_id/stats",
                get(crate::sky_stats::get_figure_stats),
            )
            .route(
                "/api/profiles/:profile_id/figures/:figure_id/edit",
                post(crate::sky_edit::edit_figure),
            )
            .route(
                "/api/profiles/:profile_id/figures/:figure_id/reset",
                post(crate::sky_edit::reset_figure),
            );
    }

    #[cfg(feature = "dev-tools")]
    {
        api = api.route("/api/_dev/log", post(dev_log));
    }

    // PWA icons + manifest. The phone's index.html references stable URLs
    // (`/icons/icon-180.png`, `/manifest.webmanifest`); the server picks
    // which on-disk file to serve based on the `dev-tools` feature so a
    // dev build's home-screen install ends up with a Kaos-tinted icon
    // and "Skylander Portal (DEV)" name. Production swaps in the gold
    // variant + stock manifest. See phone/index.html for the contract.
    api = api
        .route("/icons/:filename", get(serve_icon))
        .route("/manifest.webmanifest", get(serve_manifest));

    #[cfg(feature = "test-hooks")]
    {
        api = api
            .route("/api/_test/inject_load", post(inject_load))
            .route("/api/_test/set_game", post(set_game_state))
            .route("/api/_test/game_trouble", post(set_game_trouble))
            .route("/api/_test/screen", get(screen_testhook))
            .route("/api/_test/boot_gate", get(boot_gate).post(set_boot_gate))
            .route("/api/_test/phone_link", post(set_phone_link))
            .route("/api/_test/inject_profile", post(inject_profile))
            .route("/api/_test/unlock_session", post(unlock_session_testhook))
            .route("/api/_test/hmac_key", get(hmac_key_testhook))
            .route(
                "/api/_test/clear_eviction_cooldown",
                post(clear_eviction_cooldown_testhook),
            )
            .route(
                "/api/_test/set_session_profile",
                post(set_session_profile_testhook),
            )
            .route("/api/_test/layout/:profile_id", get(layout_testhook))
            .route("/api/_test/fire_kaos_taunt", post(fire_kaos_taunt_testhook))
            .route("/api/_test/fire_kaos_swap", post(fire_kaos_swap_testhook))
            .route("/api/_test/fire_takeover", post(fire_takeover_testhook));
    }

    // Static phone SPA (PLAN 7.1). Serves out of the embedded
    // `phone/dist` snapshot; debug builds re-read from disk per
    // request via the rust-embed `debug-embed` opt-out, so trunk-
    // watch iteration keeps working without a server restart.
    //
    // Cache-busting: the embedded fallback handler emits `no-store`
    // on the SPA shell. iOS Safari (especially in PWA mode after
    // Add-to-Home-Screen) caches `index.html` aggressively; without
    // an explicit no-store header, every code change requires
    // deleting + re-adding the home-screen icon. Trunk-emitted
    // hashed wasm/js filenames are immutable and safe to cache.
    api.fallback(page).with_state(state)
}

/// The device the request's cookies prove, if any.
fn device_of(state: &AppState, headers: &axum::http::HeaderMap) -> Option<DeviceId> {
    let cookies = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok());
    Pairing::new(&state.hmac_key).device(cookies)
}

/// Everything that matched no route: the phone's page and its files. A `GET` of
/// the join address pairs the browser (OpenSpec BC.1) and sends it on to the
/// same address without the code, and every load of the page by a paired browser
/// gives its cookie a fresh age. `HEAD` pairs nobody.
async fn page(State(state): State<Arc<AppState>>, req: axum::extract::Request) -> Response {
    let device = device_of(&state, req.headers());
    let pairing = Pairing::new(&state.hmac_key);
    let get = req.method() == Method::GET;
    let path = req.uri().path();

    if get && path == "/" {
        let (codes, rest) = pairing::split_code(req.uri().query().unwrap_or_default());
        if !codes.is_empty() {
            let to = match rest.is_empty() {
                true => "/".to_string(),
                false => format!("/?{rest}"),
            };
            let right = codes.iter().any(|code| pairing.code_matches(code));
            let mut response = (
                StatusCode::SEE_OTHER,
                [
                    (header::LOCATION, to),
                    (header::CACHE_CONTROL, "no-store".to_string()),
                ],
            )
                .into_response();
            if right {
                // A browser already paired stays the device it was.
                let id = device.unwrap_or_else(DeviceId::random);
                add_cookie(&mut response, &pairing.set_cookie(id));
            }
            return response;
        }
    }

    match crate::embedded_assets::page_or_asset(path) {
        Ok(bytes) => {
            let mut response = crate::embedded_assets::page_response(bytes);
            if get && let Some(id) = device {
                add_cookie(&mut response, &pairing.set_cookie(id));
            }
            response
        }
        Err(file) => file,
    }
}

fn add_cookie(response: &mut Response, cookie: &str) {
    let value = HeaderValue::from_str(cookie).expect("hex and ascii attributes");
    response.headers_mut().append(header::SET_COOKIE, value);
}

async fn list_figures(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let session_id = headers
        .get("x-session-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .map(SessionId);

    let profile_id = match session_id {
        Some(sid) => state.sessions.profile_of(sid).await,
        None => None,
    };

    let usage: std::collections::HashMap<String, String> = match &profile_id {
        Some(pid) => state.profiles.fetch_usage(pid).await.unwrap_or_else(|e| {
            warn!("fetch_usage({pid}): {e}");
            std::collections::HashMap::new()
        }),
        None => std::collections::HashMap::new(),
    };

    let current_game = {
        let rpcs3 = state.rpcs3.lock().await;
        rpcs3
            .current
            .as_ref()
            .and_then(|g| skylander_core::game_of_origin_from_serial(&g.serial))
    };

    // A figure with no file to start one from is listed with the reason,
    // unless this holder already has its file.
    let held = match Holder::of(profile_id.as_deref()) {
        Some(holder) => crate::working_copies::held_ids(&holder).unwrap_or_else(|e| {
            warn!("held_ids({holder}): {e:#}");
            Default::default()
        }),
        None => Default::default(),
    };

    // Filter to figures compatible with the running game. When no game
    // is running (current_game is None) we return everything — that's
    // the "browse my collection" view from the join screen. Once a
    // game boots, only the figures playable in that title come back —
    // Chris flagged 2026-04-24 ("the skylander list doesn't seem to
    // be filtered to what is supported in game"). Pre-2026-04-24 the
    // handler computed a `compat` boolean and only used it as a sort
    // key, so newer-game figures still showed up under the supported
    // ones in earlier games — which the phone presented as playable.
    let mut figs: Vec<(Option<String>, PublicFigure)> = state
        .library
        .figures
        .iter()
        .filter(|f| match current_game {
            Some(cg) => skylander_core::is_compatible(f.game, f.category, cg),
            None => true,
        })
        .map(|f| {
            let last_used = usage.get(f.id.as_str()).cloned();
            let mut public = f.to_public();
            if crate::working_copies::fresh_source(&state.library, f).is_err()
                && !held.contains(f.id.as_str())
            {
                public.unavailable = Some(crate::working_copies::unavailable(f));
            }
            (last_used, public)
        })
        .collect();

    // WHY: `last_used` is `Option<String>` holding RFC3339 — None sorts
    // last so never-used figures come after used ones. Reverse on the
    // timestamp gives most-recent-first.
    figs.sort_by(|a, b| {
        match (&a.0, &b.0) {
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (Some(x), Some(y)) => y.cmp(x),
            (None, None) => std::cmp::Ordering::Equal,
        }
        .then_with(|| a.1.canonical_name.cmp(&b.1.canonical_name))
    });

    let out: Vec<PublicFigure> = figs.into_iter().map(|(_, f)| f).collect();
    axum::Json(out)
}

#[derive(Deserialize, Default)]
struct ImageQuery {
    #[serde(default)]
    size: Option<String>,
}

/// GET /api/figures/:id/image?size=thumb|hero
///
/// Serves the scraped wiki hero portrait from
/// `<data_root>/images/<id>/<size>.png`, or 404: the phone draws the figure's
/// element and name itself. Nothing is read from a pack.
async fn figure_image(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    axum::extract::Query(q): axum::extract::Query<ImageQuery>,
) -> Response {
    // Input validation — canonical FigureId forms post-PLAN-6.6.3:
    //   - `{6-hex}-{4-hex}` — tag-identity pack figures (common case)
    //   - `sha:{16-hex}` — parse-failure fallback
    // Be strict about the charset so this endpoint can't be turned into
    // an arbitrary-file-read vector.
    if !is_safe_figure_id(&id) {
        return (StatusCode::BAD_REQUEST, "bad figure id").into_response();
    }
    let size = match q.size.as_deref().unwrap_or("thumb") {
        "thumb" => "thumb",
        "hero" => "hero",
        other => {
            return (StatusCode::BAD_REQUEST, format!("unknown size: {other}")).into_response();
        }
    };

    let scraped = state
        .data_root
        .join("images")
        .join(&id)
        .join(format!("{size}.png"));

    if let Ok(bytes) = tokio::fs::read(&scraped).await {
        return image_response(bytes);
    }

    // Second-choice fallback when `size=hero` was requested but only a
    // `thumb.png` is on disk: serve the thumb. The hero slot is a gitignored
    // ~320px download that the scraper skips on fresh checkouts (thumb is the
    // committed 128×128 and covers the `.detail-hero-image` 128×128 render
    // size fine). Without this every figure's detail view had no portrait,
    // though 488 figures have real thumbnails on disk.
    if size == "hero" {
        let thumb = state.data_root.join("images").join(&id).join("thumb.png");
        if let Ok(bytes) = tokio::fs::read(&thumb).await {
            return image_response(bytes);
        }
    }

    (StatusCode::NOT_FOUND, "no image available").into_response()
}

fn image_response(bytes: Vec<u8>) -> Response {
    // Release builds cache hard — images don't change between versions,
    // and the 24h hit avoids re-downloading every portrait on each app
    // launch. Dev builds intentionally skip the cache so regens and
    // re-scrapes (`tools/rekey-figure-ids`, `tools/wiki-scrape`) are
    // visible without the reviewer knowing to clear Safari's store.
    // 6.6 live verify 2026-04-23 hit this — post-migration thumbs
    // looked like element-icon fallbacks until the 24h cache expired.
    #[cfg(feature = "dev-tools")]
    let cache_control = "no-cache";
    #[cfg(not(feature = "dev-tools"))]
    let cache_control = "public, max-age=86400";
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, cache_control),
        ],
        bytes,
    )
        .into_response()
}

/// Accepts the two `FigureId` shapes the pack walk produces (PLAN 6.6.3):
///   - `{6-hex}-{4-hex}` — tag-identity pack figures
///   - `sha:{hex}`       — parse-failure fallback (16 hex chars)
///
/// Anything else is rejected so this endpoint can't be coerced into
/// reading arbitrary paths under `data/images/`.
fn is_safe_figure_id(id: &str) -> bool {
    // `{6-hex}-{4-hex}`
    if id.len() == 11 {
        let bytes = id.as_bytes();
        if bytes[6] == b'-'
            && bytes[..6]
                .iter()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            && bytes[7..]
                .iter()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return true;
        }
    }
    if let Some(rest) = id.strip_prefix("sha:") {
        return rest.len() == 16 && rest.chars().all(|c| c.is_ascii_hexdigit());
    }
    false
}

/// GET /api/join-qr.png
///
/// Pre-rendered round QR of the phone's join URL (same URL the TV
/// launcher encodes — mDNS-stable when available, raw-IP fallback
/// otherwise). Computed once at startup in `main.rs` and stored as
/// `AppState.join_qr_png`; this handler just serves the bytes.
///
/// Used by the phone menu overlay's INVITE card to hand the QR to a
/// would-be new joiner without re-opening the TV launcher.
async fn join_qr(State(state): State<Arc<AppState>>) -> Response {
    if state.join_qr_png.is_empty() {
        return (StatusCode::INTERNAL_SERVER_ERROR, "join QR render failed").into_response();
    }
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            // Boot-id-scoped: URL + HMAC key both change only across
            // restarts, so ~1h cache is plenty. Phones re-fetch after
            // a server restart because the WS Welcome event's boot_id
            // mismatch flips them through the reconnect flow anyway.
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        (*state.join_qr_png).clone(),
    )
        .into_response()
}

/// GET /api/games/:serial/image
///
/// Serves the scraped box-art PNG from `<data_root>/games/<serial>.png` for
/// the phone's game-picker cards. Box art is optional polish — a miss returns
/// 404 with no fallback (cards render fine without an image thanks to their
/// per-slug CSS gradient).
async fn game_image(
    State(state): State<Arc<AppState>>,
    AxumPath(serial): AxumPath<String>,
) -> Response {
    serve_game_image(&state.data_root, &serial).await
}

/// Shared core of `game_image`, factored out so tests can exercise the
/// validation + filesystem logic against a temp `data_root` without having
/// to construct a full `AppState`.
async fn serve_game_image(data_root: &std::path::Path, serial: &str) -> Response {
    // Strict format check — path-traversal guard analogous to the figure
    // route's hex validation. All supported PS3 serials match
    // ^(BLUS|BLES|BCUS|BCES)\d{5}$; anything else is rejected without
    // touching the filesystem.
    if !is_valid_ps3_serial(serial) {
        return (StatusCode::BAD_REQUEST, "bad game serial").into_response();
    }

    let path = data_root.join("games").join(format!("{serial}.png"));
    match tokio::fs::read(&path).await {
        Ok(bytes) => image_response(bytes),
        Err(_) => (StatusCode::NOT_FOUND, "").into_response(),
    }
}

fn is_valid_ps3_serial(s: &str) -> bool {
    if s.len() != 9 {
        return false;
    }
    // `get`: a slice panics when byte 4 falls inside a character.
    if !matches!(s.get(..4), Some("BLUS" | "BLES" | "BCUS" | "BCES")) {
        return false;
    }
    s[4..].chars().all(|c| c.is_ascii_digit())
}

async fn get_portal(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let portal = state.portal.lock().await.clone();
    axum::Json(portal)
}

#[derive(Deserialize)]
struct LoadBody {
    figure_id: FigureId,
}

async fn load_slot(
    State(state): State<Arc<AppState>>,
    AxumPath(n): AxumPath<u8>,
    CurrentSession(sid): CurrentSession,
    Signed(body_bytes): Signed,
) -> Response {
    let slot = match SlotIndex::from_display(n) {
        Ok(s) => s,
        Err(_) => {
            return (StatusCode::BAD_REQUEST, format!("slot {n} out of range")).into_response();
        }
    };
    let body: LoadBody = match serde_json::from_slice(&body_bytes) {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("bad load body: {e}")).into_response(),
    };
    let figure = match state.lookup_figure(&body.figure_id) {
        Some(f) => f.clone(),
        None => return (StatusCode::NOT_FOUND, "unknown figure_id").into_response(),
    };
    let figure_id = figure.id.clone();

    // Who placed this figure? The caller's WS session's unlocked profile.
    // `None` means the session is locked — still allowed to load (placed_by
    // just falls back to None on the resulting SlotState); a locked session
    // can still operate the portal while other phones do their own thing.
    let placed_by = state.sessions.profile_of(sid).await;

    // The file the driver gets is always a working copy (PLAN 3.11.2), so
    // progress persists and the game never writes to the pack. A session with
    // no profile unlocked plays from a folder of its own.
    let Some(holder) = Holder::of(placed_by.as_deref()) else {
        warn!(profile = ?placed_by, "load refused: the session holds no profile id");
        return refused(StatusCode::FORBIDDEN, NOT_YOUR_PROFILE);
    };
    let path = match crate::working_copies::resolve_load_path(&state.library, &holder, &figure) {
        Ok((path, _)) => path,
        Err(e) => {
            let figure = figure.canonical_name.clone();
            return no_copy(e, Failed::SetUp { figure });
        }
    };

    // Bump figure_usage.last_used_at. Best-effort — we don't fail the load
    // just because the usage row can't be written.
    if let Some(profile_id) = &placed_by
        && let Err(e) = state
            .profiles
            .record_figure_usage(profile_id, &figure_id.0)
            .await
    {
        warn!("record_figure_usage failed: {e}");
    }

    // Back pressure: atomically flip the slot to Loading, rejecting if it's
    // already in-flight. Avoids queueing a second load that would open a
    // duplicate file dialog on top of the first one still in progress.
    let loading = SlotState::Loading {
        figure_id: Some(figure_id.clone()),
        placed_by: placed_by.clone(),
    };
    {
        let mut p = state.portal.lock().await;
        if matches!(p[slot.as_usize()], SlotState::Loading { .. }) {
            return (StatusCode::TOO_MANY_REQUESTS, "slot busy").into_response();
        }
        p[slot.as_usize()] = loading.clone();
    }
    let _ = state.events.send(skylander_core::Event::SlotChanged {
        slot,
        state: loading,
    });

    let job = DriverJob::LoadFigure {
        slot,
        figure_id,
        path,
        placed_by,
        canonical_name: figure.canonical_name.clone(),
    };
    if state.driver_tx.send(job).await.is_err() {
        return (StatusCode::SERVICE_UNAVAILABLE, "driver channel closed").into_response();
    }
    (StatusCode::ACCEPTED, "queued").into_response()
}

/// Reset a figure's working copy to the pack's fresh contents (destroys
/// level/gold/playtime). Expects the phone to have confirmed with the user
/// — extra-confirmation flow for Creation Crystals lives on the phone side.
///
/// Flow: clear the slot, re-fork the working copy from the pack, re-load.
/// Net effect: the same figure is back on the slot but with zero progress.
async fn reset_slot(
    State(state): State<Arc<AppState>>,
    AxumPath(n): AxumPath<u8>,
    CurrentSession(sid): CurrentSession,
    Signed(body_bytes): Signed,
) -> Response {
    let slot = match SlotIndex::from_display(n) {
        Ok(s) => s,
        Err(_) => {
            return (StatusCode::BAD_REQUEST, format!("slot {n} out of range")).into_response();
        }
    };
    #[derive(Deserialize)]
    struct ResetBody {
        figure_id: FigureId,
    }
    let body: ResetBody = match serde_json::from_slice(&body_bytes) {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("bad reset body: {e}")).into_response(),
    };
    let figure = match state.lookup_figure(&body.figure_id) {
        Some(f) => f.clone(),
        None => return (StatusCode::NOT_FOUND, "unknown figure_id").into_response(),
    };

    // Reset requires an unlocked profile — it's a destructive per-profile
    // action. A locked session isn't allowed to reset someone else's save.
    let Some(profile_id) = state.sessions.profile_of(sid).await else {
        return (StatusCode::FORBIDDEN, "unlock a profile first").into_response();
    };

    let Some(holder) = ProfileId::parse(&profile_id).map(Holder::Profile) else {
        warn!(profile = ?profile_id, "reset refused: the session holds no profile id");
        return refused(StatusCode::FORBIDDEN, NOT_YOUR_PROFILE);
    };

    // Refused before the slot is touched.
    let doing = Failed::Reset {
        figure: figure.canonical_name.clone(),
    };
    if let Err(e) = crate::working_copies::reset_source(&state.library, &holder, &figure) {
        return no_copy(e, doing);
    }

    // Back pressure: reject if the slot is already mid-transition.
    let loading = SlotState::Loading {
        figure_id: Some(figure.id.clone()),
        placed_by: Some(profile_id.clone()),
    };
    let before = {
        let mut p = state.portal.lock().await;
        if matches!(p[slot.as_usize()], SlotState::Loading { .. }) {
            return (StatusCode::TOO_MANY_REQUESTS, "slot busy").into_response();
        }
        std::mem::replace(&mut p[slot.as_usize()], loading.clone())
    };
    let _ = state.events.send(skylander_core::Event::SlotChanged {
        slot,
        state: loading,
    });

    // Start the working copy over. If this fails the driver never gets
    // called: the slot goes back as it was and the phone gets a toast.
    let path = match crate::working_copies::reset_to_fresh(&state.library, &holder, &figure) {
        Ok((path, _)) => path,
        Err(e) => {
            state.portal.lock().await[slot.as_usize()] = before.clone();
            let _ = state.events.send(skylander_core::Event::SlotChanged {
                slot,
                state: before,
            });
            // Every phone saw the slot go to loading and back.
            if let crate::working_copies::NoCopy::Failed(why) = &e {
                phone_words::toast(&state.events, &doing, why);
            }
            return no_copy(e, doing);
        }
    };

    let job = DriverJob::LoadFigure {
        slot,
        figure_id: figure.id.clone(),
        path,
        placed_by: Some(profile_id),
        canonical_name: figure.canonical_name.clone(),
    };
    if state.driver_tx.send(job).await.is_err() {
        return (StatusCode::SERVICE_UNAVAILABLE, "driver channel closed").into_response();
    }
    (StatusCode::ACCEPTED, "queued").into_response()
}

/// What a phone is told when it names a profile it hasn't unlocked.
const NOT_YOUR_PROFILE: &str = "Unlock that profile on this phone first.";

/// The folder a route that names a profile may act on: the calling session's
/// own unlocked profile and no other. A name that is no id is refused before
/// the session is asked.
#[cfg(feature = "sky-stats")]
// The error is the reply itself, sent at once.
#[allow(clippy::result_large_err)]
pub(crate) async fn own_profile(
    state: &AppState,
    session: SessionId,
    named: &str,
) -> Result<Holder, Response> {
    let Some(id) = ProfileId::parse(named) else {
        warn!(profile = ?named, "refused: not a profile id");
        return Err(refused(StatusCode::BAD_REQUEST, NOT_YOUR_PROFILE));
    };
    if state.sessions.profile_of(session).await.as_deref() != Some(id.as_str()) {
        warn!(
            profile = id.as_str(),
            "refused: not the caller's unlocked profile"
        );
        return Err(refused(StatusCode::FORBIDDEN, NOT_YOUR_PROFILE));
    }
    Ok(Holder::Profile(id))
}

/// The reply for a figure with no file: its sentence, for the phone to show,
/// or for a failure nothing that names a path.
pub(crate) fn no_copy(why: crate::working_copies::NoCopy, doing: Failed) -> Response {
    match why {
        crate::working_copies::NoCopy::Unavailable(message) => {
            refused(StatusCode::CONFLICT, message)
        }
        crate::working_copies::NoCopy::Failed(e) => {
            phone_words::reply(StatusCode::INTERNAL_SERVER_ERROR, &doing, &e)
        }
    }
}

async fn clear_slot(
    State(state): State<Arc<AppState>>,
    AxumPath(n): AxumPath<u8>,
    Signed(_body): Signed,
) -> Response {
    let slot = match SlotIndex::from_display(n) {
        Ok(s) => s,
        Err(_) => {
            return (StatusCode::BAD_REQUEST, format!("slot {n} out of range")).into_response();
        }
    };

    // placed_by=None for clears — the slot is emptying, ownership doesn't
    // apply. Any inbound Loaded after this keeps its own placed_by.
    let loading = SlotState::Loading {
        figure_id: None,
        placed_by: None,
    };
    {
        let mut p = state.portal.lock().await;
        if matches!(p[slot.as_usize()], SlotState::Loading { .. }) {
            return (StatusCode::TOO_MANY_REQUESTS, "slot busy").into_response();
        }
        p[slot.as_usize()] = loading.clone();
    }
    let _ = state.events.send(skylander_core::Event::SlotChanged {
        slot,
        state: loading,
    });

    if state
        .driver_tx
        .send(DriverJob::ClearSlot { slot })
        .await
        .is_err()
    {
        return (StatusCode::SERVICE_UNAVAILABLE, "driver channel closed").into_response();
    }
    (StatusCode::ACCEPTED, "queued").into_response()
}

async fn refresh_portal(State(state): State<Arc<AppState>>, Signed(_body): Signed) -> Response {
    if state
        .driver_tx
        .send(DriverJob::RefreshPortal)
        .await
        .is_err()
    {
        return (StatusCode::SERVICE_UNAVAILABLE, "driver channel closed").into_response();
    }
    (StatusCode::ACCEPTED, "queued").into_response()
}

#[derive(Serialize)]
struct PublicGame {
    serial: GameSerial,
    display_name: String,
}

impl From<&InstalledGame> for PublicGame {
    fn from(g: &InstalledGame) -> Self {
        PublicGame {
            serial: g.serial.clone(),
            display_name: g.display_name.clone(),
        }
    }
}

async fn list_games(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    // A phone's ask is one of the moments the folder and its games.yml are
    // read; a change also goes to every phone over the socket.
    state.look_for_rpcs3_folder();
    let list: Vec<PublicGame> = state.games.list().iter().map(PublicGame::from).collect();
    axum::Json(list)
}

#[derive(Serialize)]
struct StatusBody {
    /// True iff an `RpcsProcess` handle is held in the lifecycle.
    /// Under PLAN 4.15.16 this stays true across game quits (stop_emulation
    /// leaves the process alive); it's false only during the brief startup
    /// window before the initial spawn completes and during crash-respawn.
    /// The phone game picker can use this to gate launch affordances on
    /// "emulator actually ready".
    rpcs3_running: bool,
    current_game: Option<GameLaunched>,
}

async fn get_status(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let rpcs3 = state.rpcs3.lock().await;
    axum::Json(StatusBody {
        rpcs3_running: rpcs3.process.is_some(),
        current_game: rpcs3.current.clone(),
    })
}

/// Version handshake body — just the server's compile-time token.
/// Phone compares against its own baked-in `BUILD_TOKEN`; a mismatch
/// raises the StaleVersion overlay telling the user to refresh.
#[derive(Serialize)]
struct VersionBody {
    build_token: &'static str,
}

/// GET /api/version
///
/// Signed so that on a bad HMAC key the phone gets a 401 here and
/// surfaces the pairing overlay (same as any other signed request
/// would). Thereby a single handshake covers BOTH failure modes
/// the phone cares about: wrong-key AND stale-bundle. Called at app
/// mount and after every WS reconnect.
async fn get_version(Signed(_body): Signed) -> Response {
    axum::Json(VersionBody {
        build_token: BUILD_TOKEN,
    })
    .into_response()
}

/// PLAN 20.6 — current launcher window mode, so the phone's Konami-gated admin
/// toggle renders the correct state. Unsigned read (mirrors `get_status`).
#[derive(Serialize)]
struct WindowModeStatus {
    window_mode: crate::config::WindowMode,
}

async fn get_window_mode(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    axum::Json(WindowModeStatus {
        window_mode: state.window_mode,
    })
}

/// PLAN S — current 2× render-pass setting, so the phone's admin toggle renders the
/// correct state. Unsigned read (mirrors `get_window_mode`).
#[derive(Serialize)]
struct Render2xStatus {
    render_2x: bool,
}

async fn get_render_2x(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    axum::Json(Render2xStatus {
        render_2x: state.render_2x,
    })
}

#[derive(Deserialize)]
struct SetWindowModeBody {
    window_mode: crate::config::WindowMode,
}

/// POST /api/launcher/window-mode — grown-ups action (Konami-gated on the
/// phone). Rewrites `window_mode` in config.json; takes effect on the next
/// launcher restart (the viewport flags are fixed at `eframe::run_native`, so a
/// live flip would mean recreating the window). Returns 202. Dev builds read
/// `.env.dev` rather than config.json, so there the write is a logged no-op and
/// the phone's "restart to apply" hint is advisory only. PLAN 20.6.
async fn set_window_mode(Signed(body): Signed) -> Response {
    let req: SetWindowModeBody = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("bad body: {e}")).into_response(),
    };
    let path = match crate::paths::config_json_path() {
        Ok(p) => p,
        Err(e) => {
            warn!("window-mode: config path error: {e}");
            return (StatusCode::INTERNAL_SERVER_ERROR, "config path error").into_response();
        }
    };
    match crate::wizard::PersistedConfig::read(&path) {
        Ok(mut persisted) => {
            persisted.window_mode = req.window_mode;
            if let Err(e) = persisted.write(&path) {
                warn!("window-mode: write config.json failed: {e}");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "couldn't persist window mode",
                )
                    .into_response();
            }
            info!(
                "window mode set to {:?} (restart to apply)",
                req.window_mode
            );
        }
        Err(e) => {
            // Dev builds (no config.json — `.env.dev` is the source) land here.
            warn!("window-mode: no config.json to update ({e}); dev build? not persisted");
        }
    }
    (
        StatusCode::ACCEPTED,
        "window mode saved — restart the launcher to apply",
    )
        .into_response()
}

#[derive(Deserialize)]
struct SetRender2xBody {
    render_2x: bool,
}

/// POST /api/launcher/render-2x — grown-ups action (Konami-gated). Rewrites
/// `render_2x` in config.json; takes effect on the next launcher boot (the launcher
/// exports `SKYLANDER_SURFACE_2X` from cfg at startup, inherited by the RPCS3 child).
/// Returns 202. Dev builds read `.env.dev`, so there the write is a logged no-op.
/// PLAN S.
async fn set_render_2x(Signed(body): Signed) -> Response {
    let req: SetRender2xBody = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("bad body: {e}")).into_response(),
    };
    let path = match crate::paths::config_json_path() {
        Ok(p) => p,
        Err(e) => {
            warn!("render-2x: config path error: {e}");
            return (StatusCode::INTERNAL_SERVER_ERROR, "config path error").into_response();
        }
    };
    match crate::wizard::PersistedConfig::read(&path) {
        Ok(mut persisted) => {
            persisted.render_2x = req.render_2x;
            if let Err(e) = persisted.write(&path) {
                warn!("render-2x: write config.json failed: {e}");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "couldn't persist render-2x",
                )
                    .into_response();
            }
            info!("2x render set to {} (restart to apply)", req.render_2x);
        }
        Err(e) => {
            warn!("render-2x: no config.json to update ({e}); dev build? not persisted");
        }
    }
    (
        StatusCode::ACCEPTED,
        "2x render saved — restart the launcher to apply",
    )
        .into_response()
}

#[derive(Deserialize)]
struct LaunchBody {
    serial: GameSerial,
}

/// RAII handle that clears `LauncherStatus::loading_game` on drop UNLESS
/// explicitly disarmed via [`LoadingGuard::disarm`].
///
/// The launch handler arms a guard right after setting `loading_game` so
/// every error-return path scrubs the LOADING surface (otherwise the TV
/// would sit on it forever after a boot failure). Once boot succeeds, the
/// success path disarms the guard so `loading_game` survives all the way
/// through shader/cache compile (~minutes for first runs) — the launcher
/// dispatcher clears it later when it transitions to the in-game render.
/// Disarming is essential: without it, the QR card flashes back the
/// instant `launch_game` returns (Chris flagged 2026-04-19).
struct LoadingGuard<'a> {
    status: &'a Arc<std::sync::Mutex<crate::state::LauncherStatus>>,
    /// `None` once the boot is queued: from there the worker tells the phones.
    events: Option<&'a tokio::sync::broadcast::Sender<Event>>,
    clear_on_drop: bool,
}

impl<'a> LoadingGuard<'a> {
    /// New guard armed to clear on drop. Use after writing
    /// `loading_game = Some(...)` so that any early-return error path
    /// implicitly scrubs the surface.
    fn armed(
        status: &'a Arc<std::sync::Mutex<crate::state::LauncherStatus>>,
        events: &'a tokio::sync::broadcast::Sender<Event>,
    ) -> Self {
        Self {
            status,
            events: Some(events),
            clear_on_drop: true,
        }
    }

    /// Cancel the on-drop clear. Call only on the success path, after the
    /// post-boot `LauncherStatus` write — the launcher dispatcher then owns
    /// clearing `loading_game` on the in-game transition.
    fn disarm(&mut self) {
        self.clear_on_drop = false;
    }
}

impl Drop for LoadingGuard<'_> {
    fn drop(&mut self) {
        if !self.clear_on_drop {
            return;
        }
        if let Ok(mut st) = self.status.lock() {
            st.loading_game = None;
        }
        // For a phone that was told this game was starting.
        if let Some(events) = self.events {
            let _ = events.send(Event::GameChanged { current: None });
        }
    }
}

/// Refused because a game is on its way up (or just got there): the body names
/// it, so the phone can say so instead of calling its own tap a failure.
fn starting(game: GameLaunched) -> Response {
    (StatusCode::CONFLICT, axum::Json(game)).into_response()
}

/// A refusal in the one shape the phone reads: `{"message": …}`, a sentence for
/// a person. Never a path or a file name; those go to the log.
pub(crate) fn refused(status: StatusCode, message: impl Into<String>) -> Response {
    let body = serde_json::json!({ "message": message.into() });
    (status, axum::Json(body)).into_response()
}

/// Why a launch can't work before anything is started. A boot without firmware
/// leaves the emulator waiting on a dialog on the TV. The mock driver has no
/// emulator to ask for any.
fn firmware_refusal(state: &AppState) -> Option<Response> {
    if matches!(state.driver_kind, crate::config::DriverKind::Mock) {
        return None;
    }
    match firmware::check(&state.emulator_dir, ConfigLayout::HOST) {
        Firmware::Installed(_) => None,
        Firmware::Missing => {
            warn!(
                dir = %state.emulator_dir.display(),
                "launch refused: no PS3 firmware in RPCS3"
            );
            Some(refused(StatusCode::CONFLICT, firmware::MISSING_AT_LAUNCH))
        }
        Firmware::Unknown(why) => {
            warn!("couldn't check for PS3 firmware, the emulator decides: {why}");
            None
        }
    }
}

/// Runs `work` to its end whatever happens to the request awaiting it. A phone
/// that locks or loses Wi-Fi drops its request and the handler with it; what
/// has been claimed and put on the TV must not go with them.
async fn outlive_request(work: impl Future<Output = Response> + Send + 'static) -> Response {
    match tokio::spawn(work).await {
        Ok(response) => response,
        // A panic goes on as it did in the request. Nothing cancels the task
        // while a request is here to see it.
        Err(e) => std::panic::resume_unwind(e.into_panic()),
    }
}

async fn launch_game(State(state): State<Arc<AppState>>, Signed(body_bytes): Signed) -> Response {
    let body: LaunchBody = match serde_json::from_slice(&body_bytes) {
        Ok(b) => b,
        Err(e) => {
            return (StatusCode::BAD_REQUEST, format!("bad launch body: {e}")).into_response();
        }
    };
    // Ahead of the game: a folder that was missing at start left no games.
    if state.look_for_rpcs3_folder() {
        warn!(dir = %state.config_dir.display(), "launch refused: the RPCS3 folder is missing");
        return refused(StatusCode::CONFLICT, FOLDER_MISSING_AT_LAUNCH);
    }
    let Some(game) = state.games.find(&body.serial) else {
        return refused(
            StatusCode::NOT_FOUND,
            "That game isn't in the list any more.",
        );
    };
    if let Some(refusal) = firmware_refusal(&state) {
        return refusal;
    }

    // PLAN 10.8.4 direct-boot: RPCS3 is launched on demand, not at
    // server startup. `process` being None here just means "no game is
    // running yet" — it's the normal pre-launch state. We only refuse
    // if a game is *already* running (caller must /api/quit first).
    let mut guard = state.rpcs3.lock().await;
    if let Some(running) = guard.current.clone() {
        return starting(running);
    }
    // PLAN 16.9.3: refuse to boot while the settings GUI is open — a second
    // RPCS3 instance would collide on the singleton lockfile + IPC socket.
    if guard.config_gui.as_mut().is_some_and(|p| p.is_alive()) {
        return refused(
            StatusCode::CONFLICT,
            "Close RPCS3's settings on the TV's computer first.",
        );
    }
    // A restart in progress keeps the game it took; so does another launch.
    let Some(claim) = guard.boot.claim(Booter::Launch) else {
        return match guard.boot.booting() {
            Some(game) => starting(game),
            None => refused(StatusCode::CONFLICT, guard.boot.busy_with()),
        };
    };
    claim.boots(GameLaunched {
        serial: game.serial.clone(),
        display_name: game.display_name.clone(),
    });
    drop(guard);

    // No await between the claim and here, so a dropped request has either
    // claimed nothing or leaves the launch running.
    outlive_request(boot_claimed(state, body, game, claim)).await
}

/// The launch from its claim on: LOADING, the boot, and what follows it.
async fn boot_claimed(
    state: Arc<AppState>,
    body: LaunchBody,
    game: InstalledGame,
    claim: crate::state::BootClaim,
) -> Response {
    info!(
        serial = %body.serial,
        display_name = %game.display_name,
        "booting game (RPCS3 already running — UIA-pick + boot by serial)",
    );

    // Tell the launcher UI we're loading. RAII so any error return
    // path below automatically clears the flag — the launcher would
    // otherwise sit on a stale "LOADING ..." surface forever after a
    // boot failure. The success path also clears (drop on function
    // return) and then sets `rpcs3_running = true` + `current_game =
    // Some(name)`, which transitions the launcher into in-game.
    //
    // PLAN 4.15.9 — if a switch-in-progress flag is set (prior
    // /api/quit?switch=true), clear it here. The SWITCHING GAMES
    // heading was the bridge visual; now we're loading the next game
    // and the launcher should show that instead.
    if let Ok(mut st) = state.launcher_status.lock() {
        st.loading_game = Some(game.display_name.clone());
        st.switching = false;
        // Before the boot, not after: the crash screen would hide LOADING for
        // the whole of it, and a launch that fails leaves the QR.
        st.end_crash();
    }
    let mut loading_guard = LoadingGuard::armed(&state.launcher_status, &state.events);

    // PLAN 10.8.4: serial-validation lives in the BootDirect path now.
    // The games.yml lookup below either resolves to a real EBOOT or
    // returns 404 with the same "isn't in RPCS3's library" message the
    // old UIA enumeration produced. UIA EnumerateGames is gone — RPCS3
    // doesn't run at startup any more, so there's no library to walk.

    // PLAN 4.20.x — pre-set the primary display mode if we've captured
    // one for this serial on a prior boot. RPCS3's launch sequence
    // requests the game's preferred resolution mid-boot, which on
    // mismatched-desktop displays triggers a mode flicker that masks
    // egui-side animations (Chris 2026-04-24). With the mode already
    // matching what RPCS3 wants, the boot stays at one resolution and
    // the launcher's animations survive.
    // Demo boots nothing that changes the mode, so it leaves the TV's alone.
    let demo = matches!(state.driver_kind, crate::config::DriverKind::Mock);
    if !demo {
        match state.profiles.get_display_mode(body.serial.as_str()).await {
            Ok(Some(mode)) => {
                let was_set = crate::display_mode::try_set(mode);
                info!(
                    serial = %body.serial.as_str(),
                    ?mode,
                    was_set,
                    "pre-set display mode from saved per-game preference",
                );
            }
            Ok(None) => {
                info!(
                    serial = %body.serial.as_str(),
                    "no saved display mode — first launch, will capture after boot",
                );
            }
            Err(e) => {
                warn!(
                    serial = %body.serial.as_str(),
                    "display mode lookup failed: {e}; proceeding without pre-set",
                );
            }
        }
    }

    // Resolve serial → game directory → EBOOT.BIN via games.yml
    // (PLAN 10.8.4). 404 if the picked serial isn't in RPCS3's library.
    //
    // Skipped under the mock driver: BootDirect's mock branch ignores
    // `eboot_path` entirely (no real RPCS3 to spawn), and on macOS
    // there's typically no RPCS3 install at all so `games.yml` won't
    // exist — the lookup would always 404 and every game-card click
    // would dead-end on the picker. Gated on driver kind rather than
    // `cfg(windows)` so a future Mac port with a real driver still
    // gets the lookup. (PLAN 9.7 sibling fix, surfaced 2026-05-04
    // playtest.)
    let eboot_path = if demo {
        std::path::PathBuf::new()
    } else {
        let not_in_library = || {
            refused(
                StatusCode::NOT_FOUND,
                format!(
                    "{} isn't in RPCS3's library. Add it there, then try again.",
                    game.display_name
                ),
            )
        };
        let Some(game_dir) = state.games.dir_of(&body.serial) else {
            return not_in_library();
        };
        match skylander_rpcs3_control::games_yml::eboot_for(&game_dir) {
            Some(p) => p,
            None => {
                warn!(
                    serial = %body.serial.as_str(),
                    dir = %game_dir.display(),
                    "launch refused: no EBOOT.BIN in the game's folder"
                );
                return refused(
                    StatusCode::NOT_FOUND,
                    format!(
                        "The game files for {} are missing. Check it in RPCS3 on the TV's computer.",
                        game.display_name
                    ),
                );
            }
        }
    };

    // The reason goes to the log: it can name files.
    let did_not_start = |why: String| {
        warn!(serial = %body.serial.as_str(), "launch failed: {why}");
        refused(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("{} didn't start. Try again.", game.display_name),
        )
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    if let Err(e) = state
        .driver_tx
        .send(crate::state::DriverJob::BootDirect {
            eboot_path,
            expected_name: game.display_name.clone(),
            display_name: game.display_name.clone(),
            serial: body.serial.as_str().to_string(),
            timeout: Duration::from_secs(180),
            claim: Arc::new(claim),
            done: tx,
        })
        .await
    {
        return did_not_start(format!("queue BootDirect: {e}"));
    }
    loading_guard.events = None;
    match rx.await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return did_not_start(format!("direct-boot failed: {e:#}")),
        Err(e) => return did_not_start(format!("BootDirect ack dropped: {e}")),
    }

    // BootDirect handler already published current + current_eboot in
    // RpcsLifecycle, set rpcs3_running + current_game in launcher_status,
    // and broadcast Event::GameChanged. The handler still needs to
    // disarm the loading guard so the LOADING surface persists across
    // shader-compile (handler closes that out on the in-game transition).
    loading_guard.disarm();
    if demo {
        return (StatusCode::ACCEPTED, "launched").into_response();
    }

    // PLAN 4.20.x — capture the display mode after the first
    // skylander hits the portal. Earlier we used `game_playable + 2s`
    // but Trap Team (and likely others) don't surface clean shader-
    // compile state, so `game_playable` can fire mid-boot at the
    // wrong resolution. The first portal load is a more stable
    // signal: the user is actively playing, RPCS3 is rendering a
    // gameplay frame, and the display mode has settled into whatever
    // the game is going to use. Run detached so the launch handler
    // returns immediately.
    let capture_state = state.clone();
    let capture_serial = body.serial.as_str().to_string();
    tokio::spawn(async move {
        use skylander_core::SlotState;
        // Wait up to 5 minutes for the first portal load. Skylanders
        // games gate the portal slot until the player gets through
        // the intro / demands a figure on the portal — varies by
        // game, but 5 min covers everything Chris's family hits.
        let deadline = std::time::Instant::now() + Duration::from_secs(300);
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if std::time::Instant::now() > deadline {
                info!(
                    serial = %capture_serial,
                    "display mode capture skipped — no portal load within 5 min",
                );
                return;
            }
            // current_game cleared (quit/switch) → bail.
            let still_running = capture_state
                .launcher_status
                .lock()
                .map(|s| s.current_game.is_some())
                .unwrap_or(false);
            if !still_running {
                info!(
                    serial = %capture_serial,
                    "display mode capture aborted — game ended before first load",
                );
                return;
            }
            // Any slot occupied → first load has happened, capture now.
            let any_loaded = {
                let portal = capture_state.portal.lock().await;
                portal.iter().any(|s| matches!(s, SlotState::Loaded { .. }))
            };
            if any_loaded {
                break;
            }
        }
        // Tiny settle so the game's display mode has fully stabilised
        // after the first frame of "loaded figure on portal" finishes
        // rendering. 200ms covers a handful of frames at the worst-
        // case 30Hz.
        tokio::time::sleep(Duration::from_millis(200)).await;
        match crate::display_mode::get_current() {
            Ok(Some(mode)) => {
                if let Err(e) = capture_state
                    .profiles
                    .save_display_mode(&capture_serial, mode)
                    .await
                {
                    warn!(serial = %capture_serial, ?mode, "save_display_mode failed: {e}");
                } else {
                    info!(serial = %capture_serial, ?mode, "captured display mode for next launch");
                }
            }
            Ok(None) => {
                info!(
                    serial = %capture_serial,
                    "EnumDisplaySettings returned no mode — capture skipped",
                );
            }
            Err(e) => {
                warn!(serial = %capture_serial, "display mode read failed: {e}");
            }
        }
    });

    (StatusCode::ACCEPTED, "launched").into_response()
}

#[derive(Deserialize)]
struct QuitQuery {
    #[serde(default)]
    force: bool,
    /// PLAN 4.15.9 — `true` when the phone's HOLD TO SWITCH GAMES fired.
    /// Server sets `launcher_status.switching = true` so the launcher
    /// holds iris-closed + "SWITCHING GAMES" text instead of playing
    /// the ReturnFromGame reveal. Cleared on the next `/api/launch`.
    #[serde(default)]
    switch: bool,
}

#[cfg(feature = "test-hooks")]
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum InjectLoadOutcome {
    Ok,
    FileInUse { message: Option<String> },
    QtModal { message: String },
    Timeout,
}

#[cfg(feature = "test-hooks")]
#[derive(Deserialize)]
struct InjectLoadBody {
    /// Sequence of outcomes for upcoming `load` calls.
    outcomes: Vec<InjectLoadOutcome>,
}

#[cfg(feature = "test-hooks")]
#[derive(Deserialize)]
struct SetGameBody {
    /// `None` → clear the current game.
    current: Option<GameLaunched>,
}

/// Up unless a test cut it (`/api/_test/phone_link`).
#[cfg(feature = "test-hooks")]
static PHONE_LINK: std::sync::LazyLock<tokio::sync::watch::Sender<bool>> =
    std::sync::LazyLock::new(|| tokio::sync::watch::Sender::new(true));

#[cfg(feature = "test-hooks")]
#[derive(Deserialize)]
struct PhoneLinkBody {
    up: bool,
}

/// Drops every phone's socket and refuses new ones until it is up again, so a
/// test can change things while a phone isn't listening.
#[cfg(feature = "test-hooks")]
async fn set_phone_link(axum::Json(body): axum::Json<PhoneLinkBody>) -> Response {
    PHONE_LINK.send_replace(body.up);
    (StatusCode::ACCEPTED, "set").into_response()
}

#[cfg(feature = "test-hooks")]
async fn boot_gate() -> Response {
    axum::Json(*crate::state::boot_gate::GATE.borrow()).into_response()
}

#[cfg(feature = "test-hooks")]
async fn set_boot_gate(axum::Json(body): axum::Json<crate::state::boot_gate::Gate>) -> Response {
    crate::state::boot_gate::GATE.send_modify(|g| {
        g.hold = body.hold;
        g.fail = body.fail;
    });
    (StatusCode::ACCEPTED, "set").into_response()
}

/// Which surface the TV is told to draw: `in_game` is `Main` with a game in
/// play, `main` the QR or LOADING. The e2e can't read the pixels.
#[cfg(feature = "test-hooks")]
async fn screen_testhook(State(state): State<Arc<AppState>>) -> Response {
    use crate::state::LauncherScreen;
    let screen = state.launcher_status.lock().map(|st| match st.screen {
        LauncherScreen::Main
            if st.rpcs3_running && st.current_game.is_some() && st.game_playable =>
        {
            "in_game"
        }
        LauncherScreen::Main => "main",
        LauncherScreen::Crashed { .. } => "crashed",
        LauncherScreen::Farewell => "farewell",
        LauncherScreen::ServerError { .. } => "server_error",
    });
    screen.unwrap_or("poisoned").into_response()
}

#[cfg(feature = "test-hooks")]
#[derive(Deserialize)]
struct GameTroubleBody {
    /// A `game_crashed` or `game_recovering` event, or `None` once over.
    trouble: Option<Event>,
}

/// What the crash supervisor leaves behind and broadcasts, without an emulator.
#[cfg(feature = "test-hooks")]
async fn set_game_trouble(
    State(state): State<Arc<AppState>>,
    axum::Json(body): axum::Json<GameTroubleBody>,
) -> Response {
    if body.trouble.is_some() {
        state.rpcs3.lock().await.current = None;
    }
    if let Ok(mut st) = state.launcher_status.lock() {
        match body.trouble.clone() {
            Some(Event::GameCrashed { message }) => st.crash(message),
            other => st.game_trouble = other,
        }
    }
    if let Some(evt) = body.trouble {
        let _ = state.events.send(evt);
        let _ = state.events.send(Event::GameChanged { current: None });
    }
    (StatusCode::ACCEPTED, "set").into_response()
}

#[cfg(feature = "test-hooks")]
async fn set_game_state(
    State(state): State<Arc<AppState>>,
    axum::Json(body): axum::Json<SetGameBody>,
) -> Response {
    let mut guard = state.rpcs3.lock().await;
    guard.current = body.current.clone();
    if body.current.is_some()
        && let Ok(mut st) = state.launcher_status.lock()
    {
        st.end_crash();
    }
    let _ = state.events.send(Event::GameChanged {
        current: body.current,
    });
    (StatusCode::ACCEPTED, "set").into_response()
}

#[cfg(feature = "test-hooks")]
async fn inject_load(
    State(state): State<Arc<AppState>>,
    axum::Json(body): axum::Json<InjectLoadBody>,
) -> Response {
    let mock = match &state.test_mock {
        Some(m) => m.clone(),
        None => {
            return (
                StatusCode::CONFLICT,
                "/api/_test/inject_load requires the mock driver",
            )
                .into_response();
        }
    };
    let mapped: Vec<skylander_rpcs3_control::MockOutcome> = body
        .outcomes
        .into_iter()
        .map(|o| match o {
            InjectLoadOutcome::Ok => skylander_rpcs3_control::MockOutcome::Ok,
            InjectLoadOutcome::FileInUse { message } => {
                skylander_rpcs3_control::MockOutcome::FileInUse {
                    message: message.unwrap_or_else(|| "file is in use".into()),
                }
            }
            InjectLoadOutcome::QtModal { message } => {
                skylander_rpcs3_control::MockOutcome::QtModal { message }
            }
            InjectLoadOutcome::Timeout => skylander_rpcs3_control::MockOutcome::Timeout,
        })
        .collect();
    mock.queue_load_outcomes(mapped);
    (StatusCode::ACCEPTED, "queued").into_response()
}

async fn quit_game(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(q): axum::extract::Query<QuitQuery>,
    Signed(_body): Signed,
) -> Response {
    // `?force=true` only answers a crash: it never stops a running game.
    //
    // PLAN 10.8.4 direct-boot: "quit" means "kill RPCS3 entirely" —
    // there's no library-view fallback. PLAN 10.8.7b adds a
    // cover-before-kill window: set `cover_active` (or `switching`,
    // for the switch flavour), wait for the launcher to render the
    // opaque cover (≥1 tick of its 4 Hz in-game heartbeat), THEN
    // kill RPCS3 underneath the cover. Without this gap RPCS3 dies
    // before the launcher's next frame and the still-rendered
    // transparent in-game panel briefly reveals the desktop.
    let claim = {
        let guard = state.rpcs3.lock().await;
        let claim = guard.boot.claim(Booter::Quit);
        if guard.current.is_none() {
            // The supervisor took the game and is about to bring it back:
            // saying it quit would be false.
            if guard.boot.held_by() == Some(Booter::Recovery) {
                return (StatusCode::CONFLICT, "the game is restarting").into_response();
            }
            // Nothing to quit is what the caller asked for. RETURN TO GAMES on
            // the crash screen always lands here, and so does a second phone's
            // quit.
            if let Ok(mut st) = state.launcher_status.lock()
                && matches!(st.game_trouble, Some(Event::GameCrashed { .. }))
            {
                st.end_crash();
            }
            return (StatusCode::ACCEPTED, "no game is running").into_response();
        }
        // `force` is the crash screen's RETURN TO GAMES, and the game that
        // crashed is never `current`: the supervisor took it. One that is was
        // booted since, by someone else, and stays. Saying so again takes the
        // pressing phone off its picker.
        if q.force {
            let current = guard.current.clone();
            let _ = state.events.send(Event::GameChanged { current });
            return (StatusCode::ACCEPTED, "another game has started").into_response();
        }
        match (claim, guard.boot.held_by()) {
            (Some(claim), _) => claim,
            // Another quit, or SHUT DOWN, is already ending it.
            (None, Some(Booter::Quit) | None) => {
                return (StatusCode::ACCEPTED, "already quitting").into_response();
            }
            (None, _) => {
                return (StatusCode::CONFLICT, "the game is still starting").into_response();
            }
        }
    };

    // As in a launch: claimed, so it finishes without the request.
    outlive_request(end_game(state, q.switch, claim)).await
}

/// The quit from its claim on. `_claim` is held to the end: a crash while this
/// runs is not restarted.
async fn end_game(state: Arc<AppState>, switch: bool, _claim: crate::state::BootClaim) -> Response {
    // Phase 1: arm cover. switching=true takes precedence over
    // cover_active in back-face selection (gives SWITCHING badge for
    // ?switch=true, RETURNING badge otherwise).
    if let Ok(mut st) = state.launcher_status.lock() {
        if switch {
            st.switching = true;
        } else {
            st.cover_active = true;
        }
    }

    // Phase 2: let the cover land before killing RPCS3. The iris-open
    // (`ReturnFromGame`) animation takes `INTRO_TRANSITION_S = 1.8s`
    // to grow from `iris_radius=0` to `IRIS_FULL`. Under the
    // 10.8.7e+ punch-through model, killing RPCS3 mid-animation
    // leaves a half-grown opaque disc surrounded by
    // see-through-to-desktop transparency — exactly the "sudden
    // flip" we just removed. Wait for the cover to fully land
    // (~1.5s — slight overlap with the tail of the ease-out cubic,
    // imperceptible to the user) before killing.
    tokio::time::sleep(Duration::from_millis(1500)).await;

    // Phase 3: kill RPCS3 behind the cover. Now safe — the launcher
    // is rendering opaque (Main with iris animating 0→IRIS_FULL,
    // Returning or Switching back-face).
    let mut guard = state.rpcs3.lock().await;
    guard.current = None;
    guard.current_eboot = None;
    let proc = guard.process.take();
    drop(guard);
    if let Some(mut proc) = proc {
        // PLAN 16.6.1.3: under no-GUI + IPC there's no "RPCS3 " main window — pass
        // the IPC-published game-window handle so WM_CLOSE has a real target
        // (else it falls back to the legacy main-window lookup / force path).
        let hwnd = state
            .launcher_status
            .lock()
            .ok()
            .and_then(|st| st.game_window_handle);
        let result = tokio::task::spawn_blocking(move || {
            proc.shutdown_graceful_to_hwnd(hwnd, Duration::from_millis(500))
        })
        .await;
        match result {
            Ok(Ok(path)) => info!(?path, "quit: RPCS3 killed"),
            Ok(Err(e)) => warn!("quit errored: {e}"),
            Err(e) => warn!("quit task panicked: {e}"),
        }
    }

    // Phase 4: clear lifecycle flags. Leave switching=true if it was
    // a switch (next /api/launch clears it on entry); clear
    // cover_active so the launcher's ReturnFromGame animation can
    // land on AwaitingConnect.
    if let Ok(mut st) = state.launcher_status.lock() {
        st.rpcs3_running = false;
        st.current_game = None;
        st.cover_active = false;
        // Raised by a hang that the quit has just ended.
        st.frozen = false;
    }

    // Reset the portal snapshot since the game is no longer loaded.
    *state.portal.lock().await = std::array::from_fn(|_| SlotState::Empty);
    let _ = state.events.send(Event::PortalSnapshot {
        slots: std::array::from_fn(|_| SlotState::Empty),
    });
    let _ = state.events.send(Event::GameChanged { current: None });

    (StatusCode::ACCEPTED, "quit").into_response()
}

/// POST /api/shutdown — phone's SHUT DOWN menu action (PLAN 4.15.11 +
/// 4.15.16).
///
/// Coordinated exit:
/// 1. If a game is running, stop emulation first so RPCS3 can flush its
///    caches cleanly. Best-effort — if stop fails we still proceed.
/// 2. Gracefully shut down the RPCS3 process (File → Exit via WM_CLOSE).
///    The launcher's Job Object would kill it on viewport-close anyway,
///    but a graceful exit gives RPCS3 a chance to write its config +
///    shader caches before it dies.
/// 3. Flip the launcher into the `Farewell` surface. The egui side
///    runs a ~3s countdown, then sends `ViewportCommand::Close` which
///    is the same mechanism the Exit-to-Desktop button uses.
///
/// We don't exit the server process directly because (a) the eframe
/// loop owns the only legal way to close the viewport cleanly, and
/// (b) the farewell screen gives the user visual confirmation before
/// the window disappears.
async fn shutdown_launcher(State(state): State<Arc<AppState>>, Signed(_body): Signed) -> Response {
    info!("shutdown requested via /api/shutdown");

    // Nothing starts from here on, and a boot or a restart under way stops.
    state.rpcs3.lock().await.boot.close();

    // Flip screen to Farewell IMMEDIATELY, before touching RPCS3. Why:
    // during in-game the launcher paints a transparent CentralPanel so
    // RPCS3 shows through. If we kill RPCS3 first the user sees a frame
    // of desktop before the Farewell render takes over (Chris 2026-04-
    // 24). Flipping to Farewell first routes the dispatcher to the
    // Farewell arm, which paints the dark-iris + GOODBYE badge over
    // the still-running game — RPCS3 dies BENEATH the cover, invisible
    // to the user.
    if let Ok(mut st) = state.launcher_status.lock() {
        st.screen = crate::state::LauncherScreen::Farewell;
    }

    // Everything else is detached so the HTTP handler returns 202 to
    // the phone *now*. The Farewell countdown fires `ViewportCommand::
    // Close` ~3.8s later, which tears down the axum server too — if
    // this handler were still awaiting the stop + graceful-exit dance
    // at that point, the in-flight response gets cut and the phone
    // renders a "shutdown failed" toast even though the launcher
    // actually did shut down. Phone wants a fast ACK; the teardown
    // proceeds on its own timeline.
    let detached_state = state.clone();
    tokio::spawn(async move {
        // Give the iris-wipe close animation time to complete before
        // we start killing RPCS3. The display-mode flip back to
        // desktop res when the process dies drops frames and
        // obliterates any in-flight close animation — waiting 1.2s
        // lets the ~1s close (with its 200ms lead-in lag) settle
        // into a fully-dark screen before the mode flip hits.
        tokio::time::sleep(Duration::from_millis(1200)).await;

        crate::state::end_emulators(&detached_state.rpcs3, &detached_state.launcher_status).await;
    });

    (StatusCode::ACCEPTED, "farewell").into_response()
}

/// POST /api/rpcs3/settings — open RPCS3's full settings GUI on the TV for
/// on-demand per-game configuration (PLAN 16.9.3 — the CONFIGURE GAME admin
/// action). Launches a **separate** RPCS3 instance in plain-GUI mode (no
/// `--no-gui`, none of the borderless/IPC env) pointed at `config_dir`; the user
/// edits a game's Custom Configuration with the HTPC keyboard/mouse and RPCS3
/// persists `config/custom_configs/config_<SERIAL>.yml` for the `--no-gui` boots
/// to consume — the controller never reads or writes that YAML. The launcher
/// minimises while it's open (the Qt window needs the whole TV); a one-shot
/// watcher restores everything when the user closes RPCS3.
///
/// - **409** while a game is running (the two RPCS3 instances would collide on
///   the singleton lockfile + IPC socket) — the user quits to the picker first.
///   No auto-stop.
/// - **202** (no-op) if the settings GUI is already open.
/// - **409** on the mock driver (no real RPCS3 to configure).
/// - **409** while the RPCS3 folder is missing: the emulator would make it.
async fn open_rpcs3_settings(
    State(state): State<Arc<AppState>>,
    Signed(_body): Signed,
) -> Response {
    if matches!(state.driver_kind, crate::config::DriverKind::Mock) {
        return (
            StatusCode::CONFLICT,
            "RPCS3 settings aren't available on this platform",
        )
            .into_response();
    }

    if state.look_for_rpcs3_folder() {
        return refused(StatusCode::CONFLICT, FOLDER_MISSING_AT_LAUNCH);
    }

    // Held until `config_gui` is stored, which is what a launch looks at.
    let _claim = {
        let mut guard = state.rpcs3.lock().await;
        if guard.current.is_some() {
            return (
                StatusCode::CONFLICT,
                "stop the running game before opening RPCS3 settings",
            )
                .into_response();
        }
        if guard.config_gui.as_mut().is_some_and(|p| p.is_alive()) {
            return (StatusCode::ACCEPTED, "settings already open").into_response();
        }
        // A dead handle the watcher hasn't reaped yet — drop it before relaunch.
        guard.config_gui = None;
        match guard.boot.claim(Booter::Settings) {
            Some(claim) => claim,
            None if guard.boot.held_by() == Some(Booter::Settings) => {
                return (StatusCode::ACCEPTED, "settings already opening").into_response();
            }
            None => {
                return (StatusCode::CONFLICT, "a game is starting or stopping").into_response();
            }
        }
    };

    let exe = state.rpcs3_exe.clone();
    let config_dir = state.config_dir.clone();
    let launched = tokio::task::spawn_blocking(move || {
        skylander_rpcs3_control::RpcsProcess::launch_gui_config(&exe, Some(&config_dir))
    })
    .await;
    let proc = match launched {
        Ok(Ok(p)) => p,
        Ok(Err(e)) => {
            return phone_words::reply(StatusCode::INTERNAL_SERVER_ERROR, &Failed::Settings, &e);
        }
        Err(e) => {
            warn!("open RPCS3 settings: launch task panicked: {e}");
            return (StatusCode::INTERNAL_SERVER_ERROR, "launch task panicked").into_response();
        }
    };

    {
        let mut guard = state.rpcs3.lock().await;
        guard.config_gui = Some(proc);
    }
    if let Ok(mut st) = state.launcher_status.lock() {
        st.config_gui_open = true;
    }
    let _ = state
        .events
        .send(Event::Rpcs3SettingsChanged { open: true });
    info!("RPCS3 settings GUI opened for per-game config");

    // One-shot watcher restores the launcher + phones when the user closes it.
    crate::state::spawn_config_gui_watcher(
        state.rpcs3.clone(),
        state.launcher_status.clone(),
        state.events.clone(),
        Duration::from_millis(750),
    );

    (StatusCode::ACCEPTED, "settings opening").into_response()
}

/// Optional WS query string, how a reconnecting phone gets its old seat back.
/// `?token=` is the secret from its last `Welcome` and takes that session
/// whether or not its old socket has been noticed gone. `?reclaim=<profile_id>`
/// only adopts a ghost (PLAN 8.1.4): profile ids are public, so one must never
/// take a live session. Neither matching means the normal `register()` path.
#[derive(Debug, Clone, Default, Deserialize)]
struct WsQuery {
    reclaim: Option<String>,
    token: Option<String>,
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    Query(q): Query<WsQuery>,
    State(state): State<Arc<AppState>>,
) -> Response {
    #[cfg(feature = "test-hooks")]
    if !*PHONE_LINK.borrow() {
        return (StatusCode::SERVICE_UNAVAILABLE, "link cut by a test").into_response();
    }
    ws.on_upgrade(move |socket| handle_ws(socket, state, q))
        .into_response()
}

/// Sends one event; `false` means the socket is dead.
async fn send_event<S>(sender: &mut S, evt: &Event) -> bool
where
    S: Sink<Message> + Unpin,
{
    match serde_json::to_string(evt) {
        Ok(j) => sender.send(Message::Text(j)).await.is_ok(),
        Err(e) => {
            debug!("serialize event: {e}");
            true
        }
    }
}

/// Welcome, the portal snapshot and the session's profile. Returns the profile
/// id the session holds.
async fn send_session_state<S>(
    sender: &mut S,
    state: &Arc<AppState>,
    sid: SessionId,
) -> Option<String>
where
    S: Sink<Message> + Unpin,
{
    // First: the client's session id, so it can attach it on REST and filter
    // targeted broadcast events for itself.
    // No token for a session evicted before it got here.
    let token = state.sessions.get(sid).await.map(|s| s.token);
    let welcome = Event::Welcome {
        session_id: sid.0,
        boot_id: state.boot_id,
        token: token.unwrap_or_default(),
    };
    send_event(sender, &welcome).await;

    let snap: [SlotState; SLOT_COUNT] = state.portal.lock().await.clone();
    send_event(sender, &Event::PortalSnapshot { slots: snap }).await;

    // May have been seeded by `pending_unlock` from a test-hook, or stay None
    // in production until the phone unlocks.
    let current_profile = state.sessions.profile_of(sid).await;
    let unlocked = match &current_profile {
        Some(pid) => match state.profiles.get(pid).await {
            Ok(Some(row)) => Some(UnlockedProfile {
                id: row.id,
                display_name: row.display_name,
                color: row.color,
                kaos_enabled: row.kaos_enabled,
            }),
            _ => None,
        },
        None => None,
    };
    let evt = Event::ProfileChanged {
        session_id: sid.0,
        profile: unlocked,
    };
    send_event(sender, &evt).await;
    current_profile
}

/// What every phone shares beyond the portal: the game, the settings screen on
/// the TV, the installed games, a missing RPCS3 folder, a crash or recovery
/// still showing. A phone that reconnects or falls behind has no other way to
/// learn what it missed of these.
async fn send_room_state<S>(sender: &mut S, state: &Arc<AppState>) -> bool
where
    S: Sink<Message> + Unpin,
{
    let current = state.rpcs3.lock().await.current.clone();
    let (open, missing, trouble) = state
        .launcher_status
        .lock()
        .map(|st| {
            (
                st.config_gui_open,
                st.missing_rpcs3_folder.is_some(),
                st.game_trouble.clone(),
            )
        })
        .unwrap_or_default();
    let games = state.games.list();
    // The game first: on the phone a running game dismisses the crash screen.
    let mut ok = send_event(sender, &Event::GameChanged { current }).await;
    ok &= send_event(sender, &Event::Rpcs3SettingsChanged { open }).await;
    // The list before the folder, so the line never clears over an old one.
    ok &= send_event(sender, &Event::GamesChanged { games }).await;
    ok &= send_event(sender, &Event::Rpcs3FolderChanged { missing }).await;
    if let Some(evt) = trouble {
        ok &= send_event(sender, &evt).await;
    }
    ok
}

/// For a phone that fell behind the event channel. `false` means the socket is
/// dead.
async fn resend_state<S>(sender: &mut S, state: &Arc<AppState>, sid: SessionId) -> bool
where
    S: Sink<Message> + Unpin,
{
    // Only an eviction takes a connected session out of the registry, and its
    // `TakenOver` may be among the events this phone lost.
    if state.sessions.get(sid).await.is_none() {
        let left = state
            .sessions
            .forced_evict_cooldown_left(std::time::Instant::now())
            .await;
        let evt = Event::TakenOver {
            session_id: sid.0,
            by_kaos: random_kaos_taunt().to_string(),
            cooldown_remaining_secs: left.as_secs_f32().ceil() as u32,
        };
        return send_event(sender, &evt).await;
    }
    send_session_state(sender, state, sid).await;
    send_room_state(sender, state).await
}

/// Tells a socket its session has moved to another, so its page stops trying.
/// To the phone it is a takeover with nothing to wait out. A socket that is
/// really gone can't take the words, so they get a second and no more.
async fn say_replaced<S>(sender: &mut S, sid: SessionId)
where
    S: Sink<Message> + Unpin,
{
    let evt = Event::TakenOver {
        session_id: sid.0,
        by_kaos: random_kaos_taunt().to_string(),
        cooldown_remaining_secs: 0,
    };
    let farewell = async {
        send_event(sender, &evt).await;
        let close = CloseFrame {
            code: crate::profiles::CLOSE_REPLACED,
            reason: "replaced".into(),
        };
        let _ = sender.send(Message::Close(Some(close))).await;
    };
    let _ = tokio::time::timeout(Duration::from_secs(1), farewell).await;
}

/// Resolves when a test cuts the phones' network.
#[cfg(feature = "test-hooks")]
async fn link_cut() {
    let mut up = PHONE_LINK.subscribe();
    let _ = up.wait_for(|up| !*up).await;
}

#[cfg(not(feature = "test-hooks"))]
async fn link_cut() {
    std::future::pending().await
}

/// How often a socket is pinged. A browser answers a protocol ping by itself,
/// so the phone needs no code for it. Long enough for a phone on weak Wi-Fi to
/// get a resent packet through before the next one, and no cost on a LAN with
/// two sockets.
pub(crate) const PING_INTERVAL: Duration = Duration::from_secs(10);

/// Pings in a row that nothing came back for before the socket counts as
/// closed: 30 to 40 s of silence. One lost packet or a late answer never does
/// it. Erring short costs little while nobody else joins: a ghost's figures
/// stay on the portal and its token takes the seat back. A third phone that
/// evicts it clears them.
pub(crate) const MAX_UNANSWERED_PINGS: u32 = 3;

/// Generic over the socket so the tests can act between two handshake
/// messages; production only ever passes axum's `WebSocket`.
async fn handle_ws<S>(socket: S, state: Arc<AppState>, query: WsQuery)
where
    S: Stream<Item = Result<Message, axum::Error>> + Sink<Message> + Send + 'static,
{
    state
        .connected_clients
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);

    let (mut sender, mut receiver) = socket.split();

    // Subscribe before registering and before reading anything the handshake
    // sends, so a change from here on is either in the handshake or queued for
    // the writer. A queued event can repeat or predate the snapshot: each one
    // overwrites what it names, in send order, so the phone ends on the latest.
    let mut rx: broadcast::Receiver<Event> = state.events.subscribe();

    // A phone coming back. Its token takes its own session, live or ghosted;
    // failing that, the profile id it last had unlocked adopts a ghost (PLAN
    // 8.1.4). Either way the SessionId is the one it had.
    let taken = match query.token.as_deref() {
        Some(t) if !t.is_empty() => state.sessions.take_over(t).await,
        _ => None,
    };
    let claimed = match (taken, query.reclaim.as_deref()) {
        (Some((sid, events, conn)), _) => Some((sid, events, Some(conn))),
        (None, Some(pid)) if !pid.is_empty() => state
            .sessions
            .claim_ghost(pid)
            .await
            .map(|(sid, events)| (sid, events, None)),
        _ => None,
    };

    // Register with the 2-slot FIFO. Three outcomes:
    //   - Admitted(sid): seat was free, proceed.
    //   - AdmittedByEvicting { session, evicted, evicted_ghost_profile }:
    //     we took the oldest seat. If the seat was a live phone, broadcast
    //     `TakenOver` to that session. If it was a ghost, the phone is
    //     already gone; instead clean up the figures it had on the portal.
    //   - RejectedByCooldown: both seats full and the 1-min forced-evict
    //     cooldown hasn't elapsed; send an Error event and close.
    let is_reclaim = claimed.is_some();
    let (sid, replay_events, taken_connection) = if let Some(claimed) = claimed {
        // No registration, no eviction, no cooldown.
        claimed
    } else {
        let outcome = state.sessions.register().await;
        let sid = match outcome {
            RegistrationOutcome::Admitted(sid) => sid,
            RegistrationOutcome::AdmittedByEvicting {
                session,
                evicted,
                evicted_ghost_profile,
            } => {
                if let Some(pid) = evicted_ghost_profile {
                    // Force-evicted a ghost: no live WS to notify, just
                    // drop the figures it left on the portal.
                    state.clear_slots_for_profile(&pid).await;
                } else {
                    // Live phone is being shown the takeover screen.
                    // Cooldown was just started by the registry (PLAN
                    // 3.10), so the remaining wall-clock window is
                    // exactly `FORCED_EVICT_COOLDOWN`. Phone uses this
                    // to drive its local 1Hz countdown + disabled
                    // KICK BACK IN button (PLAN 8.2a).
                    let cooldown_remaining_secs =
                        crate::profiles::FORCED_EVICT_COOLDOWN.as_secs() as u32;
                    let _ = state.events.send(Event::TakenOver {
                        session_id: evicted.0,
                        by_kaos: random_kaos_taunt().to_string(),
                        cooldown_remaining_secs,
                    });
                }
                session
            }
            RegistrationOutcome::RejectedByCooldown { retry_after } => {
                let secs = retry_after.as_secs_f32().ceil() as u64;
                let evt = phone_words::cooling_down(secs);
                if let Ok(j) = serde_json::to_string(&evt) {
                    let _ = sender.send(Message::Text(j)).await;
                }
                let _ = sender.send(Message::Close(None)).await;
                state
                    .connected_clients
                    .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                return;
            }
        };
        (sid, Vec::new(), None)
    };
    // Nobody else can have taken a session whose token hasn't been sent yet. An
    // evicted one has no connection to hand out, and the default matches none.
    let connection = match taken_connection {
        Some(c) => c,
        None => state
            .sessions
            .get(sid)
            .await
            .map(|s| s.connection)
            .unwrap_or_default(),
    };
    // Publish the new session snapshot so the TV launcher can update its
    // orbit pip count + max-players card flip (PLAN 4.15.6 / 4.15.7).
    state.publish_session_snapshot().await;

    // Where the phone stands: Welcome, portal, profile.
    let current_profile = send_session_state(&mut sender, &state, sid).await;

    // If this session came in with a profile already bound (via
    // `pending_unlock`, typically after a reload or test-hook seed), offer the
    // resume prompt here. Without this hook the WS-reconnect path would
    // silently miss it — `unlock_profile` is only the explicit-PIN-entry path.
    //
    // Sent on `sender` directly: this one is for this socket, and a broadcast
    // would reach the other phone too.
    //
    // Skipped on a reclaim (PLAN 8.1.3) — the figures are already on the
    // portal (ghost protection), so prompting "Resume last setup?" would be
    // redundant + confusing.
    if !is_reclaim
        && let Some(pid) = current_profile
        && let Some(evt) = build_resume_prompt(&state, sid.0, &pid).await
    {
        send_event(&mut sender, &evt).await;
    }

    send_room_state(&mut sender, &state).await;

    // Replay buffer (PLAN 8.1.4) — events that arrived while this
    // session was ghosted, flushed in arrival order to the
    // freshly-reclaimed connection. Sent on `sender` directly (not
    // broadcast) so they land before the writer starts pumping
    // live events. Empty for every non-reclaim path.
    if !replay_events.is_empty() {
        info!(
            session_id = sid.0,
            count = replay_events.len(),
            "ghost reclaim — flushing replay buffer to reconnected phone",
        );
        for evt in &replay_events {
            if !send_event(&mut sender, evt).await {
                break;
            }
        }
    }

    // A phone that goes away without closing (battery, out of range) sends
    // nothing back, and no send here fails for minutes. Kept apart from the
    // writer, which may be stuck sending to that very phone.
    let unanswered = AtomicU32::new(0);
    let ping_due = tokio::sync::Notify::new();
    let heartbeat = async {
        let mut tick =
            tokio::time::interval_at(tokio::time::Instant::now() + PING_INTERVAL, PING_INTERVAL);
        // A stalled runtime must not make up for lost ticks in a burst, which
        // would count pings no phone had time to answer.
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            if unanswered.load(Ordering::Relaxed) >= MAX_UNANSWERED_PINGS {
                break;
            }
            unanswered.fetch_add(1, Ordering::Relaxed);
            ping_due.notify_one();
        }
    };

    // Writer — forward broadcast events to the socket. No server-side
    // filtering: each client gets every event, and client-side JS filters
    // session-targeted variants (`ProfileChanged`, `TakenOver`) by
    // `session_id`. The set of possible values is tiny (≤2) so the network
    // overhead is negligible.
    let writer = async {
        loop {
            let received = tokio::select! {
                evt = rx.recv() => evt,
                () = ping_due.notified() => {
                    if sender.send(Message::Ping(Vec::new())).await.is_err() {
                        break;
                    }
                    continue;
                }
            };
            let delivered = match received {
                Ok(evt) => send_event(&mut sender, &evt).await,
                // Events are gone for good, so say where things stand instead.
                // What is still queued follows and repeats or predates that,
                // which the phone takes (each event overwrites, in send order).
                Err(broadcast::error::RecvError::Lagged(missed)) => {
                    info!(
                        session_id = sid.0,
                        missed, "phone fell behind; resending state"
                    );
                    resend_state(&mut sender, &state, sid).await
                }
                Err(broadcast::error::RecvError::Closed) => false,
            };
            if !delivered {
                break;
            }
        }
    };

    // Reader — no inbound commands yet (REST covers those); just watch
    // for close, and hear the pongs. Anything at all means the phone is there.
    let reader = async {
        while let Some(Ok(msg)) = receiver.next().await {
            if matches!(msg, Message::Close(_)) {
                break;
            }
            unanswered.store(0, Ordering::Relaxed);
        }
    };

    // Either one ending ends the connection: a socket left open with nobody
    // writing to it shows as connected on the phone and never changes again.
    let replaced = tokio::select! {
        () = writer => false,
        () = reader => false,
        // Gone quiet: the same end as a closed socket.
        () = heartbeat => {
            info!(session_id = sid.0, "phone stopped answering pings");
            false
        }
        () = link_cut() => false,
        () = connection.replaced() => true,
    };
    if replaced {
        info!(session_id = sid.0, "session taken over by a new socket");
        say_replaced(&mut sender, sid).await;
    }

    // Disconnect dispatch (PLAN 8.1.4):
    //   - Locked session (no profile bound) → drop it. Nothing to
    //     preserve; a fresh connect re-registers from scratch.
    //   - Profile-bound session → ghost it. The profile's placed
    //     figures stay on the portal until the phone comes back with its
    //     token or `?reclaim=<pid>`, or `GHOST_TIMEOUT` elapses (the
    //     periodic sweep clears slots and removes the entry).
    //   - Taken over by a newer socket → it isn't ours to touch.
    //
    // Ghosts continue to count against `MAX_SESSIONS`, so a 3rd
    // connection still triggers forced eviction; the ghost path in
    // `register_at` surfaces the evicted profile_id so cleanup runs
    // there too. PLAN 3.10.9's eager-cleanup contract is preserved
    // for live phones whose connection was never associated with a
    // profile.
    let ghosted = state
        .sessions
        .release(sid, &connection, std::time::Instant::now())
        .await;
    if let Some(pid) = ghosted {
        info!(
            session_id = sid.0,
            profile_id = %pid,
            "WS dropped — ghosting session, deferring slot cleanup"
        );
    }
    state.publish_session_snapshot().await;
    state
        .connected_clients
        .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
}

// ============================================================ profile routes

/// A profile route's own refusal (a PIN, name or colour it won't take) is a
/// sentence of ours and the phone's to show; anything else is the database's.
fn profiles_failed(e: &anyhow::Error) -> Response {
    match e.downcast_ref::<crate::profiles::Invalid>() {
        Some(invalid) => refused(StatusCode::BAD_REQUEST, invalid.0),
        None => phone_words::reply(StatusCode::INTERNAL_SERVER_ERROR, &Failed::Profiles, e),
    }
}

async fn list_profiles(State(state): State<Arc<AppState>>) -> Response {
    match state.profiles.list().await {
        Ok(rows) => {
            let public: Vec<PublicProfile> = rows.iter().map(PublicProfile::from).collect();
            axum::Json(public).into_response()
        }
        Err(e) => profiles_failed(&e),
    }
}

#[derive(Deserialize)]
struct CreateProfileBody {
    display_name: String,
    pin: String,
    color: String,
}

async fn create_profile(
    State(state): State<Arc<AppState>>,
    Signed(body_bytes): Signed,
) -> Response {
    let body: CreateProfileBody = match serde_json::from_slice(&body_bytes) {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                format!("bad create-profile body: {e}"),
            )
                .into_response();
        }
    };
    match state.profiles.count().await {
        Ok(n) if (n as usize) >= MAX_PROFILES => {
            return (
                StatusCode::CONFLICT,
                format!("profile limit reached ({MAX_PROFILES})"),
            )
                .into_response();
        }
        Ok(_) => {}
        Err(e) => return profiles_failed(&e),
    }

    match state
        .profiles
        .create(&body.display_name, &body.pin, &body.color)
        .await
    {
        Ok(id) => (
            StatusCode::CREATED,
            axum::Json(serde_json::json!({
                "id": id,
                "display_name": body.display_name,
                "color": body.color,
            })),
        )
            .into_response(),
        Err(e) => profiles_failed(&e),
    }
}

#[derive(Deserialize)]
struct PinBody {
    pin: String,
}

async fn delete_profile(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Signed(_body_bytes): Signed,
) -> Response {
    // No PIN re-verification (PLAN 9.7 playtest 2026-05-04). Delete
    // lives behind the Konami-gated Manage Profiles flow and the
    // hold-to-confirm action button — that's the auth gate. The
    // `_body_bytes` capture keeps the `Signed` extractor wired so the
    // HMAC check still runs; older phone bundles that send `{ "pin":
    // "..." }` round-trip cleanly because we just ignore the body.
    match state.profiles.delete(&id).await {
        Ok(true) => (StatusCode::OK, "deleted").into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "no such profile").into_response(),
        Err(e) => profiles_failed(&e),
    }
}

async fn unlock_profile(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    CurrentSession(sid): CurrentSession,
    Signed(body_bytes): Signed,
) -> Response {
    let body: PinBody = match serde_json::from_slice(&body_bytes) {
        Ok(b) => b,
        Err(e) => {
            return (StatusCode::BAD_REQUEST, format!("bad unlock body: {e}")).into_response();
        }
    };
    let now = std::time::Instant::now();
    match state.profiles.lockouts.check(&id, now).await {
        LockoutCheck::LockedOut { retry_after } => {
            let secs = retry_after.as_secs_f32().ceil() as u64;
            return axum::response::Response::builder()
                .status(StatusCode::UNAUTHORIZED)
                .header("Retry-After", secs.max(1).to_string())
                .body(axum::body::Body::from(format!(
                    "locked out; retry in {secs}s"
                )))
                .unwrap();
        }
        LockoutCheck::Allowed => {}
    }

    let ok = match state.profiles.verify_pin(&id, &body.pin).await {
        Ok(v) => v,
        Err(e) => return profiles_failed(&e),
    };

    if !ok {
        let triggered = state.profiles.lockouts.record_failure(&id, now).await;
        if triggered {
            return axum::response::Response::builder()
                .status(StatusCode::UNAUTHORIZED)
                .header(
                    "Retry-After",
                    crate::profiles::LOCKOUT_DURATION.as_secs().to_string(),
                )
                .body(axum::body::Body::from("too many attempts; locked out"))
                .unwrap();
        }
        return (StatusCode::UNAUTHORIZED, "wrong pin").into_response();
    }

    state.profiles.lockouts.record_success(&id).await;

    let row = match state.profiles.get(&id).await {
        Ok(Some(r)) => r,
        Ok(None) => return (StatusCode::NOT_FOUND, "no such profile").into_response(),
        Err(e) => return profiles_failed(&e),
    };

    // Bind the unlocked profile to this specific WS session. Other phones
    // stay independent.
    state.sessions.set_profile(sid, Some(id.clone())).await;
    // Republish session pips so the TV orbit picks up this profile's
    // colour + initial (PLAN 4.15.7).
    state.publish_session_snapshot().await;

    let unlocked = UnlockedProfile {
        id: row.id.clone(),
        display_name: row.display_name.clone(),
        color: row.color.clone(),
        kaos_enabled: row.kaos_enabled,
    };
    // Broadcast — both connected clients receive it, only the one whose
    // session_id matches applies the update.
    let _ = state.events.send(Event::ProfileChanged {
        session_id: sid.0,
        profile: Some(unlocked.clone()),
    });

    // PLAN 3.12.2: if this profile has a stored portal layout from an earlier
    // session, offer a "Resume last setup?" prompt. Broadcast; the client
    // filters by its own session id. Silent on DB errors — resume is a nice-
    // to-have, not worth failing the unlock for.
    maybe_send_resume_prompt(&state, sid.0, &id).await;

    (StatusCode::OK, axum::Json(unlocked)).into_response()
}

/// Load + parse the persisted layout for `profile_id`, returning an
/// `Event::ResumePrompt` if one should be offered (layout exists and isn't
/// all-Empty). Caller sends via either `sender` (direct, for handshake)
/// or `state.events` (broadcast, once the phone is past its handshake).
async fn build_resume_prompt(
    state: &Arc<AppState>,
    session_id: u64,
    profile_id: &str,
) -> Option<Event> {
    let json = match state.profiles.load_portal_layout(profile_id).await {
        Ok(Some(j)) => j,
        Ok(None) => return None,
        Err(e) => {
            warn!("load_portal_layout({profile_id}): {e}");
            return None;
        }
    };
    let slots: [SlotState; SLOT_COUNT] = match serde_json::from_str(&json) {
        Ok(a) => a,
        Err(e) => {
            warn!("parse last_portal_layout_json for {profile_id}: {e}");
            return None;
        }
    };
    if slots.iter().all(|s| matches!(s, SlotState::Empty)) {
        return None;
    }
    Some(Event::ResumePrompt { session_id, slots })
}

/// Convenience wrapper that builds + broadcasts. Used from REST handlers
/// (`unlock_profile`, the test-hook unlock path) where the recipient
/// session already has a writer task draining the broadcast channel.
async fn maybe_send_resume_prompt(state: &Arc<AppState>, session_id: u64, profile_id: &str) {
    if let Some(evt) = build_resume_prompt(state, session_id, profile_id).await {
        let _ = state.events.send(evt);
    }
}

async fn lock_profile(
    State(state): State<Arc<AppState>>,
    AxumPath(_id): AxumPath<String>,
    CurrentSession(sid): CurrentSession,
    Signed(_body): Signed,
) -> Response {
    state.sessions.set_profile(sid, None).await;
    // Republish session pips — the lock drops this profile's colour
    // from the TV orbit indicator (PLAN 4.15.7).
    state.publish_session_snapshot().await;
    let _ = state.events.send(Event::ProfileChanged {
        session_id: sid.0,
        profile: None,
    });
    (StatusCode::OK, "locked").into_response()
}

/// `POST /api/profiles/:id/clear_resume` — drop the saved portal layout
/// for this profile so the next unlock won't fire `Event::ResumePrompt`.
/// Phone calls this when the user taps "Start Fresh" on the resume
/// modal. Pre-2026-04-24 the modal only dismissed itself client-side,
/// leaving the saved JSON intact, so every subsequent unlock re-offered
/// the same resume.
async fn clear_resume(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Signed(_body): Signed,
) -> Response {
    match state.profiles.clear_portal_layout(&id).await {
        Ok(()) => (StatusCode::OK, "cleared").into_response(),
        Err(e) => {
            warn!("clear_portal_layout({id}): {e}");
            profiles_failed(&e)
        }
    }
}

#[derive(Deserialize)]
struct ResetPinBody {
    /// Kept as `serde(default)` for backwards-compat with older phone
    /// builds that still send a `current_pin` field; the server no
    /// longer checks it (PLAN 9.7 playtest 2026-05-04 — this is the
    /// Konami-gated "I forgot the PIN" recovery flow, not a
    /// re-authentication. Konami is the auth gate; requiring the
    /// current PIN here defeats the recovery purpose).
    #[serde(default)]
    #[allow(dead_code)]
    current_pin: String,
    new_pin: String,
}

async fn reset_pin(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Signed(body_bytes): Signed,
) -> Response {
    let body: ResetPinBody = match serde_json::from_slice(&body_bytes) {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("bad reset body: {e}")).into_response(),
    };
    match state.profiles.reset_pin(&id, &body.new_pin).await {
        Ok(()) => (StatusCode::OK, "updated").into_response(),
        Err(e) => profiles_failed(&e),
    }
}

#[derive(Deserialize)]
struct SetKaosBody {
    enabled: bool,
}

/// PLAN 8.2b.1 — flip a profile's Kaos opt-in. Signed POST body
/// `{ "enabled": true|false }`. No PIN re-verify: the toggle is
/// already behind the phone's per-profile unlock flow + menu kebab,
/// which means the requester is the same physical player already
/// running on the session. Returns 404 if the id doesn't match a
/// profile.
///
/// Broadcasts `ProfileChanged` to every session currently holding
/// this profile unlocked so both connected phones (same player on
/// two devices) update their toggle state without a round-trip.
async fn set_kaos_enabled(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Signed(body_bytes): Signed,
) -> Response {
    let body: SetKaosBody = match serde_json::from_slice(&body_bytes) {
        Ok(b) => b,
        Err(e) => {
            return (StatusCode::BAD_REQUEST, format!("bad set_kaos body: {e}")).into_response();
        }
    };
    match state.profiles.set_kaos_enabled(&id, body.enabled).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::NOT_FOUND, "unknown profile").into_response(),
        Err(e) => return profiles_failed(&e),
    };
    // Rebroadcast the updated profile to every session currently
    // holding it unlocked so the kebab toggle reflects the new
    // state on both (co-op) phones of the same profile.
    let Ok(Some(row)) = state.profiles.get(&id).await else {
        return (StatusCode::OK, "updated").into_response();
    };
    let ids = state.sessions.all_ids().await;
    for sid in ids {
        if state.sessions.profile_of(sid).await.as_deref() == Some(&id) {
            let _ = state.events.send(Event::ProfileChanged {
                session_id: sid.0,
                profile: Some(UnlockedProfile {
                    id: row.id.clone(),
                    display_name: row.display_name.clone(),
                    color: row.color.clone(),
                    kaos_enabled: row.kaos_enabled,
                }),
            });
        }
    }
    (StatusCode::OK, "updated").into_response()
}

// ============================================================ icons + manifest

/// In debug builds, swap icon requests to the Kaos-tinted variants so
/// pinned dev installs are visually distinct from prod installs on the
/// home screen. In release builds, serve the gold variants. The phone's
/// index.html requests stable URLs (`/icons/icon-180.png`,
/// `/icons/icon.svg`); we map them to the appropriate on-disk file.
///
/// Gated on `cfg!(debug_assertions)`, NOT the `dev-tools` Cargo feature:
/// the icon swap is purely a build-flavor visual signal, and the user-
/// intuitive contract is "`cargo run --release` looks like production."
/// Cargo features are orthogonal to profiles, so `--release` alone keeps
/// default features (incl. `dev-tools`) on — feature-gating the icon
/// swap would leave `--release` builds wearing the dev tint. Things that
/// genuinely depend on the dev-tools machinery (mock driver, `.env.dev`,
/// dev_log endpoint) stay feature-gated; this is a cosmetic decision.
///
/// Recognized URL shapes:
///   - `icon-{size}.png` → `icon-dev-{size}.png` (debug) or unchanged (release)
///   - `icon.svg`        → `icon-dev.svg`        (debug) or unchanged (release)
fn dev_swapped(filename: &str) -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    // Already-dev names — never double-swap. Check both shapes (with and
    // without trailing dash) before any prefix manipulation; the test
    // `dev_build_does_not_double_swap` caught a bug where `icon-dev.svg`
    // slipped through the dash-required check and became `icon-dev-dev.svg`.
    if filename.starts_with("icon-dev-") || filename == "icon-dev.svg" {
        return None;
    }
    if filename == "icon.svg" {
        return Some("icon-dev.svg".to_string());
    }
    if let Some(rest) = filename.strip_prefix("icon-") {
        return Some(format!("icon-dev-{rest}"));
    }
    None
}

async fn serve_icon(AxumPath(filename): AxumPath<String>) -> Response {
    // Path-traversal guard. The single-segment matcher already prevents
    // slashes, but `..` could still be slipped in. Belt + braces.
    if filename.contains("..") {
        return (StatusCode::BAD_REQUEST, "bad icon name").into_response();
    }
    let resolved = dev_swapped(&filename).unwrap_or_else(|| filename.clone());
    let key = format!("icons/{resolved}");
    crate::embedded_assets::serve(&key)
}

async fn serve_manifest(State(state): State<Arc<AppState>>) -> Response {
    // Same gate as the icon swap — see `dev_swapped` doc comment for why
    // this uses `debug_assertions` and not the `dev-tools` feature.
    let filename = if cfg!(debug_assertions) {
        "manifest-dev.webmanifest"
    } else {
        "manifest.webmanifest"
    };

    // Inject the current HMAC key into `start_url` so pinned home-screen
    // shortcuts include it (iOS uses the manifest's start_url for the
    // PWA launch URL, not whatever was in the address bar at pin time,
    // and it strips fragments + query params from the raw URL). Without
    // this, pinning loses the key and the app lands in the
    // PairingRequired overlay on every PWA launch until the user
    // re-scans the QR. Chris flagged 2026-04-24.
    let (bytes, _) = match crate::embedded_assets::lookup(filename) {
        Some(b) => b,
        None => {
            return (
                StatusCode::NOT_FOUND,
                format!("manifest {filename} not embedded"),
            )
                .into_response();
        }
    };
    let raw = match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("manifest decode: {e}"),
            )
                .into_response();
        }
    };
    let key_hex = hex::encode(&state.hmac_key);
    // Replace the `/` start_url with `/?k=<hex>`. Tolerates either
    // `"start_url": "/"` (what ships today) or a pre-injected variant.
    let rewritten = raw.replace(
        r#""start_url": "/""#,
        &format!(r#""start_url": "/?k={key_hex}""#),
    );

    (
        StatusCode::OK,
        [(
            axum::http::header::CONTENT_TYPE,
            "application/manifest+json",
        )],
        rewritten,
    )
        .into_response()
}

// ============================================================ dev-tools

/// Dev-time log forwarder. Phone POSTs a batch of console-mirror entries;
/// we re-emit each as `tracing` output so it lands in whatever sink the
/// launcher process is using (PowerShell on the dev HTPC, daily-rotated
/// files in dev-data/logs/, etc.). Lets us debug real-device behavior
/// without a Mac + Safari Web Inspector tether.
///
/// Compiled into dev/test builds only — gated on the default-on `dev-tools`
/// feature so release builds physically can't accept phone log bodies.
/// PLAN 4.18.21 supporting infra.
#[cfg(feature = "dev-tools")]
#[derive(Deserialize)]
struct DevLogEntry {
    /// Browser-side `Date.now()` (ms since epoch). Useful for ordering
    /// when batches from multiple phones interleave in the server log.
    t: f64,
    level: String,
    msg: String,
}

#[cfg(feature = "dev-tools")]
async fn dev_log(axum::Json(entries): axum::Json<Vec<DevLogEntry>>) -> StatusCode {
    for e in entries {
        // Choose tracing level by the JS source. Anything weird falls
        // through as info — never want a malformed batch to cost a log line.
        match e.level.as_str() {
            "warn" => tracing::warn!(target: "phone", browser_t = e.t, "{}", e.msg),
            "error" => tracing::error!(target: "phone", browser_t = e.t, "{}", e.msg),
            _ => tracing::info!(target: "phone", browser_t = e.t, "{}", e.msg),
        }
    }
    StatusCode::NO_CONTENT
}

// ============================================================ test-hooks

#[cfg(feature = "test-hooks")]
#[derive(Deserialize)]
struct InjectProfileBody {
    name: String,
    pin: String,
    color: String,
}

#[cfg(feature = "test-hooks")]
async fn inject_profile(
    State(state): State<Arc<AppState>>,
    axum::Json(body): axum::Json<InjectProfileBody>,
) -> Response {
    match state
        .profiles
        .create(&body.name, &body.pin, &body.color)
        .await
    {
        Ok(id) => (
            StatusCode::CREATED,
            axum::Json(serde_json::json!({ "id": id })),
        )
            .into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

#[cfg(feature = "test-hooks")]
#[derive(Deserialize)]
struct UnlockSessionBody {
    profile_id: String,
}

#[cfg(feature = "test-hooks")]
async fn layout_testhook(
    State(state): State<Arc<AppState>>,
    AxumPath(profile_id): AxumPath<String>,
) -> Response {
    match state.profiles.load_portal_layout(&profile_id).await {
        Ok(Some(json)) => (StatusCode::OK, json).into_response(),
        Ok(None) => (StatusCode::NO_CONTENT, "").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[cfg(feature = "test-hooks")]
async fn clear_eviction_cooldown_testhook(State(state): State<Arc<AppState>>) -> Response {
    state.sessions.clear_forced_evict_cooldown().await;
    (StatusCode::OK, "cleared").into_response()
}

#[cfg(feature = "test-hooks")]
#[derive(Deserialize)]
struct SetSessionProfileBody {
    session_id: u64,
    profile_id: String,
}

#[cfg(feature = "test-hooks")]
async fn set_session_profile_testhook(
    State(state): State<Arc<AppState>>,
    axum::Json(body): axum::Json<SetSessionProfileBody>,
) -> Response {
    let sid = crate::profiles::SessionId(body.session_id);
    // Verify the profile exists before binding.
    let row = match state.profiles.get(&body.profile_id).await {
        Ok(Some(r)) => r,
        Ok(None) => return (StatusCode::NOT_FOUND, "no such profile").into_response(),
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    state
        .sessions
        .set_profile(sid, Some(body.profile_id.clone()))
        .await;
    state.publish_session_snapshot().await;
    let _ = state.events.send(Event::ProfileChanged {
        session_id: sid.0,
        profile: Some(UnlockedProfile {
            id: row.id,
            display_name: row.display_name,
            color: row.color,
            kaos_enabled: row.kaos_enabled,
        }),
    });
    (StatusCode::OK, "bound").into_response()
}

#[cfg(feature = "test-hooks")]
async fn hmac_key_testhook(State(state): State<Arc<AppState>>) -> Response {
    // Dev bypass exists precisely so the e2e harness doesn't HAVE to sign
    // requests, but that leaves the HMAC path unverified. Expose the key
    // here so the harness can build `#k=<hex>` URLs and exercise the real
    // signed flow end-to-end. Only compiled when `test-hooks` is on.
    let hex = hex::encode(&state.hmac_key);
    (
        StatusCode::OK,
        axum::Json(serde_json::json!({ "hmac_key": hex })),
    )
        .into_response()
}

#[cfg(feature = "test-hooks")]
async fn unlock_session_testhook(
    State(state): State<Arc<AppState>>,
    axum::Json(body): axum::Json<UnlockSessionBody>,
) -> Response {
    // Confirm the profile exists before we seed it; otherwise tests get a
    // confusing "unlock appeared but then disappeared" when the WS looks it
    // up on connect.
    match state.profiles.get(&body.profile_id).await {
        Ok(Some(_)) => {}
        Ok(None) => return (StatusCode::NOT_FOUND, "no such profile").into_response(),
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
    // Seed the next session's unlock so any freshly-registered connection
    // (including reconnect-after-reload) inherits this profile. pending
    // auto-clears on next `register()`. For 2-phone tests, callers must
    // sequence this between Phone::new()s so the right profile lands on
    // each session.
    state
        .sessions
        .set_pending_unlock(Some(body.profile_id.clone()))
        .await;

    // Also push to the most-recent existing session if any is still
    // connected — covers the "test sets up after Phone::new" flow, and the
    // reload race where a new WS registers before `pending_unlock` is set.
    let ids = state.sessions.all_ids().await;
    if let Some(&sid) = ids.iter().max_by_key(|s| s.0) {
        state
            .sessions
            .set_profile(sid, Some(body.profile_id.clone()))
            .await;
        let row = state.profiles.get(&body.profile_id).await.ok().flatten();
        if let Some(row) = row {
            let _ = state.events.send(Event::ProfileChanged {
                session_id: sid.0,
                profile: Some(UnlockedProfile {
                    id: row.id,
                    display_name: row.display_name,
                    color: row.color,
                    kaos_enabled: row.kaos_enabled,
                }),
            });
        }
        // Mirror the real unlock_profile path: after binding a profile to a
        // session, offer the resume prompt if there's a prior layout. This
        // matters for the post-reload flow where the fresh WS registers
        // with no profile and gets bound via this hook after the fact.
        maybe_send_resume_prompt(&state, sid.0, &body.profile_id).await;
        state.publish_session_snapshot().await;
    }
    (StatusCode::OK, "unlocked").into_response()
}

// ---- screenshot-tour hooks (PLAN docs/8.4 follow-up) ---------------------

#[cfg(feature = "test-hooks")]
#[derive(Deserialize)]
struct FireKaosTauntBody {
    profile_id: String,
    /// Slot index (0..SLOT_COUNT) the synthetic swap targeted.
    slot: u8,
    /// Library figure id of the figure being swapped out + replaced. Both
    /// fields are best-effort hints for the phone's reconciler — the
    /// screenshot tour just needs the overlay to render with the right
    /// taunt text, so any non-empty FigureId works.
    old_figure_id: String,
    new_figure_id: String,
    /// The taunt copy. Free-form so screenshot tours can pin a particular
    /// catchphrase rather than rolling the dice on `random_swap_taunt`.
    taunt: String,
}

/// Broadcast a synthetic `Event::KaosTaunt`. Lets the screenshot tour
/// reach the kaos_swap overlay variant without arming the real timer
/// (which warmups for 20 minutes on session unlock).
#[cfg(feature = "test-hooks")]
async fn fire_kaos_taunt_testhook(
    State(state): State<Arc<AppState>>,
    axum::Json(body): axum::Json<FireKaosTauntBody>,
) -> Response {
    let Ok(slot) = SlotIndex::new(body.slot) else {
        return (StatusCode::BAD_REQUEST, "slot out of range").into_response();
    };
    let _ = state.events.send(Event::KaosTaunt {
        profile_id: body.profile_id,
        slot,
        old_figure_id: FigureId::new(body.old_figure_id),
        new_figure_id: FigureId::new(body.new_figure_id),
        taunt: body.taunt,
    });
    (StatusCode::OK, "fired").into_response()
}

#[cfg(feature = "test-hooks")]
#[derive(Deserialize)]
struct FireKaosSwapBody {
    profile_id: String,
}

/// Fire a REAL Kaos swap on demand (the demo reel's Kaos beat, PLAN A.3) —
/// runs the same `select_swap` + `execute_kaos_swap` path the 20-min timer
/// uses, so a portal figure is genuinely cleared and a compatible replacement
/// LOADed onto the slot (the overlay + taunt broadcast fall out of
/// `execute_kaos_swap`). Bypasses the warmup timer + the `kaos_enabled` gate
/// — the demo forces the swap deterministically. Returns "no eligible swap"
/// (still 200) when the portal has nothing this profile placed, or the current
/// game has no compatible library match.
#[cfg(feature = "test-hooks")]
async fn fire_kaos_swap_testhook(
    State(state): State<Arc<AppState>>,
    axum::Json(body): axum::Json<FireKaosSwapBody>,
) -> Response {
    let portal = state.portal.lock().await.clone();
    let current_game = state
        .current_game_of_origin()
        .await
        .unwrap_or(skylander_core::GameOfOrigin::Imaginators);
    let mut rng = rand_core::OsRng;
    match crate::kaos::select_swap(
        current_game,
        &portal,
        &state.library.figures,
        state.library.blanks,
        &body.profile_id,
        &mut rng,
    ) {
        Some(swap) => {
            let taunt = crate::kaos::random_swap_taunt(&mut rng);
            state
                .execute_kaos_swap(&swap, &body.profile_id, taunt)
                .await;
            (StatusCode::OK, "swapped").into_response()
        }
        None => (StatusCode::OK, "no eligible swap").into_response(),
    }
}

#[cfg(feature = "test-hooks")]
#[derive(Deserialize)]
struct FireTakeoverBody {
    /// Session id to target — the phone with this id is what will see
    /// the takeover overlay (other connected phones drop the event).
    session_id: u64,
    by_kaos: String,
    /// Cooldown countdown the overlay shows on the kickback button.
    /// Pass 0 to skip the disabled-state and capture the enabled
    /// variant of the screen.
    cooldown_remaining_secs: u32,
}

/// Broadcast a synthetic `Event::TakenOver` directly. Reaches the
/// takeover surface for the screenshot tour without spinning up a 3rd
/// phone + running the FIFO eviction path.
#[cfg(feature = "test-hooks")]
async fn fire_takeover_testhook(
    State(state): State<Arc<AppState>>,
    axum::Json(body): axum::Json<FireTakeoverBody>,
) -> Response {
    let _ = state.events.send(Event::TakenOver {
        session_id: body.session_id,
        by_kaos: body.by_kaos,
        cooldown_remaining_secs: body.cooldown_remaining_secs,
    });
    (StatusCode::OK, "fired").into_response()
}

/// `games.yml` under `dir`, where this system's emulator reads it.
#[cfg(test)]
fn list_giants(dir: &std::path::Path, game: &std::path::Path) {
    let path = skylander_rpcs3_control::games_yml::games_yml_path(dir, ConfigLayout::HOST);
    // With no file yet the rule names the system's own.
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("BLUS30968: {}\n", game.display())).unwrap();
}

#[cfg(test)]
mod figure_id_tests {
    use super::*;

    #[test]
    fn accepts_only_the_pack_walks_id_forms() {
        assert!(is_safe_figure_id("000009-0000"));
        assert!(is_safe_figure_id("sha:0123456789abcdef"));
        // The scanner's id form left with the ACR122 reader (AD).
        assert!(!is_safe_figure_id("scan:7FC1ADA3"));
        assert!(!is_safe_figure_id("00000A-0000"));
        assert!(!is_safe_figure_id("000009-000"));
        assert!(!is_safe_figure_id("sha:0123"));
        // Path traversal, shaped to hit each branch's length check.
        assert!(!is_safe_figure_id("../../etc/x"));
        assert!(!is_safe_figure_id("sha:../../../../etcx"));
    }
}

#[cfg(test)]
mod icon_swap_tests {
    //! `dev_swapped` is gated on `cfg!(debug_assertions)`. `cargo test`
    //! always runs in debug profile (--release would also enable
    //! optimizations on tests, which we don't do), so the dev-side
    //! assertions always run. The "release-build is no-op" branch is
    //! covered indirectly by CI's `cargo build --release --workspace`
    //! step plus manual verification when running `cargo run --release`.

    use super::*;

    #[test]
    fn debug_build_maps_png_filenames_to_dev_variant() {
        assert_eq!(
            dev_swapped("icon-180.png").as_deref(),
            Some("icon-dev-180.png")
        );
        assert_eq!(
            dev_swapped("icon-32.png").as_deref(),
            Some("icon-dev-32.png")
        );
        assert_eq!(
            dev_swapped("icon-512.png").as_deref(),
            Some("icon-dev-512.png")
        );
    }

    #[test]
    fn debug_build_maps_svg_to_dev_variant() {
        assert_eq!(dev_swapped("icon.svg").as_deref(), Some("icon-dev.svg"));
    }

    /// Belt + braces: if the SPA somehow already requests the dev-named
    /// file directly, the swap must NOT prepend another `dev-`. Without
    /// this guard we'd 404 because `icon-dev-dev-180.png` doesn't exist.
    #[test]
    fn debug_build_does_not_double_swap() {
        assert_eq!(dev_swapped("icon-dev-180.png"), None);
        assert_eq!(dev_swapped("icon-dev.svg"), None);
    }

    #[test]
    fn debug_build_passes_through_unknown_filenames() {
        assert_eq!(dev_swapped("manifest.webmanifest"), None);
        assert_eq!(dev_swapped("random.png"), None);
        assert_eq!(dev_swapped(""), None);
    }
}

#[cfg(all(test, feature = "dev-tools"))]
mod dev_log_handler_tests {
    //! Server-side tests for `POST /api/_dev/log` (PLAN 4.18.21).
    //!
    //! Pinned contracts:
    //!   - Well-formed batch with mixed levels → 204 No Content.
    //!   - Levels other than log/warn/error fall through to info (no panic,
    //!     no rejection — handler is forgiving so a SPA-side typo doesn't
    //!     drop the batch).
    //!   - Empty batch → 204 (legitimate "tick fired but nothing to send"
    //!     never happens in practice because flusher skips empty, but the
    //!     handler should not 400 on it).
    //!   - Malformed JSON → 4xx (axum's Json extractor returns 400/415).
    //!   - Missing fields → 4xx (deserialization fails).
    //!
    //! These all run via `Router::oneshot` with no live server — fast,
    //! and validates the route wiring lands as expected.
    //!
    //! NOTE: The "messages from a disconnect window get delivered later"
    //! contract is enforced on the SPA side (see `phone/src/dev_log.rs`
    //! tests). The server endpoint itself is stateless — every batch is
    //! independent — so there's nothing for it to "remember" across the
    //! disconnect; the test value here is at the SPA buffer layer.

    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn router() -> Router {
        Router::new().route("/api/_dev/log", post(dev_log))
    }

    async fn post_json(body: &str) -> axum::http::Response<Body> {
        router()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/_dev/log")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn well_formed_batch_returns_204() {
        let body = serde_json::json!([
            {"t": 1.0, "level": "log",   "msg": "[ws] onclose attempts 0→1"},
            {"t": 2.0, "level": "warn",  "msg": "[ws] backoff 8s"},
            {"t": 3.0, "level": "error", "msg": "[overlay] grace fired"},
        ]);
        let resp = post_json(&body.to_string()).await;
        assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn unknown_level_falls_through_to_info() {
        // Forgiveness contract: a typo'd or future level shouldn't 4xx
        // the whole batch. We don't have a tracing capture here, but the
        // 204 confirms the handler reached the end without panicking on
        // the unknown variant.
        let body = serde_json::json!([
            {"t": 1.0, "level": "trace",  "msg": "future-level"},
            {"t": 2.0, "level": "garble", "msg": "typo"},
        ]);
        let resp = post_json(&body.to_string()).await;
        assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn empty_batch_returns_204() {
        let resp = post_json("[]").await;
        assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn malformed_json_is_rejected() {
        let resp = post_json("not json").await;
        assert!(
            resp.status().is_client_error(),
            "expected 4xx, got {}",
            resp.status()
        );
    }

    #[tokio::test]
    async fn missing_required_fields_is_rejected() {
        // Each entry needs t/level/msg; omit `msg`.
        let body = serde_json::json!([
            {"t": 1.0, "level": "log"},
        ]);
        let resp = post_json(&body.to_string()).await;
        assert!(
            resp.status().is_client_error(),
            "expected 4xx, got {}",
            resp.status()
        );
    }

    /// Sanity that we can read the response body — used in case future
    /// changes start returning a JSON ack and a test wants to inspect it.
    /// Today the body is empty for 204.
    #[tokio::test]
    async fn no_content_response_body_is_empty() {
        let resp = post_json("[]").await;
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        assert!(bytes.is_empty());
    }
}

#[cfg(test)]
mod loading_guard_tests {
    //! `LoadingGuard` is the RAII handle that protects against the TV
    //! sitting on a stale "LOADING ..." surface after a boot failure.
    //! These tests pin the two semantics that have already broken in
    //! live testing:
    //!
    //!   1. Armed guard clears `loading_game` on drop (any error-return
    //!      path through `launch_game` triggers this).
    //!   2. Disarmed guard preserves `loading_game` (success path; the
    //!      dispatcher clears it on in-game transition instead).
    //!
    //! The bug that motivated #2: pre-disarm, the QR card would flash
    //! back the instant `launch_game` returned, even though the game
    //! was still in the multi-minute first-run shader compile.
    use super::*;
    use crate::state::LauncherStatus;

    fn status_with_loading() -> Arc<std::sync::Mutex<LauncherStatus>> {
        Arc::new(std::sync::Mutex::new(LauncherStatus {
            loading_game: Some("Spyro's Adventure".into()),
            ..Default::default()
        }))
    }

    #[test]
    fn armed_guard_clears_loading_game_on_drop() {
        let events = tokio::sync::broadcast::channel(1).0;
        let status = status_with_loading();
        {
            let _g = LoadingGuard::armed(&status, &events);
        }
        assert!(
            status.lock().unwrap().loading_game.is_none(),
            "armed guard must scrub loading_game so the TV doesn't sit on a stale LOADING surface",
        );
    }

    #[test]
    fn disarmed_guard_preserves_loading_game() {
        let events = tokio::sync::broadcast::channel(1).0;
        // The success-path contract: the launcher dispatcher owns
        // clearing loading_game on the in-game transition, NOT this
        // handler. Without disarm, the QR card flashes back the
        // instant `launch_game` returns.
        let status = status_with_loading();
        {
            let mut g = LoadingGuard::armed(&status, &events);
            g.disarm();
        }
        assert_eq!(
            status.lock().unwrap().loading_game.as_deref(),
            Some("Spyro's Adventure"),
            "disarmed guard must leave loading_game intact through compile",
        );
    }

    #[test]
    fn arming_does_not_touch_loading_game_until_drop() {
        let events = tokio::sync::broadcast::channel(1).0;
        // The handler writes `loading_game = Some(...)` BEFORE arming
        // the guard. Arming itself must not mutate the status — only
        // the eventual drop does.
        let status = status_with_loading();
        let _g = LoadingGuard::armed(&status, &events);
        assert_eq!(
            status.lock().unwrap().loading_game.as_deref(),
            Some("Spyro's Adventure"),
        );
    }
}

#[cfg(test)]
mod game_image_tests {
    //! `GET /api/games/:serial/image` — serves scraped box-art PNGs to the
    //! phone game picker. Pinned contracts:
    //!
    //!   1. Well-formed serial with PNG present → 200 + image/png body.
    //!   2. Well-formed serial with no file → 404 (polish asset; no fallback).
    //!   3. Malformed serial (bad prefix, wrong length, non-digits, path
    //!      traversal attempt) → 400 and the filesystem is never touched.
    //!
    //! The filesystem-touch guard matters: `AxumPath` already decodes %-encoded
    //! input, so a serial of `"..%2F..%2Fetc%2Fpasswd"` would arrive as
    //! `"../../etc/passwd"` without the strict regex check below.

    use super::*;
    use axum::Router;
    use axum::body::Body;
    use axum::http::Request;
    use axum::routing::get;
    use http_body_util::BodyExt;
    use tempfile::TempDir;
    use tower::ServiceExt;

    /// Build a tiny router that wraps `serve_game_image` against a
    /// temp-dir data root — avoids constructing a full `AppState`.
    fn router(data_root: Arc<std::path::PathBuf>) -> Router {
        Router::new().route(
            "/api/games/:serial/image",
            get(move |AxumPath(serial): AxumPath<String>| {
                let root = data_root.clone();
                async move { serve_game_image(&root, &serial).await }
            }),
        )
    }

    async fn get_image(
        data_root: Arc<std::path::PathBuf>,
        serial: &str,
    ) -> axum::http::Response<Body> {
        router(data_root)
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/games/{serial}/image"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    #[test]
    fn serial_validator_accepts_all_four_region_prefixes() {
        assert!(is_valid_ps3_serial("BLUS30906"));
        assert!(is_valid_ps3_serial("BLES30906"));
        assert!(is_valid_ps3_serial("BCUS30906"));
        assert!(is_valid_ps3_serial("BCES30906"));
    }

    #[test]
    fn serial_validator_rejects_malformed_inputs() {
        // Wrong length / missing digits.
        assert!(!is_valid_ps3_serial(""));
        assert!(!is_valid_ps3_serial("BLUS"));
        assert!(!is_valid_ps3_serial("BLUS3090"));
        assert!(!is_valid_ps3_serial("BLUS309066"));
        // Unknown prefix.
        assert!(!is_valid_ps3_serial("XXXX30906"));
        // Lowercase prefix.
        assert!(!is_valid_ps3_serial("blus30906"));
        // Non-digit tail.
        assert!(!is_valid_ps3_serial("BLUS3090a"));
        // Path traversal / separators.
        assert!(!is_valid_ps3_serial("../etc/passwd"));
        assert!(!is_valid_ps3_serial("BLUS/0906"));
    }

    #[tokio::test]
    async fn well_formed_serial_with_file_returns_200_png() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("games")).unwrap();
        let png_path = tmp.path().join("games").join("BLUS30906.png");
        // Minimal PNG header — the handler just reads the bytes and sets
        // the content-type; it never decodes. 8-byte signature is enough.
        std::fs::write(&png_path, b"\x89PNG\r\n\x1a\n").unwrap();

        let root = Arc::new(tmp.path().to_path_buf());
        let resp = get_image(root, "BLUS30906").await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers()
                .get(axum::http::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("image/png"),
        );
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], b"\x89PNG\r\n\x1a\n");
    }

    #[tokio::test]
    async fn well_formed_serial_with_missing_file_returns_404() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("games")).unwrap();
        let root = Arc::new(tmp.path().to_path_buf());
        let resp = get_image(root, "BLES99999").await;
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        assert!(body.is_empty(), "404 body should be empty");
    }

    #[tokio::test]
    async fn malformed_serial_returns_400() {
        let tmp = TempDir::new().unwrap();
        let root = Arc::new(tmp.path().to_path_buf());
        let resp = get_image(root.clone(), "XXXX30906").await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        // Wrong length.
        let resp = get_image(root.clone(), "BLUS1").await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }
}

/// The WS handshake against changes that land while it runs. Each test acts
/// from inside the server's send of a handshake message (or holds a lock the
/// handshake needs), so none of them depends on timing.
#[cfg(test)]
mod ws_handshake_tests {
    use super::list_giants;
    use crate::rpcs3_folder::GameShelf;
    use std::pin::Pin;
    use std::task::{Context, Poll};

    use skylander_core::{FigureId, SlotIndex};
    use tokio::sync::{Mutex, mpsc};

    use super::*;
    use crate::profiles::{ProfileStore, SessionRegistry};
    use crate::state::LauncherScreen;

    /// Only there so a broken server fails instead of hanging the suite.
    const STALL: Duration = Duration::from_secs(10);
    const SENTINEL: &str = "test sentinel";

    type OnSend = Box<dyn FnMut(&Event) + Send>;

    struct FakeSocket {
        inbound: mpsc::UnboundedReceiver<Message>,
        outbound: mpsc::UnboundedSender<Event>,
        on_send: OnSend,
        link: Arc<std::sync::Mutex<Link>>,
    }

    /// The network under a [`FakeSocket`].
    #[derive(Default)]
    struct Link {
        /// Not draining: a send waits until the test lets go.
        stalled: bool,
        /// A send has run into the stall.
        waiting: bool,
        /// Every send from here on fails.
        broken: bool,
        waker: Option<std::task::Waker>,
        /// The code of the close frame the server sent.
        closed_with: Option<u16>,
        /// Protocol pings the server sent.
        pings: u32,
    }

    impl Stream for FakeSocket {
        type Item = Result<Message, axum::Error>;
        fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
            self.inbound.poll_recv(cx).map(|m| m.map(Ok))
        }
    }

    impl Sink<Message> for FakeSocket {
        type Error = axum::Error;
        fn poll_ready(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            let mut link = self.link.lock().expect("link");
            if link.broken {
                return Poll::Ready(Err(axum::Error::new("broken pipe")));
            }
            if link.stalled {
                link.waiting = true;
                link.waker = Some(cx.waker().clone());
                return Poll::Pending;
            }
            Poll::Ready(Ok(()))
        }
        fn start_send(mut self: Pin<&mut Self>, item: Message) -> Result<(), Self::Error> {
            match item {
                Message::Text(json) => {
                    let evt: Event = serde_json::from_str(&json).expect("server sends Events");
                    (self.on_send)(&evt);
                    let _ = self.outbound.send(evt);
                }
                Message::Close(Some(frame)) => {
                    self.link.lock().expect("link").closed_with = Some(frame.code);
                }
                Message::Ping(_) => self.link.lock().expect("link").pings += 1,
                _ => {}
            }
            Ok(())
        }
        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }
        fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }
    }

    struct Phone {
        /// Dropping it is the disconnect.
        _to_server: mpsc::UnboundedSender<Message>,
        from_server: mpsc::UnboundedReceiver<Event>,
        link: Arc<std::sync::Mutex<Link>>,
        task: tokio::task::JoinHandle<()>,
    }

    impl Phone {
        fn connect(state: &Arc<AppState>, on_send: impl FnMut(&Event) + Send + 'static) -> Self {
            Self::connect_as(state, WsQuery::default(), on_send)
        }

        /// A phone coming back, with what it kept from before.
        fn come_back(state: &Arc<AppState>, token: Option<&str>, profile: Option<&str>) -> Self {
            let query = WsQuery {
                reclaim: profile.map(str::to_string),
                token: token.map(str::to_string),
            };
            Self::connect_as(state, query, |_| {})
        }

        fn connect_as(
            state: &Arc<AppState>,
            query: WsQuery,
            on_send: impl FnMut(&Event) + Send + 'static,
        ) -> Self {
            let (to_server, inbound) = mpsc::unbounded_channel();
            let (outbound, from_server) = mpsc::unbounded_channel();
            let link = Arc::new(std::sync::Mutex::new(Link::default()));
            let socket = FakeSocket {
                inbound,
                outbound,
                on_send: Box::new(on_send),
                link: link.clone(),
            };
            let task = tokio::spawn(handle_ws(socket, state.clone(), query));
            Self {
                _to_server: to_server,
                from_server,
                link,
                task,
            }
        }

        /// Stops draining, and returns once the server is stuck sending one
        /// `Error` the test broadcasts to it.
        async fn stall(&self, state: &AppState) {
            self.link.lock().expect("link").stalled = true;
            state
                .events
                .send(Event::Error {
                    message: "into the stall".into(),
                })
                .expect("a receiver");
            wait_until(|| async { self.link.lock().expect("link").waiting }).await;
        }

        fn drain(&self) {
            let mut link = self.link.lock().expect("link");
            link.stalled = false;
            if let Some(w) = link.waker.take() {
                w.wake();
            }
        }

        async fn next(&mut self) -> Event {
            tokio::time::timeout(STALL, self.from_server.recv())
                .await
                .expect("server stopped sending")
                .expect("socket closed")
        }

        async fn handshake(&mut self) -> [Event; 3] {
            [self.next().await, self.next().await, self.next().await]
        }

        /// Everything after the handshake, up to a marker sent once the
        /// server is listening. A lost event shows as absent, not as a wait.
        async fn until_sentinel(&mut self, state: &AppState) -> Vec<Event> {
            wait_until(|| async { state.events.receiver_count() > 0 }).await;
            state
                .events
                .send(Event::Error {
                    message: SENTINEL.into(),
                })
                .expect("a receiver");
            let mut seen = Vec::new();
            loop {
                match self.next().await {
                    Event::Error { message } if message == SENTINEL => return seen,
                    evt => seen.push(evt),
                }
            }
        }
    }

    async fn wait_until<F, Fut>(mut done: F)
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = bool>,
    {
        tokio::time::timeout(STALL, async {
            while !done().await {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("condition never held");
    }

    pub(super) async fn app_state() -> Arc<AppState> {
        let (driver_tx, _) = mpsc::channel(1);
        let (events, _) = broadcast::channel(64);
        Arc::new(AppState {
            library: Default::default(),
            driver_kind: crate::config::DriverKind::Mock,
            window_mode: Default::default(),
            render_2x: false,
            driver_tx,
            portal: Arc::new(Mutex::new(std::array::from_fn(|_| SlotState::Empty))),
            events,
            connected_clients: Default::default(),
            launcher_status: Default::default(),
            games: Default::default(),
            rpcs3_exe: Default::default(),
            config_dir: Default::default(),
            emulator_dir: Default::default(),
            data_root: Default::default(),
            phone_dist: Default::default(),
            hmac_key: vec![7; 32],
            boot_id: 1,
            rpcs3: Default::default(),
            profiles: ProfileStore::open_in_memory().await.expect("store"),
            sessions: Arc::new(SessionRegistry::default()),
            join_qr_png: Default::default(),
            #[cfg(feature = "test-hooks")]
            test_mock: None,
        })
    }

    fn loading() -> SlotState {
        SlotState::Loading {
            figure_id: Some(FigureId::new("000009-0000")),
            placed_by: None,
        }
    }

    fn loaded() -> SlotState {
        SlotState::Loaded {
            figure_id: Some(FigureId::new("000009-0000")),
            display_name: "Eruptor".into(),
            placed_by: None,
        }
    }

    /// What the driver worker does: change the portal, then tell the phones.
    fn change_slot(state: &AppState, to: SlotState) {
        state.portal.try_lock().expect("portal free")[0] = to.clone();
        let _ = state.events.send(Event::SlotChanged {
            slot: SlotIndex::new(0).expect("slot 0"),
            state: to,
        });
    }

    /// Slot 0 as the phone shows it after applying `events` in order.
    fn phone_slot_0(events: &[Event]) -> Option<SlotState> {
        events.iter().fold(None, |shown, evt| match evt {
            Event::PortalSnapshot { slots } => Some(slots[0].clone()),
            Event::SlotChanged { slot, state } if slot.as_u8() == 0 => Some(state.clone()),
            _ => shown,
        })
    }

    #[tokio::test]
    async fn a_phone_that_fell_behind_is_brought_current_and_stays_connected() {
        let state = app_state().await;
        let mut phone = Phone::connect(&state, |_| {});
        let mut all = phone.handshake().await.to_vec();
        wait_until(|| async { state.events.receiver_count() > 0 }).await;

        phone.stall(&state).await;
        // Slot 0's last word stays queued. Slot 7's is pushed out, so only the
        // server saying it again can bring it.
        let seven = SlotIndex::new(7).expect("slot 7");
        state.portal.lock().await[7] = loaded();
        let _ = state.events.send(Event::SlotChanged {
            slot: seven,
            state: loaded(),
        });
        change_slot(&state, loading());
        flood(&state);
        phone.drain();

        all.extend(phone.until_sentinel(&state).await);
        assert_eq!(phone_slot_0(&all), Some(loaded()));
        let seventh = last(&all, |e| match e {
            Event::PortalSnapshot { slots } => Some(slots[7].clone()),
            Event::SlotChanged { slot, state } if *slot == seven => Some(state.clone()),
            _ => None,
        });
        assert_eq!(seventh, Some(loaded()));
    }

    #[tokio::test]
    async fn a_phone_that_hangs_up_frees_its_seat() {
        let state = app_state().await;
        let mut phone = Phone::connect(&state, |_| {});
        phone.handshake().await;
        assert_eq!(state.sessions.all_ids().await.len(), 1);

        let Phone {
            _to_server, task, ..
        } = phone;
        drop(_to_server);
        tokio::time::timeout(STALL, task)
            .await
            .expect("socket left open")
            .expect("handler panicked");
        assert!(state.sessions.all_ids().await.is_empty());
    }

    fn giants() -> GameLaunched {
        GameLaunched {
            serial: GameSerial::new("BLUS30968"),
            display_name: "Skylanders Giants".into(),
        }
    }

    fn crashed() -> Event {
        Event::GameCrashed {
            message: "Skylanders Giants exited unexpectedly".into(),
        }
    }

    /// The last value `pick` found, the phone's view after applying `events`.
    fn last<T>(events: &[Event], pick: impl Fn(&Event) -> Option<T>) -> Option<T> {
        events.iter().filter_map(pick).next_back()
    }

    /// The serial of the game the phone shows, `Some(None)` for the picker.
    fn phone_game(events: &[Event]) -> Option<Option<String>> {
        last(events, |e| match e {
            Event::GameChanged { current } => {
                Some(current.as_ref().map(|g| g.serial.as_str().to_string()))
            }
            _ => None,
        })
    }

    fn phone_settings_open(events: &[Event]) -> Option<bool> {
        last(events, |e| match e {
            Event::Rpcs3SettingsChanged { open } => Some(*open),
            _ => None,
        })
    }

    fn welcomed_as(events: &[Event]) -> u64 {
        last(events, |e| match e {
            Event::Welcome { session_id, .. } => Some(*session_id),
            _ => None,
        })
        .expect("a Welcome")
    }

    /// More than the channel's 64, so whatever was sent before is dropped.
    fn flood(state: &AppState) {
        for _ in 0..80 {
            change_slot(state, loaded());
        }
    }

    #[tokio::test]
    async fn a_phone_that_connects_is_told_the_game_the_settings_screen_and_the_crash() {
        let state = app_state().await;
        state.rpcs3.lock().await.current = Some(giants());
        state
            .launcher_status
            .lock()
            .expect("status")
            .config_gui_open = true;
        let mut phone = Phone::connect(&state, |_| {});
        let mut all = phone.handshake().await.to_vec();
        all.extend(phone.until_sentinel(&state).await);
        assert_eq!(phone_game(&all), Some(Some("BLUS30968".to_string())));
        assert_eq!(phone_settings_open(&all), Some(true));
        assert!(!all.iter().any(|e| matches!(e, Event::GameCrashed { .. })));

        state.rpcs3.lock().await.current = None;
        {
            let mut st = state.launcher_status.lock().expect("status");
            st.config_gui_open = false;
            st.game_trouble = Some(crashed());
        }
        let mut phone = Phone::connect(&state, |_| {});
        let mut all = phone.handshake().await.to_vec();
        all.extend(phone.until_sentinel(&state).await);
        assert_eq!(phone_game(&all), Some(None));
        assert_eq!(phone_settings_open(&all), Some(false));
        assert!(all.iter().any(|e| matches!(e, Event::GameCrashed { .. })));
    }

    /// The serials of the last list a phone was sent.
    fn phone_games(events: &[Event]) -> Option<Vec<String>> {
        last(events, |e| match e {
            Event::GamesChanged { games } => Some(
                games
                    .iter()
                    .map(|g| g.serial.as_str().to_string())
                    .collect(),
            ),
            _ => None,
        })
    }

    fn phone_folder_missing(events: &[Event]) -> Vec<bool> {
        events
            .iter()
            .filter_map(|e| match e {
                Event::Rpcs3FolderChanged { missing } => Some(*missing),
                _ => None,
            })
            .collect()
    }

    async fn ask_for_the_games(state: &Arc<AppState>) {
        use tower::ServiceExt;
        let req = axum::http::Request::get("/api/games")
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = router(state.clone(), Default::default())
            .oneshot(req)
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    /// Standing state: sent on connect whichever way it stands, sent again only
    /// when a look finds it changed.
    #[tokio::test]
    async fn a_phone_is_told_whether_the_rpcs3_folder_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("rpcs3");
        let mut state = app_state().await;
        let s = Arc::get_mut(&mut state).expect("not shared yet");
        s.driver_kind = crate::config::DriverKind::Ipc;
        s.config_dir = folder.clone();

        assert!(state.look_for_rpcs3_folder());
        let mut phone = Phone::connect(&state, |_| {});
        let mut all = phone.handshake().await.to_vec();
        all.extend(phone.until_sentinel(&state).await);
        assert_eq!(phone_folder_missing(&all), [true]);

        // Nothing changed, nothing to say.
        ask_for_the_games(&state).await;
        assert_eq!(
            phone_folder_missing(&phone.until_sentinel(&state).await),
            [false; 0]
        );

        std::fs::create_dir(&folder).unwrap();
        ask_for_the_games(&state).await;
        assert_eq!(
            phone_folder_missing(&phone.until_sentinel(&state).await),
            [false]
        );
        assert!(
            state
                .launcher_status
                .lock()
                .unwrap()
                .missing_rpcs3_folder
                .is_none()
        );

        std::fs::remove_dir_all(&folder).unwrap();
        ask_for_the_games(&state).await;
        assert_eq!(
            phone_folder_missing(&phone.until_sentinel(&state).await),
            [true]
        );
        assert_eq!(
            state.launcher_status.lock().unwrap().missing_rpcs3_folder,
            Some(folder)
        );
    }

    #[test]
    fn the_tv_knows_of_a_missing_folder_before_any_phone_asks() {
        use crate::config::DriverKind;
        use crate::state::LauncherStatus;
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("rpcs3");
        let at_start = |driver, folder| LauncherStatus::at_start(driver, folder);
        assert_eq!(
            at_start(DriverKind::Ipc, &gone).missing_rpcs3_folder,
            Some(gone.clone())
        );
        assert_eq!(
            at_start(DriverKind::Ipc, dir.path()).missing_rpcs3_folder,
            None
        );
        assert_eq!(at_start(DriverKind::Mock, &gone).missing_rpcs3_folder, None);
        assert!(at_start(DriverKind::Ipc, &gone).driver_is_ipc);
        assert!(!at_start(DriverKind::Mock, &gone).driver_is_ipc);
    }

    #[tokio::test]
    async fn demo_mode_has_no_rpcs3_folder_to_miss() {
        let state = app_state().await;
        assert!(!state.look_for_rpcs3_folder());
        let mut phone = Phone::connect(&state, |_| {});
        let mut all = phone.handshake().await.to_vec();
        all.extend(phone.until_sentinel(&state).await);
        assert_eq!(phone_folder_missing(&all), [false]);
    }

    #[tokio::test]
    async fn a_game_that_ends_while_a_phone_connects_reaches_it() {
        let state = app_state().await;
        state.rpcs3.lock().await.current = Some(giants());
        let server = state.clone();
        let mut phone = Phone::connect(&state, move |sent| {
            if matches!(sent, Event::GameChanged { current: Some(_) }) {
                server.rpcs3.try_lock().expect("lifecycle free").current = None;
                let _ = server.events.send(Event::GameChanged { current: None });
            }
        });
        let mut all = phone.handshake().await.to_vec();
        all.extend(phone.until_sentinel(&state).await);
        assert_eq!(phone_game(&all), Some(None));
    }

    /// The game is read with the socket already listening, so an end that
    /// follows the read is queued. Held at the lock, the handshake has gone
    /// exactly that far.
    #[tokio::test]
    async fn the_socket_listens_before_the_game_is_read() {
        let state = app_state().await;
        let held = state.rpcs3.lock().await;
        let mut phone = Phone::connect(&state, |_| {});
        phone.handshake().await;
        assert_eq!(state.events.receiver_count(), 1);
        drop(held);
    }

    #[tokio::test]
    async fn a_phone_that_fell_behind_learns_the_game_the_screens_and_its_profile() {
        let state = app_state().await;
        state.rpcs3.lock().await.current = Some(giants());
        let mut phone = Phone::connect(&state, |_| {});
        let mut all = phone.handshake().await.to_vec();
        let sid = welcomed_as(&all);
        wait_until(|| async { state.events.receiver_count() > 0 }).await;
        phone.stall(&state).await;

        let pid = state
            .profiles
            .create("Ash", "1234", "#ff0000")
            .await
            .expect("profile");
        state
            .sessions
            .set_profile(SessionId(sid), Some(pid.clone()))
            .await;
        state.rpcs3.lock().await.current = None;
        {
            let mut st = state.launcher_status.lock().expect("status");
            st.config_gui_open = true;
            st.game_trouble = Some(crashed());
        }
        let _ = state.events.send(Event::GameChanged { current: None });
        flood(&state);
        phone.drain();

        all.extend(phone.until_sentinel(&state).await);
        assert_eq!(phone_game(&all), Some(None));
        assert_eq!(phone_settings_open(&all), Some(true));
        assert!(all.iter().any(|e| matches!(e, Event::GameCrashed { .. })));
        let profile = last(&all, |e| match e {
            Event::ProfileChanged { profile, .. } => Some(profile.clone()),
            _ => None,
        });
        assert_eq!(profile.flatten().map(|p| p.id), Some(pid));
    }

    #[tokio::test]
    async fn a_phone_evicted_while_it_was_behind_is_still_told() {
        let state = app_state().await;
        let mut evicted = Phone::connect(&state, |_| {});
        let sid = welcomed_as(&evicted.handshake().await);
        wait_until(|| async { state.events.receiver_count() > 0 }).await;
        evicted.stall(&state).await;

        let mut second = Phone::connect(&state, |_| {});
        second.handshake().await;
        let mut third = Phone::connect(&state, |_| {});
        third.handshake().await;
        // The `TakenOver` for the first phone is among what this pushes out.
        flood(&state);
        evicted.drain();

        let all = evicted.until_sentinel(&state).await;
        assert!(
            all.iter().any(|e| matches!(
                e,
                Event::TakenOver { session_id, cooldown_remaining_secs: 1.., .. }
                    if *session_id == sid
            )),
            "{all:?}"
        );
    }

    #[tokio::test]
    async fn a_socket_nobody_can_write_to_is_dropped_not_left_open() {
        let state = app_state().await;
        let mut phone = Phone::connect(&state, |_| {});
        phone.handshake().await;
        wait_until(|| async { state.events.receiver_count() > 0 }).await;

        phone.link.lock().expect("link").broken = true;
        change_slot(&state, loaded());

        // The phone says nothing and doesn't close: only the writer can end it.
        tokio::time::timeout(STALL, &mut phone.task)
            .await
            .expect("socket left open")
            .expect("handler panicked");
        assert!(state.sessions.all_ids().await.is_empty());
    }

    #[tokio::test]
    async fn return_to_games_ends_the_crash_screen_for_later_connections() {
        let state = app_state().await;
        for crash in [true, false] {
            // The other case is a restart in flight, which keeps its message.
            let _restarting = (!crash).then(|| {
                let slot = state.rpcs3.try_lock().expect("lifecycle").boot.clone();
                slot.claim(Booter::Recovery).expect("free")
            });
            {
                let mut st = state.launcher_status.lock().expect("status");
                st.screen = LauncherScreen::Main;
                if crash {
                    st.crash("exited".into());
                } else {
                    st.game_trouble = Some(Event::GameRecovering {
                        message: "stopped responding".into(),
                    });
                }
            }
            let response = quit_game(
                State(state.clone()),
                Query(QuitQuery {
                    force: true,
                    switch: false,
                }),
                Signed(Default::default()),
            )
            .await;
            let expected = if crash {
                StatusCode::ACCEPTED
            } else {
                StatusCode::CONFLICT
            };
            assert_eq!(response.status(), expected);
            let st = state.launcher_status.lock().expect("status");
            assert!(matches!(st.screen, LauncherScreen::Main), "{:?}", st.screen);
            assert_eq!(st.game_trouble.is_some(), !crash);
        }
    }

    /// The QR card, not an in-game view of a game that is gone.
    #[tokio::test]
    async fn return_to_games_after_a_crash_in_play_leaves_the_tv_its_qr() {
        let state = app_state().await;
        {
            let mut st = state.launcher_status.lock().expect("status");
            st.rpcs3_running = true;
            st.current_game = Some("Skylanders Giants".into());
            st.game_playable = true;
            st.loading_game = Some("Skylanders Giants".into());
        }
        show_crash(&state);

        let query = Query(QuitQuery {
            force: true,
            switch: false,
        });
        quit_game(State(state.clone()), query, Signed(Default::default())).await;

        let st = state.launcher_status.lock().expect("status");
        assert!(matches!(st.screen, LauncherScreen::Main), "{:?}", st.screen);
        assert_eq!(st.current_game, None);
        assert_eq!(st.loading_game, None);
        assert!(!st.rpcs3_running && !st.game_playable);
    }

    /// Another phone launched while this one still showed the crash.
    #[tokio::test]
    async fn a_late_return_to_games_leaves_the_new_game_running() {
        let state = app_state().await;
        state.rpcs3.lock().await.current = Some(giants());
        {
            let mut st = state.launcher_status.lock().expect("status");
            st.rpcs3_running = true;
            st.current_game = Some("Skylanders Giants".into());
        }
        let mut events = state.events.subscribe();

        assert_eq!(quit(&state, false).await, StatusCode::ACCEPTED);

        let life = state.rpcs3.lock().await;
        assert!(life.current.is_some(), "the new game was stopped");
        assert_eq!(life.boot.held_by(), None);
        let st = state.launcher_status.lock().expect("status");
        assert!(st.rpcs3_running && !st.cover_active && !st.switching);
        assert_eq!(st.current_game.as_deref(), Some("Skylanders Giants"));
        // The pressing phone went to its picker: this brings it back.
        assert!(matches!(
            events.try_recv(),
            Ok(Event::GameChanged { current: Some(_) })
        ));
        assert!(events.try_recv().is_err());
    }

    /// A Giants in play, for the supervisor to lose.
    async fn playing_giants(state: &AppState) {
        {
            let mut life = state.rpcs3.lock().await;
            life.current = Some(giants());
            life.current_eboot = Some("EBOOT.BIN".into());
        }
        let mut st = state.launcher_status.lock().expect("status");
        st.rpcs3_running = true;
        st.current_game = Some("Skylanders Giants".into());
        st.game_playable = true;
    }

    fn watch(state: &AppState, driver_tx: mpsc::Sender<crate::state::DriverJob>) {
        crate::state::spawn_crash_watchdog(
            state.rpcs3.clone(),
            state.portal.clone(),
            state.events.clone(),
            state.launcher_status.clone(),
            driver_tx,
            Default::default(),
            state.rpcs3_folder(),
            Duration::from_millis(10),
        );
    }

    async fn settings(state: &Arc<AppState>) -> StatusCode {
        open_rpcs3_settings(State(state.clone()), Signed(Default::default()))
            .await
            .status()
    }

    /// The drive goes mid-game and the emulator dies: the restart starts nothing.
    #[tokio::test]
    async fn a_restart_with_the_folder_gone_starts_nothing() {
        let drive = tempfile::tempdir().unwrap();
        let folder = drive.path().join("rpcs3");
        std::fs::create_dir(&folder).unwrap();
        let mut state = app_state().await;
        let s = Arc::get_mut(&mut state).expect("not shared yet");
        s.driver_kind = crate::config::DriverKind::Ipc;
        s.config_dir = folder.clone();
        playing_giants(&state).await;
        let (driver_tx, mut jobs) = mpsc::channel(4);
        let mut events = state.events.subscribe();
        std::fs::remove_dir(&folder).unwrap();
        state.launcher_status.lock().expect("status").frozen = true;
        watch(&state, driver_tx);

        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                tokio::select! {
                    _ = next_job(&mut jobs) => panic!("a restart was started"),
                    evt = events.recv() => {
                        if matches!(evt, Ok(Event::GameCrashed { .. })) {
                            break;
                        }
                    }
                }
            }
        })
        .await
        .expect("the supervisor never gave up");
        assert!(std::fs::read_dir(drive.path()).unwrap().next().is_none());
    }

    /// An app on the real-emulator driver with its folder at `drive/rpcs3`,
    /// holding Giants' boot file and `games.yml`, and no network keys yet.
    fn an_rpcs3_folder(drive: &std::path::Path) -> std::path::PathBuf {
        let folder = drive.join("rpcs3");
        let game = folder.join("giants");
        std::fs::create_dir_all(game.join("PS3_GAME/USRDIR")).unwrap();
        std::fs::write(game.join("PS3_GAME/USRDIR/EBOOT.BIN"), b"stub").unwrap();
        for file in [crate::firmware::BOOT_FILE, crate::firmware::VERSION_FILE] {
            let file = folder.join("dev_flash").join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "release:04.8900:\n").unwrap();
        }
        list_giants(&folder, &game);
        folder
    }

    /// Whether the emulator's config holds the three network keys.
    fn keys_in(folder: &std::path::Path) -> bool {
        let path = crate::rpcs3_config::emulator_config_yml(folder, ConfigLayout::HOST);
        let config = std::fs::read_to_string(path).unwrap_or_default();
        crate::rpcs3_config::NET_KEYS
            .iter()
            .all(|(k, v)| config.contains(&format!("{k}: {v}")))
    }

    fn set_up_with(state: &mut Arc<AppState>, folder: &std::path::Path) {
        let s = Arc::get_mut(state).expect("not shared yet");
        s.driver_kind = crate::config::DriverKind::Ipc;
        s.config_dir = folder.to_path_buf();
        s.emulator_dir = folder.to_path_buf();
    }

    /// The supervisor's next step: a restart's job, or its giving up.
    async fn restart_or_give_up(
        jobs: &mut mpsc::Receiver<crate::state::DriverJob>,
        events: &mut broadcast::Receiver<Event>,
    ) -> Result<crate::state::DriverJob, String> {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                tokio::select! {
                    job = jobs.recv() => return Ok(job.expect("queue closed")),
                    evt = events.recv() => {
                        if let Ok(Event::GameCrashed { message }) = evt {
                            return Err(message);
                        }
                    }
                }
            }
        })
        .await
        .expect("the supervisor stalled")
    }

    const FOLDER_GONE: &str = "Skylanders: Giants stopped responding. The RPCS3 folder is missing.";

    async fn playing_and_hung(state: &AppState) {
        playing_giants(state).await;
        state.rpcs3.lock().await.current = Some(skylander_core::GameLaunched {
            serial: GameSerial::new("BLUS30968"),
            display_name: "Skylanders: Giants".into(),
        });
        state.launcher_status.lock().expect("status").frozen = true;
    }

    /// The drive goes between two tries: no third emulator, and no later try.
    /// A crash after it is back restarts as ever, with the keys in place.
    #[tokio::test]
    async fn a_folder_that_goes_between_tries_ends_them_and_the_next_crash_restarts() {
        let drive = tempfile::tempdir().unwrap();
        let folder = an_rpcs3_folder(drive.path());
        let mut state = app_state().await;
        set_up_with(&mut state, &folder);
        playing_and_hung(&state).await;
        let (driver_tx, mut jobs) = mpsc::channel(4);
        let mut events = state.events.subscribe();
        watch(&state, driver_tx);

        let first = restart_or_give_up(&mut jobs, &mut events).await;
        std::fs::remove_dir_all(&folder).unwrap();
        answer(first.expect("a first try"), Err(anyhow::anyhow!("no")));
        let gave_up = restart_or_give_up(&mut jobs, &mut events).await;
        assert_eq!(gave_up.err().as_deref(), Some(FOLDER_GONE));
        assert!(std::fs::read_dir(drive.path()).unwrap().next().is_none());
        {
            let st = state.launcher_status.lock().expect("status");
            assert!(matches!(st.screen, LauncherScreen::Crashed { .. }));
            assert!(st.loading_game.is_none());
            assert!(st.missing_rpcs3_folder.is_some());
        }
        // Twenty of its ticks: it is done with that crash.
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(jobs.try_recv().is_err(), "a later try");
        assert_eq!(state.rpcs3.lock().await.boot.held_by(), None);

        an_rpcs3_folder(drive.path());
        playing_and_hung(&state).await;
        let job = restart_or_give_up(&mut jobs, &mut events).await;
        assert!(keys_in(&folder), "restarting without the keys");
        answer(job.expect("a restart"), Ok(()));
    }

    /// A phone whose list is older than the drive's return taps a game: that
    /// launch is the first look, and the keys are there before its boot.
    #[tokio::test]
    async fn a_launch_that_is_first_to_see_the_folder_back_writes_the_keys_first() {
        let drive = tempfile::tempdir().unwrap();
        let folder = drive.path().join("rpcs3");
        let mut state = app_state().await;
        set_up_with(&mut state, &folder);
        let (driver_tx, mut jobs) = mpsc::channel(4);
        Arc::get_mut(&mut state).expect("sole owner").driver_tx = driver_tx;
        state.rpcs3_folder().start();

        an_rpcs3_folder(drive.path());
        let launching = state.clone();
        let launch = tokio::spawn(async move { launch_giants(&launching).await });
        let job = next_job(&mut jobs).await;
        assert!(keys_in(&folder), "booting without the keys");
        answer(job, Ok(()));
        assert_eq!(launch.await.unwrap(), StatusCode::ACCEPTED);
    }

    /// The whole evening: there, gone, back, gone again mid-game.
    #[tokio::test]
    async fn an_evening_of_a_drive_pulled_and_plugged_in() {
        let drive = tempfile::tempdir().unwrap();
        let folder = an_rpcs3_folder(drive.path());
        let mut state = app_state().await;
        set_up_with(&mut state, &folder);
        let (driver_tx, mut jobs) = mpsc::channel(4);
        Arc::get_mut(&mut state).expect("sole owner").driver_tx = driver_tx.clone();
        state.rpcs3_folder().start();
        assert!(keys_in(&folder));

        let mut phone = Phone::connect(&state, |_| {});
        let mut all = phone.handshake().await.to_vec();
        all.extend(phone.until_sentinel(&state).await);
        assert_eq!(phone_games(&all), Some(vec!["BLUS30968".to_string()]));

        // Gone: a launch is refused and nothing is made.
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(launch_giants(&state).await, StatusCode::CONFLICT);
        assert!(std::fs::read_dir(drive.path()).unwrap().next().is_none());
        let heard = phone.until_sentinel(&state).await;
        assert_eq!(phone_folder_missing(&heard), [true]);

        // Back, a fresh copy with no keys: a phone asks, the picker lists it.
        an_rpcs3_folder(drive.path());
        ask_for_the_games(&state).await;
        let heard = phone.until_sentinel(&state).await;
        assert_eq!(phone_folder_missing(&heard), [false]);
        assert!(keys_in(&folder));

        let launching = state.clone();
        let launch = tokio::spawn(async move { launch_giants(&launching).await });
        let job = next_job(&mut jobs).await;
        assert!(keys_in(&folder), "booting without the keys");
        {
            let mut life = state.rpcs3.lock().await;
            life.current = Some(giants());
            life.current_eboot = Some("EBOOT.BIN".into());
        }
        answer(job, Ok(()));
        assert_eq!(launch.await.unwrap(), StatusCode::ACCEPTED);

        // Gone mid-game, and the emulator dies.
        let mut events = state.events.subscribe();
        std::fs::remove_dir_all(&folder).unwrap();
        playing_and_hung(&state).await;
        watch(&state, driver_tx);
        let gave_up = restart_or_give_up(&mut jobs, &mut events).await;
        assert_eq!(gave_up.err().as_deref(), Some(FOLDER_GONE));
        assert!(std::fs::read_dir(drive.path()).unwrap().next().is_none());
        // A phone that wasn't listening is told the same.
        let mut late = Phone::connect(&state, |_| {});
        let mut all = late.handshake().await.to_vec();
        all.extend(late.until_sentinel(&state).await);
        assert_eq!(phone_folder_missing(&all), [true]);
        assert!(
            all.iter()
                .any(|e| matches!(e, Event::GameCrashed { message } if message == FOLDER_GONE))
        );
    }

    async fn shutdown(state: &Arc<AppState>) {
        let response = shutdown_launcher(State(state.clone()), Signed(Default::default())).await;
        assert_eq!(response.status(), StatusCode::ACCEPTED);
    }

    #[tokio::test]
    async fn the_settings_screen_is_refused_while_a_game_is_on_its_way_up() {
        let mut state = app_state().await;
        // Past the mock's own refusal. There is no emulator to start: getting
        // as far as trying is a 500.
        let inner = Arc::get_mut(&mut state).expect("sole owner");
        inner.driver_kind = crate::config::DriverKind::Ipc;
        // A folder that is there, or every try is refused for it.
        inner.config_dir = std::env::temp_dir();
        for who in [Booter::Recovery, Booter::Launch] {
            let slot = state.rpcs3.lock().await.boot.clone();
            let _held = slot.claim(who).expect("free");
            assert_eq!(settings(&state).await, StatusCode::CONFLICT, "{who:?}");
        }
    }

    /// The crash hits inside the quit's wait for the cover.
    #[tokio::test]
    async fn a_quit_under_way_when_the_game_dies_stays_a_quit() {
        let state = app_state().await;
        let (driver_tx, mut jobs) = mpsc::channel(4);
        playing_giants(&state).await;
        watch(&state, driver_tx);

        let quitting = state.clone();
        // The menu's SWITCH GAMES.
        let quit = tokio::spawn(async move { quit(&quitting, true).await });
        wait_until(|| async { state.launcher_status.lock().expect("status").switching }).await;
        state.launcher_status.lock().expect("status").frozen = true;

        assert_eq!(quit.await.expect("quit"), StatusCode::ACCEPTED);
        // Twenty of the supervisor's ticks, with the flag as the quit left it.
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(jobs.try_recv().is_err(), "a restart was queued");
        assert!(state.rpcs3.lock().await.current.is_none());
        let st = state.launcher_status.lock().expect("status");
        assert!(matches!(st.screen, LauncherScreen::Main), "{:?}", st.screen);
        assert!(st.game_trouble.is_none() && st.loading_game.is_none());
    }

    #[tokio::test]
    async fn shut_down_ends_the_restart_tries() {
        let state = app_state().await;
        let (driver_tx, mut jobs) = mpsc::channel(4);
        playing_giants(&state).await;
        state.launcher_status.lock().expect("status").frozen = true;
        watch(&state, driver_tx);
        let first = next_job(&mut jobs).await;

        shutdown(&state).await;
        let slot = state.rpcs3.lock().await.boot.clone();
        answer(first, Err(anyhow::anyhow!("no")));

        // The next try would be 800ms on.
        tokio::select! {
            _ = next_job(&mut jobs) => panic!("another try after SHUT DOWN"),
            () = wait_until(|| async { slot.held_by().is_none() }) => {}
        }
        assert!(jobs.try_recv().is_err());
    }

    #[tokio::test]
    async fn nothing_starts_after_shut_down() {
        let mut state = app_state().await;
        with_giants(&mut state);
        let (driver_tx, mut jobs) = mpsc::channel(4);
        Arc::get_mut(&mut state).expect("sole owner").driver_tx = driver_tx;

        shutdown(&state).await;

        assert_launch_refused(&state, &mut jobs, "after SHUT DOWN").await;
    }

    /// Stands in for the emulator: writes its pid and stays.
    #[cfg(unix)]
    struct FakeRpcs3 {
        dir: tempfile::TempDir,
    }

    #[cfg(unix)]
    impl FakeRpcs3 {
        fn new() -> Self {
            use std::os::unix::fs::PermissionsExt;
            let dir = tempfile::tempdir().expect("temp dir");
            let fake = Self { dir };
            let script = format!(
                "#!/bin/sh\necho $$ > '{0}.new'\nmv '{0}.new' '{0}'\nexec sleep 600\n",
                fake.pid_file().display()
            );
            std::fs::write(fake.exe(), script).expect("script");
            std::fs::set_permissions(fake.exe(), std::fs::Permissions::from_mode(0o755))
                .expect("executable");
            fake
        }

        fn exe(&self) -> std::path::PathBuf {
            self.dir.path().join("rpcs3")
        }

        fn pid_file(&self) -> std::path::PathBuf {
            self.dir.path().join("pid")
        }

        fn pid(&self) -> Option<String> {
            let text = std::fs::read_to_string(self.pid_file()).ok()?;
            Some(text.trim().to_string())
        }

        fn launch(&self) -> skylander_rpcs3_control::RpcsProcess {
            skylander_rpcs3_control::RpcsProcess::launch_no_gui(
                &self.exe(),
                std::path::Path::new("EBOOT.BIN"),
                &self.dir.path().join("no.sock"),
                None,
            )
            .expect("fake")
        }

        fn running(&self) -> bool {
            self.pid().is_some_and(|pid| {
                std::process::Command::new("kill")
                    .args(["-0", &pid])
                    .stderr(std::process::Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
            })
        }

        /// The real worker on the IPC boot path, its socket never answering,
        /// handed one boot of this emulator.
        async fn boot(
            &self,
            state: &AppState,
            timeout: Duration,
        ) -> tokio::sync::oneshot::Receiver<anyhow::Result<()>> {
            let driver = skylander_rpcs3_control::IpcPortalDriver::with_path(
                self.dir.path().join("no.sock"),
            );
            let worker = crate::state::spawn_driver_worker(
                Arc::new(driver),
                crate::config::DriverKind::Ipc,
                state.portal.clone(),
                state.events.clone(),
                state.profiles.clone(),
                state.sessions.clone(),
                Default::default(),
                state.rpcs3.clone(),
                self.exe(),
                self.dir.path().to_path_buf(),
                state.launcher_status.clone(),
            );
            let slot = state.rpcs3.lock().await.boot.clone();
            let claim = Arc::new(slot.claim(Booter::Launch).expect("free"));
            let (done, outcome) = tokio::sync::oneshot::channel();
            worker
                .send(crate::state::DriverJob::BootDirect {
                    eboot_path: "EBOOT.BIN".into(),
                    expected_name: "Skylanders Giants".into(),
                    display_name: "Skylanders Giants".into(),
                    serial: "BLUS30968".into(),
                    timeout,
                    claim,
                    done,
                })
                .await
                .expect("worker");
            outcome
        }
    }

    #[cfg(unix)]
    impl Drop for FakeRpcs3 {
        fn drop(&mut self) {
            if let Some(pid) = self.pid() {
                let _ = std::process::Command::new("kill")
                    .args(["-9", &pid])
                    .stderr(std::process::Stdio::null())
                    .status();
            }
        }
    }

    #[cfg(unix)]
    async fn outcome(rx: tokio::sync::oneshot::Receiver<anyhow::Result<()>>) -> String {
        tokio::time::timeout(Duration::from_secs(10), rx)
            .await
            .expect("the boot went on")
            .expect("answered")
            .expect_err("it was never playable")
            .to_string()
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn shut_down_stops_a_boot_and_the_emulator_it_started() {
        let fake = FakeRpcs3::new();
        let state = app_state().await;
        let boot = fake.boot(&state, Duration::from_secs(600)).await;
        wait_until(|| async { fake.running() }).await;

        shutdown(&state).await;

        outcome(boot).await;
        assert!(!fake.running(), "the emulator outlived its boot");
    }

    /// A restart that fails is followed by another: none may stay behind.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_boot_that_gives_up_ends_the_emulator_it_started() {
        let fake = FakeRpcs3::new();
        let state = app_state().await;
        // Long enough for the script to have written its pid.
        let boot = fake.boot(&state, Duration::from_secs(3)).await;

        outcome(boot).await;
        assert!(fake.pid().is_some(), "it never started");
        assert!(!fake.running(), "left behind");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_boot_still_queued_at_shut_down_starts_nothing() {
        let fake = FakeRpcs3::new();
        // Getting as far as starting it is another error.
        std::fs::remove_file(fake.exe()).expect("no emulator");
        let state = app_state().await;
        // Claimed and queued; the worker hasn't run when SHUT DOWN arrives.
        let boot = fake.boot(&state, Duration::from_secs(600)).await;
        shutdown(&state).await;

        let said = outcome(boot).await;
        assert!(said.contains("shutting down"), "{said}");
    }

    /// The window closes while a boot or a quit still has an emulator in hand.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_launcher_waits_for_the_holder_and_ends_what_it_leaves() {
        let fake = FakeRpcs3::new();
        let settings = FakeRpcs3::new();
        let state = app_state().await;
        let slot = state.rpcs3.lock().await.boot.clone();
        let held = slot.claim(Booter::Launch).expect("free");

        let ending = state.clone();
        let mut end = tokio::spawn(async move {
            crate::state::end_emulators(&ending.rpcs3, &ending.launcher_status).await;
        });
        wait_until(|| async { held.closed() }).await;
        // What the holder stores before it lets go.
        {
            let mut life = state.rpcs3.lock().await;
            life.process = Some(fake.launch());
            life.config_gui = Some(settings.launch());
        }
        wait_until(|| async { fake.running() && settings.running() }).await;
        let early = tokio::time::timeout(Duration::from_millis(200), &mut end).await;
        assert!(early.is_err(), "it didn't wait");

        drop(held);
        tokio::time::timeout(Duration::from_secs(10), end)
            .await
            .expect("never ended")
            .expect("panicked");
        assert!(!fake.running(), "left behind");
        assert!(!settings.running(), "the settings screen was left behind");
        assert!(state.rpcs3.lock().await.process.is_none());
    }

    /// A launch between the settings' check and their process would put two
    /// emulators up.
    #[test]
    fn the_settings_screen_holds_the_boot_while_it_opens() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(1)
            .build()
            .expect("runtime");
        runtime.block_on(async {
            let mut state = app_state().await;
            let inner = Arc::get_mut(&mut state).expect("sole owner");
            inner.driver_kind = crate::config::DriverKind::Ipc;
            inner.config_dir = std::env::temp_dir();
            // The one blocking thread is busy, so the emulator's start waits.
            let (go, held) = std::sync::mpsc::channel::<()>();
            let busy = tokio::task::spawn_blocking(move || held.recv());
            let slot = state.rpcs3.lock().await.boot.clone();
            let mut opening = std::pin::pin!(settings(&state));
            let first = std::future::poll_fn(|cx| {
                std::task::Poll::Ready(opening.as_mut().poll(cx).is_pending())
            })
            .await;
            assert!(first, "it can't have started anything yet");
            assert_eq!(slot.held_by(), Some(Booter::Settings));

            go.send(()).expect("busy");
            // There is no emulator at the empty path.
            assert_eq!(opening.await, StatusCode::INTERNAL_SERVER_ERROR);
            assert_eq!(slot.held_by(), None);
            let _ = busy.await;
        });
    }

    /// Nothing was asked of the emulator, so the crash is still the news.
    #[tokio::test]
    async fn a_refused_launch_keeps_the_crash_screen() {
        let state = app_state().await;
        show_crash(&state);

        // No games are installed: an unknown serial.
        assert_eq!(launch_giants(&state).await, StatusCode::NOT_FOUND);

        let st = state.launcher_status.lock().expect("status");
        assert!(matches!(st.screen, LauncherScreen::Crashed { .. }));
        assert!(st.game_trouble.is_some());
    }

    #[tokio::test]
    async fn a_new_launch_ends_the_old_crash_screen() {
        let mut state = app_state().await;
        let inner = Arc::get_mut(&mut state).expect("sole owner");
        inner.games = shelf_of_giants();
        state.launcher_status.lock().expect("status").game_trouble = Some(crashed());

        // The launch itself fails (no driver worker here), past the point
        // where the crash stopped being the news.
        let body = Signed(r#"{"serial":"BLUS30968"}"#.into());
        let response = launch_game(State(state.clone()), body).await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let st = state.launcher_status.lock().expect("status");
        assert!(st.game_trouble.is_none());
    }

    fn with_giants(state: &mut Arc<AppState>) {
        Arc::get_mut(state).expect("sole owner").games = shelf_of_giants();
    }

    fn shelf_of_giants() -> Arc<GameShelf> {
        let giants = InstalledGame {
            serial: GameSerial::new("BLUS30968"),
            display_name: "Skylanders Giants".into(),
        };
        Arc::new(GameShelf::new(vec![giants], Default::default()))
    }

    /// Demo mode: launches answered by the real worker over the mock driver.
    fn on_a_mock_worker(state: &mut Arc<AppState>) {
        let inner = Arc::get_mut(state).expect("sole owner");
        inner.driver_tx = crate::state::spawn_driver_worker(
            Arc::new(skylander_rpcs3_control::MockPortalDriver::new()),
            inner.driver_kind,
            inner.portal.clone(),
            inner.events.clone(),
            inner.profiles.clone(),
            inner.sessions.clone(),
            Default::default(),
            inner.rpcs3.clone(),
            Default::default(),
            Default::default(),
            inner.launcher_status.clone(),
        );
    }

    fn show_crash(state: &AppState) {
        let mut st = state.launcher_status.lock().expect("status");
        st.crash("exited".into());
    }

    async fn launch_giants(state: &Arc<AppState>) -> StatusCode {
        let body = Signed(r#"{"serial":"BLUS30968"}"#.into());
        launch_game(State(state.clone()), body).await.status()
    }

    async fn quit(state: &Arc<AppState>, switch: bool) -> StatusCode {
        let query = Query(QuitQuery {
            force: !switch,
            switch,
        });
        quit_game(State(state.clone()), query, Signed(Default::default()))
            .await
            .status()
    }

    /// Answers a queued boot as the worker would, letting go of the job.
    fn answer(job: crate::state::DriverJob, result: anyhow::Result<()>) {
        let crate::state::DriverJob::BootDirect { done, .. } = job else {
            panic!("not a boot");
        };
        let _ = done.send(result);
    }

    async fn next_job(
        jobs: &mut mpsc::Receiver<crate::state::DriverJob>,
    ) -> crate::state::DriverJob {
        tokio::time::timeout(Duration::from_secs(10), jobs.recv())
            .await
            .expect("no boot was queued")
            .expect("queue closed")
    }

    /// A launch that must be turned away without queuing a boot.
    async fn assert_launch_refused(
        state: &Arc<AppState>,
        jobs: &mut mpsc::Receiver<crate::state::DriverJob>,
        when: &str,
    ) {
        let state = state.clone();
        let launch = tokio::spawn(async move { launch_giants(&state).await });
        tokio::select! {
            status = launch => assert_eq!(status.unwrap(), StatusCode::CONFLICT, "{when}"),
            _ = next_job(jobs) => panic!("{when}: the launch queued a boot of its own"),
        }
    }

    /// The supervisor's own steps, its restarts answered by hand. The frozen
    /// flag triggers it without a process.
    #[tokio::test]
    async fn a_launch_during_a_restart_is_refused_until_the_restarts_are_over() {
        let mut state = app_state().await;
        with_giants(&mut state);
        let (driver_tx, mut jobs) = mpsc::channel(4);
        Arc::get_mut(&mut state).expect("sole owner").driver_tx = driver_tx;
        {
            let mut life = state.rpcs3.lock().await;
            life.current = Some(skylander_core::GameLaunched {
                serial: GameSerial::new("BLUS30968"),
                display_name: "Skylanders Giants".into(),
            });
            life.current_eboot = Some("EBOOT.BIN".into());
        }
        state.launcher_status.lock().expect("status").frozen = true;
        let mut events = state.events.subscribe();
        crate::state::spawn_crash_watchdog(
            state.rpcs3.clone(),
            state.portal.clone(),
            state.events.clone(),
            state.launcher_status.clone(),
            state.driver_tx.clone(),
            Default::default(),
            state.rpcs3_folder(),
            Duration::from_millis(10),
        );

        let first = next_job(&mut jobs).await;
        assert_launch_refused(&state, &mut jobs, "a restart is queued").await;
        assert_eq!(told_starting(&state).await.as_deref(), Some("BLUS30968"));
        assert_eq!(quit(&state, true).await, StatusCode::CONFLICT);
        answer(first, Err(anyhow::anyhow!("no")));
        // The supervisor hasn't run since: it is between two tries.
        assert_launch_refused(&state, &mut jobs, "between two tries").await;

        for _ in 0..2 {
            let job = next_job(&mut jobs).await;
            answer(job, Err(anyhow::anyhow!("no")));
        }
        tokio::time::timeout(Duration::from_secs(10), async {
            while !matches!(events.recv().await, Ok(Event::GameCrashed { .. })) {}
        })
        .await
        .expect("the supervisor never gave up");

        // Given up: RETURN TO GAMES is answered as done, the next launch queued.
        assert_eq!(quit(&state, false).await, StatusCode::ACCEPTED);
        let after = state.clone();
        let launch = tokio::spawn(async move { launch_giants(&after).await });
        tokio::select! {
            job = next_job(&mut jobs) => answer(job, Ok(())),
            status = launch => panic!("refused after the give-up: {status:?}"),
        }
    }

    /// The recovery lets go once the game is back, not after the reveal.
    #[tokio::test]
    async fn a_restart_that_succeeds_gives_the_boot_up() {
        let state = app_state().await;
        let (driver_tx, mut jobs) = mpsc::channel(4);
        {
            let mut life = state.rpcs3.lock().await;
            life.current = Some(skylander_core::GameLaunched {
                serial: GameSerial::new("BLUS30968"),
                display_name: "Skylanders Giants".into(),
            });
            life.current_eboot = Some("EBOOT.BIN".into());
        }
        state.launcher_status.lock().expect("status").frozen = true;
        crate::state::spawn_crash_watchdog(
            state.rpcs3.clone(),
            state.portal.clone(),
            state.events.clone(),
            state.launcher_status.clone(),
            driver_tx,
            Default::default(),
            state.rpcs3_folder(),
            Duration::from_millis(10),
        );

        let job = next_job(&mut jobs).await;
        let slot = state.rpcs3.lock().await.boot.clone();
        assert_eq!(slot.held_by(), Some(Booter::Recovery));
        answer(job, Ok(()));
        tokio::time::timeout(Duration::from_secs(10), async {
            while slot.held_by().is_some() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the recovery kept the boot");
    }

    /// A phone that locks mid-boot drops its request; the boot it queued goes
    /// on, and is still the only one.
    #[tokio::test]
    async fn a_boot_is_owned_until_the_worker_is_done_with_it() {
        let mut state = app_state().await;
        with_giants(&mut state);
        let (driver_tx, mut jobs) = mpsc::channel(4);
        Arc::get_mut(&mut state).expect("sole owner").driver_tx = driver_tx;

        let first = state.clone();
        let launch = tokio::spawn(async move { launch_giants(&first).await });
        let job = next_job(&mut jobs).await;
        assert_launch_refused(&state, &mut jobs, "another phone").await;
        // Nothing is running yet, and no toast is owed for saying quit.
        assert_eq!(quit(&state, true).await, StatusCode::ACCEPTED);
        launch.abort();
        assert!(launch.await.unwrap_err().is_cancelled());
        assert_launch_refused(&state, &mut jobs, "after the hang-up").await;

        drop(job);
        assert_eq!(state.rpcs3.lock().await.boot.held_by(), None);
    }

    /// Runs the runtime until `done`. Under a paused clock a timeout never
    /// fires while the loop keeps the runtime busy, so the cap is wall time.
    async fn settle(mut done: impl FnMut() -> bool) {
        let started = std::time::Instant::now();
        while !done() {
            assert!(started.elapsed() < STALL, "condition never held");
            tokio::task::yield_now().await;
        }
    }

    /// Nothing the request started is still running: each holds the state.
    async fn request_work_done(state: &Arc<AppState>) {
        settle(|| Arc::strong_count(state) == 1).await;
    }

    fn loading_game(state: &AppState) -> Option<String> {
        state
            .launcher_status
            .lock()
            .expect("status")
            .loading_game
            .clone()
    }

    /// A phone that locks or loses Wi-Fi mid-boot drops its request. The boot
    /// goes on, so LOADING does too, and ends as the boot does.
    #[tokio::test]
    async fn a_request_dropped_mid_boot_leaves_loading_up() {
        for boots in [true, false] {
            let mut state = app_state().await;
            with_giants(&mut state);
            let (driver_tx, mut jobs) = mpsc::channel(4);
            Arc::get_mut(&mut state).expect("sole owner").driver_tx = driver_tx;
            let mut events = state.events.subscribe();

            let asking = state.clone();
            let launch = tokio::spawn(async move { launch_giants(&asking).await });
            let job = next_job(&mut jobs).await;
            tokio::time::pause();
            launch.abort();
            assert!(launch.await.expect_err("aborted").is_cancelled());

            assert_eq!(loading_game(&state).as_deref(), Some("Skylanders Giants"));
            assert!(events.try_recv().is_err(), "a phone was told something");
            // A second kid, during the boot nobody is waiting for.
            assert_eq!(told_starting(&state).await.as_deref(), Some("BLUS30968"));
            assert_eq!(
                state.rpcs3.lock().await.boot.held_by(),
                Some(Booter::Launch)
            );

            let result = match boots {
                true => Ok(()),
                false => Err(anyhow::anyhow!("no")),
            };
            answer(job, result);
            request_work_done(&state).await;
            assert_eq!(loading_game(&state).is_some(), boots, "boots: {boots}");
            assert_eq!(state.rpcs3.lock().await.boot.held_by(), None);
            // The next round opens a database, which a paused clock times out.
            tokio::time::resume();
        }
    }

    /// The same through a real socket: it is the server's own hang-up handling
    /// that drops the handler. The request is unsigned, which only a dev build
    /// takes.
    #[cfg(feature = "dev-tools")]
    #[tokio::test]
    async fn a_phone_that_hangs_up_mid_boot_leaves_loading_up() {
        use tokio::io::AsyncWriteExt;

        /// Says when the request it rode on is dropped.
        struct Gone(Arc<std::sync::atomic::AtomicBool>);
        impl Drop for Gone {
            fn drop(&mut self) {
                self.0.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }

        let mut state = app_state().await;
        with_giants(&mut state);
        let (driver_tx, mut jobs) = mpsc::channel(4);
        Arc::get_mut(&mut state).expect("sole owner").driver_tx = driver_tx;
        let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = dropped.clone();
        let app = router(state.clone(), Default::default()).layer(axum::middleware::from_fn(
            move |req, next: axum::middleware::Next| {
                let gone = Gone(flag.clone());
                async move {
                    let _gone = gone;
                    next.run(req).await
                }
            },
        ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move { axum::serve(listener, app).await });

        let body = r#"{"serial":"BLUS30968"}"#;
        let request = format!(
            "POST /api/launch HTTP/1.1\r\nHost: tv\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let mut phone = tokio::net::TcpStream::connect(addr).await.expect("connect");
        phone.write_all(request.as_bytes()).await.expect("send");
        let _job = next_job(&mut jobs).await;
        drop(phone);
        settle(|| dropped.load(std::sync::atomic::Ordering::SeqCst)).await;

        assert_eq!(loading_game(&state).as_deref(), Some("Skylanders Giants"));
    }

    /// Dropped before anything was claimed, a request leaves nothing behind.
    #[tokio::test]
    async fn a_request_dropped_before_its_claim_does_nothing() {
        let mut state = app_state().await;
        with_giants(&mut state);
        let (driver_tx, mut jobs) = mpsc::channel(4);
        Arc::get_mut(&mut state).expect("sole owner").driver_tx = driver_tx;
        tokio::time::pause();

        let lifecycle = state.rpcs3.clone();
        let held = lifecycle.lock().await;
        let asking = state.clone();
        let launch = tokio::spawn(async move { launch_giants(&asking).await });
        // Up to the lock it can't have.
        tokio::task::yield_now().await;
        launch.abort();
        assert!(launch.await.expect_err("aborted").is_cancelled());
        drop(held);
        request_work_done(&state).await;

        // The clock runs only when nothing else can, so this is every chance.
        let queued = tokio::time::timeout(Duration::from_secs(60), jobs.recv()).await;
        assert!(queued.is_err(), "a boot was queued");
        assert_eq!(state.rpcs3.lock().await.boot.held_by(), None);
        assert_eq!(loading_game(&state), None);

        playing_giants(&state).await;
        let held = lifecycle.lock().await;
        let asking = state.clone();
        let quit = tokio::spawn(async move { menu_quit(&asking, false).await });
        tokio::task::yield_now().await;
        quit.abort();
        assert!(quit.await.expect_err("aborted").is_cancelled());
        drop(held);
        tokio::time::advance(Duration::from_secs(60)).await;
        request_work_done(&state).await;
        assert!(
            state.rpcs3.lock().await.current.is_some(),
            "quit all the same"
        );
        assert!(!state.launcher_status.lock().expect("status").cover_active);
    }

    /// The menu's quit, `switch` for SWITCH GAMES.
    async fn menu_quit(state: &Arc<AppState>, switch: bool) -> StatusCode {
        let query = Query(QuitQuery {
            force: false,
            switch,
        });
        quit_game(State(state.clone()), query, Signed(Default::default()))
            .await
            .status()
    }

    /// Dropped inside the quit's wait for the cover: the quit finishes.
    #[tokio::test]
    async fn a_request_dropped_mid_quit_still_ends_the_game() {
        for switch in [false, true] {
            let state = app_state().await;
            playing_giants(&state).await;
            state.rpcs3.lock().await.process = Some(skylander_rpcs3_control::RpcsProcess::mock());
            let mut events = state.events.subscribe();
            tokio::time::pause();

            let asking = state.clone();
            let quit = tokio::spawn(async move { menu_quit(&asking, switch).await });
            settle(|| {
                let st = state.launcher_status.lock().expect("status");
                st.cover_active || st.switching
            })
            .await;
            tokio::time::advance(Duration::from_millis(500)).await;
            quit.abort();
            assert!(quit.await.expect_err("aborted").is_cancelled());
            tokio::time::advance(Duration::from_secs(2)).await;
            request_work_done(&state).await;

            let life = state.rpcs3.lock().await;
            assert!(life.current.is_none(), "switch: {switch}: still running");
            assert!(life.process.is_none());
            assert_eq!(life.boot.held_by(), None);
            drop(life);
            {
                let st = state.launcher_status.lock().expect("status");
                assert!(!st.cover_active && !st.rpcs3_running);
                assert!(st.current_game.is_none());
                assert_eq!(st.switching, switch);
            }
            let mut said = Vec::new();
            while let Ok(evt) = events.try_recv() {
                said.push(evt);
            }
            assert_eq!(phone_game(&said), Some(None), "{said:?}");
            tokio::time::resume();
        }
    }

    /// The game a refused launch is told is starting.
    async fn told_starting(state: &Arc<AppState>) -> Option<String> {
        let body = Signed(r#"{"serial":"BLUS30968"}"#.into());
        let response = launch_game(State(state.clone()), body).await;
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .expect("body");
        serde_json::from_slice::<GameLaunched>(&body)
            .ok()
            .map(|g| g.serial.as_str().to_string())
    }

    #[tokio::test]
    async fn a_launch_refused_for_a_game_on_its_way_up_names_it() {
        let mut state = app_state().await;
        let inner = Arc::get_mut(&mut state).expect("sole owner");
        let both = [
            ("BLUS30968", "Skylanders Giants"),
            ("BLUS31076", "Skylanders Swap Force"),
        ]
        .map(|(serial, name)| InstalledGame {
            serial: GameSerial::new(serial),
            display_name: name.into(),
        });
        inner.games = Arc::new(GameShelf::new(both.to_vec(), Default::default()));
        let (driver_tx, mut jobs) = mpsc::channel(4);
        inner.driver_tx = driver_tx;

        let first = state.clone();
        let _launch = tokio::spawn(async move {
            let body = Signed(r#"{"serial":"BLUS31076"}"#.into());
            launch_game(State(first), body).await
        });
        let _job = next_job(&mut jobs).await;
        assert_eq!(told_starting(&state).await.as_deref(), Some("BLUS31076"));

        // Up, before this phone heard.
        state.rpcs3.lock().await.current = Some(giants());
        assert_eq!(told_starting(&state).await.as_deref(), Some("BLUS30968"));
    }

    /// The boot goes on without the phone that asked for it. If it then fails,
    /// the worker tells the phones: a second word from the launch could come
    /// after another phone's launch and take that one's glow off.
    #[tokio::test]
    async fn a_phone_that_leaves_mid_boot_does_not_say_the_game_is_over() {
        let mut state = app_state().await;
        with_giants(&mut state);
        let (driver_tx, mut jobs) = mpsc::channel(4);
        Arc::get_mut(&mut state).expect("sole owner").driver_tx = driver_tx;
        let mut events = state.events.subscribe();

        let asking = state.clone();
        let launch = tokio::spawn(async move { launch_giants(&asking).await });
        let job = next_job(&mut jobs).await;
        launch.abort();
        assert!(launch.await.expect_err("aborted").is_cancelled());
        assert!(events.try_recv().is_err());

        answer(job, Err(anyhow::anyhow!("never playable")));
        request_work_done(&state).await;
        assert_eq!(loading_game(&state), None);
        assert!(events.try_recv().is_err(), "the launch said it too");
    }

    /// Claimed but not queued, the driver being busy: past the claim the phone
    /// gets its boot all the same.
    #[tokio::test]
    async fn a_request_dropped_while_its_boot_waits_for_the_queue_still_boots() {
        let mut state = app_state().await;
        with_giants(&mut state);
        let (driver_tx, mut jobs) = mpsc::channel(1);
        let busy = crate::state::DriverJob::ClearSlot {
            slot: SlotIndex::from_display(1).expect("slot"),
        };
        driver_tx.try_send(busy).expect("room for one");
        Arc::get_mut(&mut state).expect("sole owner").driver_tx = driver_tx;

        let asking = state.clone();
        let launch = tokio::spawn(async move { launch_giants(&asking).await });
        settle(|| loading_game(&state).is_some()).await;
        launch.abort();
        assert!(launch.await.expect_err("aborted").is_cancelled());
        assert_eq!(loading_game(&state).as_deref(), Some("Skylanders Giants"));

        next_job(&mut jobs).await;
        answer(next_job(&mut jobs).await, Ok(()));
        request_work_done(&state).await;
        assert_eq!(loading_game(&state).as_deref(), Some("Skylanders Giants"));
    }

    /// Another phone may be showing this game as starting.
    #[tokio::test]
    async fn a_launch_that_fails_before_its_boot_is_queued_tells_the_phones() {
        let mut state = app_state().await;
        with_giants(&mut state);
        // Lists the game, and finds no boot file. The firmware is there, or the
        // launch is refused before it claims the boot.
        let dir = tempfile::tempdir().expect("tempdir");
        list_giants(dir.path(), &dir.path().join("nowhere"));
        for file in [crate::firmware::BOOT_FILE, crate::firmware::VERSION_FILE] {
            let file = dir.path().join("dev_flash").join(file);
            std::fs::create_dir_all(file.parent().expect("parent")).expect("folder");
            std::fs::write(file, "release:04.8900:\n").expect("file");
        }
        let inner = Arc::get_mut(&mut state).expect("sole owner");
        inner.driver_kind = crate::config::DriverKind::Ipc;
        inner.emulator_dir = dir.path().to_path_buf();
        inner.config_dir = dir.path().to_path_buf();
        let mut events = state.events.subscribe();

        assert_eq!(launch_giants(&state).await, StatusCode::NOT_FOUND);

        // The launch's own look says the list changed, first.
        assert!(matches!(events.try_recv(), Ok(Event::GamesChanged { .. })));
        assert!(matches!(
            events.try_recv(),
            Ok(Event::GameChanged { current: None })
        ));
    }

    #[tokio::test]
    async fn a_game_launched_from_the_crash_screen_is_on_the_tv() {
        let mut state = app_state().await;
        with_giants(&mut state);
        on_a_mock_worker(&mut state);
        show_crash(&state);

        assert_eq!(launch_giants(&state).await, StatusCode::ACCEPTED);

        let st = state.launcher_status.lock().expect("status");
        assert!(matches!(st.screen, LauncherScreen::Main), "{:?}", st.screen);
        assert_eq!(st.current_game.as_deref(), Some("Skylanders Giants"));
        assert!(st.game_trouble.is_none());
    }

    /// Demo has no game that changes the TV's display mode, so a mode saved from
    /// a real one isn't set and the desktop's isn't saved over it. Read from the
    /// log: only Windows has a mode to change.
    #[test]
    fn a_demo_launch_leaves_the_display_mode_alone() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let ((), log) = crate::test_log::logged(|| {
            rt.block_on(async {
                let mut state = app_state().await;
                with_giants(&mut state);
                on_a_mock_worker(&mut state);
                let mode = crate::display_mode::DisplayMode {
                    width: 1280,
                    height: 720,
                    refresh_hz: 60,
                };
                let saved = state.profiles.save_display_mode("BLUS30968", mode).await;
                saved.expect("saved");

                assert_eq!(launch_giants(&state).await, StatusCode::ACCEPTED);
                // After the worker's own first read of the portal. The capture
                // would come 0.7 s after a launch that has a figure on.
                state.portal.lock().await[0] = loaded();
                tokio::time::sleep(Duration::from_secs(1)).await;
            })
        });

        assert!(log.contains("booting game"), "nothing captured: {log}");
        for touched in ["display_mode::", "display mode", "EnumDisplaySettings"] {
            assert!(!log.contains(touched), "{touched}: {log}");
        }
    }

    /// The TV is left on `Main` with nothing loading or covering it, which is
    /// the QR card.
    #[tokio::test]
    async fn a_launch_that_fails_from_the_crash_screen_leaves_the_tv_its_qr() {
        let mut state = app_state().await;
        with_giants(&mut state);
        let (driver_tx, mut jobs) = mpsc::channel(1);
        Arc::get_mut(&mut state).expect("sole owner").driver_tx = driver_tx;
        let worker = tokio::spawn(async move {
            let Some(crate::state::DriverJob::BootDirect { done, .. }) = jobs.recv().await else {
                panic!("no boot job");
            };
            let _ = done.send(Err(anyhow::anyhow!("never playable")));
        });
        show_crash(&state);

        assert_eq!(
            launch_giants(&state).await,
            StatusCode::INTERNAL_SERVER_ERROR
        );
        worker.await.expect("worker");

        let st = state.launcher_status.lock().expect("status");
        assert!(matches!(st.screen, LauncherScreen::Main), "{:?}", st.screen);
        assert_eq!(st.loading_game, None);
        assert_eq!(st.current_game, None);
        assert!(!st.switching && !st.cover_active);
        assert!(st.game_trouble.is_none());
    }

    #[tokio::test]
    async fn a_figure_that_finishes_loading_after_the_snapshot_reaches_the_phone() {
        let state = app_state().await;
        state.portal.lock().await[0] = loading();
        let server = state.clone();
        let mut phone = Phone::connect(&state, move |sent| {
            if matches!(sent, Event::PortalSnapshot { .. }) {
                change_slot(&server, loaded());
            }
        });

        let mut all = phone.handshake().await.to_vec();
        assert_eq!(phone_slot_0(&all), Some(loading()));
        all.extend(phone.until_sentinel(&state).await);
        assert_eq!(phone_slot_0(&all), Some(loaded()));
    }

    /// The other side of subscribing early: the phone gets changes its
    /// snapshot already holds, the older one included.
    #[tokio::test]
    async fn changes_the_snapshot_already_holds_leave_the_phone_on_the_latest() {
        let state = app_state().await;
        let server = state.clone();
        let mut phone = Phone::connect(&state, move |sent| {
            if matches!(sent, Event::Welcome { .. }) {
                change_slot(&server, loading());
                change_slot(&server, loaded());
            }
        });

        let mut all = phone.handshake().await.to_vec();
        assert_eq!(phone_slot_0(&all), Some(loaded()));
        all.extend(phone.until_sentinel(&state).await);
        assert_eq!(phone_slot_0(&all), Some(loaded()));
    }

    #[tokio::test]
    async fn welcome_snapshot_profile_go_first_whatever_is_queued() {
        let state = app_state().await;
        let server = state.clone();
        let mut phone = Phone::connect(&state, move |sent| {
            if matches!(sent, Event::Welcome { .. }) {
                change_slot(&server, loaded());
            }
        });

        let first = phone.handshake().await;
        assert!(
            matches!(
                first,
                [
                    Event::Welcome { .. },
                    Event::PortalSnapshot { .. },
                    Event::ProfileChanged { profile: None, .. },
                ]
            ),
            "{first:?}"
        );
    }

    /// The session can be evicted from the moment it is in the registry, so
    /// the socket has to be listening by then. With the registry held, the
    /// handshake stops at its first touch of it, on both ways in; this runtime
    /// is single-threaded, so once the client is counted it is parked there.
    #[tokio::test]
    async fn the_socket_listens_before_its_session_exists() {
        for (token, profile) in [
            (None, None),
            (None, Some("some-profile")),
            (Some("some-token"), None),
        ] {
            let state = app_state().await;
            let held = state.sessions.hold().await;
            let mut phone = Phone::come_back(&state, token, profile);
            wait_until(|| async {
                state
                    .connected_clients
                    .load(std::sync::atomic::Ordering::Relaxed)
                    == 1
            })
            .await;
            assert_eq!(state.events.receiver_count(), 1, "{token:?} {profile:?}");
            drop(held);
            phone.handshake().await;
        }
    }

    /// A real eviction of a phone that has registered and not yet been sent
    /// anything. Holding `launcher_status` stops every handshake inside
    /// `publish_session_snapshot`, just past registration.
    #[tokio::test(flavor = "multi_thread", worker_threads = 6)]
    async fn a_phone_evicted_while_it_connects_is_told() {
        let state = app_state().await;
        let (locked_tx, locked_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let status = state.launcher_status.clone();
        let holder = std::thread::spawn(move || {
            let _held = status.lock().expect("status");
            locked_tx.send(()).expect("test alive");
            // An Err is the test dropping the sender as it fails.
            let _ = release_rx.recv();
        });
        locked_rx.recv().expect("lock taken");
        let mut broadcasts = state.events.subscribe();
        let registered = |n: usize| {
            let sessions = state.sessions.clone();
            move || {
                let sessions = sessions.clone();
                async move { sessions.all_ids().await.len() == n }
            }
        };

        let mut evicted = Phone::connect(&state, |_| {});
        wait_until(registered(1)).await;
        let _second = Phone::connect(&state, |_| {});
        wait_until(registered(2)).await;
        let _third = Phone::connect(&state, |_| {});
        let target = tokio::time::timeout(STALL, broadcasts.recv())
            .await
            .expect("no eviction")
            .expect("broadcast open");
        let Event::TakenOver {
            session_id: target, ..
        } = target
        else {
            panic!("expected TakenOver, got {target:?}");
        };
        drop(broadcasts);
        release_tx.send(()).expect("holder alive");
        holder.join().expect("holder");

        let [welcome, ..] = evicted.handshake().await;
        let Event::Welcome { session_id, .. } = welcome else {
            panic!("expected Welcome, got {welcome:?}");
        };
        assert_eq!(session_id, target, "the first phone is the one evicted");
        let rest = evicted.until_sentinel(&state).await;
        assert!(
            rest.iter()
                .any(|e| matches!(e, Event::TakenOver { session_id: s, .. } if *s == session_id)),
            "{rest:?}"
        );
    }

    /// A phone on a seat: what it would keep to come back with.
    struct Seat {
        phone: Phone,
        sid: u64,
        token: String,
        profile: Option<String>,
    }

    async fn seat(state: &Arc<AppState>, name: Option<&str>) -> Seat {
        let mut phone = Phone::connect(state, |_| {});
        let (sid, token) = welcome(&phone.handshake().await);
        let mut profile = None;
        if let Some(name) = name {
            let pid = state
                .profiles
                .create(name, "1234", "#ff0000")
                .await
                .expect("profile");
            state
                .sessions
                .set_profile(SessionId(sid), Some(pid.clone()))
                .await;
            profile = Some(pid);
        }
        Seat {
            phone,
            sid,
            token,
            profile,
        }
    }

    fn welcome(events: &[Event]) -> (u64, String) {
        last(events, |e| match e {
            Event::Welcome {
                session_id, token, ..
            } => Some((*session_id, token.clone())),
            _ => None,
        })
        .expect("a Welcome")
    }

    fn profile_in(events: &[Event]) -> Option<String> {
        last(events, |e| match e {
            Event::ProfileChanged { profile, .. } => Some(profile.as_ref().map(|p| p.id.clone())),
            _ => None,
        })
        .flatten()
    }

    async fn seated(state: &AppState) -> Vec<u64> {
        let mut ids: Vec<u64> = state.sessions.all_ids().await.iter().map(|s| s.0).collect();
        ids.sort_unstable();
        ids
    }

    async fn is_ghost(state: &AppState, sid: u64) -> bool {
        state
            .sessions
            .get(SessionId(sid))
            .await
            .expect("session")
            .is_ghost()
    }

    async fn ended(task: &mut tokio::task::JoinHandle<()>) {
        tokio::time::timeout(STALL, task)
            .await
            .expect("socket left open")
            .expect("handler panicked");
    }

    fn told_taken_over(events: &[Event]) -> bool {
        events.iter().any(|e| matches!(e, Event::TakenOver { .. }))
    }

    /// Two kids on both seats; one phone goes quiet without closing and comes
    /// back. It gets its own seat, and the other kid hears nothing.
    #[tokio::test]
    async fn a_silent_phone_that_comes_back_takes_its_own_seat() {
        // Both ways a socket is silent: never read, and stuck mid-send.
        for stuck in [false, true] {
            let state = app_state().await;
            let gone = seat(&state, Some("Ash")).await;
            let mut other = seat(&state, Some("Sam")).await;
            wait_until(|| async { state.events.receiver_count() == 2 }).await;
            if stuck {
                gone.phone.stall(&state).await;
            }
            let mut old = gone.phone;

            let mut back = Phone::come_back(&state, Some(&gone.token), gone.profile.as_deref());
            let mut all = back.handshake().await.to_vec();

            assert_eq!(welcome(&all), (gone.sid, gone.token.clone()), "{stuck}");
            assert_eq!(profile_in(&all), gone.profile, "no PIN to ask for");
            assert_eq!(seated(&state).await, [gone.sid, other.sid]);
            ended(&mut old.task).await;
            // The old socket's end is none of the session's business now.
            assert!(!is_ghost(&state, gone.sid).await, "{stuck}");
            assert_eq!(seated(&state).await, [gone.sid, other.sid]);
            all.extend(back.until_sentinel(&state).await);
            assert!(!told_taken_over(&all), "{all:?}");
            assert!(!told_taken_over(&other.phone.until_sentinel(&state).await));
        }
    }

    /// A kid still at the profile picker holds a seat too, and gets that one
    /// back rather than the sibling's.
    #[tokio::test]
    async fn a_silent_phone_with_no_profile_takes_its_own_seat() {
        let state = app_state().await;
        let mut other = seat(&state, Some("Sam")).await;
        let mut gone = seat(&state, None).await;

        let mut back = Phone::come_back(&state, Some(&gone.token), None);
        let all = back.handshake().await;

        assert_eq!(welcome(&all).0, gone.sid);
        ended(&mut gone.phone.task).await;
        // A session with no profile is dropped when its socket ends; not this one.
        assert_eq!(seated(&state).await, [other.sid, gone.sid]);
        assert!(!told_taken_over(&other.phone.until_sentinel(&state).await));
    }

    /// Profile ids are on a public list, so one alone is no claim on a seat
    /// somebody is using: the sibling gets what a new phone gets.
    #[tokio::test]
    async fn without_its_token_a_live_session_is_not_to_be_had() {
        for guess in [None, Some(""), Some("0123456789abcdef0123456789abcdef")] {
            let state = app_state().await;
            let kid = seat(&state, Some("Ash")).await;
            let other = seat(&state, Some("Sam")).await;

            let mut third = Phone::come_back(&state, guess, kid.profile.as_deref());
            let all = third.handshake().await;

            let (sid, token) = welcome(&all);
            assert!(sid != kid.sid && sid != other.sid, "{guess:?}");
            assert_ne!(token, kid.token);
            assert_eq!(profile_in(&all), None, "{guess:?}");
            // The third phone's eviction of the oldest, as ever.
            assert_eq!(seated(&state).await, [other.sid, sid], "{guess:?}");
        }
    }

    #[tokio::test]
    async fn every_session_has_a_token_of_its_own() {
        let state = app_state().await;
        let a = seat(&state, None).await;
        let b = seat(&state, None).await;
        assert_eq!(a.token.len(), 32);
        assert_ne!(a.token, b.token);
    }

    /// The same phone in two tabs, or a copied token: the newest socket has the
    /// seat, and the other is told so in a way its page won't retry.
    #[tokio::test]
    async fn a_healthy_socket_that_loses_its_session_is_told_and_closed() {
        let state = app_state().await;
        let mut first = seat(&state, Some("Ash")).await;
        let other = seat(&state, Some("Sam")).await;
        wait_until(|| async { state.events.receiver_count() == 2 }).await;

        let mut second = Phone::come_back(&state, Some(&first.token), None);
        second.handshake().await;
        ended(&mut first.phone.task).await;

        let mut said = Vec::new();
        while let Some(evt) = first.phone.from_server.recv().await {
            said.push(evt);
        }
        assert!(
            said.iter().any(|e| matches!(
                e,
                Event::TakenOver { session_id, cooldown_remaining_secs: 0, .. }
                    if *session_id == first.sid
            )),
            "{said:?}"
        );
        assert_eq!(
            first.phone.link.lock().expect("link").closed_with,
            Some(crate::profiles::CLOSE_REPLACED)
        );
        assert_eq!(seated(&state).await, [first.sid, other.sid]);
        assert!(!told_taken_over(&second.until_sentinel(&state).await));
    }

    /// Evicted is not replaced: the token went with the session, so that phone
    /// comes back through KICK BACK IN, cooldown and all.
    #[tokio::test]
    async fn an_evicted_phones_token_gets_it_nothing() {
        let state = app_state().await;
        let first = seat(&state, Some("Ash")).await;
        let second = seat(&state, Some("Sam")).await;
        let third = seat(&state, None).await;
        assert_eq!(seated(&state).await, [second.sid, third.sid]);

        let mut back = Phone::come_back(&state, Some(&first.token), first.profile.as_deref());
        assert!(matches!(back.next().await, Event::Error { .. }), "cooldown");
        assert_eq!(seated(&state).await, [second.sid, third.sid]);

        state.sessions.clear_forced_evict_cooldown().await;
        let mut back = Phone::come_back(&state, Some(&first.token), first.profile.as_deref());
        let all = back.handshake().await;
        assert!(welcome(&all).0 > third.sid);
        assert_eq!(profile_in(&all), None);
    }

    /// The everyday drop: the server saw the socket go, so the session waited as
    /// a ghost. It is live again after, or the ghost sweep would clear its figures
    /// mid-game; the phone hears what it missed, and isn't offered back figures
    /// that never left the portal.
    #[tokio::test]
    async fn a_ghost_comes_back_live_with_what_it_missed() {
        for by_token in [true, false] {
            let state = app_state().await;
            let kid = seat(&state, Some("Ash")).await;
            let profile = kid.profile.expect("profile");
            let mut placed: [SlotState; SLOT_COUNT] = std::array::from_fn(|_| SlotState::Empty);
            placed[0] = SlotState::Loaded {
                figure_id: None,
                display_name: "Eruptor".into(),
                placed_by: Some(profile.clone()),
            };
            state
                .profiles
                .save_portal_layout(&profile, &serde_json::to_string(&placed).expect("json"))
                .await
                .expect("layout");
            let mut old = kid.phone;
            drop(std::mem::replace(
                &mut old._to_server,
                mpsc::unbounded_channel().0,
            ));
            ended(&mut old.task).await;
            assert!(is_ghost(&state, kid.sid).await);
            let missed = Event::Error {
                message: "missed".into(),
            };
            state
                .sessions
                .push_replay_for_profile(&profile, &missed)
                .await;

            let token = by_token.then_some(kid.token.as_str());
            let mut back = Phone::come_back(&state, token, Some(&profile));
            assert_eq!(welcome(&back.handshake().await).0, kid.sid);
            let rest = back.until_sentinel(&state).await;

            assert!(!is_ghost(&state, kid.sid).await, "by token: {by_token}");
            assert!(
                rest.iter()
                    .any(|e| matches!(e, Event::Error { message } if message == "missed")),
                "by token: {by_token}: {rest:?}"
            );
            assert!(
                !rest.iter().any(|e| matches!(e, Event::ResumePrompt { .. })),
                "by token: {by_token}: {rest:?}"
            );
        }
    }

    /// The clock of a heartbeat test: paused, and read from the moment the
    /// phone's socket settled. It stands [`Clock::LATE`] past each whole
    /// second, since a timer rounded up to the next millisecond would
    /// otherwise wait out a whole step. Under 5 ms, past which `Delay` moves
    /// the ticks after a late one.
    struct Clock(tokio::time::Instant);

    impl Clock {
        const LATE: Duration = Duration::from_millis(3);

        async fn start() -> Self {
            let clock = Self(tokio::time::Instant::now());
            tokio::time::advance(Self::LATE).await;
            clock
        }

        /// Runs the clock on to `secs` after the start a second at a time, so
        /// each tick fires when it is due and every task has its turn.
        async fn at(&self, secs: u64) {
            let due = self.0 + Duration::from_secs(secs) + Self::LATE;
            loop {
                for _ in 0..32 {
                    tokio::task::yield_now().await;
                }
                let left = due.saturating_duration_since(tokio::time::Instant::now());
                if left.is_zero() {
                    break;
                }
                tokio::time::advance(left.min(Duration::from_secs(1))).await;
            }
        }
    }

    /// A phone with `profile` unlocked (the database is made before the clock
    /// stops) on a socket that says nothing unless the test does.
    async fn quiet_seat(state: &Arc<AppState>, profile: bool) -> (Seat, Clock) {
        let pid = match profile {
            true => Some(
                state
                    .profiles
                    .create("Ash", "1234", "#ff0000")
                    .await
                    .expect("profile"),
            ),
            false => None,
        };
        tokio::time::pause();
        let mut kid = seat(state, None).await;
        state
            .sessions
            .set_profile(SessionId(kid.sid), pid.clone())
            .await;
        kid.profile = pid;
        wait_until(|| async { state.events.receiver_count() > 0 }).await;
        let clock = Clock::start().await;
        (kid, clock)
    }

    fn pings(phone: &Phone) -> u32 {
        phone.link.lock().expect("link").pings
    }

    fn pong(phone: &Phone) {
        phone
            ._to_server
            .send(Message::Pong(Vec::new()))
            .expect("socket open");
    }

    /// The numbers, held as the phone lives them.
    #[test]
    fn a_quiet_phone_is_given_half_a_minute() {
        assert_eq!(PING_INTERVAL, Duration::from_secs(10));
        assert_eq!(MAX_UNANSWERED_PINGS, 3);
    }

    /// Three pings go unanswered, each with its whole interval, and then the
    /// socket is closed like any other: ghost if it holds a profile, gone if
    /// not.
    #[tokio::test]
    async fn a_socket_that_answers_nothing_is_ghosted_after_three_pings() {
        for profile in [true, false] {
            for stuck in [false, true] {
                let state = app_state().await;
                let (mut kid, clock) = quiet_seat(&state, profile).await;
                if stuck {
                    // Mid-send, so no ping can even leave.
                    kid.phone.stall(&state).await;
                }

                clock.at(39).await;
                assert_eq!(pings(&kid.phone), if stuck { 0 } else { 3 });
                assert!(!kid.phone.task.is_finished(), "gone early: {stuck}");
                assert!(!is_ghost(&state, kid.sid).await);

                clock.at(41).await;
                ended(&mut kid.phone.task).await;
                assert_eq!(state.events.receiver_count(), 0);
                if profile {
                    assert_eq!(seated(&state).await, [kid.sid]);
                    assert!(is_ghost(&state, kid.sid).await, "stuck: {stuck}");
                } else {
                    assert!(seated(&state).await.is_empty(), "stuck: {stuck}");
                }
                // The next round's database.
                tokio::time::resume();
            }
        }
    }

    /// Pings are protocol frames: a phone sees no event, however long it
    /// listens.
    #[tokio::test]
    async fn a_ping_is_not_an_event() {
        let state = app_state().await;
        let (mut kid, clock) = quiet_seat(&state, false).await;
        while kid.phone.from_server.try_recv().is_ok() {}
        for round in 1..=5 {
            clock.at(round * 10).await;
            assert_eq!(pings(&kid.phone), round as u32);
            pong(&kid.phone);
        }
        assert!(kid.phone.from_server.try_recv().is_err());
    }

    /// Weak Wi-Fi, or a browser slow to wake: two pings lost and the third
    /// answered just before the next, over and over, keeps the seat.
    #[tokio::test]
    async fn an_answer_late_but_in_time_keeps_the_seat() {
        let state = app_state().await;
        let (mut kid, clock) = quiet_seat(&state, true).await;
        for round in 0..4 {
            // Pings at +10, +20 and +30 of the round; the answer at +39.
            clock.at(round * 30 + 39).await;
            assert!(!kid.phone.task.is_finished(), "round {round}");
            assert!(!is_ghost(&state, kid.sid).await, "round {round}");
            pong(&kid.phone);
            clock.at(round * 30 + 39).await;
        }
        assert_eq!(pings(&kid.phone), 12);

        // And then no more.
        clock.at(3 * 30 + 39 + 41).await;
        ended(&mut kid.phone.task).await;
        assert!(is_ghost(&state, kid.sid).await);
    }

    /// The TV's computer slept, or its runtime stalled: the missed ticks don't
    /// come all at once, so the phone still gets its three pings.
    #[tokio::test]
    async fn a_stalled_server_does_not_drop_a_phone_it_never_asked() {
        let state = app_state().await;
        let (kid, clock) = quiet_seat(&state, true).await;
        tokio::time::advance(Duration::from_secs(120)).await;
        clock.at(121).await;
        assert_eq!(pings(&kid.phone), 1);
        assert!(!kid.phone.task.is_finished());
        pong(&kid.phone);
        clock.at(155).await;
        assert!(!is_ghost(&state, kid.sid).await);
    }

    /// The kid's phone died in a pocket and a third one joins: the quiet seat is
    /// already a ghost, so its figures leave the portal.
    #[tokio::test]
    async fn a_third_phone_clears_the_figures_of_one_that_went_quiet() {
        let mut state = app_state().await;
        let (driver_tx, mut jobs) = mpsc::channel(4);
        Arc::get_mut(&mut state).expect("sole owner").driver_tx = driver_tx;
        let (mut gone, clock) = quiet_seat(&state, true).await;
        state.portal.lock().await[0] = SlotState::Loaded {
            figure_id: None,
            display_name: "Eruptor".into(),
            placed_by: gone.profile.clone(),
        };
        clock.at(41).await;
        ended(&mut gone.phone.task).await;
        tokio::time::resume();

        let _sibling = seat(&state, None).await;
        let _third = seat(&state, None).await;

        assert!(!seated(&state).await.contains(&gone.sid));
        assert!(matches!(
            jobs.try_recv(),
            Ok(crate::state::DriverJob::ClearSlot { slot }) if slot.as_u8() == 0
        ));
    }

    /// A ghosted phone that wakes gets its seat, its profile and no PIN.
    #[tokio::test]
    async fn a_phone_ghosted_for_quiet_comes_back_to_its_seat() {
        let state = app_state().await;
        let (mut kid, clock) = quiet_seat(&state, true).await;
        clock.at(41).await;
        ended(&mut kid.phone.task).await;
        tokio::time::resume();

        let mut back = Phone::come_back(&state, Some(&kid.token), kid.profile.as_deref());
        let all = back.handshake().await;

        assert_eq!(welcome(&all), (kid.sid, kid.token.clone()));
        assert_eq!(profile_in(&all), kid.profile);
        assert!(!is_ghost(&state, kid.sid).await);
    }

    /// Over a real socket, where the pongs are the client library's own, as a
    /// browser's are: one that reads keeps its seat, one that stops reading
    /// (the phone that is gone) loses it.
    #[tokio::test]
    async fn a_real_client_that_reads_answers_and_one_that_does_not_is_dropped() {
        for reads in [true, false] {
            let state = app_state().await;
            let app = router(state.clone(), Default::default());
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind");
            let addr = listener.local_addr().expect("addr");
            tokio::spawn(async move { axum::serve(listener, app).await });
            let (mut client, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/ws"))
                .await
                .expect("connect");
            // Welcome, portal, profile.
            for _ in 0..3 {
                futures_util::StreamExt::next(&mut client)
                    .await
                    .expect("open")
                    .expect("frame");
            }
            wait_until(|| async { state.events.receiver_count() > 0 }).await;
            tokio::time::pause();

            let heard = Arc::new(std::sync::atomic::AtomicU32::new(0));
            let count = heard.clone();
            let _phone = if reads {
                tokio::spawn(async move {
                    while let Some(Ok(frame)) = futures_util::StreamExt::next(&mut client).await {
                        if frame.is_ping() {
                            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        }
                    }
                })
            } else {
                // Held open, never read.
                tokio::spawn(async move {
                    let _client = client;
                    std::future::pending::<()>().await
                })
            };

            // Kept busy so the clock moves only by hand, with turns enough
            // for the sockets to carry each ping and its answer.
            for _second in 0..90 {
                tokio::time::advance(Duration::from_secs(1)).await;
                for _ in 0..400 {
                    tokio::task::yield_now().await;
                }
            }

            let seats = state.sessions.all_ids().await.len();
            if reads {
                assert!(heard.load(std::sync::atomic::Ordering::SeqCst) >= 6);
                assert_eq!(seats, 1, "a phone that answers was dropped");
            } else {
                assert_eq!(seats, 0, "a phone that is gone kept its seat");
            }
            tokio::time::resume();
        }
    }

    /// The token also picks the phone's own ghost out of two on one profile.
    #[tokio::test]
    async fn a_token_takes_its_own_ghost_not_the_oldest_on_the_profile() {
        let state = app_state().await;
        let a = seat(&state, Some("Ash")).await;
        let mut b = seat(&state, None).await;
        state
            .sessions
            .set_profile(SessionId(b.sid), a.profile.clone())
            .await;
        for mut phone in [a.phone, b.phone] {
            let Phone {
                _to_server, task, ..
            } = &mut phone;
            drop(std::mem::replace(_to_server, mpsc::unbounded_channel().0));
            ended(task).await;
        }
        b.phone = Phone::come_back(&state, Some(&b.token), a.profile.as_deref());
        assert_eq!(welcome(&b.phone.handshake().await).0, b.sid);
        assert!(is_ghost(&state, a.sid).await);
    }

    /// A ghost adopted on the profile id alone may not be its owner's phone, so
    /// the owner's old token stops opening it.
    #[tokio::test]
    async fn a_ghost_adopted_by_profile_gets_a_new_token() {
        let state = app_state().await;
        let kid = seat(&state, Some("Ash")).await;
        let mut old = kid.phone;
        drop(std::mem::replace(
            &mut old._to_server,
            mpsc::unbounded_channel().0,
        ));
        ended(&mut old.task).await;

        let mut claimer = Phone::come_back(&state, None, kid.profile.as_deref());
        let (sid, token) = welcome(&claimer.handshake().await);
        assert_eq!(sid, kid.sid);
        assert_ne!(token, kid.token);

        let mut owner = Phone::come_back(&state, Some(&kid.token), kid.profile.as_deref());
        assert_ne!(welcome(&owner.handshake().await).0, sid);
        assert!(!claimer.task.is_finished());
    }
}

// A launch with no PS3 firmware is refused before the driver worker, which is
// the only thing that starts an emulator, is asked for anything.
#[cfg(all(test, feature = "dev-tools"))]
mod launch_firmware_tests {
    use super::list_giants;
    use crate::rpcs3_folder::GameShelf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::ws_handshake_tests::app_state;
    use super::*;
    use crate::config::DriverKind;

    const GIANTS: &str = "BLUS30968";

    struct Setup {
        dir: tempfile::TempDir,
        state: Arc<AppState>,
        /// Boots the stand-in worker was asked for.
        boots: Arc<AtomicUsize>,
    }

    /// A server with one game it could boot, under `driver`, its emulator
    /// folder empty.
    async fn setup(driver: DriverKind) -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("game");
        std::fs::create_dir_all(game.join("PS3_GAME/USRDIR")).unwrap();
        std::fs::write(game.join("PS3_GAME/USRDIR/EBOOT.BIN"), b"stub").unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let boots = Arc::new(AtomicUsize::new(0));
        let counted = boots.clone();
        tokio::spawn(async move {
            while let Some(job) = rx.recv().await {
                if let DriverJob::BootDirect { done, .. } = job {
                    counted.fetch_add(1, Ordering::SeqCst);
                    let _ = done.send(Ok(()));
                }
            }
        });

        let mut state = app_state().await;
        let s = Arc::get_mut(&mut state).expect("not shared yet");
        s.driver_kind = driver;
        s.driver_tx = tx;
        s.games = Arc::new(GameShelf::new(
            vec![InstalledGame {
                serial: GameSerial::new(GIANTS),
                display_name: "Skylanders Giants".into(),
            }],
            [(GIANTS.to_string(), game)].into(),
        ));
        s.config_dir = dir.path().to_path_buf();
        s.emulator_dir = dir.path().join("rpcs3");
        list_giants(dir.path(), &dir.path().join("game"));
        Setup { dir, state, boots }
    }

    async fn launch(state: &Arc<AppState>) -> (StatusCode, String) {
        let body = serde_json::json!({ "serial": GameSerial::new(GIANTS) }).to_string();
        let req = Request::post("/api/launch").body(Body::from(body)).unwrap();
        let resp = tokio::time::timeout(
            Duration::from_secs(5),
            router(state.clone(), Default::default()).oneshot(req),
        )
        .await
        .expect("the launch wasn't answered at once")
        .unwrap();
        let status = resp.status();
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn no_firmware_refuses_with_the_reason_and_boots_nothing() {
        for driver in [DriverKind::Ipc, DriverKind::Uia] {
            let t = setup(driver).await;
            let (status, body) = launch(&t.state).await;
            assert_eq!(status, StatusCode::CONFLICT, "{body}");
            let json: serde_json::Value = serde_json::from_str(&body).expect("JSON");
            assert_eq!(json["message"], firmware::MISSING_AT_LAUNCH);
            assert_eq!(t.boots.load(Ordering::SeqCst), 0);
            // Nothing was claimed or left on the TV.
            assert!(
                t.state
                    .launcher_status
                    .lock()
                    .unwrap()
                    .loading_game
                    .is_none()
            );
            assert!(
                t.state
                    .rpcs3
                    .lock()
                    .await
                    .boot
                    .claim(Booter::Launch)
                    .is_some()
            );
        }
    }

    /// The one shape the phone reads, holding no folder or file.
    fn reason(body: &str) -> String {
        let json: serde_json::Value = serde_json::from_str(body).expect("JSON");
        let message = json["message"].as_str().expect("a message").to_string();
        for named in ["/", "\\", "EBOOT", ".yml", ".exe"] {
            assert!(!message.contains(named), "{message}");
        }
        message
    }

    #[tokio::test]
    async fn a_missing_rpcs3_folder_refuses_with_the_reason_and_starts_nothing() {
        let mut t = setup(DriverKind::Ipc).await;
        let gone = t.dir.path().join("gone");
        Arc::get_mut(&mut t.state).expect("not shared").config_dir = gone.clone();

        let (status, body) = launch(&t.state).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(reason(&body), FOLDER_MISSING_AT_LAUNCH);
        assert_eq!(t.boots.load(Ordering::SeqCst), 0);
        assert_eq!(
            t.state.launcher_status.lock().unwrap().missing_rpcs3_folder,
            Some(gone.clone())
        );

        // The settings window would make the folder.
        let req = Request::post("/api/rpcs3/settings")
            .body(Body::empty())
            .unwrap();
        let resp = router(t.state.clone(), Default::default())
            .oneshot(req)
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CONFLICT);
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(
            reason(&String::from_utf8_lossy(&body)),
            FOLDER_MISSING_AT_LAUNCH
        );
        assert!(!gone.exists());
    }

    /// A server started without the folder read no library, so it has no game to
    /// find: the folder is the reason, not the game.
    #[tokio::test]
    async fn a_folder_missing_since_the_start_is_the_reason_not_the_game() {
        let mut t = setup(DriverKind::Ipc).await;
        let s = Arc::get_mut(&mut t.state).expect("not shared");
        s.config_dir = t.dir.path().join("gone");
        s.games = Default::default();
        let (status, body) = launch(&t.state).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(reason(&body), FOLDER_MISSING_AT_LAUNCH);
    }

    /// The phone shows these as they are, so each has to be true of what is
    /// holding the TV.
    #[tokio::test]
    async fn a_launch_with_no_game_to_name_says_what_the_tv_is_doing() {
        let t = setup(DriverKind::Mock).await;
        let slot = t.state.rpcs3.lock().await.boot.clone();
        for (who, says) in [
            (Booter::Launch, "A game is already starting."),
            (Booter::Recovery, "A game is already starting."),
            (
                Booter::Quit,
                "The last game is still closing. Try again in a moment.",
            ),
            (
                Booter::Settings,
                "RPCS3's settings are opening on the TV's computer.",
            ),
        ] {
            let _held = slot.claim(who).expect("free");
            let (status, body) = launch(&t.state).await;
            assert_eq!(status, StatusCode::CONFLICT, "{who:?}");
            assert_eq!(reason(&body), says, "{who:?}");
        }
        slot.close();
        let (status, body) = launch(&t.state).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(reason(&body), "The app on the TV is shutting down.");
        assert_eq!(t.boots.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_game_with_no_boot_file_is_refused_without_naming_its_folder() {
        let t = setup(DriverKind::Ipc).await;
        install_firmware(&t);
        std::fs::remove_file(t.dir.path().join("game/PS3_GAME/USRDIR/EBOOT.BIN")).unwrap();
        let (status, body) = launch(&t.state).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
        assert_eq!(
            reason(&body),
            "The game files for Skylanders: Giants are missing. Check it in RPCS3 on the TV's computer."
        );
    }

    #[tokio::test]
    async fn a_boot_that_fails_says_so_without_the_reason_it_logged() {
        let mut t = setup(DriverKind::Mock).await;
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        Arc::get_mut(&mut t.state).expect("not shared").driver_tx = tx;
        tokio::spawn(async move {
            while let Some(job) = rx.recv().await {
                if let DriverJob::BootDirect { done, .. } = job {
                    let _ = done.send(Err(anyhow::anyhow!("spawn /Users/kid/rpcs3 failed")));
                }
            }
        });
        let (status, body) = launch(&t.state).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
        assert_eq!(reason(&body), "Skylanders Giants didn't start. Try again.");
    }

    fn install_firmware(t: &Setup) {
        let flash = t.dir.path().join("rpcs3/dev_flash");
        for file in [firmware::BOOT_FILE, firmware::VERSION_FILE] {
            std::fs::create_dir_all(flash.join(file).parent().unwrap()).unwrap();
            std::fs::write(flash.join(file), "release:04.8900:\n").unwrap();
        }
    }

    #[tokio::test]
    async fn installed_firmware_reaches_the_driver() {
        let t = setup(DriverKind::Ipc).await;
        install_firmware(&t);
        let (status, body) = launch(&t.state).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        assert_eq!(t.boots.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn an_unreadable_setting_lets_the_emulator_decide() {
        let t = setup(DriverKind::Ipc).await;
        // A folder where each layout's vfs.yml would be.
        std::fs::create_dir_all(t.dir.path().join("rpcs3/vfs.yml")).unwrap();
        std::fs::create_dir_all(t.dir.path().join("rpcs3/config/vfs.yml")).unwrap();
        let (status, body) = launch(&t.state).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        assert_eq!(t.boots.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn the_mock_driver_needs_no_firmware() {
        let t = setup(DriverKind::Mock).await;
        let (status, body) = launch(&t.state).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        assert_eq!(t.boots.load(Ordering::SeqCst), 1);
    }
}

// One id can stand for two toys (seven pairs in the emulator's table, OpenSpec
// BA.22): whatever a route does with that id, it does with the same one.
#[cfg(all(test, feature = "sky-stats"))]
mod shared_id_tests {
    use std::path::{Path, PathBuf};

    use axum::body::Body;
    use axum::http::Request;
    use skylander_core::{Category, Element, Figure, FigureId, GameOfOrigin, TagVariant};
    use skylander_sky_parser::{BlankSerial, blank_figure};
    use tokio::sync::mpsc;
    use tower::ServiceExt;

    use super::*;
    use crate::library::Library;
    use crate::state::DriverJob;

    const ID: &str = "00000e-0805";

    fn toy(name: &str, game: GameOfOrigin) -> Figure {
        Figure {
            id: FigureId::new(ID),
            canonical_name: name.into(),
            variant_group: name.into(),
            variant_tag: "base".into(),
            game,
            element: Some(Element::Water),
            category: Category::Figure,
            vehicle_terrain: None,
            toy_id: 14,
            variant: TagVariant::new(0x2805),
            in_pack: false,
        }
    }

    fn held(profile: &str) -> Holder {
        Holder::of(Some(profile)).expect("a profile id")
    }

    fn file(dir: &Path, name: &str, serial: u32) -> PathBuf {
        let path = dir.join(name);
        let variant = TagVariant::new(0x2805);
        std::fs::write(
            &path,
            blank_figure(14, variant, BlankSerial(serial.to_le_bytes())),
        )
        .unwrap();
        path
    }

    struct Room {
        state: Arc<AppState>,
        jobs: mpsc::Receiver<DriverJob>,
        profile: String,
        session: SessionId,
        /// The two toys' files: `first` is the one a plain search finds.
        first: Vec<u8>,
        second: Vec<u8>,
        _dir: tempfile::TempDir,
    }

    impl Room {
        async fn new(profile: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let profile = crate::holder::test_id(&format!("test_shared_id_{profile}"));
            crate::working_copies::remove_all_of(&held(&profile));
            let a = file(dir.path(), "a.sky", 1);
            let b = file(dir.path(), "b.sky", 2);
            let first = std::fs::read(&a).unwrap();
            let second = std::fs::read(&b).unwrap();
            // A pack keeps one file for an id, the later name's; the earlier
            // toy's file stands for what a plain search would have taken.
            let library = Arc::new(Library::of(vec![
                (
                    toy("Anchors Away Gill Grunt", GameOfOrigin::SwapForce),
                    Some(a),
                ),
                (
                    toy("Tidal Wave Gill Grunt", GameOfOrigin::TrapTeam),
                    Some(b),
                ),
            ]));
            let (driver_tx, jobs) = mpsc::channel(8);
            let mut state = Arc::into_inner(super::ws_handshake_tests::app_state().await).unwrap();
            state.library = library;
            state.driver_tx = driver_tx;
            let state = Arc::new(state);
            let crate::profiles::RegistrationOutcome::Admitted(session) =
                state.sessions.register().await
            else {
                panic!("no seat");
            };
            state
                .sessions
                .set_profile(session, Some(profile.clone()))
                .await;
            Self {
                state,
                jobs,
                profile,
                session,
                first,
                second,
                _dir: dir,
            }
        }

        async fn send(&self, method: &str, uri: &str, body: &str) -> (StatusCode, Vec<u8>) {
            let request = Request::builder()
                .method(method)
                .uri(uri)
                .header("content-type", "application/json")
                .header("x-session-id", self.session.0.to_string())
                .body(Body::from(body.to_string()))
                .unwrap();
            let response = router(self.state.clone(), PathBuf::new())
                .oneshot(request)
                .await
                .unwrap();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            (status, bytes.to_vec())
        }

        /// The load the driver was handed: its name and the file's bytes.
        fn loaded(&mut self) -> (String, Vec<u8>) {
            match self.jobs.try_recv().expect("a driver job") {
                DriverJob::LoadFigure {
                    path,
                    canonical_name,
                    ..
                } => (canonical_name, std::fs::read(path).unwrap()),
                other => panic!("not a load: {other:?}"),
            }
        }

        fn working_copy(&self) -> PathBuf {
            crate::paths::working_copy_path(&held(&self.profile), ID).unwrap()
        }

        fn is_second(&self, bytes: &[u8], what: &str) {
            assert!(bytes != self.first, "{what} took the other toy's file");
            assert!(bytes == self.second, "{what} took neither toy's file");
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            crate::working_copies::remove_all_of(&held(&self.profile));
        }
    }

    const BODY: &str = r#"{"figure_id":"00000e-0805"}"#;

    #[tokio::test]
    async fn placing_takes_the_second() {
        let mut room = Room::new("load").await;
        let (status, _) = room.send("POST", "/api/portal/slot/1/load", BODY).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let (name, bytes) = room.loaded();
        assert_eq!(name, "Tidal Wave Gill Grunt");
        room.is_second(&bytes, "load");
    }

    #[tokio::test]
    async fn resetting_a_slot_takes_the_second() {
        let mut room = Room::new("slot_reset").await;
        let (status, _) = room.send("POST", "/api/portal/slot/1/reset", BODY).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let (name, bytes) = room.loaded();
        assert_eq!(name, "Tidal Wave Gill Grunt");
        room.is_second(&bytes, "slot reset");
    }

    #[tokio::test]
    async fn stats_edits_the_second() {
        let room = Room::new("edit").await;
        // Level 20 is over the first's cap (Swap Force, 15) and at the
        // second's (Trap Team, 20).
        let uri = format!("/api/profiles/{}/figures/{ID}/edit", room.profile);
        let (status, said) = room.send("POST", &uri, r#"{"level":20,"gold":7}"#).await;
        assert_eq!(
            status,
            StatusCode::ACCEPTED,
            "{}",
            String::from_utf8_lossy(&said)
        );
        let edited = std::fs::read(room.working_copy()).unwrap();
        // The header block (the serial is what tells the two apart) is untouched.
        assert!(edited[..16] == room.second[..16], "STATS forked the first");
    }

    /// What STATS saved is what the phone reads back, demo or not: a demo's
    /// files are in a folder of their own.
    #[tokio::test]
    async fn stats_reads_the_file_it_edits() {
        for demo in [false, true] {
            let mut room = Room::empty("stats_read").await;
            let state = Arc::get_mut(&mut room.state).expect("the state is the room's alone");
            let library = Arc::get_mut(&mut state.library).expect("the library is the room's");
            library.blanks = &[Category::Figure];
            library.demo = demo;
            let figure = library.figures[0].clone();
            let stats = format!("/api/profiles/{}/figures/{ID}/stats", room.profile);
            assert_eq!(
                room.send("GET", &stats, "").await.0,
                StatusCode::NOT_FOUND,
                "demo {demo}"
            );
            let edit = format!("/api/profiles/{}/figures/{ID}/edit", room.profile);
            let (status, _) = room.send("POST", &edit, r#"{"level":5,"gold":777}"#).await;
            assert_eq!(status, StatusCode::ACCEPTED, "demo {demo}");
            let (status, said) = room.send("GET", &stats, "").await;
            assert_eq!(status, StatusCode::OK, "demo {demo}");
            let said: serde_json::Value = serde_json::from_slice(&said).unwrap();
            assert_eq!(said["gold"], 777, "demo {demo}");
            let file = crate::working_copies::copy_path(
                &room.state.library,
                &held(&room.profile),
                &figure,
            )
            .unwrap();
            assert_eq!(file == room.working_copy(), !demo);
            std::fs::remove_file(file).unwrap();
        }
    }

    #[tokio::test]
    async fn resetting_a_figure_takes_the_second() {
        let room = Room::new("reset").await;
        let uri = format!("/api/profiles/{}/figures/{ID}/reset", room.profile);
        let (status, _) = room.send("POST", &uri, "").await;
        assert_eq!(status, StatusCode::ACCEPTED);
        room.is_second(&std::fs::read(room.working_copy()).unwrap(), "reset");
    }

    #[tokio::test]
    async fn a_crash_restore_places_the_second() {
        let mut room = Room::new("restore").await;
        let slot = SlotIndex::new(0).unwrap();
        let held = [(slot, FigureId::new(ID), Some(room.profile.clone()))];
        crate::state::restore_portal_figures(
            &room.state.portal,
            &room.state.events,
            &room.state.driver_tx,
            &room.state.library,
            &held,
        )
        .await;
        let (name, bytes) = room.loaded();
        assert_eq!(name, "Tidal Wave Gill Grunt");
        room.is_second(&bytes, "restore");
    }

    #[tokio::test]
    async fn a_kaos_swap_places_the_second() {
        let mut room = Room::new("kaos").await;
        let swap = crate::kaos::KaosSwap {
            slot: SlotIndex::new(0).unwrap(),
            old_figure_id: FigureId::new("000009-0000"),
            new_figure_id: FigureId::new(ID),
        };
        room.state
            .execute_kaos_swap(&swap, &room.profile, "ha")
            .await;
        assert!(matches!(
            room.jobs.try_recv(),
            Ok(DriverJob::ClearSlot { .. })
        ));
        let (name, bytes) = room.loaded();
        assert_eq!(name, "Tidal Wave Gill Grunt");
        room.is_second(&bytes, "kaos");
    }

    /// Every job waiting for the driver, each load's file checked: none may
    /// sit in the pack. A new kind of job has to be judged here.
    fn loads_outside(jobs: &mut mpsc::Receiver<DriverJob>, pack: &Path) -> Vec<PathBuf> {
        let mut loads = Vec::new();
        while let Ok(job) = jobs.try_recv() {
            match job {
                DriverJob::LoadFigure { path, .. } => {
                    assert!(!path.starts_with(pack), "the driver got the pack's file");
                    loads.push(path);
                }
                DriverJob::ClearSlot { .. }
                | DriverJob::RefreshPortal
                | DriverJob::WindowSet { .. } => {}
                DriverJob::BootDirect { eboot_path, .. } => {
                    assert!(!eboot_path.starts_with(pack));
                }
            }
        }
        loads
    }

    #[tokio::test]
    async fn no_load_hands_the_driver_a_pack_file() {
        let mut room = Room::new("no_pack_path").await;
        let slot = SlotIndex::new(0).unwrap();
        let crate::profiles::RegistrationOutcome::Admitted(locked) =
            room.state.sessions.register().await
        else {
            panic!("no second seat");
        };
        let locked_copy = crate::paths::working_copy_path(&Holder::Locked, ID).unwrap();
        let _ = std::fs::remove_file(&locked_copy);

        room.send("POST", "/api/portal/slot/1/load", BODY).await;
        room.send("POST", "/api/portal/slot/2/reset", BODY).await;
        let held = [(slot, FigureId::new(ID), Some(room.profile.clone()))];
        crate::state::restore_portal_figures(
            &room.state.portal,
            &room.state.events,
            &room.state.driver_tx,
            &room.state.library,
            &held,
        )
        .await;
        let swap = crate::kaos::KaosSwap {
            slot,
            old_figure_id: FigureId::new("000009-0000"),
            new_figure_id: FigureId::new(ID),
        };
        room.state
            .execute_kaos_swap(&swap, &room.profile, "ha")
            .await;
        let mine = loads_outside(&mut room.jobs, room._dir.path());
        assert_eq!(mine, vec![room.working_copy(); 4]);

        // With no profile unlocked, a folder of its own.
        room.session = locked;
        let (status, _) = room.send("POST", "/api/portal/slot/3/load", BODY).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let theirs = loads_outside(&mut room.jobs, room._dir.path());
        assert_eq!(theirs, vec![locked_copy.clone()]);
        assert_eq!(std::fs::read(&locked_copy).unwrap(), room.second);
        let _ = std::fs::remove_file(&locked_copy);
    }

    impl Room {
        /// The same room with no pack and no kind it makes.
        async fn empty(profile: &str) -> Self {
            let mut room = Self::new(profile).await;
            let library = Arc::new(Library::of(vec![(
                toy("Tidal Wave Gill Grunt", GameOfOrigin::TrapTeam),
                None,
            )]));
            let state = Arc::get_mut(&mut room.state).expect("the state is the room's alone");
            state.library = library;
            room
        }

        /// The list's one figure.
        async fn listed(&self) -> serde_json::Value {
            let (status, said) = self.send("GET", "/api/figures", "").await;
            assert_eq!(status, StatusCode::OK);
            let list: Vec<serde_json::Value> = serde_json::from_slice(&said).unwrap();
            list.into_iter().next().unwrap()
        }
    }

    #[tokio::test]
    async fn a_figure_with_nothing_to_start_from_is_refused() {
        let mut room = Room::empty("refused").await;
        let edit = format!("/api/profiles/{}/figures/{ID}/edit", room.profile);
        let reset = format!("/api/profiles/{}/figures/{ID}/reset", room.profile);
        for (uri, body) in [
            ("/api/portal/slot/1/load", BODY),
            ("/api/portal/slot/1/reset", BODY),
            (&edit, r#"{"level":5,"gold":7}"#),
            (&reset, ""),
        ] {
            let (status, said) = room.send("POST", uri, body).await;
            assert_eq!(status, StatusCode::CONFLICT, "{uri}");
            let said: serde_json::Value = serde_json::from_slice(&said).unwrap();
            assert_eq!(
                said["message"],
                crate::working_copies::unavailable(&room.state.library.figures[0]),
                "{uri}"
            );
        }
        assert!(room.jobs.try_recv().is_err(), "the driver was asked");
        assert!(matches!(
            room.state.portal.lock().await[0],
            SlotState::Empty
        ));
        assert!(!room.working_copy().exists());
    }

    #[tokio::test]
    async fn the_list_says_which_figures_cannot_be_placed() {
        let room = Room::empty("listed").await;
        assert_eq!(
            room.listed().await["unavailable"],
            crate::working_copies::unavailable(&room.state.library.figures[0])
        );
        // The profile that already has a file can still place it.
        std::fs::write(room.working_copy(), &room.second).unwrap();
        assert!(room.listed().await.get("unavailable").is_none());
        let (status, _) = room.send("POST", "/api/portal/slot/1/load", BODY).await;
        assert_eq!(status, StatusCode::ACCEPTED);
    }

    #[tokio::test]
    async fn a_reset_that_fails_leaves_the_slot_as_it_was() {
        let mut room = Room::new("reset_fails").await;
        // The pack file is there at start and gone by the reset.
        std::fs::remove_dir_all(room._dir.path()).unwrap();
        let (status, said) = room.send("POST", "/api/portal/slot/1/reset", BODY).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        let said = String::from_utf8(said).unwrap();
        assert!(!said.contains(".sky"), "{said}");
        assert!(matches!(
            room.state.portal.lock().await[0],
            SlotState::Empty
        ));
        assert!(room.jobs.try_recv().is_err());
    }
}

// What STATS saves is what the phone reads back (OpenSpec BA.20): every toy of
// the catalogue with a level, saved at its cap and read back through the routes.
#[cfg(all(test, feature = "sky-stats"))]
mod stats_readback_tests {
    use std::path::Path;

    use skylander_core::{Category, Figure, FigureId, GameOfOrigin, TagVariant};
    use skylander_sky_parser::{decrypt_figure, encrypt_figure_preserving_unwritten};

    use super::path_rule_tests::Room;
    use super::*;
    use crate::config::DriverKind;
    use crate::library::Library;

    /// The server's own list with no pack, under the mock driver, so every
    /// figure's first file is a blank of its own toy.
    async fn catalogue_room() -> Room {
        Room::with(crate::library::load(Path::new(""), DriverKind::Mock).unwrap()).await
    }

    /// A STATS route of the session's own profile.
    fn route(room: &Room, id: &FigureId, last: &str) -> String {
        format!("/api/profiles/{}/figures/{}/{last}", room.mine, id.0)
    }

    /// The holder the session plays as, made as a load makes it.
    fn holder(room: &Room) -> Holder {
        Holder::of(Some(&room.mine)).expect("a profile id")
    }

    /// The STATS save, then the level the STATS read gives the phone.
    async fn save_and_read(room: &Room, id: &FigureId, level: u8) -> u8 {
        let body = format!(r#"{{"level":{level},"gold":7}}"#);
        let (status, said) = room
            .send_signed("POST", &route(room, id, "edit"), &body)
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{}: {said}", id.0);
        read(room, id).await
    }

    async fn read(room: &Room, id: &FigureId) -> u8 {
        let (status, said) = room.send("GET", &route(room, id, "stats"), &[], "").await;
        assert_eq!(status, StatusCode::OK, "{}: {said}", id.0);
        let said: serde_json::Value = serde_json::from_str(&said).unwrap();
        said["level"].as_u64().unwrap() as u8
    }

    fn is_trap_toy(figure: &Figure) -> bool {
        (0x0D2..=0x0DC).contains(&figure.toy_id)
    }

    /// The list files the two Kaos Traps as Kaos, which STATS takes.
    #[tokio::test]
    async fn a_kaos_trap_is_not_edited() {
        let room = catalogue_room().await;
        let traps: Vec<Figure> = room
            .state
            .library
            .figures
            .iter()
            .filter(|f| f.category == Category::Kaos && is_trap_toy(f))
            .cloned()
            .collect();
        assert_eq!(traps.len(), 2);
        for trap in traps {
            let (status, said) = room
                .send_signed(
                    "POST",
                    &route(&room, &trap.id, "edit"),
                    r#"{"level":5,"gold":7}"#,
                )
                .await;
            assert_eq!(
                status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{}: {said}",
                trap.id.0
            );
            // The one shape the edit sheet shows; plain text reads "HTTP 422".
            let said: serde_json::Value = serde_json::from_str(&said).expect("a sentence");
            assert_eq!(said["message"], "A trap has no level or gold to change.");
            let path = crate::working_copies::copy_path(&room.state.library, &holder(&room), &trap)
                .unwrap();
            let serial =
                skylander_sky_parser::BlankSerial::emulator_creator(trap.toy_id, trap.variant);
            assert_eq!(
                std::fs::read(path).unwrap(),
                skylander_sky_parser::blank_figure(trap.toy_id, trap.variant, serial),
                "the file was written"
            );
        }
    }

    /// Every editable toy of `game` the list opens, saved at the cap the STATS
    /// screen offers it and read back.
    async fn every_toy_reads_its_cap(game: GameOfOrigin, cap: u8) {
        let room = catalogue_room().await;
        let toys: Vec<Figure> = room
            .state
            .library
            .figures
            .iter()
            .filter(|f| {
                f.game == game
                    && matches!(
                        f.category,
                        Category::Figure | Category::Sidekick | Category::Giant | Category::Kaos
                    )
                    && room.state.lookup_figure(&f.id).unwrap().canonical_name == f.canonical_name
                    // No level to save: `a_kaos_trap_is_not_edited`.
                    && !is_trap_toy(f)
            })
            .cloned()
            .collect();
        assert!(!toys.is_empty());
        let mut lower = Vec::new();
        for toy in &toys {
            let read = save_and_read(&room, &toy.id, cap).await;
            if read != cap {
                lower.push(format!(
                    "{} {:#06x} read {read}",
                    toy.canonical_name, toy.variant.0
                ));
            }
        }
        assert!(
            lower.is_empty(),
            "{} of {} toys saved at {cap} read another level: {lower:?}",
            lower.len(),
            toys.len()
        );
    }

    #[tokio::test]
    async fn a_spyros_adventure_cap_reads_back() {
        every_toy_reads_its_cap(GameOfOrigin::SpyrosAdventure, 10).await;
    }

    #[tokio::test]
    async fn a_giants_cap_reads_back() {
        every_toy_reads_its_cap(GameOfOrigin::Giants, 10).await;
    }

    #[tokio::test]
    async fn a_swap_force_cap_reads_back() {
        every_toy_reads_its_cap(GameOfOrigin::SwapForce, 15).await;
    }

    #[tokio::test]
    async fn a_trap_team_cap_reads_back() {
        every_toy_reads_its_cap(GameOfOrigin::TrapTeam, 20).await;
    }

    #[tokio::test]
    async fn a_superchargers_cap_reads_back() {
        every_toy_reads_its_cap(GameOfOrigin::Superchargers, 20).await;
    }

    #[tokio::test]
    async fn an_imaginators_cap_reads_back() {
        every_toy_reads_its_cap(GameOfOrigin::Imaginators, 20).await;
    }

    fn toy(name: &str, game: GameOfOrigin, category: Category, variant: u16) -> Figure {
        Figure {
            id: FigureId::new(name),
            canonical_name: name.into(),
            variant_group: name.into(),
            variant_tag: "base".into(),
            game,
            element: None,
            category,
            vehicle_terrain: None,
            toy_id: 14,
            variant: TagVariant::new(variant),
            in_pack: false,
        }
    }

    /// A room with one toy of the test's own, made new on first use.
    async fn room_of(figure: Figure) -> Room {
        let mut library = Library::of(vec![(figure, None)]);
        library.blanks = &[Category::Figure, Category::Vehicle];
        Room::with(library).await
    }

    #[tokio::test]
    async fn a_word_with_no_year_code_reads_back() {
        let figure = toy("noyear", GameOfOrigin::SwapForce, Category::Figure, 0);
        let id = figure.id.clone();
        let room = room_of(figure).await;
        assert_eq!(save_and_read(&room, &id, 15).await, 15);
    }

    /// The list's game wins over the tag's year code, both ways: the STATS
    /// screen's cap and the XP written are the list's game's.
    #[tokio::test]
    async fn the_lists_game_wins_over_the_tags_year_code() {
        // Trap Team in the list, a Giants year code on the tag.
        let figure = toy("later", GameOfOrigin::TrapTeam, Category::Figure, 0x1000);
        let id = figure.id.clone();
        let room = room_of(figure).await;
        assert_eq!(save_and_read(&room, &id, 20).await, 20);

        drop(room);

        // Giants in the list, an Imaginators year code on the tag, and XP left
        // in a later slot by a later game: a Giants figure doesn't count it.
        let figure = toy("earlier", GameOfOrigin::Giants, Category::Figure, 0x5000);
        let id = figure.id.clone();
        let room = room_of(figure.clone()).await;
        assert_eq!(save_and_read(&room, &id, 10).await, 10);
        let path =
            crate::working_copies::copy_path(&room.state.library, &holder(&room), &figure).unwrap();
        put_xp_2013(&path, 101_000);
        assert_eq!(read(&room, &id).await, 10);
    }

    /// A vehicle's XP is all in the first slot; the third holds its Gearbits.
    #[tokio::test]
    async fn a_vehicle_counts_the_first_slot_only() {
        let figure = toy("vehicle", GameOfOrigin::Superchargers, Category::Vehicle, 0);
        let id = figure.id.clone();
        let room = room_of(figure.clone()).await;
        let (path, _) =
            crate::working_copies::resolve_load_path(&room.state.library, &holder(&room), &figure)
                .unwrap();
        put_xp_2013(&path, 33_000);
        assert_eq!(read(&room, &id).await, 1);
    }

    /// Put `xp` in the third XP slot of both mirrors, as a game's own write
    /// would leave it.
    fn put_xp_2013(path: &Path, xp: u32) {
        let source: [u8; 1024] = std::fs::read(path).unwrap().try_into().unwrap();
        let mut bytes = source;
        decrypt_figure(&mut bytes);
        for block in [0x11, 0x2D] {
            bytes[block * 16 + 8..block * 16 + 12].copy_from_slice(&xp.to_le_bytes());
        }
        encrypt_figure_preserving_unwritten(&mut bytes, &source);
        std::fs::write(path, bytes).unwrap();
    }
}

#[cfg(test)]
#[path = "path_rule_tests.rs"]
mod path_rule_tests;

#[cfg(test)]
#[path = "pairing_route_tests.rs"]
mod pairing_route_tests;
