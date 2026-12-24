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

// ---- The one check in front of the routes (BC.2) --------------------------

/// Every path the router routes, read out of the router itself, so a route
/// can't be added without being asked here.
fn routed(router: &axum::Router) -> Vec<String> {
    let debug = format!("{router:?}");
    // The routes of the table, not the fallback's.
    let table = debug
        .split("fallback_router")
        .next()
        .expect("the routes come first");
    let mut paths: Vec<String> = table
        .split("RouteId(")
        .filter_map(|part| {
            let (_, rest) = part.split_once("): \"")?;
            rest.split('"').next().map(str::to_string)
        })
        .filter(|p| p.starts_with('/'))
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

/// A route's pattern with every parameter filled in.
fn asked(path: &str) -> String {
    path.split('/')
        .map(|part| {
            if part.starts_with(':') || part.starts_with('*') {
                "x"
            } else {
                part
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

const METHODS: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "DELETE", "PATCH", "OPTIONS"];

/// The routed paths that answer anything but 401 to a caller with no cookie,
/// under any method.
async fn open_to_anyone(router: &axum::Router) -> Vec<String> {
    let mut open = Vec::new();
    for path in routed(router) {
        for method in METHODS {
            let request = Request::builder()
                .method(method)
                .uri(asked(&path))
                .body(Body::empty())
                .unwrap();
            let response = router.clone().oneshot(request).await.unwrap();
            if response.status() != StatusCode::UNAUTHORIZED {
                open.push(path.clone());
                break;
            }
        }
    }
    open
}

/// The routes anyone may ask, by name.
const PUBLIC: [&str; 3] = ["/api/version", "/icons/:filename", "/manifest.webmanifest"];

#[tokio::test]
async fn every_route_wants_a_paired_caller_but_the_ones_named() {
    let state = app_state().await;
    let shipped = router(state.clone(), PathBuf::new());
    let paths = routed(&shipped);
    // The walk reads the router's debug text; these fail it if that changes.
    assert!(paths.len() > 25, "{paths:?}");
    for known in ["/api/portal/slot/:n/load", "/ws", "/api/profiles/:id"] {
        assert!(paths.iter().any(|p| p == known), "{known}: {paths:?}");
    }
    assert_eq!(open_to_anyone(&shipped).await, PUBLIC);
}

/// The walk sees a route the gate doesn't cover.
#[tokio::test]
async fn the_walk_catches_a_route_outside_the_gate() {
    let state = app_state().await;
    let router = router(state.clone(), PathBuf::new())
        .route("/api/outside", axum::routing::get(|| async { "open" }));
    let open = open_to_anyone(&router).await;
    assert!(open.iter().any(|p| p == "/api/outside"), "{open:?}");
}

#[tokio::test]
async fn an_unpaired_caller_is_refused_with_a_sentence_and_a_missing_route_too() {
    let state = app_state().await;
    let id = DeviceId::random();
    for cookie in [None, Some(test_cookie(&[9; 32], id))] {
        let headers: Vec<(&str, &str)> = cookie.iter().map(|c| ("cookie", c.as_str())).collect();
        for uri in [
            "/api/figures",
            "/api/profiles",
            "/api/portal",
            "/api/join-qr.png",
            "/api/figures/000009-0000/image",
            "/api",
            "/api/",
            "/api/no-such-route",
            "/api/version/x",
            "/ws",
            "/ws/x",
        ] {
            let answer = ask(&state, "GET", uri, &headers).await;
            assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{uri}");
            let body: serde_json::Value = serde_json::from_str(&answer.body).expect(uri);
            assert_eq!(body["message"], NOT_PAIRED, "{uri}");
        }
    }
    let cookie = test_cookie(&state.hmac_key, id);
    let answer = ask(&state, "GET", "/api/no-such-route", &[("cookie", &cookie)]).await;
    assert_ne!(answer.status, StatusCode::UNAUTHORIZED);
}

/// The page, its files, the icons, the manifest and the version route.
#[tokio::test]
async fn what_an_unpaired_caller_may_have() {
    let state = app_state().await;
    for uri in [
        "/",
        "/index.html",
        "/some/page",
        "/kaos.svg",
        "/icons/icon.svg",
        "/manifest.webmanifest",
        "/api/version",
    ] {
        let answer = ask(&state, "GET", uri, &[]).await;
        assert_eq!(answer.status, StatusCode::OK, "{uri}: {}", answer.body);
    }
}

#[tokio::test]
async fn the_version_route_says_whether_the_caller_is_paired() {
    let state = app_state().await;
    let cookie = test_cookie(&state.hmac_key, DeviceId::random());
    let other = test_cookie(&[9; 32], DeviceId::random());
    for (cookie, paired) in [(None, false), (Some(other), false), (Some(cookie), true)] {
        let headers: Vec<(&str, &str)> = cookie.iter().map(|c| ("cookie", c.as_str())).collect();
        let answer = ask(&state, "GET", "/api/version", &headers).await;
        let body: serde_json::Value = serde_json::from_str(&answer.body).unwrap();
        assert_eq!(body["paired"], paired);
        assert_eq!(body["build_token"], BUILD_TOKEN);
    }
}

/// Refused before the upgrade: the client gets a 401 and takes no seat.
#[tokio::test]
async fn an_unpaired_socket_is_refused_before_it_opens() {
    let state = app_state().await;
    let app = router(state.clone(), PathBuf::new());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });

    let refused = tokio_tungstenite::connect_async(format!("ws://{addr}/ws")).await;
    let Err(tokio_tungstenite::tungstenite::Error::Http(response)) = refused else {
        panic!("not refused: {refused:?}");
    };
    assert_eq!(response.status(), 401);
    assert!(state.sessions.all_ids().await.is_empty());
    assert_eq!(state.events.receiver_count(), 0);
}
