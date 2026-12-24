//! What a user meets of pairing, in a real browser (OpenSpec BC.8, BC.40,
//! BC.41). The pairing code is in the join address the server logged; nothing
//! here prints it or a cookie.

use std::time::Duration;

use fantoccini::Locator;
use reqwest::StatusCode;
use reqwest::header::COOKIE;
use serde_json::json;
use skylander_e2e_tests::{
    PAIRING_COOKIE, Phone, TestServer, inject_load_outcomes, inject_profile, launch_giants,
    paired_client, set_session_profile,
};

/// Covers the phone's backoff, which tops out at 8 s between tries.
const BACK: Duration = Duration::from_secs(30);

const PAIRING: &str = ".pairing-required";
const PICKER: &str = ".profile-picker";

/// The app's address with no code, and the code.
fn address_and_code(server: &TestServer) -> (String, String) {
    let (app, code) = server
        .join_url
        .split_once("/?k=")
        .expect("a join address with a code");
    (app.to_string(), code.to_string())
}

async fn open(server: &TestServer, address: &str) -> Phone {
    Phone::new(address, &server.chromedriver_url)
        .await
        .expect("open the app")
}

async fn shows(phone: &Phone, selector: &str) {
    phone
        .wait_for(Locator::Css(selector), BACK)
        .await
        .unwrap_or_else(|_| panic!("never showed {selector}"));
}

async fn run(phone: &Phone, script: &str) -> serde_json::Value {
    phone.client.execute(script, vec![]).await.expect("script")
}

async fn has_cookie(phone: &Phone) -> bool {
    phone.cookie().await.is_ok()
}

/// What this page holds of the old scheme's key.
async fn stored_key_is_gone(phone: &Phone) -> bool {
    run(phone, "return localStorage.getItem('hmac_key') === null;").await == json!(true)
}

/// Whether the address holds neither a query nor a fragment.
async fn address_is_bare(phone: &Phone) -> bool {
    let url = phone.client.current_url().await.expect("address");
    url.path() == "/" && url.query().is_none() && url.fragment().is_none()
}

/// Stores `value` as the old scheme's key and reloads, as a tab paired by an
/// earlier version meets this one.
async fn reload_with_stored_key(phone: &Phone, value: &str) {
    let script = "localStorage.setItem('hmac_key', arguments[0]);
                  window.__before_reload = true;
                  location.reload();";
    phone
        .client
        .execute(script, vec![json!(value)])
        .await
        .expect("store and reload");
    phone
        .wait_until(BACK, || async {
            phone
                .client
                .execute("return window.__before_reload === undefined;", vec![])
                .await
                .is_ok_and(|v| v == json!(true))
        })
        .await
        .expect("never reloaded");
}

/// How this document was arrived at: `reload`, or `navigate` with any
/// redirects on the way.
async fn arrived(phone: &Phone) -> (String, u64) {
    let v = run(
        phone,
        "const n = performance.getEntriesByType('navigation')[0];
         return [n.type, n.redirectCount];",
    )
    .await;
    serde_json::from_value(v).expect("a navigation entry")
}

/// An unpaired page, on the screen that says so.
async fn unpaired_page(server: &TestServer) -> Phone {
    let (app, _) = address_and_code(server);
    let phone = open(server, &app).await;
    shows(&phone, PAIRING).await;
    phone
}

// ---- BC.8 ----------------------------------------------------------------

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn an_unpaired_browser_is_shown_pairing_and_refused_the_figures() {
    let server = TestServer::spawn().expect("spawn");
    let phone = unpaired_page(&server).await;
    assert!(!has_cookie(&phone).await, "the bare address set a cookie");

    let status = phone
        .client
        .execute_async(
            "const done = arguments[arguments.length - 1];
             fetch('/api/figures').then(r => done(r.status), () => done(0));",
            vec![],
        )
        .await
        .expect("fetch");
    assert_eq!(status, json!(401), "the figure list");

    phone.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn the_join_address_lands_on_the_profile_picker_with_no_code() {
    let server = TestServer::spawn().expect("spawn");
    let phone = open(&server, &server.phone_url().await.unwrap()).await;

    shows(&phone, PICKER).await;
    assert!(
        address_is_bare(&phone).await,
        "the address holds more than /"
    );
    assert!(has_cookie(&phone).await, "no pairing cookie");
    assert!(
        phone.client.find(Locator::Css(PAIRING)).await.is_err(),
        "the pairing screen is up"
    );

    phone.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_launcher_restart_leaves_the_browser_paired() {
    let mut server = TestServer::spawn().expect("spawn");
    inject_profile(&server.url, "Ash", "1234", "#39d39f")
        .await
        .unwrap();
    let phone = open(&server, &server.phone_url().await.unwrap()).await;
    shows(&phone, ".profile-card:not(.add)").await;
    let before = phone.cookie().await.unwrap();

    run(&phone, "window.__unreloaded = true;").await;
    server.restart_server().expect("restart");

    // A new boot id: the page reloads itself once it is back.
    phone
        .wait_until(BACK, || async {
            phone
                .client
                .execute("return window.__unreloaded === undefined;", vec![])
                .await
                .is_ok_and(|v| v == json!(true))
        })
        .await
        .expect("the page never came back to the new server");
    shows(&phone, ".status-dot[aria-label=connected]").await;
    // A command of its own, with no scan.
    phone.sign_in("1234").await.expect("sign in");
    shows(&phone, ".game-picker .game-card").await;
    assert!(phone.client.find(Locator::Css(PAIRING)).await.is_err());
    assert!(phone.cookie().await.unwrap() == before, "a new cookie");

    phone.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_stored_key_and_no_cookie_ends_paired_with_the_key_removed() {
    let server = TestServer::spawn().expect("spawn");
    let (_, code) = address_and_code(&server);
    let phone = unpaired_page(&server).await;
    assert!(!has_cookie(&phone).await);

    reload_with_stored_key(&phone, &code).await;

    shows(&phone, PICKER).await;
    phone
        .wait_until(BACK, || async { has_cookie(&phone).await })
        .await
        .expect("never paired");
    assert!(stored_key_is_gone(&phone).await, "the key is still stored");
    assert!(
        address_is_bare(&phone).await,
        "the address holds more than /"
    );
    assert!(phone.client.find(Locator::Css(PAIRING)).await.is_err());

    phone.close().await.unwrap();
}

/// The second phone sends the first one's session number, the way a phone of
/// the signed scheme named itself.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_second_browser_that_names_the_firsts_session_acts_as_itself() {
    let server = TestServer::spawn().expect("spawn");
    let ash = inject_profile(&server.url, "Ash", "1111", "#ff6b2a")
        .await
        .unwrap();
    let sam = inject_profile(&server.url, "Sam", "2222", "#5ac96b")
        .await
        .unwrap();
    launch_giants(&server.url).await.unwrap();
    inject_load_outcomes(&server.url, json!([{"kind": "ok"}, {"kind": "ok"}]))
        .await
        .unwrap();

    let join = server.phone_url().await.unwrap();
    let first = open(&server, &join).await;
    let ash_seat = seat_of(&first).await;
    set_session_profile(&server.url, ash_seat, &ash)
        .await
        .unwrap();
    let second = open(&server, &join).await;
    let sam_seat = seat_of(&second).await;
    set_session_profile(&server.url, sam_seat, &sam)
        .await
        .unwrap();
    for phone in [&first, &second] {
        phone.wait_for_portal(BACK).await.expect("portal");
    }

    // Ash places a figure, so Ash has a file Sam could be after.
    first.open_toy_box_lid().await.unwrap();
    first.place_first_figure().await.unwrap();
    let harness = paired_client(&server.url).await.unwrap();
    let ashes_figure = loaded(&harness, &server, 1).await.0;

    let as_sam = second.http().await.expect("Sam's cookie");
    let forged =
        |request: reqwest::RequestBuilder| request.header("x-session-id", ash_seat.to_string());
    let base = &server.url;
    let stats = format!("{base}/api/profiles/{ash}/figures/{ashes_figure}/stats");
    let reset = format!("{base}/api/profiles/{ash}/figures/{ashes_figure}/reset");
    // Ash's own browser is answered, so the refusals below are about who asks.
    let own = first
        .http()
        .await
        .unwrap()
        .get(&stats)
        .send()
        .await
        .unwrap();
    assert_eq!(own.status(), StatusCode::OK, "Ash's own stats");
    let theirs = forged(as_sam.get(&stats)).send().await.unwrap();
    assert_eq!(theirs.status(), StatusCode::FORBIDDEN, "stats");
    let theirs = forged(as_sam.post(&reset)).send().await.unwrap();
    assert_eq!(theirs.status(), StatusCode::FORBIDDEN, "reset");

    // A load is taken, as Sam's.
    let figures: Vec<serde_json::Value> = harness
        .get(format!("{base}/api/figures"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let other = figures
        .iter()
        .filter_map(|f| f["id"].as_str())
        .find(|id| *id != ashes_figure)
        .expect("a second figure");
    let load = forged(as_sam.post(format!("{base}/api/portal/slot/2/load")))
        .json(&json!({ "figure_id": other }))
        .send()
        .await
        .unwrap();
    assert_eq!(load.status(), StatusCode::ACCEPTED, "load");
    assert_eq!(loaded(&harness, &server, 2).await.1, sam, "placed by");

    first.close().await.unwrap();
    second.close().await.unwrap();
}

async fn seat_of(phone: &Phone) -> u64 {
    phone
        .wait_until(BACK, || async {
            matches!(phone.session_id().await, Ok(Some(_)))
        })
        .await
        .expect("no Welcome");
    phone.session_id().await.unwrap().unwrap()
}

/// The figure and owner of `slot` (1 is the first), once it is loaded.
async fn loaded(harness: &reqwest::Client, server: &TestServer, slot: usize) -> (String, String) {
    let url = format!("{}/api/portal", server.url);
    let deadline = std::time::Instant::now() + BACK;
    loop {
        let portal: serde_json::Value = harness
            .get(&url)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let held = &portal[slot - 1];
        if held["kind"] == "loaded" {
            return (
                held["figure_id"].as_str().expect("figure id").to_string(),
                held["placed_by"].as_str().unwrap_or_default().to_string(),
            );
        }
        assert!(
            std::time::Instant::now() < deadline,
            "slot {slot} never loaded: {portal}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

// ---- BC.41 ---------------------------------------------------------------

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_cookie_removed_while_the_app_is_open_shows_pairing_and_rejoins() {
    let server = TestServer::spawn().expect("spawn");
    let profile = inject_profile(&server.url, "Ash", "1234", "#39d39f")
        .await
        .unwrap();
    let join = server.phone_url().await.unwrap();
    let phone = open(&server, &join).await;
    set_session_profile(&server.url, seat_of(&phone).await, &profile)
        .await
        .unwrap();
    shows(&phone, ".game-card--giants").await;

    phone.client.delete_all_cookies().await.expect("cookies");
    assert!(!has_cookie(&phone).await);
    // The next tap. The card is still there behind anything that shows.
    assert!(phone.js_click(".game-card--giants").await.unwrap());
    shows(&phone, PAIRING).await;

    phone.client.goto(&join).await.expect("the join address");
    shows(&phone, ".app .status-dot[aria-label=connected]").await;
    phone
        .wait_until(BACK, || async {
            phone.client.find(Locator::Css(PAIRING)).await.is_err()
        })
        .await
        .expect("still on the pairing screen");
    assert!(has_cookie(&phone).await);

    phone.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_fragment_key_is_traded_and_gone_from_the_address() {
    let server = TestServer::spawn().expect("spawn");
    let (app, code) = address_and_code(&server);
    let phone = open(&server, &format!("{app}/#k={code}")).await;

    shows(&phone, PICKER).await;
    phone
        .wait_until(BACK, || async {
            has_cookie(&phone).await && address_is_bare(&phone).await
        })
        .await
        .expect("never paired at a bare address");
    assert!(phone.client.find(Locator::Css(PAIRING)).await.is_err());
    assert!(stored_key_is_gone(&phone).await);

    phone.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_malformed_stored_key_is_removed_and_never_sent() {
    let server = TestServer::spawn().expect("spawn");
    let phone = unpaired_page(&server).await;
    // One digit short, and one that isn't a digit.
    for bad in ["0".repeat(63), format!("{}g", "0".repeat(63))] {
        reload_with_stored_key(&phone, &bad).await;
        shows(&phone, PAIRING).await;
        assert!(stored_key_is_gone(&phone).await, "kept {} chars", bad.len());
        // A trade leaves the page for the join address and comes back by its
        // redirect, so this would no longer read as the reload.
        assert_eq!(arrived(&phone).await, ("reload".to_string(), 0), "sent");
        assert!(!has_cookie(&phone).await);
    }

    phone.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_wrong_stored_key_ends_on_pairing_with_no_second_try() {
    let server = TestServer::spawn().expect("spawn");
    let phone = unpaired_page(&server).await;

    reload_with_stored_key(&phone, &"0".repeat(64)).await;

    // Sent once: the join address redirected back with no cookie.
    phone
        .wait_until(BACK, || async {
            phone.client.find(Locator::Css(PAIRING)).await.is_ok()
                && arrived(&phone).await == ("navigate".to_string(), 1)
        })
        .await
        .expect("never came back from the join address");
    assert!(stored_key_is_gone(&phone).await, "the key is still stored");
    assert!(!has_cookie(&phone).await);
    // A second try would be set off by the server's answers to this page, the
    // version at load and again as its socket closes. Both come within the
    // first second or two; 5 s is well past them.
    run(&phone, "window.__settled = true;").await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(
        run(&phone, "return window.__settled === true;").await,
        json!(true)
    );

    phone.close().await.unwrap();
}

/// Also BC.40's: the socket of an unpaired page is opened and closed with 4401,
/// and the page stops trying.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn an_unpaired_pages_socket_is_closed_4401_and_not_tried_again() {
    let server = TestServer::spawn().expect("spawn");
    let phone = unpaired_page(&server).await;
    // Sockets the page opens from here on are counted. The retry ladder
    // (`phone/src/ws.rs`) is 1, 2, 4 then 8 s, so a page still trying makes
    // one within 1 s of a close and three within 7; 10 s holds them.
    run(
        &phone,
        "window.__Real = window.WebSocket;
         window.__made = 0;
         window.WebSocket = class extends window.__Real {
             constructor(url) { super(url); window.__made++; }
         };",
    )
    .await;
    tokio::time::sleep(Duration::from_secs(10)).await;
    assert_eq!(run(&phone, "return window.__made;").await, json!(0));
    assert!(phone.client.find(Locator::Css(PAIRING)).await.is_ok());

    // What the server does with such a socket, as this browser sees it.
    let seen = phone
        .client
        .execute_async(
            "const done = arguments[arguments.length - 1];
             const socket = new window.__Real('ws://' + location.host + '/ws');
             const seen = { opened: false, messages: 0 };
             socket.onopen = () => seen.opened = true;
             socket.onmessage = () => seen.messages++;
             socket.onclose = e => done([seen.opened, seen.messages, e.code]);",
            vec![],
        )
        .await
        .expect("a socket");
    assert_eq!(seen, json!([true, 0, 4401]), "opened, messages, close code");

    phone.close().await.unwrap();
}

/// A cookie the server didn't make is no better than none.
#[tokio::test(flavor = "current_thread")]
#[ignore = "starts the server and its hidden launcher"]
async fn a_made_up_cookie_is_refused() {
    let server = TestServer::spawn().expect("spawn");
    let made_up = format!(
        "{PAIRING_COOKIE}00000000={}.{}",
        "0".repeat(32),
        "0".repeat(64)
    );
    let reply = reqwest::Client::new()
        .get(format!("{}/api/figures", server.url))
        .header(COOKIE, made_up)
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), StatusCode::UNAUTHORIZED);
}
