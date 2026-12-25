//! Skylander Portal — phone SPA.
//!
//! MVP (Phase 2): connect to the server's WS, show the full figure collection,
//! let the user tap a slot → pick a figure → watch the slot flip
//! Loading → Loaded. The Skylanders aesthetic polish pass comes in Phase 3.

mod api;
pub mod components;
pub mod dev_log;
mod model;
mod pairing;
mod pwa;
mod screens;
mod ws;

use leptos::prelude::*;

use crate::api::{ask_for_games, check_pairing, BUILD_TOKEN};
use crate::components::{
    ConnectionLost, GameCrashScreen, Header, KaosOverlay, PairingRequired, Rpcs3SettingsOverlay,
    StaleVersion,
};
use crate::model::{
    Category, ConnState, Element, GameLaunched, GameOfOrigin, InstalledGame, PublicProfile, Slot,
    SlotState, UnlockedProfile, SLOT_COUNT,
};
use crate::pairing::Screen;
use crate::screens::*;

/// A session that got forcibly evicted (server sent `Event::TakenOver`).
/// When this is `Some`, the phone renders the Kaos takeover screen instead
/// of the normal profile/game/portal flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TakeoverReason {
    /// The session that lost its seat, so a repeat can be told from a new one.
    pub session_id: u64,
    pub by_kaos: String,
    /// Wall-clock seconds the kickback button should stay greyed
    /// out before a reload could even reach a free seat. Captured
    /// from `Event::TakenOver`'s `cooldown_remaining_secs` at the
    /// instant we received it; the overlay component re-runs a
    /// 1Hz timer from there. PLAN 8.2a.
    pub cooldown_remaining_secs: u32,
}

/// Pending "Resume last setup?" offer from `Event::ResumePrompt`. Set on
/// unlock when the profile has a saved layout; cleared when the user picks
/// "Resume" or "Start fresh" (or just dismisses).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResumeOffer {
    pub slots: Vec<SlotState>,
}

/// Pending Kaos mid-game swap (PLAN 8.2b.5). Set when the server
/// broadcasts `Event::KaosTaunt`; cleared by a 5s auto-dismiss timer
/// inside the overlay component, or on manual tap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KaosSwapAnnouncement {
    pub taunt: String,
    /// Profile id whose slot got swapped. Today the overlay shows
    /// the same copy for everyone; surfacing the id here lets a
    /// future refinement tint the overlay in the target player's
    /// colour so co-op players can tell it's Alice's figure that
    /// was yanked, not Bob's.
    #[allow(dead_code)]
    pub profile_id: String,
}

/// The emulator died or hung. Set when the server broadcasts
/// `Event::GameCrashed` (terminal — PLAN 4.15.14) or `Event::GameRecovering`
/// (transient auto-recovery — PLAN 16.7.2/.3); cleared when a new
/// `GameChanged { current: Some(_) }` arrives or the user taps "RETURN TO
/// GAMES" in the terminal overlay. The `message` is the short diagnostic the
/// server produced (`"<Game> exited unexpectedly"` / `"… stopped responding"`);
/// rendered underneath the heading for players who want context.
///
/// `recovering` switches `GameCrashScreen` between its two forms: `true` →
/// transient "RECONNECTING…" (spinner, no action button, the server is
/// relaunching); `false` → terminal "GAME CRASHED" (RETURN TO GAMES button).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GameCrashReason {
    pub message: String,
    pub recovering: bool,
}

/// In-flight "reset this figure to a fresh copy?" prompt. Set when the user
/// taps RESET on a loaded slot OR on the figure-detail screen; cleared on
/// cancel, fire, or modal dismiss.
///
/// `slot` is 1-indexed when present (matches the server route for
/// slot-context reset). `None` means the figure is being reset from the
/// figure-detail screen with no portal involvement — the modal routes to
/// the figure-keyed endpoint instead. `profile_id` is required in both
/// cases (the server keys working copies by `(profile_id, figure_id)`).
/// `display_name` is what the modal heading uses ("All of <NAME>'s
/// treasure ...").
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResetTarget {
    pub slot: Option<u8>,
    pub profile_id: String,
    pub figure_id: String,
    pub display_name: String,
}

/// Direction of the most recent screen-stack transition. Drives the
/// per-screen entrance animation (slide-up for going deeper, slide-down
/// for coming back). Set by effects that watch `unlocked_profile` and
/// `current_game` for None↔Some flips. PLAN 4.14.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NavDir {
    Forward,
    Back,
}
impl NavDir {
    fn class(self) -> &'static str {
        match self {
            NavDir::Forward => "screen-fwd",
            NavDir::Back => "screen-back",
        }
    }
}

#[component]
pub fn App() -> impl IntoView {
    // Before any request: what the server says about this browser lands here.
    let screen = RwSignal::new(Screen::default());
    pairing::web::start(screen);
    // Asked at mount and after every WS reconnect: a restarted server with a
    // new build shows as a stale page within seconds.
    let run_version_check = move || {
        leptos::task::spawn_local(async move {
            check_pairing().await;
        });
    };
    run_version_check();
    let pairing_required: Signal<bool> = Signal::derive(move || screen.get() == Screen::Pairing);
    let stale_version_visible: Signal<bool> =
        Signal::derive(move || matches!(screen.get(), Screen::Stale { .. }));
    let server_build_token: Signal<Option<String>> = Signal::derive(move || match screen.get() {
        Screen::Stale { server_token } => Some(server_token),
        _ => None,
    });
    // Fire up the phone→server log forwarder. Mirrors console output to
    // the launcher process so on-device debugging doesn't need a Mac +
    // Web Inspector. See `dev_log.rs`.
    dev_log::start_flusher();

    let portal = RwSignal::new(empty_portal());
    let picking_for = RwSignal::new(None::<u8>);
    let conn = RwSignal::new(ConnState::Connecting);
    let toasts = RwSignal::new(Vec::<ToastMsg>::new());
    let element_filter = RwSignal::new(None::<Element>);
    let game_filter = RwSignal::new(None::<GameOfOrigin>);
    let category_filter = RwSignal::new(None::<Category>);
    let search = RwSignal::new(String::new());
    let current_game = RwSignal::new(None::<GameLaunched>);
    let unlocked_profile = RwSignal::new(None::<UnlockedProfile>);
    let takeover = RwSignal::new(None::<TakeoverReason>);
    let kaos_swap = RwSignal::new(None::<KaosSwapAnnouncement>);
    let resume_offer = RwSignal::new(None::<ResumeOffer>);
    let game_crash = RwSignal::new(None::<GameCrashReason>);
    // PLAN 16.9.3 — true while RPCS3's settings GUI is open on the TV (set by the
    // WS `Rpcs3SettingsChanged` handler). Drives the "configuring on the TV…"
    // overlay; the portal is unavailable for its duration.
    let rpcs3_settings_open = RwSignal::new(false);
    // The game another phone is booting, for the picker to mark.
    let starting = RwSignal::new(None::<String>);
    let folder_missing = RwSignal::new(false);
    let reset_target = RwSignal::new(None::<ResetTarget>);
    let menu_open = RwSignal::new(false);
    // Konami-gate trigger shared between the kebab menu's MANAGE PROFILES action
    // and the ProfilePicker that owns the gate UI. Set from MenuOverlay,
    // read+reset inside ProfilePicker.
    let manage_gate = RwSignal::new(false);
    let nav_dir = RwSignal::new(NavDir::Forward);
    // Bumps on every profile CRUD so the ProfilePicker re-fetches.
    let profiles_epoch = RwSignal::new(0u32);
    // Flat list of known profiles, refreshed on mount and every time
    // `profiles_epoch` bumps. Read by the portal's per-slot ownership
    // indicator (PLAN 4.18.17) which resolves `placed_by` → color +
    // initial so both co-op players can tell whose figure is whose.
    let known_profiles: RwSignal<Vec<PublicProfile>> = RwSignal::new(Vec::new());
    Effect::new(move |_| {
        // Track so a CRUD bump re-fetches. The initial run hits the
        // server once on mount; subsequent runs only on explicit bumps.
        let _ = profiles_epoch.get();
        leptos::task::spawn_local(async move {
            known_profiles.set(api::fetch_profiles().await);
        });
    });
    // Failed-WS-reconnect counter (written by ws.rs, read by ConnectionLost
    // to decide when to surface the manual TRY AGAIN button) and a bump
    // counter the user fires from that button (watched by ws.rs to cancel
    // the pending backoff and reconnect immediately). PLAN 4.18.21.
    let reconnect_attempts = RwSignal::new(0u32);
    let manual_retry = RwSignal::new(0u32);
    // PLAN 11.14 — bumps on every WS `Event::FigureUpdated`. figure_detail
    // subscribes alongside its local `stats_rev` so cross-phone edits +
    // the local same-phone race both surface in the stats strip.
    let figure_updates_rev = RwSignal::new(0u32);

    // Re-fetch the figure list whenever the current game changes —
    // the server filters `/api/figures` by what's compatible with the
    // running game, so a stale list (fetched before launch, or
    // fetched while a different game was running) shows figures the
    // current game doesn't support. Tracking `current_game` inside
    // the LocalResource fetcher kicks a refresh on every transition.
    // Chris flagged 2026-04-25 ("still seeing sensei in Trap Team").
    // And on a change of profile: which figures can be placed depends on the
    // files it already has. A memo, since every reconnect repeats the profile.
    let profile_id = Memo::new(move |_| unlocked_profile.get().map(|p| p.id));
    let figures = LocalResource::new(move || {
        let _ = current_game.get();
        let _ = profile_id.get();
        api::fetch_figures()
    });
    // `None` until the socket has said.
    let games = RwSignal::new(None::<Vec<InstalledGame>>);

    // The current game comes down the socket with the rest of the state. A
    // REST read beside it could land after a newer event and undo it.
    ws::connect(
        portal,
        conn,
        toasts,
        current_game,
        unlocked_profile,
        takeover,
        resume_offer,
        game_crash,
        reconnect_attempts,
        manual_retry,
        kaos_swap,
        figure_updates_rev,
        rpcs3_settings_open,
        starting,
        folder_missing,
        games,
    );

    // Watch `conn` for transitions into Connected (i.e. WS onopen after
    // any reconnect or the initial boot) and re-fire the version
    // handshake. Uses a Cell-held prior state so every transition
    // fires once — not on unrelated re-renders.
    {
        use std::cell::Cell;
        let prev = Cell::new(conn.get_untracked());
        Effect::new(move |_| {
            let now = conn.get();
            let was = prev.replace(now);
            if matches!(now, ConnState::Connected) && !matches!(was, ConnState::Connected) {
                run_version_check();
                // A phone that was asleep may have missed a drive going in.
                if current_game.get_untracked().is_none() {
                    leptos::task::spawn_local(ask_for_games());
                }
            }
        });
    }

    // Track depth-stack direction for screen entrance animations.
    // unlocked_profile None→Some and current_game None→Some are "deeper";
    // the reverse flips are "back". Effects use Cell to remember prior
    // value so we can detect the direction of change without a separate
    // signal. PLAN 4.14.1.
    {
        use std::cell::Cell;
        let prev_unlocked = Cell::new(unlocked_profile.get_untracked().is_some());
        Effect::new(move |_| {
            let now = unlocked_profile.get().is_some();
            if now != prev_unlocked.get() {
                nav_dir.set(if now { NavDir::Forward } else { NavDir::Back });
                prev_unlocked.set(now);
            }
        });
        let prev_game = Cell::new(current_game.get_untracked().is_some());
        Effect::new(move |_| {
            let now = current_game.get().is_some();
            if now != prev_game.get() {
                nav_dir.set(if now { NavDir::Forward } else { NavDir::Back });
                prev_game.set(now);
            }
        });
    }

    // PLAN 4.18.29: reset browser filters on any game change. The search
    // field + element/game/category drill-downs persist across game
    // transitions by default (they live at app level), which means a
    // query typed while Giants was booted keeps filtering the library
    // after switching to Trap Team. Fire an Effect that clears all four
    // on every `current_game` transition *after* the app's initial mount,
    // so booting into an already-running game doesn't clobber a fresh
    // Signal value the user never touched. Compares by serial so
    // re-picking the same game (unlikely but harmless) is a no-op.
    {
        use std::cell::{Cell, RefCell};
        let first_run = Cell::new(true);
        let prev_serial: RefCell<Option<String>> =
            RefCell::new(current_game.get_untracked().map(|g| g.serial));
        Effect::new(move |_| {
            let now_serial = current_game.get().map(|g| g.serial);
            if first_run.replace(false) {
                *prev_serial.borrow_mut() = now_serial;
                return;
            }
            let prev = prev_serial.replace(now_serial.clone());
            if prev != now_serial {
                search.set(String::new());
                element_filter.set(None);
                game_filter.set(None);
                category_filter.set(None);
            }
        });
    }

    // Helper: capture nav_dir at the moment the wrapper mounts so the class
    // (and its CSS animation) reflects the direction of the transition that
    // brought this screen on-screen, not subsequent direction changes.
    let screen_cls = move |extra: &str| {
        let dir = nav_dir.get_untracked().class();
        format!("screen {dir} {extra}")
    };

    view! {
        <div class="app">
            <MagicDust />
            <Header conn current_game unlocked_profile menu_open />
            // Modal stacking per `docs/aesthetic/navigation.md` §3.8:
            //   1. ConnectionLost  (rendered last → highest z; preempts all)
            //   2. GameCrashed     (full-screen, preempts takeover + normal flow)
            //   3. KaosTakeover    (below)
            // GameCrashed is placed *outside* takeover so a crash during a
            // takeover still wins — the portal is dead, nothing else matters.
            // ConnectionLost lives outside this Show stack entirely (see the
            // bottom of this view) so it can overlay any of these states
            // without restructuring the route flow.
            <Show
                when=move || game_crash.get().is_none()
                fallback=move || view! {
                    <div class={screen_cls("screen-game-crash")}>
                        <GameCrashScreen game_crash current_game toasts />
                    </div>
                }
            >
            <Show
                when=move || takeover.get().is_none() && kaos_swap.get().is_none()
                fallback=move || view! {
                    <div class={screen_cls("screen-takeover")}>
                        <KaosOverlay takeover kaos_swap />
                    </div>
                }
            >
            <Show
                when=move || unlocked_profile.get().is_some()
                fallback=move || view! {
                    <div class={screen_cls("screen-profile-picker")}>
                        <ProfilePicker toasts profiles_epoch manage_gate />
                    </div>
                }
            >
            <Show
                when=move || current_game.get().is_some()
                fallback=move || view! {
                    <div class={screen_cls("screen-game-picker")}>
                        <GamePicker games toasts starting folder_missing />
                    </div>
                }
            >
                <div class={screen_cls("screen-portal")}>
                    <Picking picking_for />
                    <Portal portal picking_for known_profiles />
                    <Suspense fallback=|| view! { <div class="empty-msg">"Loading figures…"</div> }>
                        {move || figures.get().map(|figs| view! {
                            <Browser
                                figures=figs.take()
                                picking_for
                                portal
                                element_filter
                                game_filter
                                category_filter
                                search
                                toasts
                                unlocked_profile
                                reset_target
                                figure_updates_rev
                            />
                        })}
                    </Suspense>
                </div>
            </Show>
            </Show>
            </Show>
            </Show>
            // PLAN 11.15 — only surface the resume prompt once a game
            // has actually launched. Server emits `ResumePrompt` on
            // profile unlock, but RPCS3 isn't up yet so RESUME would
            // fire `post_load`s into a 500. Modal stays queued in
            // `resume_offer` until the user picks + launches a game.
            <Show when=move || resume_offer.get().is_some() && current_game.get().is_some() fallback=|| ()>
                <ResumeModal resume_offer unlocked_profile toasts />
            </Show>
            <ResetConfirmModal reset_target toasts />
            <Rpcs3SettingsOverlay visible=rpcs3_settings_open />
            <MenuOverlay
                open=menu_open
                unlocked_profile
                current_game
                manage_gate
                toasts
            />
            <ToastStack toasts />
            <ConnectionLost reconnect_attempts manual_retry />
            // PairingRequired + StaleVersion render LAST so they sit
            // above everything else in the stacking context. Both are
            // blocking — when either is visible, no other surface can
            // do useful work (an unpaired phone is refused; a stale bundle
            // would misbehave unpredictably), so blocking them
            // wholesale is the honest UX.
            <PairingRequired visible=pairing_required />
            <StaleVersion
                visible=stale_version_visible
                local=BUILD_TOKEN
                server=server_build_token
            />
        </div>
    }
}

/// Sparse floating-particle ambient layer (PLAN 4.5.2). Pure-CSS animation
/// per particle; positions and timings are randomised once at App mount so
/// each load has a slightly different rhythm. 24 particles is sparse enough
/// to feel ambient without competing with content.
#[component]
fn MagicDust() -> impl IntoView {
    let particles: Vec<String> = (0..24)
        .map(|_| {
            let left = js_sys::Math::random() * 100.0;
            let size = 1.5 + js_sys::Math::random() * 2.5;
            let dur = 14.0 + js_sys::Math::random() * 16.0;
            let delay = -(js_sys::Math::random() * dur);
            let drift = js_sys::Math::random() * 40.0 - 20.0;
            let opacity = 0.25 + js_sys::Math::random() * 0.45;
            format!(
                "left:{left:.2}%;width:{size:.2}px;height:{size:.2}px;\
                 --drift:{drift:.1}px;--peak-opacity:{opacity:.2};\
                 animation: dust-float {dur:.1}s {delay:.1}s linear infinite;"
            )
        })
        .collect();
    view! {
        <div class="magic-dust" aria-hidden="true">
            {particles.into_iter().map(|style| view! {
                <span class="dust-particle" style=style></span>
            }.into_any()).collect_view()}
        </div>
    }
}

// ---------- helpers ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum ToastLevel {
    Error,
    Warn,
    Success,
    Info,
}

#[derive(Clone, Debug)]
pub(crate) struct ToastMsg {
    pub(crate) id: u64,
    /// The push that last raised it; only that push's timer takes it down.
    pub(crate) stamp: u64,
    pub(crate) message: String,
    pub(crate) level: ToastLevel,
}

/// Push an error-level toast (default — matches existing call sites).
pub(crate) fn push_toast(toasts: RwSignal<Vec<ToastMsg>>, message: &str) {
    push_toast_level(toasts, message, ToastLevel::Error);
}

/// Push a toast with an explicit level.
#[allow(dead_code)]
pub(crate) fn push_toast_level(toasts: RwSignal<Vec<ToastMsg>>, message: &str, level: ToastLevel) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let stamp = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    toasts.update(|v| raise_toast(v, message, level, stamp));
    leptos::task::spawn_local(async move {
        gloo_timer(4000).await;
        toasts.update(|v| expire_toast(v, stamp));
    });
}

/// A message already up stays the one toast and takes the new `stamp`, so its
/// time starts over. Two of the same never stack.
fn raise_toast(toasts: &mut Vec<ToastMsg>, message: &str, level: ToastLevel, stamp: u64) {
    match toasts.iter_mut().find(|t| t.message == message) {
        Some(up) => up.stamp = stamp,
        None => toasts.push(ToastMsg {
            id: stamp,
            stamp,
            message: message.to_string(),
            level,
        }),
    }
}

/// The timer started under `stamp` ran out. One started before the message was
/// last raised takes nothing down.
fn expire_toast(toasts: &mut Vec<ToastMsg>, stamp: u64) {
    toasts.retain(|t| t.stamp != stamp);
}

pub(crate) async fn gloo_timer(ms: i32) {
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let cb = Closure::once_into_js(move || {
            let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
        });
        let _ = web_sys::window()
            .unwrap()
            .set_timeout_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), ms);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

pub(crate) fn first_empty_slot(p: &[Slot; SLOT_COUNT]) -> Option<u8> {
    for (i, s) in p.iter().enumerate() {
        if matches!(s.state, SlotState::Empty) {
            return Some(i as u8 + 1);
        }
    }
    None
}

pub(crate) fn empty_portal() -> [Slot; SLOT_COUNT] {
    std::array::from_fn(|_| Slot {
        state: SlotState::Empty,
    })
}

pub(crate) fn element_slug(e: Option<Element>) -> &'static str {
    match e {
        Some(Element::Air) => "air",
        Some(Element::Dark) => "dark",
        Some(Element::Earth) => "earth",
        Some(Element::Fire) => "fire",
        Some(Element::Life) => "life",
        Some(Element::Light) => "light",
        Some(Element::Magic) => "magic",
        Some(Element::Tech) => "tech",
        Some(Element::Undead) => "undead",
        Some(Element::Water) => "water",
        None => "none",
    }
}

pub(crate) fn element_short(e: Option<Element>) -> &'static str {
    match e {
        Some(Element::Air) => "AIR",
        Some(Element::Dark) => "DRK",
        Some(Element::Earth) => "ERT",
        Some(Element::Fire) => "FIR",
        Some(Element::Life) => "LIF",
        Some(Element::Light) => "LGT",
        Some(Element::Magic) => "MAG",
        Some(Element::Tech) => "TEC",
        Some(Element::Undead) => "UND",
        Some(Element::Water) => "WAT",
        None => "—",
    }
}

pub(crate) fn event_target_value(e: &leptos::ev::Event) -> String {
    use wasm_bindgen::JsCast;
    e.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
        .map(|el| el.value())
        .unwrap_or_default()
}

// ---------- entry ----------

#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}

#[cfg(test)]
mod toast_tests {
    use super::*;

    fn said(toasts: &[ToastMsg]) -> Vec<&str> {
        toasts.iter().map(|t| t.message.as_str()).collect()
    }

    #[test]
    fn a_repeated_message_stays_one_toast_and_starts_over() {
        let mut up = Vec::new();
        raise_toast(&mut up, "no", ToastLevel::Error, 0);
        raise_toast(&mut up, "no", ToastLevel::Error, 1);
        assert_eq!(said(&up), ["no"]);
        // The same element on screen.
        assert_eq!(up[0].id, 0);
        // The first push's timer no longer takes it down, the second's does.
        expire_toast(&mut up, 0);
        assert_eq!(said(&up), ["no"]);
        expire_toast(&mut up, 1);
        assert!(up.is_empty());
    }

    #[test]
    fn different_messages_keep_their_own_time() {
        let mut up = Vec::new();
        raise_toast(&mut up, "a", ToastLevel::Error, 0);
        raise_toast(&mut up, "b", ToastLevel::Error, 1);
        expire_toast(&mut up, 0);
        assert_eq!(said(&up), ["b"]);
        // Gone, so the same words are a new toast.
        raise_toast(&mut up, "a", ToastLevel::Error, 2);
        assert_eq!(said(&up), ["b", "a"]);
    }
}
