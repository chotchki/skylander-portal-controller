//! Pairing and the one check in front of the routes, through the shipped router
//! (OpenSpec BC).

use std::path::PathBuf;

use axum::body::Body;
use axum::http::{Request, header};
use tower::ServiceExt;

use super::ws_handshake_tests::app_state;
use super::*;
use crate::pairing::{DeviceId, Pairing, test_cookie};

/// What a route answered: its status, headers and body.
struct Answer {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: String,
}

impl Answer {
    fn header(&self, name: header::HeaderName) -> Option<&str> {
        self.headers.get(name).map(|v| v.to_str().expect("ascii"))
    }

    /// The device of the cookie it set, judged by this install.
    fn paired_as(&self, state: &AppState) -> Option<DeviceId> {
        let set = self.header(header::SET_COOKIE)?;
        let pair = set.split(';').next().expect("a pair");
        Pairing::new(&state.hmac_key).device([pair])
    }
}

async fn ask(state: &Arc<AppState>, method: &str, uri: &str, headers: &[(&str, &str)]) -> Answer {
    let mut request = Request::builder().method(method).uri(uri);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = router(state.clone(), PathBuf::new())
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    Answer {
        status,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

fn join(state: &AppState) -> String {
    format!("/?k={}", hex::encode(&state.hmac_key))
}

#[tokio::test]
async fn the_join_address_pairs_and_drops_the_code() {
    let state = app_state().await;
    let answer = ask(&state, "GET", &join(&state), &[]).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.header(header::LOCATION), Some("/"));
    assert_eq!(answer.header(header::CACHE_CONTROL), Some("no-store"));
    assert!(answer.paired_as(&state).is_some());

    // The attributes as sent.
    let set = answer.header(header::SET_COOKIE).unwrap();
    let mut parts = set.split("; ");
    let (name, value) = parts.next().unwrap().split_once('=').unwrap();
    assert_eq!(name, Pairing::new(&state.hmac_key).cookie_name());
    assert_eq!(value.len(), 97);
    assert_eq!(
        parts.collect::<Vec<_>>(),
        ["Max-Age=34560000", "Path=/", "HttpOnly", "SameSite=Lax"]
    );

    // A second browser is a device of its own.
    let other = ask(&state, "GET", &join(&state), &[]).await;
    assert_ne!(other.paired_as(&state), answer.paired_as(&state));
}

#[tokio::test]
async fn a_paired_browser_stays_the_device_it_was() {
    let state = app_state().await;
    let id = DeviceId::random();
    let cookie = test_cookie(&state.hmac_key, id);
    let answer = ask(&state, "GET", &join(&state), &[("cookie", &cookie)]).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.header(header::LOCATION), Some("/"));
    assert_eq!(answer.paired_as(&state), Some(id));
}

#[tokio::test]
async fn a_wrong_code_redirects_with_no_cookie() {
    let state = app_state().await;
    let wrong = hex::encode([9u8; 32]);
    let paired = test_cookie(&state.hmac_key, DeviceId::random());
    for uri in [
        format!("/?k={wrong}"),
        "/?k=".into(),
        "/?k".into(),
        "/?k=zz".into(),
    ] {
        // Paired or not: a paired browser keeps the cookie it has.
        for headers in [&[][..], &[("cookie", paired.as_str())][..]] {
            let answer = ask(&state, "GET", &uri, headers).await;
            assert_eq!(answer.status, StatusCode::SEE_OTHER, "{uri}");
            assert_eq!(answer.header(header::LOCATION), Some("/"), "{uri}");
            assert_eq!(answer.header(header::SET_COOKIE), None, "{uri}");
        }
    }
}

#[tokio::test]
async fn other_query_keys_survive_and_either_of_two_codes_will_do() {
    let state = app_state().await;
    let code = hex::encode(&state.hmac_key);
    let wrong = hex::encode([9u8; 32]);
    for (uri, to) in [
        (format!("/?a=1&k={code}&b=%20c"), "/?a=1&b=%20c"),
        (format!("/?k={wrong}&k={code}"), "/"),
        (format!("/?k={code}&k={wrong}"), "/"),
    ] {
        let answer = ask(&state, "GET", &uri, &[]).await;
        assert_eq!(answer.header(header::LOCATION), Some(to), "{uri}");
        assert!(answer.paired_as(&state).is_some(), "{uri}");
    }
}

#[tokio::test]
async fn a_bad_cookie_with_the_right_code_is_a_new_device() {
    let state = app_state().await;
    let id = DeviceId::random();
    // Another install's: its name differs, and renamed to ours its MAC does.
    let other = test_cookie(&[9; 32], id);
    let ours = Pairing::new(&state.hmac_key).cookie_name();
    let renamed = format!("{ours}={}", other.split_once('=').unwrap().1);
    for cookie in [other, renamed, format!("{ours}=junk")] {
        let answer = ask(&state, "GET", &join(&state), &[("cookie", &cookie)]).await;
        let paired = answer.paired_as(&state);
        assert!(paired.is_some() && paired != Some(id));
    }
}

#[tokio::test]
async fn head_pairs_nobody_and_only_the_root_pairs() {
    let state = app_state().await;
    let head = ask(&state, "HEAD", &join(&state), &[]).await;
    assert_eq!(head.status, StatusCode::OK);
    assert_eq!(head.header(header::SET_COOKIE), None);

    let code = hex::encode(&state.hmac_key);
    for uri in [format!("/index.html?k={code}"), format!("/x?k={code}")] {
        let answer = ask(&state, "GET", &uri, &[]).await;
        assert_eq!(answer.status, StatusCode::OK, "{uri}");
        assert_eq!(answer.header(header::SET_COOKIE), None, "{uri}");
    }
}

/// A phone in use never runs out: each page load gives the cookie its full age.
#[tokio::test]
async fn a_page_load_gives_a_paired_browser_its_cookie_again() {
    let state = app_state().await;
    let id = DeviceId::random();
    let cookie = test_cookie(&state.hmac_key, id);
    for uri in ["/", "/index.html", "/some/page", "/?a=1"] {
        let answer = ask(&state, "GET", uri, &[("cookie", &cookie)]).await;
        assert_eq!(answer.status, StatusCode::OK, "{uri}");
        assert_eq!(answer.paired_as(&state), Some(id), "{uri}");
        assert!(answer.body.contains("<html"), "{uri}");
        assert_eq!(answer.header(header::CACHE_CONTROL), Some("no-store"));

        let unpaired = ask(&state, "GET", uri, &[]).await;
        assert_eq!(unpaired.header(header::SET_COOKIE), None, "{uri}");
    }
    // A file of the bundle is not a page load.
    let file = ask(&state, "GET", "/kaos.svg", &[("cookie", &cookie)]).await;
    assert_eq!(file.status, StatusCode::OK);
    assert_eq!(file.header(header::SET_COOKIE), None);
    assert!(!file.body.contains("<html"));
}
