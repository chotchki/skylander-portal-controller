//! A family that answers the crash screen from a phone gets the TV off it too
//! (OpenSpec AX.93) and no error for it (AX.96). The TV is read as the screen
//! the launcher is told to draw: its pixels are not looked at.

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

/// Notes what the server answered the phone's `/api/quit`, and with a status
/// given answers it that instead of the server.
async fn watch_quit(phone: &Phone, answer: Option<u16>) {
    let script = "const [answer] = arguments; const real = window.fetch; \
        window.__quit = null; \
        window.fetch = (req, ...rest) => { \
            if (!req.url.includes('/api/quit')) return real.call(window, req, ...rest); \
            const reply = answer ? Promise.resolve(new Response('', { status: answer })) \
                : real.call(window, req, ...rest); \
            return reply.then(r => { window.__quit = r.status; return r; }); \
        };";
    phone
        .client
        .execute(script, vec![json!(answer)])
        .await
        .expect("watch /api/quit");
}

/// The status the quit got, once the phone has had it and had a second to
/// toast about it.
async fn quit_answered(phone: &Phone) -> u64 {
    let read = || async {
        phone
            .client
            .execute("return window.__quit;", vec![])
            .await
            .ok()
            .and_then(|v| v.as_u64())
    };
    phone
        .wait_until(WAIT, || async { read().await.is_some() })
        .await
        .expect("the phone never asked to quit");
    tokio::time::sleep(Duration::from_secs(1)).await;
    read().await.expect("status")
}

/// Error toasts only: the launch's success toast can still be up.
async fn error_toasts(phone: &Phone) -> Vec<String> {
    let mut texts = Vec::new();
    for t in phone
        .client
        .find_all(Locator::Css(".toast-error"))
        .await
        .unwrap()
    {
        texts.push(t.text().await.unwrap_or_default());
    }
    texts
}

async fn crash(server: &TestServer, phone: &Phone) {
    set_game_trouble(
        &server.url,
        Some(json!({ "kind": "game_crashed", "message": "Giants exited unexpectedly" })),
    )
    .await
    .unwrap();
    wait_for_screen(server, phone, "crashed").await;
}

async fn return_to_games(phone: &Phone) {
    phone
        .wait_for(Locator::Css(".crash-return-btn"), WAIT)
        .await
        .expect("no RETURN TO GAMES")
        .click()
        .await
        .unwrap();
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

    crash(&server, &phone).await;
    watch_quit(&phone, None).await;
    return_to_games(&phone).await;
    wait_for_screen(&server, &phone, "main").await;
    let status = quit_answered(&phone).await;
    assert_eq!(
        error_toasts(&phone).await,
        Vec::<String>::new(),
        "a button that worked showed an error (quit answered {status})"
    );

    pick_giants(&server, &phone).await;

    phone.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_return_to_games_quit_that_fails_still_reaches_the_kid() {
    let server = TestServer::spawn().expect("spawn");
    unlock_default_profile(&server.url).await.unwrap();
    let phone = Phone::new(&server.phone_url().await.unwrap(), &server.chromedriver_url)
        .await
        .expect("phone");
    pick_giants(&server, &phone).await;

    crash(&server, &phone).await;
    watch_quit(&phone, Some(500)).await;
    return_to_games(&phone).await;

    assert_eq!(quit_answered(&phone).await, 500);
    let toasts = error_toasts(&phone).await;
    assert!(
        toasts
            .iter()
            .any(|t| t.contains("Cleanup quit failed: HTTP 500")),
        "{toasts:?}"
    );

    phone.close().await.unwrap();
}
