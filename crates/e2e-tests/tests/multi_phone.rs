//! Multi-phone e2e scenarios — PLAN 3.10e.1–5 (.6 deferred with 3.10.7).
//!
//! Each test spins up 2+ `Phone` instances against the same `TestServer`.
//! Fantoccini opens a distinct browser session per `Phone::new`, and
//! chromedriver fans them out. ~2–4 Chrome instances per test; plenty on
//! modern hardware.
//!
//! Every Phone navigates to `server.phone_url()` so HMAC signing is active
//! end-to-end (see tests/hmac.rs for the signing protocol coverage).

use std::time::Duration;

use fantoccini::Locator;
use serde_json::json;

use skylander_e2e_tests::{
    Phone, TestServer, boots, clear_eviction_cooldown, inject_load_outcomes, inject_profile,
    launch_giants, set_boot_gate, set_phone_link, set_session_profile, unlock_default_profile,
    unlock_session,
};

/// Covers the phone's backoff, which tops out at 8 s between tries.
const BACK: Duration = Duration::from_secs(30);

/// Helper: open a fresh Phone against the given server.
async fn new_phone(server: &TestServer) -> Phone {
    Phone::new(&server.phone_url().await.unwrap(), &server.chromedriver_url)
        .await
        .unwrap()
}

/// Helper: poll until the phone's session id is exposed in the DOM.
async fn wait_for_session_id(phone: &Phone) -> u64 {
    for _ in 0..50 {
        if let Ok(Some(id)) = phone.session_id().await {
            return id;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("phone never received Event::Welcome");
}

// ---- 3.10e.2 concurrent_edits_both_phones --------------------------------

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn concurrent_edits_both_phones() {
    let server = TestServer::spawn().expect("spawn");
    unlock_default_profile(&server.url).await.unwrap();
    launch_giants(&server.url).await.unwrap();
    inject_load_outcomes(&server.url, json!([{"kind": "ok"}, {"kind": "ok"}]))
        .await
        .unwrap();

    // Two phones, same shared portal.
    let p1 = new_phone(&server).await;
    let s1 = wait_for_session_id(&p1).await;
    // Before P2 registers, re-seed pending_unlock so P2 also lands on a
    // profile (otherwise P2 starts at the ProfilePicker).
    unlock_default_profile(&server.url).await.unwrap();
    let p2 = new_phone(&server).await;
    let _s2 = wait_for_session_id(&p2).await;
    assert_ne!(
        s1,
        wait_for_session_id(&p2).await,
        "each phone must get a distinct session id"
    );

    p1.wait_for_portal(Duration::from_secs(10)).await.unwrap();
    p2.wait_for_portal(Duration::from_secs(10)).await.unwrap();

    // P1 places into the next empty slot (auto-picks slot 1).
    p1.open_toy_box_lid().await.unwrap();
    p1.place_first_figure().await.unwrap();
    // Wait for slot 1 to settle on P1 before P2 acts so the next
    // place auto-picks slot 2 (not slot 1 again).
    p1.wait_until(Duration::from_secs(8), || async {
        p1.slot_text(1)
            .await
            .map(|t| t != "empty" && t != "…")
            .unwrap_or(false)
    })
    .await
    .unwrap();

    // P2 places — picks a different card (P1's first card now has
    // the on-portal ribbon and would be rejected). Click the second
    // card; the auto-slot-pick lands on slot 2.
    p2.open_toy_box_lid().await.unwrap();
    let p2_cards = p2
        .client
        .find_all(Locator::Css(".fig-card-p4"))
        .await
        .unwrap();
    p2_cards[1].clone().click().await.unwrap();
    let p2_place = p2
        .wait_for(Locator::Css(".detail-btn-primary"), Duration::from_secs(5))
        .await
        .unwrap();
    p2_place.click().await.unwrap();

    // Both phones should see both slots loaded via WS broadcast.
    for phone in [&p1, &p2] {
        phone
            .wait_until(Duration::from_secs(8), || async {
                let s1 = phone.slot_text(1).await.unwrap_or_default();
                let s2 = phone.slot_text(2).await.unwrap_or_default();
                !s1.is_empty()
                    && s1 != "empty"
                    && s1 != "…"
                    && !s2.is_empty()
                    && s2 != "empty"
                    && s2 != "…"
            })
            .await
            .unwrap();
    }

    p1.close().await.unwrap();
    p2.close().await.unwrap();
}

// ---- 3.10e.3 third_connection_evicts_oldest ------------------------------

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn third_connection_evicts_oldest() {
    let server = TestServer::spawn().expect("spawn");
    unlock_default_profile(&server.url).await.unwrap();
    launch_giants(&server.url).await.unwrap();

    let p1 = new_phone(&server).await;
    let _s1 = wait_for_session_id(&p1).await;
    unlock_default_profile(&server.url).await.unwrap();
    let p2 = new_phone(&server).await;
    let _s2 = wait_for_session_id(&p2).await;
    unlock_default_profile(&server.url).await.unwrap();

    // P3 joins — should evict P1 (the oldest).
    let p3 = new_phone(&server).await;
    let _s3 = wait_for_session_id(&p3).await;

    // P1 should flip to the Kaos "taken over" screen.
    p1.wait_until(Duration::from_secs(10), || async {
        p1.client.find(Locator::Css(".takeover-void")).await.is_ok()
    })
    .await
    .expect("P1 should see takeover screen");

    // P2 should be unaffected — still on the portal/game view.
    let p2_takeover = p2.client.find(Locator::Css(".takeover-void")).await;
    assert!(
        p2_takeover.is_err(),
        "P2 should NOT see the takeover screen"
    );

    // P3 is connected on the portal as a new session.
    p3.wait_for_portal(Duration::from_secs(10)).await.unwrap();

    p1.close().await.unwrap();
    p2.close().await.unwrap();
    p3.close().await.unwrap();
}

// ---- 3.10e.4 forced_eviction_cooldown ------------------------------------

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn forced_eviction_cooldown() {
    let server = TestServer::spawn().expect("spawn");
    unlock_default_profile(&server.url).await.unwrap();
    launch_giants(&server.url).await.unwrap();

    let _p1 = new_phone(&server).await;
    wait_for_session_id(&_p1).await;
    unlock_default_profile(&server.url).await.unwrap();
    let _p2 = new_phone(&server).await;
    wait_for_session_id(&_p2).await;
    unlock_default_profile(&server.url).await.unwrap();

    // P3 evicts someone; cooldown is now active on the server.
    let _p3 = new_phone(&server).await;
    wait_for_session_id(&_p3).await;

    // Raw WS connect: should get closed with an Error event before handshake
    // completes because the cooldown is still ticking.
    use futures_util::StreamExt;
    let ws_url = server.url.replace("http://", "ws://") + "/ws";
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("ws connect");
    let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .expect("ws first message arrives within 5s")
        .expect("some message")
        .expect("non-error message");
    let text = match msg {
        tokio_tungstenite::tungstenite::Message::Text(t) => t,
        other => panic!("expected text, got {other:?}"),
    };
    let ev: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(ev["kind"], "error", "expected Error event during cooldown");
    let msg = ev["message"].as_str().unwrap_or_default();
    assert!(
        msg.to_lowercase().contains("taken over") || msg.to_lowercase().contains("full"),
        "expected 'taken over' / 'full' message, got {msg:?}"
    );

    // Clear the cooldown and retry — should be admitted this time.
    clear_eviction_cooldown(&server.url).await.unwrap();
    let (mut ws2, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("ws reconnect");
    let msg = tokio::time::timeout(Duration::from_secs(5), ws2.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let text = match msg {
        tokio_tungstenite::tungstenite::Message::Text(t) => t,
        other => panic!("expected text, got {other:?}"),
    };
    let ev: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        ev["kind"], "welcome",
        "post-cooldown-clear connect should be Admitted",
    );
}

// ---- 3.10e.5 independent_profile_unlock ----------------------------------

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn independent_profile_unlock() {
    let server = TestServer::spawn().expect("spawn");
    // Two distinct profiles.
    let pid_a = inject_profile(&server.url, "Alpha", "1111", "#ff00ff")
        .await
        .unwrap();
    let pid_b = inject_profile(&server.url, "Beta", "2222", "#00ffff")
        .await
        .unwrap();

    // Seed P1 with profile A, P2 with profile B.
    unlock_session(&server.url, &pid_a).await.unwrap();
    let p1 = new_phone(&server).await;
    let s1 = wait_for_session_id(&p1).await;
    let p2 = new_phone(&server).await;
    let s2 = wait_for_session_id(&p2).await;

    // P2 inherited the pending_unlock (A); manually flip it to B without
    // touching P1's session.
    set_session_profile(&server.url, s2, &pid_b).await.unwrap();

    // Both phones should now show their own profile chip in the header.
    // Use `wait_until` — the `ProfileChanged` broadcast is async.
    p1.wait_until(Duration::from_secs(5), || async {
        p1.client
            .find(Locator::Css(".header-identity .header-profile-name"))
            .await
            .ok()
            .map(|_| true)
            .unwrap_or(false)
    })
    .await
    .unwrap();
    p2.wait_until(Duration::from_secs(5), || async {
        p2.client
            .find(Locator::Css(".header-identity .header-profile-name"))
            .await
            .ok()
            .map(|_| true)
            .unwrap_or(false)
    })
    .await
    .unwrap();

    let chip1 = p1
        .client
        .find(Locator::Css(".header-identity .header-profile-name"))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let chip2 = p2
        .client
        .find(Locator::Css(".header-identity .header-profile-name"))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();

    assert!(chip1.contains("Alpha"), "P1 expected Alpha, got {chip1:?}");
    assert!(chip2.contains("Beta"), "P2 expected Beta, got {chip2:?}");
    assert_ne!(s1, s2);
    p1.close().await.unwrap();
    p2.close().await.unwrap();
}

// ---- 3.10e.6 ownership_pip_shows_correct_owner_per_slot ------------------
//
// Companion to 3.10.7's aesthetic pass. Two profiles with distinct colours
// each place a figure; every connected phone should see each slot's pip
// render the placing-profile's initial + colour, so a mixed 2-player
// session can tell whose figure is whose at a glance.
//
// Uses current `.p4-*` selectors directly rather than going through the
// stale `.portal .slot` helpers — 4.16.1 owns the broader selector
// migration.

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn ownership_pip_shows_correct_owner_per_slot() {
    let server = TestServer::spawn().expect("spawn");
    launch_giants(&server.url).await.unwrap();

    // Two profiles with distinct, recognisable colours so we can
    // substring-match the CSS custom-property echo.
    let alice_id = inject_profile(&server.url, "Alice", "1111", "#ff6b2a")
        .await
        .unwrap();
    let bob_id = inject_profile(&server.url, "Bob", "2222", "#5ac96b")
        .await
        .unwrap();

    unlock_session(&server.url, &alice_id).await.unwrap();
    let p1 = new_phone(&server).await;
    let s1 = wait_for_session_id(&p1).await;
    let p2 = new_phone(&server).await;
    let s2 = wait_for_session_id(&p2).await;

    // Rebind each session to its owner explicitly — pending_unlock
    // only drives the first-to-register phone (see independent_profile_unlock).
    set_session_profile(&server.url, s1, &alice_id)
        .await
        .unwrap();
    set_session_profile(&server.url, s2, &bob_id).await.unwrap();

    // Two successful loads — one per slot, same mock outcome.
    inject_load_outcomes(&server.url, json!([{"kind": "ok"}, {"kind": "ok"}]))
        .await
        .unwrap();

    // Wait for both phones to reach the portal grid.
    for phone in [&p1, &p2] {
        phone
            .wait_for(Locator::Css(".portal-p4"), Duration::from_secs(10))
            .await
            .unwrap();
    }

    // P1 (Alice) places into slot 1, then P2 (Bob) places into slot 2
    // — sequential so the auto-slot-pick lands them in 1 + 2.
    p1.open_toy_box_lid().await.unwrap();
    p1.place_first_figure().await.unwrap();
    p1.wait_until(Duration::from_secs(8), || async {
        p1.slot_text(1)
            .await
            .map(|t| t != "empty" && t != "…")
            .unwrap_or(false)
    })
    .await
    .unwrap();

    p2.open_toy_box_lid().await.unwrap();
    let p2_cards = p2
        .client
        .find_all(Locator::Css(".fig-card-p4"))
        .await
        .unwrap();
    p2_cards[1].clone().click().await.unwrap();
    let p2_place = p2
        .wait_for(Locator::Css(".detail-btn-primary"), Duration::from_secs(5))
        .await
        .unwrap();
    p2_place.click().await.unwrap();

    // Poll until both phones SHOW both ownership plates, settled (not
    // pending). The `--pending` class is stripped once the slot flips from
    // Loading to Loaded. Existing isn't showing: a new pip fades in from
    // opacity 0 (and the whole grid is hidden while the toy box is open), and
    // WebDriver reads an invisible plate's text as "".
    for phone in [&p1, &p2] {
        phone
            .wait_until(Duration::from_secs(10), || async {
                let plates = phone
                    .client
                    .find_all(Locator::Css(
                        ".p4-slot-owner:not(.p4-slot-owner--pending) .p4-slot-owner-plate",
                    ))
                    .await
                    .unwrap_or_default();
                let mut shown = 0;
                for plate in plates {
                    if !plate.text().await.unwrap_or_default().trim().is_empty() {
                        shown += 1;
                    }
                }
                shown >= 2
            })
            .await
            .expect("two settled ownership plates should show an initial");
    }

    // Each connected phone should see both pips with the correct owner
    // initial and tinted plate — ownership follows the placing profile,
    // not the viewing phone.
    for (name, phone) in [("P1", &p1), ("P2", &p2)] {
        let slot1_owner = phone
            .client
            .find(Locator::Css(".p4-slot:nth-child(1) .p4-slot-owner"))
            .await
            .unwrap_or_else(|_| panic!("{name}: slot 1 ownership pip should exist"));
        let slot1_style = slot1_owner.attr("style").await.unwrap().unwrap_or_default();
        let slot1_initial = phone
            .client
            .find(Locator::Css(".p4-slot:nth-child(1) .p4-slot-owner-plate"))
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert_eq!(
            slot1_initial.trim(),
            "A",
            "{name}: slot 1 initial expected Alice's A, got {slot1_initial:?}",
        );
        assert!(
            slot1_style.to_ascii_lowercase().contains("#ff6b2a"),
            "{name}: slot 1 style should carry Alice's #ff6b2a; got {slot1_style:?}",
        );

        let slot2_owner = phone
            .client
            .find(Locator::Css(".p4-slot:nth-child(2) .p4-slot-owner"))
            .await
            .unwrap_or_else(|_| panic!("{name}: slot 2 ownership pip should exist"));
        let slot2_style = slot2_owner.attr("style").await.unwrap().unwrap_or_default();
        let slot2_initial = phone
            .client
            .find(Locator::Css(".p4-slot:nth-child(2) .p4-slot-owner-plate"))
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert_eq!(
            slot2_initial.trim(),
            "B",
            "{name}: slot 2 initial expected Bob's B, got {slot2_initial:?}",
        );
        assert!(
            slot2_style.to_ascii_lowercase().contains("#5ac96b"),
            "{name}: slot 2 style should carry Bob's #5ac96b; got {slot2_style:?}",
        );
    }

    p1.close().await.unwrap();
    p2.close().await.unwrap();
}

// ---- 8.1.4 disconnect_ghosts_session_keeps_slots --------------------------
//
// Updated disconnect policy (PLAN 8.1): when Phone A drops while it had
// figures on the portal, the session is *ghosted* rather than removed.
// Alice's figures stay placed so a quick PWA-background / WS-blip
// reconnect can adopt the ghost and pick up where she left off. Cleanup
// is deferred to either the same-profile reconnect path (`?reclaim=`),
// the periodic `GHOST_TIMEOUT` sweep, or forced eviction by a 3rd
// phone. Bob's slot 2 must stay loaded throughout (his session is live).
//
// Replaces the old 3.10.9 contract that cleared slots eagerly on
// disconnect — that policy was only ever a placeholder; PLAN deferred
// the real semantics to "alongside the reconnect-overlay phase" which
// is now 8.1.

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn disconnect_ghosts_session_keeps_slots() {
    let server = TestServer::spawn().expect("spawn");
    launch_giants(&server.url).await.unwrap();

    let alice_id = inject_profile(&server.url, "Alice", "1111", "#ff6b2a")
        .await
        .unwrap();
    let bob_id = inject_profile(&server.url, "Bob", "2222", "#5ac96b")
        .await
        .unwrap();

    unlock_session(&server.url, &alice_id).await.unwrap();
    let p1 = new_phone(&server).await;
    let s1 = wait_for_session_id(&p1).await;
    let p2 = new_phone(&server).await;
    let s2 = wait_for_session_id(&p2).await;
    set_session_profile(&server.url, s1, &alice_id)
        .await
        .unwrap();
    set_session_profile(&server.url, s2, &bob_id).await.unwrap();

    inject_load_outcomes(&server.url, json!([{"kind": "ok"}, {"kind": "ok"}]))
        .await
        .unwrap();

    for phone in [&p1, &p2] {
        phone
            .wait_for(Locator::Css(".portal-p4"), Duration::from_secs(10))
            .await
            .unwrap();
    }

    // Alice places into slot 1, then Bob places into slot 2 —
    // sequential so the auto-slot-pick lands them in 1 + 2.
    p1.open_toy_box_lid().await.unwrap();
    p1.place_first_figure().await.unwrap();
    p1.wait_until(Duration::from_secs(8), || async {
        p1.slot_text(1)
            .await
            .map(|t| t != "empty" && t != "…")
            .unwrap_or(false)
    })
    .await
    .unwrap();

    p2.open_toy_box_lid().await.unwrap();
    let p2_cards = p2
        .client
        .find_all(Locator::Css(".fig-card-p4"))
        .await
        .unwrap();
    p2_cards[1].clone().click().await.unwrap();
    let p2_place = p2
        .wait_for(Locator::Css(".detail-btn-primary"), Duration::from_secs(5))
        .await
        .unwrap();
    p2_place.click().await.unwrap();

    // Wait for both slots to settle Loaded on P2 (the witness).
    p2.wait_until(Duration::from_secs(10), || async {
        let loaded_owners = p2
            .client
            .find_all(Locator::Css(".p4-slot-owner:not(.p4-slot-owner--pending)"))
            .await
            .unwrap_or_default();
        loaded_owners.len() >= 2
    })
    .await
    .unwrap();

    // Alice disconnects.
    p1.close().await.unwrap();

    // Both slots should remain Loaded — Alice's session ghosted, so
    // her slot 1 figure stays placed waiting for a reclaim. Bob's
    // slot 2 is unaffected (his session is live).
    //
    // Asserting an event ABSENCE is awkward, so we just settle for
    // ~1s and check the steady state. If the legacy 3.10.9 eager
    // clear ever comes back, slot 1 would flip to Empty in well
    // under 200ms.
    tokio::time::sleep(Duration::from_secs(1)).await;
    for (idx, label) in [(1usize, "Alice ghost"), (2usize, "Bob live")] {
        let css = format!(".p4-slot:nth-child({idx})");
        let slot = p2
            .client
            .find(Locator::Css(&css))
            .await
            .unwrap_or_else(|e| panic!("locate slot {idx}: {e}"));
        let cls = slot.attr("class").await.unwrap().unwrap_or_default();
        assert!(
            cls.contains("p4-slot--loaded"),
            "{label} slot {idx} should stay Loaded post-disconnect (ghost \
             protection); got class={cls:?}"
        );
    }

    p2.close().await.unwrap();
}

// ---- AX.92: a phone coming back gets its own seat ------------------------

/// Two signed-in phones; the second stops hearing its socket without closing
/// it (a phone that slept or changed networks) and reconnects. It gets its own
/// seat back with no PIN, and the first, the oldest, is left alone.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_phone_that_went_silent_comes_back_to_its_own_seat() {
    let server = TestServer::spawn().expect("spawn");
    let ash = inject_profile(&server.url, "Ash", "1111", "#ff0000")
        .await
        .unwrap();
    let sam = inject_profile(&server.url, "Sam", "2222", "#00ff00")
        .await
        .unwrap();
    launch_giants(&server.url).await.unwrap();

    let sibling = new_phone(&server).await;
    let sibling_seat = wait_for_session_id(&sibling).await;
    set_session_profile(&server.url, sibling_seat, &ash)
        .await
        .unwrap();
    let sleeper = new_phone(&server).await;
    let seat = wait_for_session_id(&sleeper).await;
    set_session_profile(&server.url, seat, &sam).await.unwrap();
    for phone in [&sibling, &sleeper] {
        phone.wait_for_portal(BACK).await.unwrap();
    }

    // Only a socket the page opens from here on can be got hold of, so have it
    // open one.
    sleeper
        .client
        .execute(
            "window.__sockets = [];
             window.WebSocket = class extends WebSocket {
                 constructor(url) { super(url); window.__sockets.push(this); }
             };",
            vec![],
        )
        .await
        .unwrap();
    set_phone_link(&server.url, false).await.unwrap();
    sleeper
        .wait_for(Locator::Css(".status-dot[aria-label=disconnected]"), BACK)
        .await
        .expect("the phone never noticed the drop");
    set_phone_link(&server.url, true).await.unwrap();
    for phone in [&sleeper, &sibling] {
        phone
            .wait_for(Locator::Css(".status-dot[aria-label=connected]"), BACK)
            .await
            .unwrap();
    }
    assert_eq!(wait_for_session_id(&sleeper).await, seat);

    // The page is told its socket closed and the server is not, then or when
    // the page shuts it.
    let before = socket_count(&sleeper).await;
    sleeper
        .client
        .execute(
            "const s = window.__sockets.at(-1);
             const closed = s.onclose;
             s.onopen = s.onmessage = s.onclose = s.onerror = null;
             s.close = () => {};
             closed.call(s, new CloseEvent('close', { code: 1006 }));",
            vec![],
        )
        .await
        .unwrap();
    sleeper
        .wait_until(BACK, || async {
            socket_count(&sleeper).await > before
                && sleeper
                    .client
                    .find(Locator::Css(".status-dot[aria-label=connected]"))
                    .await
                    .is_ok()
        })
        .await
        .expect("never reconnected");
    // Long enough for an eviction or a lock to show.
    tokio::time::sleep(Duration::from_secs(2)).await;

    assert_eq!(wait_for_session_id(&sleeper).await, seat);
    assert!(
        sleeper
            .client
            .find(Locator::Css(".portal-p4"))
            .await
            .is_ok(),
        "asked to sign in again"
    );
    assert!(
        sibling
            .client
            .find(Locator::Css(".takeover-void"))
            .await
            .is_err(),
        "the sibling was taken over"
    );

    sibling.close().await.unwrap();
    sleeper.close().await.unwrap();
}

/// A second tab of the same browser takes the first one's seat, not a second
/// one. The first says so and stays closed, or the two would trade the seat.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_second_tab_takes_the_seat_and_the_first_stays_out() {
    let server = TestServer::spawn().expect("spawn");
    unlock_default_profile(&server.url).await.unwrap();
    launch_giants(&server.url).await.unwrap();
    let phone = new_phone(&server).await;
    let seat = wait_for_session_id(&phone).await;
    phone.wait_for_portal(BACK).await.unwrap();
    phone
        .client
        .execute(
            "window.__sockets = [];
             window.WebSocket = class extends WebSocket {
                 constructor(url) { super(url); window.__sockets.push(this); }
             };",
            vec![],
        )
        .await
        .unwrap();

    let first_tab = phone.client.window().await.unwrap();
    let second_tab = phone.client.new_window(true).await.unwrap().handle;
    phone
        .client
        .switch_to_window(second_tab.clone())
        .await
        .unwrap();
    phone
        .client
        .goto(&server.phone_url().await.unwrap())
        .await
        .unwrap();
    phone.wait_for_portal(BACK).await.expect("no PIN asked");
    assert_eq!(wait_for_session_id(&phone).await, seat);

    phone.client.switch_to_window(first_tab).await.unwrap();
    phone
        .wait_for(Locator::Css(".takeover-void"), BACK)
        .await
        .expect("the first tab never heard");
    // Past the first rungs of the backoff.
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(socket_count(&phone).await, 0, "the first tab reconnected");
    phone.client.switch_to_window(second_tab).await.unwrap();
    assert!(
        phone
            .client
            .find(Locator::Css(".takeover-void"))
            .await
            .is_err(),
        "the seat went back"
    );

    phone.close().await.unwrap();
}

/// TRY AGAIN tapped while a try is still in flight, as on a phone whose Wi-Fi
/// is slow to wake. Both sockets carry the same token, and the page must not
/// take its own seat from itself and show Kaos.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn try_again_during_a_try_is_not_a_takeover() {
    let server = TestServer::spawn().expect("spawn");
    unlock_default_profile(&server.url).await.unwrap();
    launch_giants(&server.url).await.unwrap();
    let phone = new_phone(&server).await;
    let seat = wait_for_session_id(&phone).await;
    phone.wait_for_portal(BACK).await.unwrap();

    set_phone_link(&server.url, false).await.unwrap();
    let try_again = Locator::Css(".conn-lost-retry-btn");
    phone.wait_for(try_again, BACK).await.expect("TRY AGAIN");
    // From here a socket reaches the server only when the test lets it.
    phone
        .client
        .execute(
            "const Real = window.WebSocket;
             window.__sockets = [];
             window.WebSocket = class {
                 constructor(url) { this.url = url; window.__sockets.push(this); }
                 close() { this.shut = true; this.real?.close(); }
                 connect() {
                     if (this.shut) return;
                     this.real = new Real(this.url);
                     for (const on of ['onopen', 'onmessage', 'onclose', 'onerror'])
                         this.real[on] = e => this[on]?.(e);
                 }
             };",
            vec![],
        )
        .await
        .unwrap();
    let tries = |n| {
        let phone = &phone;
        async move {
            phone
                .wait_until(BACK, || async { socket_count(phone).await == n })
                .await
                .unwrap_or_else(|e| panic!("never made try {n}: {e}"));
        }
    };
    tries(1).await;
    phone
        .client
        .find(try_again)
        .await
        .unwrap()
        .click()
        .await
        .unwrap();
    tries(2).await;

    set_phone_link(&server.url, true).await.unwrap();
    // In order, the second once the first has been answered.
    phone
        .client
        .execute_async(
            "const done = arguments[0];
             const [first, second] = window.__sockets;
             first.connect();
             if (!first.real) { second.connect(); return done(); }
             first.real.addEventListener('message', () => {
                 second.connect(); done();
             }, { once: true });",
            vec![],
        )
        .await
        .unwrap();
    phone
        .wait_for(Locator::Css(".status-dot[aria-label=connected]"), BACK)
        .await
        .expect("never reconnected");
    // Long enough for a takeover, or its close, to show.
    tokio::time::sleep(Duration::from_secs(2)).await;

    assert!(
        phone
            .client
            .find(Locator::Css(".takeover-void"))
            .await
            .is_err(),
        "the page took its own seat over"
    );
    phone
        .client
        .find(Locator::Css(".status-dot[aria-label=connected]"))
        .await
        .expect("the earlier try's close reads as the page's own");
    phone
        .client
        .find(Locator::Css(".portal-p4"))
        .await
        .expect("asked to sign in again");
    assert_eq!(wait_for_session_id(&phone).await, seat);

    phone.close().await.unwrap();
}

async fn socket_count(phone: &Phone) -> u64 {
    phone
        .client
        .execute("return window.__sockets.length;", vec![])
        .await
        .unwrap()
        .as_u64()
        .unwrap()
}

// ---- AX.120 two phones picking a game at once ----------------------------

const GIANTS: &str = ".game-card--giants";
const TRAP: &str = ".game-card--trap";

/// Two signed-in phones on the game picker, and the next boot held.
async fn two_on_the_picker(server: &TestServer) -> (Phone, Phone) {
    unlock_default_profile(&server.url).await.unwrap();
    let p1 = new_phone(server).await;
    wait_for_session_id(&p1).await;
    unlock_default_profile(&server.url).await.unwrap();
    let p2 = new_phone(server).await;
    wait_for_session_id(&p2).await;
    for p in [&p1, &p2] {
        p.wait_for(Locator::Css(GIANTS), BACK)
            .await
            .expect("picker");
    }
    set_boot_gate(&server.url, true, false).await.unwrap();
    (p1, p2)
}

/// Notes what the phone's next `/api/launch` is answered, and with a status
/// given answers it that instead of the server.
async fn watch_launch(phone: &Phone, answer: Option<u16>) {
    let script = "const [answer] = arguments; const real = window.fetch; \
        window.__launch = null; \
        window.fetch = (req, ...rest) => { \
            if (!req.url.includes('/api/launch')) return real.call(window, req, ...rest); \
            const reply = answer ? Promise.resolve(new Response('', { status: answer })) \
                : real.call(window, req, ...rest); \
            return reply.then(r => { window.__launch = r.status; return r; }); \
        };";
    phone
        .client
        .execute(script, vec![json!(answer)])
        .await
        .expect("watch /api/launch");
}

async fn launch_reply(phone: &Phone) -> Option<u64> {
    phone
        .client
        .execute("return window.__launch;", vec![])
        .await
        .ok()
        .and_then(|v| v.as_u64())
}

async fn tap_card(phone: &Phone, card: &str) {
    let el = phone.wait_for(Locator::Css(card), BACK).await.expect(card);
    el.click().await.expect("tap");
}

async fn toasts(phone: &Phone, css: &str) -> Vec<String> {
    let script = "return [...document.querySelectorAll(arguments[0])].map(e => e.textContent);";
    let found = phone
        .client
        .execute(script, vec![json!(css)])
        .await
        .expect("toasts");
    serde_json::from_value(found).expect("strings")
}

async fn wait_for_boots(server: &TestServer, phone: &Phone, n: u64) {
    phone
        .wait_until(BACK, || async {
            boots(&server.url).await.is_ok_and(|b| b == n)
        })
        .await
        .expect("the boot never arrived");
}

async fn wait_for_reply(phone: &Phone) -> u64 {
    phone
        .wait_until(BACK, || async { launch_reply(phone).await.is_some() })
        .await
        .expect("the launch was never answered");
    // Time for the phone to say something about it.
    tokio::time::sleep(Duration::from_secs(1)).await;
    launch_reply(phone).await.expect("reply")
}

const NONE: Vec<String> = Vec::new();

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn two_phones_picking_a_game_at_once_boot_it_once() {
    let server = TestServer::spawn().expect("spawn");
    let (p1, p2) = two_on_the_picker(&server).await;
    watch_launch(&p1, None).await;
    watch_launch(&p2, None).await;

    tokio::join!(tap_card(&p1, GIANTS), tap_card(&p2, GIANTS));
    // One boot is held, so the only answer there can be is the refusal.
    p1.wait_until(BACK, || async {
        launch_reply(&p1).await.is_some() || launch_reply(&p2).await.is_some()
    })
    .await
    .expect("neither was answered");
    tokio::time::sleep(Duration::from_secs(1)).await;
    let replies = (launch_reply(&p1).await, launch_reply(&p2).await);
    assert!(
        matches!(replies, (Some(409), None) | (None, Some(409))),
        "{replies:?}"
    );
    for p in [&p1, &p2] {
        assert_eq!(toasts(p, ".toast-error").await, NONE);
        assert_eq!(toasts(p, ".toast-info").await, NONE, "the same game");
    }
    let refused = if replies.0.is_some() { &p1 } else { &p2 };
    refused
        .wait_for(Locator::Css(".game-card--giants.starting"), BACK)
        .await
        .expect("the refused phone shows nothing loading");

    set_boot_gate(&server.url, false, false).await.unwrap();
    for p in [&p1, &p2] {
        p.wait_for_portal(BACK).await.expect("portal");
        assert_eq!(toasts(p, ".toast-error").await, NONE);
    }
    assert_eq!(boots(&server.url).await.unwrap(), 1);

    p1.close().await.unwrap();
    p2.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_second_phone_picking_another_game_learns_which_is_starting() {
    let server = TestServer::spawn().expect("spawn");
    let (p1, p2) = two_on_the_picker(&server).await;
    tap_card(&p1, GIANTS).await;
    wait_for_boots(&server, &p1, 1).await;

    watch_launch(&p2, None).await;
    tap_card(&p2, TRAP).await;
    assert_eq!(wait_for_reply(&p2).await, 409);
    assert_eq!(toasts(&p2, ".toast-error").await, NONE);
    let told = toasts(&p2, ".toast-info .toast-msg").await;
    assert_eq!(told, vec!["Skylanders: Giants is starting".to_string()]);
    p2.wait_for(Locator::Css(".game-card--giants.starting"), BACK)
        .await
        .expect("Giants isn't marked");

    set_boot_gate(&server.url, false, false).await.unwrap();
    for p in [&p1, &p2] {
        p.wait_for_portal(BACK).await.expect("portal");
    }
    assert_eq!(boots(&server.url).await.unwrap(), 1);

    p1.close().await.unwrap();
    p2.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_boot_that_fails_is_the_asking_phones_error_and_frees_the_other() {
    let server = TestServer::spawn().expect("spawn");
    let (p1, p2) = two_on_the_picker(&server).await;
    tap_card(&p1, GIANTS).await;
    wait_for_boots(&server, &p1, 1).await;
    watch_launch(&p2, None).await;
    tap_card(&p2, GIANTS).await;
    assert_eq!(wait_for_reply(&p2).await, 409);

    set_boot_gate(&server.url, false, true).await.unwrap();
    p1.wait_until(BACK, || async {
        toasts(&p1, ".toast-error")
            .await
            .iter()
            .any(|t| t.contains("Skylanders: Giants didn't start. Try again."))
    })
    .await
    .expect("the failure never reached the phone that asked");
    p2.wait_until(BACK, || async {
        p2.client
            .find_all(Locator::Css(".game-card.starting"))
            .await
            .is_ok_and(|c| c.is_empty())
    })
    .await
    .expect("the other phone still shows it loading");
    assert_eq!(toasts(&p2, ".toast-error").await, NONE);

    set_boot_gate(&server.url, false, false).await.unwrap();
    tap_card(&p2, GIANTS).await;
    for p in [&p1, &p2] {
        p.wait_for_portal(BACK).await.expect("portal");
    }

    p1.close().await.unwrap();
    p2.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_refusal_that_is_no_game_starting_is_still_an_error() {
    let server = TestServer::spawn().expect("spawn");
    let (p1, p2) = two_on_the_picker(&server).await;
    set_boot_gate(&server.url, false, false).await.unwrap();
    watch_launch(&p1, Some(409)).await;
    tap_card(&p1, GIANTS).await;
    assert_eq!(wait_for_reply(&p1).await, 409);
    assert!(
        toasts(&p1, ".toast-error .toast-msg")
            .await
            .contains(&"Launch failed: HTTP 409".to_string())
    );

    p1.close().await.unwrap();
    p2.close().await.unwrap();
}
