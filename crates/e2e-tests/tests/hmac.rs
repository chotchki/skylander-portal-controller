//! What pairing lets through, over HTTP and the socket with no browser
//! (OpenSpec BC.7). The file held the request-signing tests; its name stays
//! because `.github/workflows/ci.yml` runs it by name.
//!
//! What replaced each of the three:
//!   - a signed unlock succeeding: a paired device's unlock binds its own seat.
//!   - a tampered signature refused: a cookie with a changed MAC is refused.
//!   - a stale timestamp refused: nothing took its place. No request carries a
//!     time, so there is no window to fall outside (spec: pairing doesn't
//!     depend on the phone's clock).

use std::time::Duration;

use futures_util::StreamExt;
use reqwest::StatusCode;
use reqwest::header::COOKIE;
use serde_json::json;

use skylander_e2e_tests::{TestServer, connect_socket, inject_profile, paired_client};

#[tokio::test(flavor = "current_thread")]
#[ignore = "starts the server and its hidden launcher"]
async fn a_paired_devices_unlock_binds_its_own_seat() {
    let server = TestServer::spawn().expect("spawn");
    let profile = inject_profile(&server.url, "PairTest", "1234", "#ffffff")
        .await
        .unwrap();
    let mut socket = connect_socket(&server.url).await.expect("socket");

    let reply = paired_client(&server.url)
        .await
        .unwrap()
        .post(format!("{}/api/profiles/{profile}/unlock", server.url))
        .json(&json!({ "pin": "1234" }))
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), StatusCode::OK);

    // The socket is this device's seat, so it hears the profile it now holds.
    let heard = tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(Ok(message)) = socket.next().await {
            let text = message.into_text().unwrap_or_default();
            let Ok(event) = serde_json::from_str::<serde_json::Value>(&text) else {
                continue;
            };
            if event["kind"] == "profile_changed" && event["profile"]["id"] == profile.as_str() {
                return true;
            }
        }
        false
    })
    .await
    .expect("no profile_changed for this seat");
    assert!(heard, "the socket closed first");
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "starts the server and its hidden launcher"]
async fn a_cookie_that_was_changed_is_refused() {
    let server = TestServer::spawn().expect("spawn");
    let url = format!("{}/api/profiles", server.url);
    // A real cookie with the last digit of its MAC changed.
    let driver_cookie = server.paired_cookie().await.expect("pair");
    let (head, last) = driver_cookie.split_at(driver_cookie.len() - 1);
    let other = if last == "0" { "1" } else { "0" };
    let forged = format!("{head}{other}");

    let client = reqwest::Client::new();
    for (cookie, want) in [
        (Some(driver_cookie.clone()), StatusCode::OK),
        (Some(forged), StatusCode::UNAUTHORIZED),
        (None, StatusCode::UNAUTHORIZED),
    ] {
        let mut request = client.get(&url);
        if let Some(cookie) = &cookie {
            request = request.header(COOKIE, cookie);
        }
        let status = request.send().await.unwrap().status();
        assert_eq!(status, want, "cookie sent: {}", cookie.is_some());
    }
}
