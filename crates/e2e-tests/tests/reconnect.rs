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

    let seconds = countdown(&phone).await;
    assert!(seconds > 30, "the second telling restarted it: {seconds}");

    phone.close().await.unwrap();
}

/// Coming back to an unchanged room leaves the phone where the kid had it:
/// the figure stays open, with the level they hadn't saved yet.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_reconnect_with_nothing_changed_keeps_the_open_figure_and_its_edit() {
    let (server, phone) = phone_on_the_portal().await;
    phone.open_search().await.unwrap();
    phone.search("Spyro").await.unwrap();
    for button in [
        ".fig-card-p4",
        ".detail-action-btn[aria-label='Edit stats']",
        ".edit-scrim [aria-label='Increase level']",
    ] {
        phone
            .wait_for(Locator::Css(button), BACK)
            .await
            .unwrap_or_else(|e| panic!("no {button}: {e}"))
            .click()
            .await
            .unwrap();
    }
    let level = || async { phone.inner_text(".edit-scrim .edit-stepper-value").await };
    assert_eq!(level().await.unwrap().as_deref(), Some("2"));
    let reads = stats_reads(&phone).await;

    drop_link(&server, &phone).await;
    restore_link_and_wait_for(&server, &phone, ".edit-scrim").await;
    // The stats may have been edited elsewhere meanwhile, so they are read
    // again, and that read is the last thing the reconnect sets off.
    phone
        .wait_until(BACK, || async { stats_reads(&phone).await > reads })
        .await
        .expect("the stats weren't read again");
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(level().await.unwrap().as_deref(), Some("2"));

    phone.close().await.unwrap();
}

/// How many stats reads this page has finished.
async fn stats_reads(phone: &Phone) -> u64 {
    phone
        .client
        .execute(
            "return performance.getEntriesByType('resource')
                 .filter(e => e.name.endsWith('/stats')).length;",
            vec![],
        )
        .await
        .unwrap()
        .as_u64()
        .unwrap()
}

/// An evicted phone whose socket drops comes back as a new session, still on
/// the takeover screen. Taken over again, it counts down from the new time,
/// with the first countdown's timer out of the way.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_second_takeover_after_a_reconnect_counts_down_afresh() {
    let server = TestServer::spawn().expect("spawn");
    let phone = Phone::new(&server.phone_url().await.unwrap(), &server.chromedriver_url)
        .await
        .expect("phone");
    let welcomed = |not: Option<u64>| {
        let phone = &phone;
        async move {
            phone
                .wait_until(BACK, || async {
                    matches!(phone.session_id().await, Ok(Some(sid)) if Some(sid) != not)
                })
                .await
                .expect("a new session id");
            phone.session_id().await.unwrap().unwrap()
        }
    };
    let first = welcomed(None).await;
    fire_takeover(&server.url, first, "Kaos!", 100)
        .await
        .unwrap();
    phone
        .wait_for(Locator::Css(".takeover-void"), BACK)
        .await
        .expect("takeover screen");

    // Not signed in, so nothing holds its session while it is away.
    drop_link(&server, &phone).await;
    set_phone_link(&server.url, true).await.unwrap();
    let second = welcomed(Some(first)).await;
    fire_takeover(&server.url, second, "Kaos again!", 60)
        .await
        .unwrap();
    phone
        .wait_until(BACK, || async { countdown(&phone).await <= 60 })
        .await
        .expect("still counting down the first takeover");

    let before = countdown(&phone).await;
    assert!(before > 50, "not the second takeover's time: {before}");
    tokio::time::sleep(Duration::from_secs(6)).await;
    let gone = before - countdown(&phone).await;
    assert!((4..=9).contains(&gone), "{gone} s counted in 6");

    phone.close().await.unwrap();
}

/// The seconds on the KICK BACK button.
async fn countdown(phone: &Phone) -> u32 {
    let text = phone
        .inner_text(".takeover-kick-btn")
        .await
        .unwrap()
        .unwrap_or_default();
    text.rsplit_once('\u{00B7}')
        .and_then(|(_, rest)| rest.trim().trim_end_matches('s').parse().ok())
        .unwrap_or_else(|| panic!("no countdown in {text:?}"))
}
