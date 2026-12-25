//! Pairing and the one check in front of the routes, through the shipped router
//! (OpenSpec BC).

use std::path::PathBuf;

use axum::body::Body;
use axum::http::{Request, header};
use tower::ServiceExt;

use super::path_rule_tests::Room;
use super::test_requests;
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
pub(super) fn routed(router: &axum::Router) -> Vec<String> {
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

/// The shipped router on a real port, for what only a socket shows.
async fn serving(state: &Arc<AppState>) -> std::net::SocketAddr {
    let app = router(state.clone(), PathBuf::new());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });
    addr
}

/// Every message a socket opened with `headers` is sent, until it closes.
async fn heard(
    addr: std::net::SocketAddr,
    query: &str,
    headers: &[(&'static str, String)],
) -> Result<Vec<tokio_tungstenite::tungstenite::Message>, u16> {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::{Error, client::IntoClientRequest};

    let mut request = format!("ws://{addr}/ws{query}")
        .into_client_request()
        .unwrap();
    for (name, value) in headers {
        request.headers_mut().insert(*name, value.parse().unwrap());
    }
    let mut socket = match tokio_tungstenite::connect_async(request).await {
        Ok((socket, response)) => {
            assert_eq!(response.status(), 101);
            socket
        }
        Err(Error::Http(response)) => return Err(response.status().as_u16()),
        Err(e) => panic!("connect: {e}"),
    };
    let mut messages = Vec::new();
    while let Ok(Some(Ok(message))) =
        tokio::time::timeout(Duration::from_secs(5), socket.next()).await
    {
        let last = message.is_close();
        messages.push(message);
        if last {
            break;
        }
    }
    Ok(messages)
}

/// The one thing an unpaired socket is sent.
fn turned_away(messages: &[tokio_tungstenite::tungstenite::Message]) {
    use tokio_tungstenite::tungstenite::Message;
    let [Message::Close(Some(frame))] = messages else {
        panic!("not one close: {messages:?}");
    };
    assert_eq!(u16::from(frame.code), CLOSE_UNPAIRED);
    assert_eq!(frame.reason, "");
}

/// Opened and closed, from the portal's own page or from none (BC.40).
#[tokio::test]
async fn an_unpaired_socket_is_opened_and_closed_with_4401() {
    let state = app_state().await;
    let addr = serving(&state).await;
    let foreign_cookie = test_cookie(&[9; 32], DeviceId::random());
    for headers in [
        vec![],
        vec![("origin", format!("http://{addr}"))],
        vec![
            ("origin", format!("http://{addr}")),
            ("cookie", foreign_cookie),
        ],
    ] {
        turned_away(&heard(addr, "", &headers).await.expect("opened"));
    }
}

/// No seat, no eviction, no ghost adopted and no subscription: two phones hold
/// both seats, one of them as a ghost whose profile the caller names.
#[tokio::test]
async fn an_unpaired_socket_touches_no_seat_and_hears_no_event() {
    let state = app_state().await;
    let addr = serving(&state).await;
    state
        .sessions
        .set_pending_unlock(Some("someone".to_string()))
        .await;
    let (dropped, ghost) = test_requests::sit(&state).await;
    state.sessions.ghost(ghost, std::time::Instant::now()).await;
    let (_, live) = test_requests::sit(&state).await;
    let mut events = state.events.subscribe();

    let messages = heard(addr, "?reclaim=someone", &[]).await.expect("opened");
    turned_away(&messages);

    let mut seats: Vec<u64> = state.sessions.all_ids().await.iter().map(|s| s.0).collect();
    seats.sort_unstable();
    assert_eq!(seats, [ghost.0, live.0]);
    let held = state.sessions.get(ghost).await.expect("the ghost");
    assert!(held.ghosted_at.is_some(), "the ghost was adopted");
    assert_eq!(state.sessions.seat_of(dropped).await, Some(ghost));
    assert_eq!(state.events.receiver_count(), 1, "it subscribed");
    assert!(events.try_recv().is_err(), "something was broadcast");
    assert_eq!(
        state
            .connected_clients
            .load(std::sync::atomic::Ordering::Relaxed),
        0
    );
}

#[tokio::test]
async fn an_unpaired_socket_from_another_origin_is_refused_before_it_opens() {
    let state = app_state().await;
    let addr = serving(&state).await;
    let refused = heard(addr, "", &[("origin", FOREIGN.to_string())]).await;
    assert_eq!(refused.err(), Some(403));
}

/// A paired socket is greeted as before.
#[tokio::test]
async fn a_paired_socket_is_welcomed() {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

    let state = app_state().await;
    let addr = serving(&state).await;
    let mut request = format!("ws://{addr}/ws").into_client_request().unwrap();
    let cookie = test_cookie(&state.hmac_key, DeviceId::random());
    request
        .headers_mut()
        .insert("cookie", cookie.parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let first = tokio::time::timeout(Duration::from_secs(5), socket.next())
        .await
        .expect("a first message");
    let Some(Ok(Message::Text(text))) = first else {
        panic!("not a welcome: {first:?}");
    };
    let event: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(event["kind"], "welcome");
    assert_eq!(state.sessions.all_ids().await.len(), 1);
}

// ---- Another site's page (BC.3) --------------------------------------------

const HOST: &str = "pc.local:8765";
const OWN: &str = "http://pc.local:8765";
const FOREIGN: &str = "http://evil.example";

/// A load of the room's figure, `from` the page named.
async fn load_from(room: &Room, method: &str, from: Option<&str>) -> (StatusCode, String) {
    let mut headers = vec![("host", HOST)];
    headers.extend(from.map(|o| ("origin", o)));
    let body = r#"{"figure_id":"00000e-0805"}"#;
    room.send(method, "/api/portal/slot/1/load", &headers, body)
        .await
}

#[tokio::test]
async fn a_post_from_the_servers_own_page_or_from_no_page_is_taken() {
    for from in [Some(OWN), Some("http://PC.local:8765"), None] {
        let mut room = Room::new().await;
        let (status, body) = load_from(&room, "POST", from).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{from:?}: {body}");
        assert!(room.jobs.try_recv().is_ok(), "{from:?}");
    }
}

#[tokio::test]
async fn a_post_from_another_origin_changes_nothing() {
    let mut room = Room::new().await;
    let before = format!("{:?}", *room.state.portal.lock().await);
    for from in [
        FOREIGN,
        "http://pc.local:8090",
        "http://pc.local",
        "https://pc.local",
        "null",
    ] {
        let (status, body) = load_from(&room, "POST", Some(from)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{from}");
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["message"], CROSS_ORIGIN, "{from}");
    }
    // Two `Origin`s, one of them ours.
    let two = [("host", HOST), ("origin", OWN), ("origin", FOREIGN)];
    let (status, _) = room
        .send("POST", "/api/portal/slot/1/clear", &two, "")
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(room.jobs.try_recv().is_err());
    assert_eq!(format!("{:?}", *room.state.portal.lock().await), before);
}

/// Every method that can change something, not only the one the phone posts.
#[tokio::test]
async fn any_changing_method_from_another_origin_is_refused() {
    let room = Room::new().await;
    let uri = format!("/api/profiles/{}", room.mine);
    let headers = [("host", HOST), ("origin", FOREIGN)];
    for method in ["POST", "PUT", "DELETE", "PATCH", "OPTIONS"] {
        let (status, _) = room.send(method, &uri, &headers, r#"{"pin":"1111"}"#).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method}");
    }
    assert_eq!(room.state.profiles.list().await.unwrap().len(), 2);
    // Reading is the browser's to guard: the reply never reaches the page.
    for method in ["GET", "HEAD"] {
        let (status, _) = room.send(method, "/api/profiles", &headers, "").await;
        assert_eq!(status, StatusCode::OK, "{method}");
    }
}

/// A socket is a `GET` that can go on to say anything, so it is judged too.
#[tokio::test]
async fn a_socket_from_another_origin_is_refused_before_it_opens() {
    use tokio_tungstenite::tungstenite::{Error, client::IntoClientRequest};

    let state = app_state().await;
    let app = router(state.clone(), PathBuf::new());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });
    let cookie = test_cookie(&state.hmac_key, DeviceId::random());
    let ask = |origin: String| {
        let mut request = format!("ws://{addr}/ws").into_client_request().unwrap();
        request
            .headers_mut()
            .insert("cookie", cookie.parse().unwrap());
        request
            .headers_mut()
            .insert("origin", origin.parse().unwrap());
        tokio_tungstenite::connect_async(request)
    };

    let refused = ask(FOREIGN.into()).await;
    let Err(Error::Http(response)) = refused else {
        panic!("not refused: {refused:?}");
    };
    assert_eq!(response.status(), 403);
    assert!(state.sessions.all_ids().await.is_empty());

    let own = ask(format!("http://{addr}")).await;
    assert!(own.is_ok(), "{own:?}");
}

/// The origin rule leaves `GET` alone, which holds only while none of them
/// changes anything. A new one fails the list here until it has been looked at.
#[tokio::test]
async fn no_get_changes_the_portal_a_profile_or_a_file() {
    let mut room = Room::new().await;
    let shipped = router(room.state.clone(), PathBuf::new());
    let mut reads = vec![
        "/api/figures",
        "/api/figures/:id/image",
        "/api/games",
        "/api/games/:serial/image",
        "/api/join-qr.png",
        "/api/launcher/render-2x",
        "/api/launcher/window-mode",
        "/api/portal",
        "/api/profiles",
        "/api/status",
        "/api/version",
        "/icons/:filename",
        "/manifest.webmanifest",
        "/ws",
    ];
    if cfg!(feature = "sky-stats") {
        reads.push("/api/profiles/:profile_id/figures/:figure_id/stats");
    }
    reads.sort_unstable();

    // As the profile that has played the figure, so its stats are there to read.
    room.unlock(&room.theirs).await;
    let before = room.everything().await;
    let mut found = Vec::new();
    for path in routed(&shipped) {
        if path.starts_with("/api/_test/") {
            continue;
        }
        let uri = path
            .replace(":profile_id", &room.theirs)
            .replace(":figure_id", "00000e-0805")
            .replace("/figures/:id", "/figures/00000e-0805")
            .replace("/profiles/:id", &format!("/profiles/{}", room.mine))
            .replace(":serial", "BLUS30968")
            .replace(":filename", "icon-180.png")
            .replace(":n", "1");
        assert!(!uri.contains(':'), "{path}: give its parameter a value");
        let (status, body) = room.send("GET", &uri, &[], "").await;
        if status != StatusCode::METHOD_NOT_ALLOWED {
            found.push(path.clone());
        }
        // The one that reads a profile's file got as far as reading it.
        if path.ends_with("/stats") {
            assert_eq!(status, StatusCode::OK, "{body}");
        }
    }
    // The page, which is the fallback's and in no table.
    room.send("GET", "/", &[], "").await;
    assert_eq!(found, reads);
    assert_eq!(room.everything().await, before);
    assert!(room.jobs.try_recv().is_err());
}

// ---- The code only for a paired phone (BC.5) -------------------------------

const PLAIN_LINK: &str = r#"<link rel="manifest" href="/manifest.webmanifest">"#;

async fn start_url(state: &Arc<AppState>, uri: &str, headers: &[(&str, &str)]) -> String {
    let answer = ask(state, "GET", uri, headers).await;
    assert_eq!(answer.status, StatusCode::OK, "{uri}: {}", answer.body);
    assert_eq!(answer.header(header::CACHE_CONTROL), Some("no-store"));
    let manifest: serde_json::Value = serde_json::from_str(&answer.body).expect(uri);
    manifest["start_url"].as_str().expect("start_url").into()
}

/// The token the page a browser gets carries, if it carries one.
async fn page_token(state: &Arc<AppState>, uri: &str, headers: &[(&str, &str)]) -> Option<String> {
    let answer = ask(state, "GET", uri, headers).await;
    assert_eq!(answer.status, StatusCode::OK, "{uri}");
    assert_eq!(answer.header(header::CACHE_CONTROL), Some("no-store"));
    let linked = answer
        .body
        .split_once(r#"href="/manifest.webmanifest?t="#)
        .map(|(_, rest)| rest.split('"').next().expect("a token").to_string());
    assert_eq!(answer.body.contains(PLAIN_LINK), linked.is_none(), "{uri}");
    linked
}

#[tokio::test]
async fn the_manifest_gives_the_code_only_for_the_token() {
    let state = app_state().await;
    let token = Pairing::new(&state.hmac_key).manifest_token();
    let other = Pairing::new(&[9; 32]).manifest_token();
    let code = hex::encode(&state.hmac_key);
    let cookie = test_cookie(&state.hmac_key, DeviceId::random());
    for query in [
        String::new(),
        "?t=".into(),
        "?t".into(),
        format!("?t={other}"),
        format!("?t={code}"),
        format!("?k={token}"),
    ] {
        let uri = format!("/manifest.webmanifest{query}");
        // A cookie alone is not the token.
        for headers in [&[][..], &[("cookie", cookie.as_str())][..]] {
            assert_eq!(start_url(&state, &uri, headers).await, "/", "{query}");
        }
    }
    for query in [format!("?t={token}"), format!("?t=junk&t={token}")] {
        let uri = format!("/manifest.webmanifest{query}");
        assert_eq!(
            start_url(&state, &uri, &[]).await,
            format!("/?k={code}"),
            "{query}"
        );
    }
}

#[tokio::test]
async fn only_a_paired_browsers_page_has_the_token() {
    let state = app_state().await;
    let token = Pairing::new(&state.hmac_key).manifest_token();
    let cookie = test_cookie(&state.hmac_key, DeviceId::random());
    let other = test_cookie(&[9; 32], DeviceId::random());
    for uri in ["/", "/index.html", "/some/page"] {
        assert_eq!(page_token(&state, uri, &[]).await, None, "{uri}");
        let headers = [("cookie", other.as_str())];
        assert_eq!(page_token(&state, uri, &headers).await, None, "{uri}");
        let headers = [("cookie", cookie.as_str())];
        let got = page_token(&state, uri, &headers).await;
        assert_eq!(got.as_ref(), Some(&token), "{uri}");
    }
}

/// The rewrite looks for the link and the start address as they are written, so
/// a change to either file fails here instead of quietly stopping it.
#[test]
fn the_page_and_the_manifests_hold_the_text_that_is_rewritten() {
    use crate::embedded_assets::MANIFEST_LINK;
    assert_eq!(MANIFEST_LINK, PLAIN_LINK);
    let source = include_str!("../../../phone/index.html");
    assert_eq!(source.matches(MANIFEST_LINK).count(), 1, "the source page");
    let (built, _) = crate::embedded_assets::lookup("index.html").expect("phone/dist is built");
    let built = String::from_utf8(built).expect("utf-8");
    assert_eq!(built.matches(MANIFEST_LINK).count(), 1, "the built page");
    for manifest in [
        include_str!("../../../phone/assets/manifest.webmanifest"),
        include_str!("../../../phone/assets/manifest-dev.webmanifest"),
    ] {
        assert_eq!(manifest.matches(r#""start_url": "/""#).count(), 1);
    }
}

#[tokio::test]
async fn the_invite_picture_is_for_paired_phones() {
    let mut state = app_state().await;
    Arc::get_mut(&mut state).expect("sole owner").join_qr_png = Arc::new(b"picture".to_vec());
    let unpaired = ask(&state, "GET", "/api/join-qr.png", &[]).await;
    assert_eq!(unpaired.status, StatusCode::UNAUTHORIZED);
    assert!(!unpaired.body.contains("picture"));

    let cookie = test_cookie(&state.hmac_key, DeviceId::random());
    let paired = ask(&state, "GET", "/api/join-qr.png", &[("cookie", &cookie)]).await;
    assert_eq!(paired.status, StatusCode::OK);
    assert_eq!(paired.body, "picture");
    assert_eq!(
        paired.header(header::CACHE_CONTROL),
        Some("private, max-age=3600")
    );
}

/// `401` means "not paired" to the phone, which drops to the pairing screen on
/// one (OpenSpec BC.32): a paired phone's wrong PIN and its lockout are `403`,
/// and nothing but the gate answers `401`.
#[tokio::test]
async fn a_wrong_pin_is_not_a_401() {
    let state = app_state().await;
    let profile = state
        .profiles
        .create("Ash", "1111", "#ff0000")
        .await
        .unwrap();
    let cookie = test_cookie(&state.hmac_key, DeviceId::random());
    let unlock = async |pin: &str| {
        let request = Request::builder()
            .method("POST")
            .uri(format!("/api/profiles/{profile}/unlock"))
            .header("cookie", &cookie)
            .header("content-type", "application/json")
            .body(Body::from(format!(r#"{{"pin":"{pin}"}}"#)))
            .unwrap();
        let response = router(state.clone(), PathBuf::new())
            .oneshot(request)
            .await
            .unwrap();
        response.status()
    };
    // Past the strikes that lock the profile, then the right PIN while locked.
    for _ in 0..=crate::profiles::LOCKOUT_STRIKES {
        assert_eq!(unlock("9999").await, StatusCode::FORBIDDEN);
    }
    assert_eq!(unlock("1111").await, StatusCode::FORBIDDEN);

    // Nor any route in another file: every source of the server but its tests.
    let mut dirs = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
    let mut answers = Vec::new();
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                dirs.push(path);
            } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") {
                let text = std::fs::read_to_string(&path).unwrap().replace('\r', "");
                let shipped = text.split("\n#[cfg(test)]\nmod ").next().unwrap();
                let found = shipped.matches("UNAUTHORIZED").count();
                answers.extend(std::iter::repeat_n(name, found));
            }
        }
    }
    assert_eq!(answers, ["http.rs"], "the gate's");
}

/// A lockout's reply carries the seconds left and a wrong PIN's doesn't, which
/// is how the phone tells them apart (OpenSpec AX.143).
#[tokio::test]
async fn only_a_lockout_answers_with_seconds_to_wait() {
    let state = app_state().await;
    let profile = state
        .profiles
        .create("Ash", "1111", "#ff0000")
        .await
        .unwrap();
    let cookie = test_cookie(&state.hmac_key, DeviceId::random());
    let unlock = async |pin: &str| {
        let request = Request::builder()
            .method("POST")
            .uri(format!("/api/profiles/{profile}/unlock"))
            .header("cookie", &cookie)
            .header("content-type", "application/json")
            .body(Body::from(format!(r#"{{"pin":"{pin}"}}"#)))
            .unwrap();
        let response = router(state.clone(), PathBuf::new())
            .oneshot(request)
            .await
            .unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    };
    let secs = |body: &str| {
        let body: serde_json::Value = serde_json::from_str(body).expect(body);
        assert!(body["message"].is_string(), "{body}");
        body["retry_after_secs"].as_u64().expect("seconds")
    };
    let whole = crate::profiles::LOCKOUT_DURATION.as_secs();

    for _ in 1..crate::profiles::LOCKOUT_STRIKES {
        assert_eq!(
            unlock("9999").await,
            (
                StatusCode::FORBIDDEN,
                r#"{"message":"That PIN didn't work. Try again."}"#.to_string()
            )
        );
    }
    // The strike that locks says the whole lockout...
    let (status, body) = unlock("9999").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(secs(&body), whole);
    // ...and every PIN after it, right or wrong, what is left.
    for pin in ["1111", "9999"] {
        let (status, body) = unlock(pin).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!((1..=whole).contains(&secs(&body)), "{body}");
    }
    // Locked again three seconds ago: what is left, not the whole of it.
    state.profiles.lockouts.record_success(&profile).await;
    let ago = std::time::Instant::now() - std::time::Duration::from_secs(3);
    for _ in 0..crate::profiles::LOCKOUT_STRIKES {
        state.profiles.lockouts.record_failure(&profile, ago).await;
    }
    let (status, body) = unlock("1111").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!((1..=whole - 3).contains(&secs(&body)), "{body}");
}

/// A profile past the last spot is refused in a sentence the phone can show
/// (OpenSpec AX.150).
#[tokio::test]
async fn a_full_house_refuses_a_profile_in_a_sentence() {
    let state = app_state().await;
    for name in ["Ash", "Bea", "Cy", "Dot"] {
        state
            .profiles
            .create(name, "1111", "#ff0000")
            .await
            .unwrap();
    }
    let request = Request::builder()
        .method("POST")
        .uri("/api/profiles")
        .header("cookie", test_cookie(&state.hmac_key, DeviceId::random()))
        .header("content-type", "application/json")
        .body(Body::from(
            r##"{"display_name":"Eve","pin":"1111","color":"#ff0000"}"##,
        ))
        .unwrap();
    let response = router(state.clone(), PathBuf::new())
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "message": "All 4 profile spots are taken. Delete one to make room."
        })
    );
    assert_eq!(state.profiles.count().await.unwrap(), 4);
}

/// What pairs a browser is in requests and replies and never in the log: the
/// code, a cookie's value, the manifest's token. Each is sent down the paired
/// path and the refused ones.
#[test]
fn nothing_that_pairs_a_browser_is_logged() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (secrets, log) = crate::test_log::logged(|| {
        runtime.block_on(async {
            let state = app_state().await;
            let code = hex::encode(&state.hmac_key);
            let token = Pairing::new(&state.hmac_key).manifest_token();
            let good = test_cookie(&state.hmac_key, DeviceId::random());
            let other = test_cookie(&[9; 32], DeviceId::random());
            for cookie in [&good, &other] {
                for from in [OWN, FOREIGN] {
                    let headers = [
                        ("cookie", cookie.as_str()),
                        ("host", HOST),
                        ("origin", from),
                    ];
                    for path in ["/", "/api/figures", "/ws", "/api/nowhere", "/x"] {
                        for method in ["GET", "POST"] {
                            let uri = format!("{path}?k={code}&t={token}");
                            ask(&state, method, &uri, &headers).await;
                        }
                    }
                    let uri = format!("/manifest.webmanifest?t={token}");
                    ask(&state, "GET", &uri, &headers).await;
                }
            }
            let value = |cookie: &str| cookie.split_once('=').unwrap().1.to_string();
            vec![code, token, value(&good), value(&other)]
        })
    });
    // Both refusals were logged, so there was a log to look in.
    for rule in ["refused: not paired", "refused: another origin"] {
        assert!(log.contains(rule), "{rule}");
    }
    for (i, secret) in secrets.iter().enumerate() {
        assert!(!log.contains(secret.as_str()), "secret {i} is in the log");
        // A cookie's two halves apart, too.
        for half in secret.split('.') {
            assert!(!log.contains(half), "part of secret {i} is in the log");
        }
    }
}
