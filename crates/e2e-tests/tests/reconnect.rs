//! A phone whose socket dropped and came back ends up on the screen that is
//! true now, whatever it missed while it was away (OpenSpec AX.91).
//!
//! The drop is the server's doing (`set_phone_link`), and new sockets are
//! refused until the test has changed things, so nothing hangs on how soon the
//! phone retries.

use std::time::Duration;

use fantoccini::Locator;
use serde_json::json;
use skylander_e2e_tests::{
    Phone, TestServer, fire_takeover, launch_giants, set_game, set_game_trouble, set_phone_link,
    unlock_default_profile,
};

/// Covers the phone's backoff, which tops out at 8 s between tries.
const BACK: Duration = Duration::from_secs(30);

/// A server running Giants and one unlocked phone on its portal.
async fn phone_on_the_portal() -> (TestServer, Phone) {
    let server = TestServer::spawn().expect("spawn");
    unlock_default_profile(&server.url).await.unwrap();
    launch_giants(&server.url).await.unwrap();
    let phone = Phone::new(&server.phone_url().await.unwrap(), &server.chromedriver_url)
        .await
        .expect("phone");
    phone.wait_for_portal(BACK).await.expect("portal");
    (server, phone)
}

/// Returns once the phone shows that it lost the server.
async fn drop_link(server: &TestServer, phone: &Phone) {
    set_phone_link(&server.url, false).await.unwrap();
    phone
        .wait_for(Locator::Css("[data-testid=connection-lost]"), BACK)
        .await
        .expect("the phone never noticed the drop");
}

/// Waits for `screen`, then for the connection overlay to be gone.
async fn restore_link_and_wait_for(server: &TestServer, phone: &Phone, screen: &str) {
    set_phone_link(&server.url, true).await.unwrap();
    phone
        .wait_for(Locator::Css(screen), BACK)
        .await
        .unwrap_or_else(|e| panic!("no {screen} after the reconnect: {e}"));
    phone
        .wait_until(BACK, || async {
            phone
                .client
                .find(Locator::Css("[data-testid=connection-lost]"))
                .await
                .is_err()
        })
        .await
        .expect("still says it lost the server");
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_game_that_ended_while_the_phone_was_away() {
    let (server, phone) = phone_on_the_portal().await;

    // The game comes down the socket alone: a REST read beside it could land
    // after a newer event and put the phone back.
    let reads = phone
        .client
        .execute(
            "return performance.getEntriesByType('resource')
                 .filter(e => e.name.includes('/api/status')).length;",
            vec![],
        )
        .await
        .unwrap();
    assert_eq!(reads.as_u64(), Some(0), "the phone read /api/status");

    drop_link(&server, &phone).await;
    set_game(&server.url, None).await.unwrap();
    // Still the profile it had: the picker, with no PIN asked.
    restore_link_and_wait_for(&server, &phone, ".screen-game-picker").await;

    phone.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_crash_that_happened_while_the_phone_was_away() {
    let (server, phone) = phone_on_the_portal().await;

    drop_link(&server, &phone).await;
    set_game_trouble(
        &server.url,
        Some(json!({ "kind": "game_crashed", "message": "Giants exited unexpectedly" })),
    )
    .await
    .unwrap();
    restore_link_and_wait_for(&server, &phone, ".crash-overlay").await;

    phone.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_recovery_that_was_over_before_the_phone_came_back() {
    let (server, phone) = phone_on_the_portal().await;
    set_game_trouble(
        &server.url,
        Some(json!({ "kind": "game_recovering", "message": "Giants stopped responding" })),
    )
    .await
    .unwrap();
    phone
        .wait_for(Locator::Css(".crash-overlay--recovering"), BACK)
        .await
        .expect("recovering screen");

    // It ends with no game running: that screen has no button, so only the
    // server can take it away.
    drop_link(&server, &phone).await;
    set_game_trouble(&server.url, None).await.unwrap();
    restore_link_and_wait_for(&server, &phone, ".screen-game-picker").await;

    phone.close().await.unwrap();
}

/// A phone that fell behind can be told twice that it was taken over. A second
/// telling starts no second countdown.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_takeover_told_twice_counts_down_once() {
    let (server, phone) = phone_on_the_portal().await;
    let sid = phone.session_id().await.unwrap().expect("a session id");

    fire_takeover(&server.url, sid, "Kaos!", 60).await.unwrap();
    phone
        .wait_for(Locator::Css(".takeover-void"), BACK)
        .await
        .expect("takeover screen");
    fire_takeover(&server.url, sid, "Kaos again!", 5)
        .await
        .unwrap();
    // Long enough for the second event to land if it is going to be heard.
    tokio::time::sleep(Duration::from_secs(2)).await;

    let text = phone
        .inner_text(".takeover-void")
        .await
        .unwrap()
        .unwrap_or_default();
    let seconds: u32 = text
        .rsplit_once('\u{00B7}')
        .and_then(|(_, rest)| rest.trim().split('s').next()?.parse().ok())
        .unwrap_or_else(|| panic!("no countdown in {text:?}"));
    assert!(seconds > 30, "the second telling restarted it: {text:?}");

    phone.close().await.unwrap();
}
