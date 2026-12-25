//! REST helpers for talking to the server.

use std::cell::Cell;

/// Short git hash (+ `-dirty`) baked in by `build.rs`. Compared with the
/// server's from `/api/version` at boot and after every WS reconnect: a
/// mismatch raises the `StaleVersion` overlay.
pub const BUILD_TOKEN: &str = env!("BUILD_TOKEN");

use serde_json::json;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Request, RequestInit, Response};

use crate::model::{PublicFigure, PublicProfile, UnlockedProfile};
use crate::pairing::{self, ServerSaid};

// The seat's public number, written by `ws.rs` on `Event::Welcome` and read
// there to pick out the events meant for this phone. Thread-local is enough:
// WASM is single-threaded.
thread_local! {
    static SESSION_ID: Cell<Option<u64>> = const { Cell::new(None) };
    /// Last-seen `boot_id` from `Event::Welcome`. Persists across WS
    /// reconnects (unlike `SESSION_ID`, which is replaced each connect).
    /// A new Welcome whose `boot_id` differs from this means the server
    /// restarted, which `ws.rs` handles by reloading the page so the
    /// phone's UI state can't drift from the server's empty state.
    static LAST_BOOT_ID: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Called by `ws.rs` when the server sends `Event::Welcome`. Replaces any
/// previously stored id — a WS reconnect yields a new session.
pub fn set_session_id(id: u64) {
    SESSION_ID.with(|c| c.set(Some(id)));
}

/// Read the current session id, if the WS has connected and sent Welcome.
pub fn current_session_id() -> Option<u64> {
    SESSION_ID.with(|c| c.get())
}

/// Compare `incoming` against the previously stored boot id (and store it
/// if absent). Returns `true` when the value changed from a known prior —
/// the caller should reload the page so any cached UI state is discarded.
/// First call after page load always returns `false`.
pub fn observe_boot_id(incoming: u64) -> bool {
    LAST_BOOT_ID.with(|c| match c.get() {
        Some(prev) if prev != incoming => true,
        Some(_) => false,
        None => {
            c.set(Some(incoming));
            false
        }
    })
}

/// localStorage key under which the most-recently-unlocked profile id
/// is cached so the next WS connect can hint `?reclaim=<pid>` to adopt
/// any matching ghost session on the server (PLAN 8.1.3 phone-side).
/// Set when `Event::ProfileChanged { profile: Some(_) }` arrives, cleared
/// on `Some → None` (lock) and on a server-restart `boot_id` change.
const RECLAIM_PROFILE_KEY: &str = "reclaim_profile_id";

/// Persist `profile_id` so the next WS reconnect can pass it as the
/// `?reclaim=` hint. Best-effort: a missing localStorage (private mode,
/// disabled storage, …) silently no-ops — without the hint we just
/// fall back to the normal `register()` path, which is correct, just
/// slower in the ghost-reclaim case.
pub fn remember_unlocked_profile(profile_id: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(RECLAIM_PROFILE_KEY, profile_id);
    }
}

/// Drop the cached reclaim hint — call when the profile locks
/// (ProfileChanged → None) or the server restarts (boot_id changed).
/// Without this a stale ghost on a long-dead server could yield a
/// wrong-profile reclaim attempt on a brand-new boot, which the server
/// would reject (no matching ghost) but would still cost a roundtrip.
pub fn forget_unlocked_profile() {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.remove_item(RECLAIM_PROFILE_KEY);
    }
}

/// Read the cached reclaim hint, if any. `None` when the user hasn't
/// unlocked yet, or after a forget.
pub fn cached_reclaim_profile() -> Option<String> {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(RECLAIM_PROFILE_KEY).ok().flatten())
        .filter(|s| !s.is_empty())
}

fn origin() -> String {
    let loc = web_sys::window().unwrap().location();
    let origin = loc.origin().unwrap_or_else(|_| "".into());
    origin
}

pub async fn fetch_figures() -> Vec<PublicFigure> {
    let url = format!("{}/api/figures", origin());
    match do_fetch(&url, "GET", None).await {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(e) => {
            web_sys::console::warn_1(&JsValue::from_str(&format!("fetch_figures: {e:?}")));
            Vec::new()
        }
    }
}

/// Subset of the server's `PublicSkyStats` JSON shape — only the
/// fields the figure-detail screen actually shows. Lots of bytes on
/// the wire we don't care about (raw blocks, hat history, web codes,
/// quest bitmaps); `serde(deny_unknown_fields)` is intentionally NOT
/// set so the server can grow new fields without forcing a phone
/// bundle rebuild.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct FigureStats {
    pub level: u8,
    pub gold: u16,
    pub playtime_secs: u32,
    pub nickname: String,
}

/// `GET /api/profiles/:profile_id/figures/:figure_id/stats`.
/// Returns `None` on 404 (no working copy yet — figure has never been
/// played by this profile, so there's nothing to read), parser errors
/// (UNPROCESSABLE_ENTITY), or transport failures. The caller treats
/// `None` as "stats unavailable, fall back to the placeholder strip".
pub async fn fetch_figure_stats(profile_id: &str, figure_id: &str) -> Option<FigureStats> {
    let url = format!(
        "{}/api/profiles/{profile_id}/figures/{figure_id}/stats",
        origin()
    );
    match do_fetch(&url, "GET", None).await {
        Ok(text) => match serde_json::from_str::<FigureStats>(&text) {
            Ok(s) => Some(s),
            Err(e) => {
                crate::dev_warn!("fetch_figure_stats: parse error {e}");
                None
            }
        },
        Err(e) => {
            // 404 just means no working copy yet — common on first
            // browse before the figure has ever been on the portal.
            // Anything else is at most a soft warn; the UI just shows
            // the placeholder strip.
            if e.status() != Some(404) {
                crate::dev_warn!("fetch_figure_stats: {e:?}");
            }
            None
        }
    }
}

/// `POST /api/profiles/:profile_id/figures/:figure_id/edit` — set level + gold
/// on the figure's working copy (PLAN 11). Ok on 202.
pub async fn post_edit_figure(
    profile_id: &str,
    figure_id: &str,
    level: u8,
    gold: u16,
) -> Result<(), Refused> {
    let url = format!(
        "{}/api/profiles/{profile_id}/figures/{figure_id}/edit",
        origin()
    );
    let body = json!({ "level": level, "gold": gold }).to_string();
    do_fetch(&url, "POST", Some(&body)).await.map(|_| ())
}

pub async fn post_load(slot: u8, figure_id: &str) -> Result<(), Refused> {
    let url = format!("{}/api/portal/slot/{slot}/load", origin());
    let body = json!({ "figure_id": figure_id }).to_string();
    match do_fetch(&url, "POST", Some(&body)).await {
        Ok(_) => Ok(()),
        Err(e) => Err(e),
    }
}

pub async fn post_clear(slot: u8) -> Result<(), Refused> {
    let url = format!("{}/api/portal/slot/{slot}/clear", origin());
    match do_fetch(&url, "POST", None).await {
        Ok(_) => Ok(()),
        Err(e) => Err(e),
    }
}

/// Reset the figure currently loaded in `slot` to pack-fresh bytes. PLAN
/// 3.11.3. Caller confirms with the user before hitting this — the endpoint
/// is destructive and intentionally has no built-in undo.
/// `POST /api/profiles/:profile_id/figures/:figure_id/reset` — reset a
/// figure's working copy to pack-fresh bytes, regardless of whether the
/// figure is currently on the portal (server rejects with 409 if it is).
/// PLAN 11.12; sibling to [`post_reset`] which is slot-keyed.
pub async fn post_reset_figure(profile_id: &str, figure_id: &str) -> Result<(), Refused> {
    let url = format!(
        "{}/api/profiles/{profile_id}/figures/{figure_id}/reset",
        origin()
    );
    do_fetch(&url, "POST", None).await.map(|_| ())
}

pub async fn post_reset(slot: u8, figure_id: &str) -> Result<(), Refused> {
    let url = format!("{}/api/portal/slot/{slot}/reset", origin());
    let body = json!({ "figure_id": figure_id }).to_string();
    match do_fetch(&url, "POST", Some(&body)).await {
        Ok(_) => Ok(()),
        Err(e) => Err(e),
    }
}

/// Asks the server to look for its RPCS3 folder and games again. The list
/// itself comes down the socket, so the reply isn't read.
pub async fn ask_for_games() {
    let url = format!("{}/api/games", origin());
    let _ = do_fetch(&url, "GET", None).await;
}

#[derive(serde::Deserialize)]
struct VersionBody {
    build_token: String,
    paired: bool,
}

/// What the version route's reply says. Anything but a body it sends is no
/// answer.
fn version_said(status: u16, body: &str) -> ServerSaid {
    match serde_json::from_str::<VersionBody>(body) {
        Ok(v) if (200..=299).contains(&status) => ServerSaid::Version {
            build_token: v.build_token,
            paired: v.paired,
        },
        _ => ServerSaid::Unreachable,
    }
}

/// Asks the version route, which answers anyone, and acts on what it says.
pub async fn check_pairing() -> ServerSaid {
    let url = format!("{}/api/version", origin());
    let said = match fetch_status(&url, "GET", None).await {
        Ok((status, body)) => version_said(status, &body),
        Err(_) => ServerSaid::Unreachable,
    };
    pairing::web::heard(&said);
    said
}

#[derive(Debug, PartialEq, Eq)]
pub enum LaunchRefused {
    /// Someone else's game is on its way up, or just got there.
    Starting(crate::model::GameLaunched),
    /// The server's own sentence, to show as it is.
    Reason(String),
    /// No sentence came with it: what went wrong, for "Launch failed: …".
    Failed(String),
}

/// A toast holds a sentence or two, not whatever a reply carries.
const REASON_MAX_CHARS: usize = 200;

/// The sentence in a `{"message": …}` refusal. Anything else (no body, plain
/// text, an error page from something in between) has none.
fn server_reason(body: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Refusal {
        message: String,
    }
    let message = serde_json::from_str::<Refusal>(body).ok()?.message;
    let message = message.trim();
    if message.is_empty() {
        return None;
    }
    match message.char_indices().nth(REASON_MAX_CHARS) {
        Some((end, _)) => Some(format!("{}\u{2026}", &message[..end])),
        None => Some(message.to_string()),
    }
}

/// Why a request of any other route didn't go through. It has no `Display`: a
/// screen gets its words from [`Refused::toast`].
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The server's own sentence.
    Said { status: u16, sentence: String },
    /// A reply with no sentence.
    Status(u16),
    /// No reply, or one that couldn't be read.
    Failed(String),
}

impl Refused {
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Said { status, .. } | Self::Status(status) => Some(*status),
            Self::Failed(_) => None,
        }
    }

    /// For a route that names a profile: it was deleted. Told by the status,
    /// never by the words.
    pub fn profile_gone(&self) -> bool {
        matches!(self, Self::Said { status: 404, .. })
    }

    /// The server's sentence with nothing in front of it. Only a reply without
    /// one is put after what was being done.
    pub fn toast(&self, doing: &str) -> String {
        match self {
            Self::Said { sentence, .. } => sentence.clone(),
            Self::Status(status) => format!("{doing}: HTTP {status}"),
            Self::Failed(why) => format!("{doing}: {why}"),
        }
    }
}

fn refusal(status: u16, body: &str) -> Refused {
    match server_reason(body) {
        Some(sentence) => Refused::Said { status, sentence },
        None => Refused::Status(status),
    }
}

/// What `/api/launch`'s reply means.
fn launch_outcome(status: u16, body: &str) -> Result<(), LaunchRefused> {
    if (200..=299).contains(&status) {
        return Ok(());
    }
    if status == 409 {
        if let Ok(game) = serde_json::from_str(body) {
            return Err(LaunchRefused::Starting(game));
        }
    }
    Err(match server_reason(body) {
        Some(reason) => LaunchRefused::Reason(reason),
        None => LaunchRefused::Failed(format!("HTTP {status}")),
    })
}

pub async fn post_launch(serial: &str) -> Result<(), LaunchRefused> {
    let url = format!("{}/api/launch", origin());
    let body = json!({ "serial": serial }).to_string();
    let (status, text) = fetch_status(&url, "POST", Some(&body))
        .await
        .map_err(LaunchRefused::Failed)?;
    launch_outcome(status, &text)
}

pub async fn fetch_profiles() -> Vec<PublicProfile> {
    let url = format!("{}/api/profiles", origin());
    match do_fetch(&url, "GET", None).await {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

pub async fn create_profile(
    display_name: &str,
    pin: &str,
    color: &str,
) -> Result<PublicProfile, Refused> {
    let url = format!("{}/api/profiles", origin());
    let body = json!({
        "display_name": display_name,
        "pin": pin,
        "color": color,
    })
    .to_string();
    let text = do_fetch(&url, "POST", Some(&body)).await?;
    serde_json::from_str(&text).map_err(|e| Refused::Failed(e.to_string()))
}

pub async fn delete_profile(id: &str) -> Result<(), Refused> {
    let url = format!("{}/api/profiles/{id}", origin());
    // The server asks for no PIN here (PLAN 9.7 playtest 2026-05-04): Konami
    // and hold-to-confirm are the gate, and the body is an empty object.
    do_fetch(&url, "DELETE", Some("{}")).await.map(|_| ())
}

/// Why a PIN didn't unlock.
#[derive(Debug, PartialEq, Eq)]
pub enum UnlockRefused {
    /// The profile is locked for `secs` more, as the server counts them.
    Locked { secs: u32, toast: String },
    /// The profile is gone: another phone deleted it.
    Gone { toast: String },
    /// Anything else, a wrong PIN among them.
    Failed { toast: String },
}

impl UnlockRefused {
    /// No sentence came with it, so the phone says what was being done.
    fn unexplained(why: impl std::fmt::Display) -> Self {
        Self::Failed {
            toast: format!("Unlock failed: {why}"),
        }
    }
}

/// A lockout is a `403` whose body names the seconds left. The words of a
/// reply are only ever shown, never read, and the server's sentence is shown
/// with nothing in front of it.
fn unlock_refusal(status: u16, body: &str) -> UnlockRefused {
    #[derive(serde::Deserialize)]
    struct Lockout {
        retry_after_secs: u32,
    }
    let Some(toast) = server_reason(body) else {
        return UnlockRefused::unexplained(format!("HTTP {status}"));
    };
    if status == 404 {
        return UnlockRefused::Gone { toast };
    }
    match serde_json::from_str::<Lockout>(body) {
        Ok(l) if status == 403 && l.retry_after_secs > 0 => UnlockRefused::Locked {
            secs: l.retry_after_secs,
            toast,
        },
        _ => UnlockRefused::Failed { toast },
    }
}

pub async fn unlock_profile(id: &str, pin: &str) -> Result<UnlockedProfile, UnlockRefused> {
    let url = format!("{}/api/profiles/{id}/unlock", origin());
    let body = json!({ "pin": pin }).to_string();
    let (status, text) = fetch_status(&url, "POST", Some(&body))
        .await
        .map_err(UnlockRefused::unexplained)?;
    if !(200..=299).contains(&status) {
        return Err(unlock_refusal(status, &text));
    }
    serde_json::from_str(&text).map_err(UnlockRefused::unexplained)
}

pub async fn reset_pin(id: &str, new_pin: &str) -> Result<(), Refused> {
    let url = format!("{}/api/profiles/{id}/reset_pin", origin());
    // No `current_pin` — Konami is the auth gate for this flow (PLAN 9.7
    // playtest 2026-05-04). Server still accepts the field for older
    // clients but ignores it.
    let body = json!({
        "new_pin": new_pin,
    })
    .to_string();
    do_fetch(&url, "POST", Some(&body)).await.map(|_| ())
}

/// Drop the saved portal layout for this profile on the server side
/// so the next unlock won't re-offer the resume modal. Called from
/// the resume modal's START FRESH handler — without it, the modal
/// only dismissed locally and the same offer would surface every
/// time the profile unlocked again.
pub async fn clear_resume(profile_id: &str) -> Result<(), Refused> {
    let url = format!("{}/api/profiles/{profile_id}/clear_resume", origin());
    do_fetch(&url, "POST", None).await.map(|_| ())
}

/// PLAN 8.2b.1 — flip a profile's Kaos opt-in. Returns `()` on 2xx;
/// the server rebroadcasts `ProfileChanged` to every unlocked-on-this-
/// profile session so the phone's `unlocked_profile` signal catches
/// the new state automatically without another round-trip.
pub async fn set_kaos_enabled(profile_id: &str, enabled: bool) -> Result<(), Refused> {
    let url = format!("{}/api/profiles/{profile_id}/kaos", origin());
    let body = serde_json::json!({ "enabled": enabled }).to_string();
    do_fetch(&url, "POST", Some(&body)).await.map(|_| ())
}

#[derive(serde::Deserialize)]
struct WindowModeBody {
    window_mode: crate::model::WindowMode,
}

/// PLAN 20.6 — the launcher's current window mode, for the admin toggle to
/// render. `None` if the read fails (the UI shows "checking…" until it lands).
pub async fn fetch_window_mode() -> Option<crate::model::WindowMode> {
    let url = format!("{}/api/launcher/window-mode", origin());
    match do_fetch(&url, "GET", None).await {
        Ok(text) => serde_json::from_str::<WindowModeBody>(&text)
            .ok()
            .map(|b| b.window_mode),
        Err(_) => None,
    }
}

/// PLAN 20.6 — set the launcher window mode (Konami-gated grown-ups action).
/// The server rewrites config.json; it takes effect on the next launcher
/// restart. Returns `()` on 2xx (202).
pub async fn set_window_mode(mode: crate::model::WindowMode) -> Result<(), Refused> {
    let url = format!("{}/api/launcher/window-mode", origin());
    let body = serde_json::json!({ "window_mode": mode }).to_string();
    do_fetch(&url, "POST", Some(&body)).await.map(|_| ())
}

#[derive(serde::Deserialize)]
struct Render2xBody {
    render_2x: bool,
}

/// PLAN S — the launcher's current 2× render setting, for the admin toggle to
/// render. `None` if the read fails (the UI shows "checking…" until it lands).
pub async fn fetch_render_2x() -> Option<bool> {
    let url = format!("{}/api/launcher/render-2x", origin());
    match do_fetch(&url, "GET", None).await {
        Ok(text) => serde_json::from_str::<Render2xBody>(&text)
            .ok()
            .map(|b| b.render_2x),
        Err(_) => None,
    }
}

/// PLAN S — set the 2× render pass (Konami-gated grown-ups action). The server
/// rewrites config.json; takes effect on the next launcher restart. `()` on 2xx.
pub async fn set_render_2x(on: bool) -> Result<(), Refused> {
    let url = format!("{}/api/launcher/render-2x", origin());
    let body = serde_json::json!({ "render_2x": on }).to_string();
    do_fetch(&url, "POST", Some(&body)).await.map(|_| ())
}

/// `force` is the crash screen's: it answers the crash and never stops a game
/// that is running.
pub async fn post_quit(force: bool) -> Result<(), Refused> {
    let url = if force {
        format!("{}/api/quit?force=true", origin())
    } else {
        format!("{}/api/quit", origin())
    };
    do_fetch(&url, "POST", None).await.map(|_| ())
}

/// Like `post_quit(false)` but signals switch-game intent (PLAN 4.15.9).
/// The server sets `launcher_status.switching = true` before stopping
/// emulation; the TV launcher pins iris-closed + "SWITCHING GAMES"
/// heading until the next `/api/launch` clears the flag. Used by the
/// phone menu's HOLD TO SWITCH GAMES action so the TV doesn't flash
/// back to the join screen between the old game stopping and the new
/// one booting.
pub async fn post_quit_for_switch() -> Result<(), Refused> {
    let url = format!("{}/api/quit?switch=true", origin());
    do_fetch(&url, "POST", None).await.map(|_| ())
}

/// Phone's SHUT DOWN menu action. Flips the TV launcher into the
/// Farewell screen; the egui side runs its ~3s countdown and then
/// closes the viewport (PLAN 4.15.11). The server stops any game itself.
pub async fn post_shutdown() -> Result<(), Refused> {
    let url = format!("{}/api/shutdown", origin());
    do_fetch(&url, "POST", None).await.map(|_| ())
}

/// Phone's CONFIGURE GAMES admin action (PLAN 16.9.3). Opens RPCS3's full
/// settings GUI on the TV so a grown-up can edit a game's Custom Configuration
/// with the HTPC keyboard/mouse; the server minimises the launcher meanwhile and
/// broadcasts `Event::Rpcs3SettingsChanged`. Refused (409) while a game is
/// running or on the mock platform.
pub async fn post_open_rpcs3_settings() -> Result<(), Refused> {
    let url = format!("{}/api/rpcs3/settings", origin());
    do_fetch(&url, "POST", None).await.map(|_| ())
}

async fn do_fetch(url: &str, method: &str, body: Option<&str>) -> Result<String, Refused> {
    match fetch_status(url, method, body)
        .await
        .map_err(Refused::Failed)?
    {
        (200..=299, text) => Ok(text),
        (status, text) => Err(refusal(status, &text)),
    }
}

/// The reply's status and body, for a caller that reads a refusal's. Every
/// request goes through here; the browser adds the pairing cookie itself.
pub(crate) async fn fetch_status(
    url: &str,
    method: &str,
    body: Option<&str>,
) -> Result<(u16, String), String> {
    let opts = RequestInit::new();
    opts.set_method(method);
    if let Some(b) = body {
        opts.set_body(&JsValue::from_str(b));
    }
    let req = Request::new_with_str_and_init(url, &opts).map_err(js_err)?;
    if body.is_some() {
        req.headers()
            .set("Content-Type", "application/json")
            .map_err(js_err)?;
    }
    let window = web_sys::window().ok_or_else(|| "no window".to_string())?;
    let resp_val = JsFuture::from(window.fetch_with_request(&req))
        .await
        .map_err(js_err)?;
    let resp: Response = resp_val.dyn_into().map_err(js_err)?;
    let status = resp.status();
    pairing::web::status_came(status);
    let text = JsFuture::from(resp.text().map_err(js_err)?)
        .await
        .map_err(js_err)?;
    Ok((status, text.as_string().unwrap_or_default()))
}

fn js_err(v: JsValue) -> String {
    v.as_string().unwrap_or_else(|| format!("{:?}", v))
}

// `dyn_into` is from wasm_bindgen's JsCast trait.
use wasm_bindgen::JsCast;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_reply_is_read_or_is_no_answer() {
        let body = r#"{"build_token":"abc","paired":false}"#;
        assert_eq!(
            version_said(200, body),
            ServerSaid::Version {
                build_token: "abc".into(),
                paired: false
            }
        );
        assert!(matches!(
            version_said(200, r#"{"build_token":"abc","paired":true}"#),
            ServerSaid::Version { paired: true, .. }
        ));
        for (status, body) in [
            (500, body),
            (200, ""),
            (200, "<html>"),
            (200, r#"{"build_token":"abc"}"#),
        ] {
            assert_eq!(
                version_said(status, body),
                ServerSaid::Unreachable,
                "{body}"
            );
        }
    }

    fn refused(status: u16, body: &str) -> LaunchRefused {
        launch_outcome(status, body).expect_err("refused")
    }

    #[test]
    fn a_refusal_with_a_sentence_is_shown_as_it_is() {
        for status in [404, 409, 500] {
            assert_eq!(
                refused(status, r#"{"message":"The RPCS3 folder is missing."}"#),
                LaunchRefused::Reason("The RPCS3 folder is missing.".into())
            );
        }
        assert_eq!(launch_outcome(202, "launched"), Ok(()));
    }

    #[test]
    fn anything_else_keeps_the_status_wording() {
        for body in [
            "",
            "unknown serial",
            "<html><body><h1>502 Bad Gateway</h1></body></html>",
            r#"{"message":""}"#,
            r#"{"message":"  \n "}"#,
            r#"{"message":7}"#,
            r#"{"error":"no"}"#,
        ] {
            assert_eq!(
                refused(502, body),
                LaunchRefused::Failed("HTTP 502".into()),
                "{body}"
            );
        }
    }

    #[test]
    fn every_route_keeps_a_sentence_it_was_sent() {
        let folder = r#"{"message":"The RPCS3 folder is missing."}"#;
        assert_eq!(
            refusal(409, folder).toast("x"),
            "The RPCS3 folder is missing."
        );
        assert_eq!(
            refusal(409, "stop the running game before opening RPCS3 settings"),
            Refused::Status(409)
        );
    }

    #[test]
    fn a_409_that_names_a_game_is_that_game_starting() {
        let body = r#"{"serial":"BLUS30968","display_name":"Skylanders: Giants"}"#;
        assert!(
            matches!(refused(409, body), LaunchRefused::Starting(g) if g.serial == "BLUS30968")
        );
        // Only a 409 says that.
        assert_eq!(refused(500, body), LaunchRefused::Failed("HTTP 500".into()));
    }

    #[test]
    fn a_lockout_is_a_403_that_names_the_seconds() {
        let body = |secs: &str| format!(r#"{{"message":"Locked.","retry_after_secs":{secs}}}"#);
        for secs in [1, 5, 47] {
            assert_eq!(
                unlock_refusal(403, &body(&secs.to_string())),
                UnlockRefused::Locked {
                    secs,
                    toast: "Locked.".into()
                }
            );
        }
        // The number is the field's, not one in the sentence.
        assert_eq!(
            unlock_refusal(403, r#"{"message":"Wait 30s","retry_after_secs":4}"#),
            UnlockRefused::Locked {
                secs: 4,
                toast: "Wait 30s".into()
            }
        );
    }

    #[test]
    fn a_404_is_a_profile_that_is_gone() {
        let body = r#"{"message":"Gone."}"#;
        assert_eq!(
            unlock_refusal(404, body),
            UnlockRefused::Gone {
                toast: "Gone.".into()
            }
        );
        assert!(refusal(404, body).profile_gone());
        // Any other status leaves the profile where it is, and so does a 404
        // that says nothing.
        for status in [400, 403, 409, 500] {
            assert!(!refusal(status, body).profile_gone(), "{status}");
        }
        assert!(!refusal(404, "").profile_gone());
        assert!(!Refused::Failed("no reply".into()).profile_gone());
        assert!(matches!(
            unlock_refusal(404, ""),
            UnlockRefused::Failed { .. }
        ));
    }

    #[test]
    fn anything_else_starts_no_countdown() {
        for (status, body) in [
            (403, r#"{"message":"That PIN didn't work. Try again."}"#),
            (403, "wrong pin"),
            // What an older server answered a lockout with.
            (403, "too many attempts; locked out"),
            (403, "locked out; retry in 5s"),
            (403, r#"{"message":"too many, 429"}"#),
            (403, r#"{"message":"Locked.","retry_after_secs":0}"#),
            (403, r#"{"message":"Locked.","retry_after_secs":"5"}"#),
            (500, r#"{"message":"Locked.","retry_after_secs":5}"#),
        ] {
            assert!(
                matches!(unlock_refusal(status, body), UnlockRefused::Failed { .. }),
                "{status} {body}"
            );
        }
    }

    #[test]
    fn a_refused_pin_shows_the_servers_sentence_and_nothing_in_front() {
        assert_eq!(
            unlock_refusal(403, r#"{"message":"That PIN didn't work. Try again."}"#),
            UnlockRefused::Failed {
                toast: "That PIN didn't work. Try again.".into()
            }
        );
    }

    #[test]
    fn a_refused_pin_with_no_sentence_says_what_was_being_done() {
        for body in ["", "wrong pin"] {
            assert_eq!(
                unlock_refusal(403, body),
                UnlockRefused::Failed {
                    toast: "Unlock failed: HTTP 403".into()
                },
                "{body:?}"
            );
        }
    }

    #[test]
    fn a_long_sentence_is_cut_on_a_character() {
        let body = |n: usize| format!(r#"{{"message":"{}"}}"#, "\u{e9}".repeat(n));
        assert_eq!(
            refused(500, &body(REASON_MAX_CHARS)),
            LaunchRefused::Reason("\u{e9}".repeat(REASON_MAX_CHARS))
        );
        assert_eq!(
            refused(500, &body(5000)),
            LaunchRefused::Reason(format!("{}\u{2026}", "\u{e9}".repeat(REASON_MAX_CHARS)))
        );
    }

    /// The server holds a figure's refusal to this length
    /// (`every_refusal_fits_the_phones_toast`).
    #[test]
    fn a_sentence_of_two_hundred_characters_is_shown_whole() {
        let sentence = "a".repeat(200);
        let body = json!({ "message": sentence }).to_string();
        assert_eq!(refusal(409, &body).toast("x"), sentence);
    }

    #[test]
    fn a_refusal_is_the_servers_sentence_and_otherwise_the_status() {
        assert_eq!(
            refusal(409, r#"{"message":"Spyro can't be placed yet."}"#),
            Refused::Said {
                status: 409,
                sentence: "Spyro can't be placed yet.".into()
            }
        );
        // Callers tell a busy slot from a failure by the number.
        assert_eq!(refusal(429, "slot busy").status(), Some(429));
        assert_eq!(
            refusal(409, r#"{"serial":"BLUS30968"}"#),
            Refused::Status(409)
        );
    }

    #[test]
    fn a_sentence_has_nothing_in_front_and_only_its_absence_does() {
        let said = r#"{"message":"Quit the game first, then open the settings."}"#;
        assert_eq!(
            refusal(409, said).toast("Couldn't open RPCS3 settings"),
            "Quit the game first, then open the settings."
        );
        assert_eq!(refusal(409, said).status(), Some(409));
        assert_eq!(
            refusal(500, "oops").toast("Quit failed"),
            "Quit failed: HTTP 500"
        );
        assert_eq!(
            Refused::Failed("offline".into()).toast("Quit failed"),
            "Quit failed: offline"
        );
    }
}
