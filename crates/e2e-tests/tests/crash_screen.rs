//! A family that answers the crash screen from a phone gets the TV off it too
//! (OpenSpec AX.93). Read as the screen the launcher is told to draw: its
//! pixels are not looked at.

use std::time::Duration;

use fantoccini::Locator;
use serde_json::json;
use skylander_e2e_tests::{
    Phone, TestServer, launcher_screen, set_game_trouble, unlock_default_profile,
};

const WAIT: Duration = Duration::from_secs(30);

async fn wait_for_screen(server: &TestServer, phone: &Phone, screen: &str) {
    phone
        .wait_until(WAIT, || async {
            launcher_screen(&server.url)
                .await
                .is_ok_and(|s| s == screen)
        })
        .await
        .unwrap_or_else(|e| {
            panic!("the TV never showed {screen}: {e}");
        });
}

/// From the phone and not `launch_giants`, which tells the launcher nothing.
async fn pick_giants(server: &TestServer, phone: &Phone) {
    phone
        .wait_for(Locator::Css(".game-card--giants"), WAIT)
        .await
        .expect("no Giants card")
        .click()
        .await
        .unwrap();
    phone.wait_for_portal(WAIT).await.expect("portal");
    wait_for_screen(server, phone, "in_game").await;
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn return_to_games_and_a_new_game_take_the_tv_off_the_crash_screen() {
    let server = TestServer::spawn().expect("spawn");
    unlock_default_profile(&server.url).await.unwrap();
    let phone = Phone::new(&server.phone_url().await.unwrap(), &server.chromedriver_url)
        .await
        .expect("phone");
    pick_giants(&server, &phone).await;

    set_game_trouble(
        &server.url,
        Some(json!({ "kind": "game_crashed", "message": "Giants exited unexpectedly" })),
    )
    .await
    .unwrap();
    wait_for_screen(&server, &phone, "crashed").await;

    phone
        .wait_for(Locator::Css(".crash-return-btn"), WAIT)
        .await
        .expect("no RETURN TO GAMES")
        .click()
        .await
        .unwrap();
    wait_for_screen(&server, &phone, "main").await;

    pick_giants(&server, &phone).await;

    phone.close().await.unwrap();
}
