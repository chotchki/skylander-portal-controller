//! End-to-end: profile picker → PIN entry → game picker (PLAN 3.9 +
//! 10.3.6d). The original Phase-3 test walked the in-SPA "create
//! profile" wizard; that's now a multi-step Konami-gated flow whose
//! steps don't add coverage we can't get more cheaply via the
//! `inject_profile` test-hook. This test instead exercises the
//! daily-use flow: an existing profile is on the picker, user taps it,
//! enters PIN, lands on the game picker. The second test locks a profile
//! with wrong PINs and sits the countdown out (OpenSpec AX.143). The third
//! mistypes twice running and reads the one toast (AX.156).
//!
//! Prereqs: chromedriver + built phone SPA. See
//! `crates/e2e-tests/README.md`.

use std::time::{Duration, Instant};

use fantoccini::Locator;
use skylander_e2e_tests::{Phone, TestServer, inject_profile};

/// The server's lockout in seconds (`LOCKOUT_DURATION` in `profiles.rs`).
const LOCKOUT_SECS: u32 = 5;

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn existing_profile_unlock_lands_on_game_picker() {
    let server = TestServer::spawn().expect("spawn");
    // Seed a profile via the test-hook so we don't have to drive the
    // multi-step Konami-gated create wizard. PIN matches what we'll
    // type into the keypad below.
    inject_profile(&server.url, "TestKid", "1234", "#39d39f")
        .await
        .expect("inject profile");

    let phone_url = server.phone_url().await.unwrap();
    let phone = Phone::new(&phone_url, &server.chromedriver_url)
        .await
        .expect("connect phone");

    // Land on the ProfilePicker — wait for the named profile card to
    // populate after the async fetch_profiles roundtrip.
    phone
        .wait_for(Locator::Css(".profile-picker"), Duration::from_secs(15))
        .await
        .expect("profile picker");
    phone
        .wait_until(Duration::from_secs(8), || async {
            phone
                .client
                .find(Locator::Css(".profile-card:not(.add)"))
                .await
                .is_ok()
        })
        .await
        .expect("seeded profile card appears");
    let card = phone
        .client
        .find(Locator::Css(".profile-card:not(.add)"))
        .await
        .unwrap();
    card.click().await.unwrap();

    // PIN keypad surfaces in the heraldic variant for the post-tap
    // unlock prompt (`.pin-keypad-heraldic` wraps the digit buttons).
    // Tap 1, 2, 3, 4 — pad auto-submits on the fourth keystroke.
    phone
        .wait_for(Locator::Css(".pin-keypad-heraldic"), Duration::from_secs(5))
        .await
        .expect("pin keypad");
    for d in ["1", "2", "3", "4"] {
        // Heraldic keys use `.pin-hkey`; ghost + backspace are
        // disabled so a positional/text match is enough. Use XPath
        // because each `.pin-hkey` button renders the digit as its
        // text content directly (no inner span to target by class).
        let xpath =
            format!("//button[contains(@class,'pin-hkey') and normalize-space(text())='{d}']");
        let key = phone
            .client
            .find(Locator::XPath(&xpath))
            .await
            .unwrap_or_else(|_| panic!("no keypad button {d}"));
        key.click().await.unwrap();
    }

    // GamePicker should mount now that the unlock landed. The post-
    // Phase-4 picker uses `.game-picker .game-card` (no `<h2>` —
    // title is rendered through `<DisplayHeading>`); count cards as
    // the structural marker matching `tests/smoke.rs`.
    phone
        .wait_for(
            Locator::Css(".game-picker .game-card"),
            Duration::from_secs(10),
        )
        .await
        .expect("game picker .game-card");
    let cards = phone
        .client
        .find_all(Locator::Css(".game-picker .game-card"))
        .await
        .unwrap();
    assert_eq!(
        cards.len(),
        6,
        "expected six Skylanders game cards in the picker, found {}",
        cards.len()
    );

    phone.close().await.unwrap();
}

async fn count(phone: &Phone, css: &str) -> usize {
    phone
        .client
        .find_all(Locator::Css(css))
        .await
        .unwrap()
        .len()
}

async fn open_pin_screen(phone: &Phone) {
    phone
        .wait_for(
            Locator::Css(".profile-card:not(.add)"),
            Duration::from_secs(8),
        )
        .await
        .expect("profile card")
        .click()
        .await
        .unwrap();
    phone
        .wait_for(Locator::Css(".pin-keypad-heraldic"), Duration::from_secs(5))
        .await
        .expect("pin keypad");
}

async fn type_pin(phone: &Phone, pin: &str) {
    for d in pin.chars() {
        let xpath =
            format!("//button[contains(@class,'pin-hkey') and normalize-space(text())='{d}']");
        phone
            .client
            .find(Locator::XPath(&xpath))
            .await
            .unwrap_or_else(|_| panic!("no keypad button {d}"))
            .click()
            .await
            .unwrap();
    }
}

/// The dots empty again once the server has refused a PIN.
async fn wait_refused(phone: &Phone) {
    phone
        .wait_until(Duration::from_secs(10), || async {
            count(phone, ".pin-dot.filled").await == 0
        })
        .await
        .expect("the refused PIN's dots clear");
}

/// What a phone reads after a mistyped PIN (`WRONG_PIN` in `phone_words.rs`).
const WRONG_PIN_SAID: &str = "That PIN didn't work. Try again.";
/// And while the profile is locked (`LOCKED_OUT`).
const LOCKED_SAID: &str = "Locked after wrong PINs. Wait for the countdown, then try again.";

/// Wait for a toast that reads `expected` and nothing else. A toast fades in
/// from nothing, and WebDriver reads nothing until it has.
async fn toast_says(phone: &Phone, expected: &str) {
    let mut seen = Vec::new();
    for _ in 0..30 {
        seen.clear();
        for toast in phone
            .client
            .find_all(Locator::Css(".toast-msg"))
            .await
            .unwrap()
        {
            // One that expires between the find and the read is gone.
            seen.push(toast.text().await.unwrap_or_default());
        }
        if seen.iter().any(|said| said.trim() == expected) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("no toast reads {expected:?}; the toasts read {seen:?}");
}

/// Wait for every toast to go. A repeat raises the one already up, so the next
/// refusal proves its own only on a clear screen.
async fn toasts_clear(phone: &Phone) {
    phone
        .wait_until(Duration::from_secs(10), || async {
            count(phone, ".toast-msg").await == 0
        })
        .await
        .expect("the toasts go");
}

/// The banner's number, once it shows.
async fn countdown(phone: &Phone) -> u32 {
    phone
        .wait_for(
            Locator::Css(".pin-lockout-countdown"),
            Duration::from_secs(3),
        )
        .await
        .expect("the lockout banner");
    let text = phone
        .text_in(Locator::Css(".pin-lockout-countdown"))
        .await
        .unwrap();
    text.trim()
        .parse()
        .unwrap_or_else(|_| panic!("banner number: {text:?}"))
}

async fn disabled_digits(phone: &Phone) -> usize {
    count(phone, ".pin-hkey:not(.pin-hkey-ghost):disabled").await
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn wrong_pins_lock_the_profile_and_the_phone_counts_it_down() {
    let server = TestServer::spawn().expect("spawn");
    let profile = inject_profile(&server.url, "TestKid", "1234", "#39d39f")
        .await
        .expect("inject profile");
    let phone_url = server.phone_url().await.unwrap();
    let phone = Phone::new(&phone_url, &server.chromedriver_url)
        .await
        .expect("connect phone");
    // A panic in the page doesn't stop it, so nothing else here would see one.
    phone
        .client
        .execute(
            "window.pageErrors = []; \
             addEventListener('error', e => pageErrors.push(String(e.message))); \
             const say = console.error; \
             console.error = (...a) => { pageErrors.push(String(a[0])); say(...a); };",
            vec![],
        )
        .await
        .unwrap();
    open_pin_screen(&phone).await;

    // Two wrong PINs are only wrong: no banner, the keypad stays live.
    for _ in 0..2 {
        toasts_clear(&phone).await;
        type_pin(&phone, "0000").await;
        wait_refused(&phone).await;
        toast_says(&phone, WRONG_PIN_SAID).await;
        assert_eq!(count(&phone, ".pin-lockout-banner").await, 0);
        assert_eq!(disabled_digits(&phone).await, 0);
    }

    // The third locks, and the phone counts the server's seconds down.
    type_pin(&phone, "0000").await;
    let first = countdown(&phone).await;
    assert!(
        (LOCKOUT_SECS - 1..=LOCKOUT_SECS).contains(&first),
        "{first}"
    );
    // Ten digit keys and the backspace.
    assert_eq!(disabled_digits(&phone).await, 11);
    toast_says(&phone, LOCKED_SAID).await;
    phone
        .wait_until(Duration::from_secs(3), || async {
            countdown(&phone).await < first
        })
        .await
        .expect("the number goes down");

    // The right PIN is refused while it counts, by the server...
    let reply = phone
        .http()
        .await
        .unwrap()
        .post(format!("{}/api/profiles/{profile}/unlock", server.url))
        .json(&serde_json::json!({ "pin": "1234" }))
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), 403);
    let body: serde_json::Value = reply.json().await.unwrap();
    let left = body["retry_after_secs"].as_u64().expect("seconds left");
    assert!((1..u64::from(LOCKOUT_SECS)).contains(&left), "{left}");

    // ...and by a keypad that hasn't counted: leaving the screen drops the
    // banner, and the next PIN brings back what is left, not the whole count.
    phone
        .client
        .find(Locator::Css(".btn-back"))
        .await
        .unwrap()
        .click()
        .await
        .unwrap();
    open_pin_screen(&phone).await;
    assert_eq!(count(&phone, ".pin-lockout-banner").await, 0);
    type_pin(&phone, "1234").await;
    let again = countdown(&phone).await;
    assert!((1..LOCKOUT_SECS).contains(&again), "{again}");
    assert_eq!(count(&phone, ".game-picker").await, 0);

    // The count ends, the keys come back and the right PIN unlocks.
    phone
        .wait_until(Duration::from_secs(10), || async {
            count(&phone, ".pin-lockout-banner").await == 0
        })
        .await
        .expect("the countdown ends");
    assert_eq!(disabled_digits(&phone).await, 0);
    type_pin(&phone, "1234").await;
    phone
        .wait_for(
            Locator::Css(".game-picker .game-card"),
            Duration::from_secs(10),
        )
        .await
        .expect("unlocked");
    // The screen BACK dropped was still counting.
    let errors = phone
        .client
        .execute("return window.pageErrors;", vec![])
        .await
        .unwrap();
    assert_eq!(errors, serde_json::json!([]), "the page's errors");

    phone.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_second_wrong_pin_starts_the_toasts_time_over() {
    let server = TestServer::spawn().expect("spawn");
    inject_profile(&server.url, "TestKid", "1234", "#39d39f")
        .await
        .expect("inject profile");
    let phone_url = server.phone_url().await.unwrap();
    let phone = Phone::new(&phone_url, &server.chromedriver_url)
        .await
        .expect("connect phone");
    open_pin_screen(&phone).await;

    type_pin(&phone, "0000").await;
    wait_refused(&phone).await;
    toast_says(&phone, WRONG_PIN_SAID).await;
    // No earlier than the first toast went up, so its 4 s are over by
    // `first + 4`.
    let first = Instant::now();

    tokio::time::sleep_until((first + Duration::from_millis(2500)).into()).await;
    type_pin(&phone, "0000").await;
    wait_refused(&phone).await;
    assert!(
        first.elapsed() < Duration::from_millis(3500),
        "the second PIN was too late to find the first toast up: {:?}",
        first.elapsed()
    );
    assert_eq!(count(&phone, ".toast-msg").await, 1);

    tokio::time::sleep_until((first + Duration::from_millis(4700)).into()).await;
    let read_at = first.elapsed();
    assert_eq!(count(&phone, ".toast-msg").await, 1, "at {read_at:?}");
    toast_says(&phone, WRONG_PIN_SAID).await;
    // And it still goes.
    toasts_clear(&phone).await;

    phone.close().await.unwrap();
}

/// Another phone deletes the profile whose PIN is being typed.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn unlocking_a_deleted_profile_says_it_is_gone() {
    let server = TestServer::spawn().expect("spawn");
    let profile = inject_profile(&server.url, "TestKid", "1234", "#39d39f")
        .await
        .expect("inject profile");
    let phone_url = server.phone_url().await.unwrap();
    let phone = Phone::new(&phone_url, &server.chromedriver_url)
        .await
        .expect("connect phone");
    open_pin_screen(&phone).await;

    let reply = phone
        .http()
        .await
        .unwrap()
        .delete(format!("{}/api/profiles/{profile}", server.url))
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), 200);

    type_pin(&phone, "1234").await;
    wait_refused(&phone).await;
    toast_says(
        &phone,
        "That profile isn't there any more. Pick another one.",
    )
    .await;
    assert_eq!(count(&phone, ".pin-lockout-banner").await, 0);

    phone.close().await.unwrap();
}

/// Into the manage list the way a grown-up gets there: the menu, then the code.
async fn open_manage(phone: &Phone) {
    phone
        .wait_for(Locator::Css(".kebab-btn"), Duration::from_secs(8))
        .await
        .expect("menu button")
        .click()
        .await
        .unwrap();
    let manage = phone
        .wait_for(
            Locator::XPath("//*[normalize-space(text())='MANAGE PROFILES']"),
            Duration::from_secs(5),
        )
        .await
        .expect("MANAGE PROFILES");
    manage.click().await.unwrap();
    phone
        .wait_for(Locator::Css(".konami-gate"), Duration::from_secs(8))
        .await
        .expect("the code screen");
    for key in [
        ".dpad-btn.up",
        ".dpad-btn.up",
        ".dpad-btn.down",
        ".dpad-btn.down",
        ".dpad-btn.left",
        ".dpad-btn.right",
        ".dpad-btn.left",
        ".dpad-btn.right",
        ".ab-btn.ab-b",
        ".ab-btn.ab-a",
    ] {
        assert!(phone.js_click(key).await.unwrap(), "no key {key}");
    }
    assert!(phone.js_click(".btn-submit").await.unwrap(), "SUBMIT");
    phone
        .wait_for(Locator::Css(".manage-list"), Duration::from_secs(8))
        .await
        .expect("the manage list");
}

/// The names on the picker's cards or the manage list's rows.
async fn names(phone: &Phone, css: &str) -> Vec<String> {
    let mut names = Vec::new();
    for name in phone.client.find_all(Locator::Css(css)).await.unwrap() {
        names.push(name.text().await.unwrap_or_default().to_uppercase());
    }
    names.sort();
    names
}

const CARDS: &str = ".profile-card:not(.add) .profile-name";
const ROWS: &str = ".manage-list .profile-name";

async fn wait_names(phone: &Phone, css: &str, expected: &[&str]) {
    let mut seen = Vec::new();
    for _ in 0..50 {
        seen = names(phone, css).await;
        if seen == expected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{css} reads {seen:?}, not {expected:?}");
}

/// The manage-list row for `name`.
fn row(name: &str, part: &str) -> String {
    format!(
        "//div[contains(@class,'profile-row')][.//div[contains(@class,'profile-name') \
         and normalize-space(text())='{name}']]{part}"
    )
}

async fn tap_in_row(phone: &Phone, name: &str, button: &str) {
    let part = format!("//button[normalize-space(text())='{button}']");
    phone
        .client
        .find(Locator::XPath(&row(name, &part)))
        .await
        .unwrap_or_else(|_| panic!("no {button} for {name}"))
        .click()
        .await
        .unwrap();
}

/// Press and keep pressing `name`'s HOLD TO DELETE.
async fn hold_delete(phone: &Phone, name: &str) {
    tap_in_row(phone, name, "DEL").await;
    let part = "//button[contains(@class,'del-confirm')]";
    let confirm = phone
        .client
        .find(Locator::XPath(&row(name, part)))
        .await
        .expect("HOLD TO DELETE");
    phone
        .client
        .execute(
            "arguments[0].dispatchEvent(new PointerEvent('pointerdown', {bubbles: true}))",
            vec![serde_json::to_value(&confirm).unwrap()],
        )
        .await
        .unwrap();
}

const GONE_SAID: &str = "That profile isn't there any more. Pick another one.";

/// Marks the page, so a later look can tell it wasn't loaded again.
async fn mark_page(phone: &Phone) {
    phone
        .client
        .execute("window.samePage = true", vec![])
        .await
        .unwrap();
}

async fn is_the_same_page(phone: &Phone) -> bool {
    phone
        .client
        .execute("return window.samePage === true", vec![])
        .await
        .unwrap()
        .as_bool()
        .unwrap()
}

/// One phone deletes a profile; the other taps its card, is told it is gone,
/// and the card goes.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_card_another_phone_deleted_goes_when_it_is_tapped() {
    let server = TestServer::spawn().expect("spawn");
    inject_profile(&server.url, "Gone", "1234", "#39d39f")
        .await
        .expect("inject profile");
    inject_profile(&server.url, "Stays", "1234", "#ff6b2a")
        .await
        .expect("inject profile");
    let phone_url = server.phone_url().await.unwrap();
    let theirs = Phone::new(&phone_url, &server.chromedriver_url)
        .await
        .expect("connect the first phone");
    let mine = Phone::new(&phone_url, &server.chromedriver_url)
        .await
        .expect("connect the second phone");
    wait_names(&mine, CARDS, &["GONE", "STAYS"]).await;
    mark_page(&mine).await;

    open_manage(&theirs).await;
    wait_names(&theirs, ROWS, &["GONE", "STAYS"]).await;
    hold_delete(&theirs, "GONE").await;
    wait_names(&theirs, ROWS, &["STAYS"]).await;
    // Nothing has told the other phone.
    assert_eq!(names(&mine, CARDS).await, ["GONE", "STAYS"]);

    mine.client
        .find(Locator::XPath(
            "//button[contains(@class,'profile-card')][.//*[normalize-space(text())='Gone']]",
        ))
        .await
        .expect("the dead card")
        .click()
        .await
        .unwrap();
    mine.wait_for(Locator::Css(".pin-keypad-heraldic"), Duration::from_secs(5))
        .await
        .expect("pin keypad");
    type_pin(&mine, "1234").await;
    toast_says(&mine, GONE_SAID).await;
    wait_names(&mine, CARDS, &["STAYS"]).await;
    assert_eq!(count(&mine, ".pin-entry-screen").await, 0);
    assert!(is_the_same_page(&mine).await, "the page was loaded again");

    theirs.close().await.unwrap();
    mine.close().await.unwrap();
}

/// The manage list of a phone another deleted three profiles under: HOLD TO
/// DELETE, a PIN reset and the Kaos switch each take the dead row away, and the
/// picker behind LOCK has none of them.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn a_row_another_phone_deleted_goes_when_it_is_used() {
    let server = TestServer::spawn().expect("spawn");
    let mut ids = Vec::new();
    for name in ["Ann", "Bea", "Cal", "Stays"] {
        ids.push(
            inject_profile(&server.url, name, "1234", "#39d39f")
                .await
                .expect("inject profile"),
        );
    }
    let phone_url = server.phone_url().await.unwrap();
    let theirs = Phone::new(&phone_url, &server.chromedriver_url)
        .await
        .expect("connect the first phone");
    let mine = Phone::new(&phone_url, &server.chromedriver_url)
        .await
        .expect("connect the second phone");
    let other = theirs.http().await.unwrap();
    let delete = async |id: &str| {
        let url = format!("{}/api/profiles/{id}", server.url);
        assert_eq!(other.delete(url).send().await.unwrap().status(), 200);
    };
    open_manage(&mine).await;
    wait_names(&mine, ROWS, &["ANN", "BEA", "CAL", "STAYS"]).await;
    mark_page(&mine).await;

    delete(&ids[0]).await;
    hold_delete(&mine, "ANN").await;
    toast_says(&mine, GONE_SAID).await;
    wait_names(&mine, ROWS, &["BEA", "CAL", "STAYS"]).await;

    delete(&ids[1]).await;
    toasts_clear(&mine).await;
    tap_in_row(&mine, "BEA", "PIN").await;
    mine.wait_for(Locator::Css(".pin-keypad-heraldic"), Duration::from_secs(5))
        .await
        .expect("new pin keypad");
    type_pin(&mine, "5555").await;
    toast_says(&mine, GONE_SAID).await;
    wait_names(&mine, ROWS, &["CAL", "STAYS"]).await;

    delete(&ids[2]).await;
    toasts_clear(&mine).await;
    tap_in_row(&mine, "CAL", "EDIT").await;
    mine.wait_for(Locator::Css(".edit-toggle"), Duration::from_secs(5))
        .await
        .expect("the kaos switch")
        .click()
        .await
        .unwrap();
    toast_says(&mine, GONE_SAID).await;
    wait_names(&mine, ROWS, &["STAYS"]).await;

    assert!(mine.js_click(".btn-back").await.unwrap(), "LOCK");
    wait_names(&mine, CARDS, &["STAYS"]).await;
    assert!(is_the_same_page(&mine).await, "the page was loaded again");

    theirs.close().await.unwrap();
    mine.close().await.unwrap();
}
