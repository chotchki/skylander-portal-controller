//! WebSocket client. Connects on mount, auto-reconnects with backoff,
//! deserialises incoming `Event`s and updates the portal signal.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use leptos::prelude::*;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{CloseEvent, MessageEvent, WebSocket};

use crate::api::{
    cached_reclaim_profile, cached_seat_token, forget_unlocked_profile, observe_boot_id,
    remember_seat_token, remember_unlocked_profile, set_session_id,
};
use crate::model::{
    ConnState, Event, GameLaunched, InstalledGame, Slot, SlotState, UnlockedProfile, SLOT_COUNT,
};
use crate::{
    dev_log, dev_warn, push_toast, GameCrashReason, KaosSwapAnnouncement, ResumeOffer,
    TakeoverReason, ToastMsg,
};

/// Pending backoff timer handle. Tracked so a manual TRY AGAIN can cancel
/// the in-flight wait and reconnect immediately. Single-threaded WASM so
/// `Rc<Cell<_>>` is fine; never crosses a thread.
type PendingTimer = Rc<Cell<Option<i32>>>;

thread_local! {
    /// The page's one socket.
    static SOCKET: RefCell<Option<WebSocket>> = const { RefCell::new(None) };
}

/// Makes `ws` the page's socket and shuts the one before it. TRY AGAIN can come
/// while a try is still in flight, and both would present the same seat token:
/// the server gives the seat to the later one and tells the earlier it was
/// taken over, which this page must not hear about itself.
fn replace_socket(ws: &WebSocket) {
    let Some(old) = SOCKET.with(|s| s.borrow_mut().replace(ws.clone())) else {
        return;
    };
    old.set_onopen(None);
    old.set_onmessage(None);
    old.set_onclose(None);
    old.set_onerror(None);
    let _ = old.close();
}

/// The server's close code for a socket whose session another socket took
/// (another tab of this browser, or a copy of its token).
const CLOSE_REPLACED: u16 = 4001;

/// Reconnecting with the same token would take the seat straight back, and the
/// two would trade it forever. KICK BACK IN is how this page returns.
fn reconnects_after(close_code: u16) -> bool {
    close_code != CLOSE_REPLACED
}

/// `/ws`'s query: the seat token gets this phone's own session back, the
/// profile id a ghost of it when the token no longer does. Both are
/// URL-encoded by the caller.
fn ws_query(token: Option<&str>, profile: Option<&str>) -> String {
    let parts: Vec<String> = [("reclaim", profile), ("token", token)]
        .into_iter()
        .filter_map(|(key, value)| value.map(|v| format!("{key}={v}")))
        .collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!("?{}", parts.join("&"))
    }
}

/// How long to wait before try number `attempt`: 500 ms doubling, 8 s at most.
/// A drop starts at try 1.
fn retry_delay_ms(attempt: u32) -> u32 {
    500u32.saturating_mul(1 << attempt.min(4))
}

/// The try that follows a socket closing. One the server said Welcome on was a
/// reconnect, so the ladder starts over. Opening isn't enough: a server that is
/// restarting, or turns the phone away, can take a socket and shut it at once,
/// and that phone has to keep backing off.
fn next_attempt(attempt: u32, welcomed: bool) -> u32 {
    if welcomed {
        1
    } else {
        attempt.saturating_add(1)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn connect(
    portal: RwSignal<[Slot; SLOT_COUNT]>,
    conn: RwSignal<ConnState>,
    toasts: RwSignal<Vec<ToastMsg>>,
    current_game: RwSignal<Option<GameLaunched>>,
    unlocked_profile: RwSignal<Option<UnlockedProfile>>,
    takeover: RwSignal<Option<TakeoverReason>>,
    resume_offer: RwSignal<Option<ResumeOffer>>,
    game_crash: RwSignal<Option<GameCrashReason>>,
    reconnect_attempts: RwSignal<u32>,
    manual_retry: RwSignal<u32>,
    kaos_swap: RwSignal<Option<KaosSwapAnnouncement>>,
    // PLAN 11.14 — bumps on every WS `Event::FigureUpdated` so
    // figure_detail's stats LocalResource refetches without
    // depending on the local edit-save callback path. Covers both
    // cross-phone edits and the local same-phone race where the
    // callback fires before the working copy hits disk.
    figure_updates_rev: RwSignal<u32>,
    // PLAN 16.9.3 — set true/false on `Event::Rpcs3SettingsChanged` so the
    // "configuring on the TV…" overlay shows while RPCS3's settings GUI is open.
    rpcs3_settings_open: RwSignal<bool>,
    starting: RwSignal<Option<String>>,
    folder_missing: RwSignal<bool>,
    games: RwSignal<Option<Vec<InstalledGame>>>,
) {
    let pending: PendingTimer = Rc::new(Cell::new(None));

    // Manual retry: when the UI bumps `manual_retry`, cancel the pending
    // backoff timer (if any) and reconnect immediately. The Effect's prev
    // arg lets us only act on changes after the initial run, so mounting
    // the component doesn't trigger a spurious reconnect.
    {
        let pending = pending.clone();
        Effect::new(move |prev: Option<u32>| {
            let now = manual_retry.get();
            if let Some(p) = prev {
                if now != p {
                    cancel_pending_timer(&pending);
                    reconnect_attempts.set(0);
                    spawn_connect(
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
                        pending.clone(),
                        0,
                    );
                }
            }
            now
        });
    }

    spawn_connect(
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
        pending,
        0,
    );
}

fn cancel_pending_timer(pending: &PendingTimer) {
    if let Some(handle) = pending.take() {
        if let Some(window) = web_sys::window() {
            window.clear_timeout_with_handle(handle);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_connect(
    portal: RwSignal<[Slot; SLOT_COUNT]>,
    conn: RwSignal<ConnState>,
    toasts: RwSignal<Vec<ToastMsg>>,
    current_game: RwSignal<Option<GameLaunched>>,
    unlocked_profile: RwSignal<Option<UnlockedProfile>>,
    takeover: RwSignal<Option<TakeoverReason>>,
    resume_offer: RwSignal<Option<ResumeOffer>>,
    game_crash: RwSignal<Option<GameCrashReason>>,
    reconnect_attempts: RwSignal<u32>,
    manual_retry: RwSignal<u32>,
    kaos_swap: RwSignal<Option<KaosSwapAnnouncement>>,
    // PLAN 11.14 — bumps on every WS `Event::FigureUpdated` so
    // figure_detail's stats LocalResource refetches without
    // depending on the local edit-save callback path. Covers both
    // cross-phone edits and the local same-phone race where the
    // callback fires before the working copy hits disk.
    figure_updates_rev: RwSignal<u32>,
    rpcs3_settings_open: RwSignal<bool>,
    starting: RwSignal<Option<String>>,
    folder_missing: RwSignal<bool>,
    games: RwSignal<Option<Vec<InstalledGame>>>,
    pending: PendingTimer,
    attempt: u32,
) {
    let loc = web_sys::window().unwrap().location();
    let host = loc.host().unwrap_or_else(|_| "localhost".into());
    let scheme = if loc.protocol().unwrap_or_default() == "https:" {
        "wss://"
    } else {
        "ws://"
    };
    // What we kept from before (PLAN 8.1.3 phone-side). URL-encode defensively
    // even though both are alphanumeric today; a future format shouldn't break
    // the handshake.
    let encoded = |v: String| String::from(js_sys::encode_uri_component(&v));
    let profile = cached_reclaim_profile().map(encoded);
    let token = cached_seat_token().map(encoded);
    let url = format!(
        "{scheme}{host}/ws{}",
        ws_query(token.as_deref(), profile.as_deref())
    );

    // Not the URL: it holds the seat token.
    dev_log!("[ws] spawn_connect attempt={attempt}");
    conn.set(ConnState::Connecting);
    let ws = match WebSocket::new(&url) {
        Ok(w) => w,
        Err(_) => {
            schedule_reconnect(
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
                pending,
                attempt,
            );
            return;
        }
    };
    replace_socket(&ws);

    // onopen — successful connection clears the attempt counter so the
    // next disconnect's overlay starts fresh (TRY AGAIN won't be premature).
    {
        let conn = conn;
        let on_open = Closure::<dyn FnMut()>::new(move || {
            dev_log!(
                "[ws] onopen — attempts→0 (was {})",
                reconnect_attempts.get_untracked()
            );
            conn.set(ConnState::Connected);
            reconnect_attempts.set(0);
        });
        ws.set_onopen(Some(on_open.as_ref().unchecked_ref()));
        on_open.forget();
    }

    // Set by this socket's Welcome, read when it closes.
    let welcomed = Rc::new(Cell::new(false));

    // onmessage
    {
        let welcomed = welcomed.clone();
        let portal = portal;
        let toasts = toasts;
        let current_game = current_game;
        let unlocked_profile = unlocked_profile;
        let takeover = takeover;
        let on_msg = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            if let Some(text) = e.data().as_string() {
                match serde_json::from_str::<Event>(&text) {
                    Ok(Event::Welcome {
                        session_id,
                        boot_id,
                        token,
                    }) => {
                        // Ahead of the reload below, which then comes back to
                        // this very session.
                        remember_seat_token(&token);
                        // Server restart detection: if the boot id changed
                        // from a known prior, reload the page so any cached
                        // UI state (unlocked profile, current screen, etc.)
                        // can't drift from the server's empty post-restart
                        // state. First connect after page load just stores
                        // the id. Also clear the reclaim hint — the
                        // server's ghost registry is empty after a restart,
                        // so leaving the hint around would just trigger
                        // wrong-profile claim attempts.
                        if observe_boot_id(boot_id) {
                            dev_log!("[ws] boot_id changed → server restarted, reloading");
                            forget_unlocked_profile();
                            if let Some(loc) = web_sys::window().map(|w| w.location()) {
                                let _ = loc.reload();
                            }
                            return;
                        }
                        welcomed.set(true);
                        set_session_id(session_id);
                        // A Welcome opens the server's account of where
                        // things stand (on every connect, and again if this
                        // socket fell behind). A crash screen it doesn't
                        // repeat is over.
                        if game_crash.get_untracked().is_some() {
                            game_crash.set(None);
                        }
                        // Expose the session id in the DOM so e2e tests can
                        // look it up without calling into WASM. Harmless to
                        // production — just an extra `data-` attr on <body>.
                        if let Some(body) = web_sys::window()
                            .and_then(|w| w.document())
                            .and_then(|d| d.body())
                        {
                            let _ = body.set_attribute("data-session-id", &session_id.to_string());
                        }
                    }
                    Ok(Event::PortalSnapshot { slots }) => {
                        let mut arr: [Slot; SLOT_COUNT] = std::array::from_fn(|_| Slot {
                            state: SlotState::Empty,
                        });
                        for (i, s) in slots.into_iter().take(SLOT_COUNT).enumerate() {
                            arr[i] = Slot { state: s };
                        }
                        portal.set(arr);
                    }
                    Ok(Event::SlotChanged { slot, state }) => {
                        portal.update(|p| {
                            let i = slot as usize;
                            if i < SLOT_COUNT {
                                p[i] = Slot { state };
                            }
                        });
                    }
                    Ok(Event::Error { message }) => {
                        push_toast(toasts, &message);
                    }
                    Ok(Event::GameChanged { current }) => {
                        // A new game booting implicitly dismisses the crash
                        // overlay (we're back up and running). Clearing to
                        // None (game ended) does NOT clear the crash — the
                        // server pushes GameChanged { current: None } right
                        // after GameCrashed, and we want the overlay to stay
                        // until either the user taps "RETURN TO GAMES" or a
                        // new game launches.
                        if current.is_some() {
                            game_crash.set(None);
                        }
                        // Whatever was starting has started, or failed: the
                        // server says `None` for that too.
                        starting.set(None);
                        // Only on a change: a set rebuilds the figure
                        // browser, and every reconnect repeats the game.
                        if current_game.get_untracked() != current {
                            current_game.set(current);
                        }
                    }
                    Ok(Event::GameCrashed { message }) => {
                        // Terminal crash (or auto-recovery gave up) — show the
                        // full overlay with the RETURN TO GAMES action.
                        game_crash.set(Some(GameCrashReason {
                            message,
                            recovering: false,
                        }));
                    }
                    Ok(Event::GameRecovering { message }) => {
                        // Auto-recovery in flight — transient "reconnecting"
                        // overlay (no action button). Dismissed by the
                        // GameChanged { current: Some(_) } the restart emits.
                        game_crash.set(Some(GameCrashReason {
                            message,
                            recovering: true,
                        }));
                    }
                    Ok(Event::Rpcs3FolderChanged { missing }) => {
                        folder_missing.set(missing);
                    }
                    Ok(Event::GamesChanged { games: list }) => {
                        // Only on a change: a set rebuilds the cards, and
                        // every reconnect repeats the list.
                        if games.with_untracked(|held| held.as_ref() != Some(&list)) {
                            games.set(Some(list));
                        }
                    }
                    Ok(Event::Rpcs3SettingsChanged { open }) => {
                        // RPCS3's settings GUI opened/closed on the TV (PLAN
                        // 16.9.3). While open the portal is unavailable; the
                        // "configuring on the TV…" overlay covers the phone.
                        rpcs3_settings_open.set(open);
                    }
                    Ok(Event::ProfileChanged {
                        session_id,
                        profile,
                    }) => {
                        // Session-filtered: only apply if it's addressed to us.
                        // Other phones' unlock changes don't affect this client.
                        if Some(session_id) == crate::api::current_session_id() {
                            // Reclaim-hint maintenance (PLAN 8.1.3
                            // phone-side): cache the profile id while
                            // unlocked so a future WS reconnect can adopt
                            // the ghost; clear on lock so we don't keep
                            // hinting after the user stepped away.
                            match &profile {
                                Some(p) => remember_unlocked_profile(&p.id),
                                None => forget_unlocked_profile(),
                            }
                            unlocked_profile.set(profile);
                        }
                    }
                    Ok(Event::TakenOver {
                        session_id,
                        by_kaos,
                        cooldown_remaining_secs,
                    }) => {
                        // Once a session: the server may repeat it to a phone
                        // that fell behind. A phone that came back as a new
                        // session still shows the old one until it is told.
                        let told = takeover.get_untracked().map(|t| t.session_id);
                        if Some(session_id) == crate::api::current_session_id()
                            && told != Some(session_id)
                        {
                            takeover.set(Some(TakeoverReason {
                                session_id,
                                by_kaos,
                                cooldown_remaining_secs,
                            }));
                        }
                    }
                    Ok(Event::ResumePrompt { session_id, slots }) => {
                        if Some(session_id) == crate::api::current_session_id() {
                            resume_offer.set(Some(ResumeOffer { slots }));
                        }
                    }
                    Ok(Event::KaosTaunt {
                        profile_id,
                        slot: _,
                        old_figure_id: _,
                        new_figure_id: _,
                        taunt,
                    }) => {
                        dev_log!("[ws] kaos taunt: {taunt}");
                        kaos_swap.set(Some(KaosSwapAnnouncement { taunt, profile_id }));
                    }
                    Ok(Event::FigureUpdated {
                        figure_id,
                        level,
                        gold,
                    }) => {
                        // PLAN 11.14 — bump the global revision so any
                        // mounted figure_detail re-fetches stats. Covers
                        // both cross-phone edits and the local
                        // same-phone race (server returns 202 before the
                        // working-copy write hits disk on some
                        // filesystems; the WS arrives strictly after the
                        // write, so this is the reliable refresh signal).
                        dev_log!("[ws] figure_updated: {figure_id} L{level} G{gold}");
                        figure_updates_rev.update(|n| *n = n.wrapping_add(1));
                    }
                    Err(err) => {
                        dev_warn!("bad ws message: {err} — {text}");
                    }
                }
            }
        });
        ws.set_onmessage(Some(on_msg.as_ref().unchecked_ref()));
        on_msg.forget();
    }

    // onclose — reconnect.
    {
        let portal = portal;
        let conn = conn;
        let toasts = toasts;
        let current_game = current_game;
        let unlocked_profile = unlocked_profile;
        let takeover = takeover;
        let resume_offer = resume_offer;
        let game_crash = game_crash;
        let pending = pending;
        let on_close = Closure::<dyn FnMut(CloseEvent)>::new(move |e: CloseEvent| {
            if !reconnects_after(e.code()) {
                dev_log!("[ws] onclose — replaced, staying closed");
                conn.set(ConnState::Disconnected);
                return;
            }
            let prev = reconnect_attempts.get_untracked();
            dev_log!("[ws] onclose — attempts {prev}→{}", prev + 1);
            conn.set(ConnState::Disconnected);
            // Bump the attempt counter so the ConnectionLost overlay can
            // promote the TRY AGAIN button after enough failed retries.
            reconnect_attempts.update(|n| *n = n.saturating_add(1));
            schedule_reconnect(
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
                pending.clone(),
                next_attempt(attempt, welcomed.get()),
            );
        });
        ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
        on_close.forget();
    }

    // onerror — let onclose handle reconnect.
    let on_err = Closure::<dyn FnMut()>::new(move || {
        dev_warn!("[ws] onerror (attempt={attempt})");
    });
    ws.set_onerror(Some(on_err.as_ref().unchecked_ref()));
    on_err.forget();
}

#[allow(clippy::too_many_arguments)]
fn schedule_reconnect(
    portal: RwSignal<[Slot; SLOT_COUNT]>,
    conn: RwSignal<ConnState>,
    toasts: RwSignal<Vec<ToastMsg>>,
    current_game: RwSignal<Option<GameLaunched>>,
    unlocked_profile: RwSignal<Option<UnlockedProfile>>,
    takeover: RwSignal<Option<TakeoverReason>>,
    resume_offer: RwSignal<Option<ResumeOffer>>,
    game_crash: RwSignal<Option<GameCrashReason>>,
    reconnect_attempts: RwSignal<u32>,
    manual_retry: RwSignal<u32>,
    kaos_swap: RwSignal<Option<KaosSwapAnnouncement>>,
    // PLAN 11.14 — bumps on every WS `Event::FigureUpdated` so
    // figure_detail's stats LocalResource refetches without
    // depending on the local edit-save callback path. Covers both
    // cross-phone edits and the local same-phone race where the
    // callback fires before the working copy hits disk.
    figure_updates_rev: RwSignal<u32>,
    rpcs3_settings_open: RwSignal<bool>,
    starting: RwSignal<Option<String>>,
    folder_missing: RwSignal<bool>,
    games: RwSignal<Option<Vec<InstalledGame>>>,
    pending: PendingTimer,
    attempt: u32,
) {
    let delay = retry_delay_ms(attempt);
    let pending_for_cb = pending.clone();
    let cb = Closure::once_into_js(move || {
        // Timer fired — clear the stored handle so a follow-up TRY AGAIN
        // doesn't try to cancel an already-fired timer (no-op but tidy).
        pending_for_cb.set(None);
        spawn_connect(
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
            pending_for_cb,
            attempt,
        );
    });
    let handle = web_sys::window()
        .unwrap()
        .set_timeout_with_callback_and_timeout_and_arguments_0(
            cb.as_ref().unchecked_ref(),
            delay as i32,
        )
        .ok();
    pending.set(handle);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The delays a run of closes waits, `welcomed` saying which sockets had
    /// been greeted.
    fn waits(welcomed: &[bool]) -> Vec<u32> {
        let mut attempt = 0;
        welcomed
            .iter()
            .map(|&w| {
                attempt = next_attempt(attempt, w);
                retry_delay_ms(attempt)
            })
            .collect()
    }

    #[test]
    fn only_a_replaced_socket_stays_closed() {
        assert!(!reconnects_after(4001));
        // A normal close, a dropped link and a server going away.
        for code in [1000, 1001, 1005, 1006, 1012] {
            assert!(reconnects_after(code), "{code}");
        }
    }

    #[test]
    fn the_query_carries_what_the_phone_kept() {
        assert_eq!(ws_query(None, None), "");
        assert_eq!(ws_query(Some("t"), None), "?token=t");
        assert_eq!(ws_query(None, Some("p")), "?reclaim=p");
        assert_eq!(ws_query(Some("t"), Some("p")), "?reclaim=p&token=t");
    }

    #[test]
    fn sockets_nobody_greeted_climb_to_the_cap() {
        assert_eq!(waits(&[false; 6]), [1000, 2000, 4000, 8000, 8000, 8000]);
    }

    #[test]
    fn a_greeted_socket_starts_the_ladder_over() {
        assert_eq!(
            waits(&[true, true, false, false, false, true]),
            [1000, 1000, 2000, 4000, 8000, 1000]
        );
    }
}
