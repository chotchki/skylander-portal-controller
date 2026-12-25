//! The RPCS3 folder the app was set up with isn't there: a drive not plugged
//! in, a folder moved.
//!
//! These run the real-emulator driver (the mock one needs no folder) and start
//! no emulator. See [`TestServer::spawn_on_rpcs3_folder`].

use std::path::Path;
use std::time::Duration;

use fantoccini::Locator;
use skylander_e2e_tests::{Phone, TestServer, set_game, set_phone_link, unlock_default_profile};
use skylander_rpcs3_control::ConfigLayout;
use skylander_rpcs3_control::games_yml::games_yml_path;

const WAIT: Duration = Duration::from_secs(30);
const PICKER_LINE: &str = "The RPCS3 folder is missing. Check the TV's computer.";
const GIANTS: &str = ".game-card--giants";

async fn phone_on_the_picker(server: &TestServer) -> Phone {
    unlock_default_profile(&server.url).await.unwrap();
    let phone = Phone::new(&server.phone_url().await.unwrap(), &server.chromedriver_url)
        .await
        .unwrap();
    phone
        .wait_for(Locator::Css(".game-picker"), WAIT)
        .await
        .expect("picker");
    phone
}

async fn texts(phone: &Phone, css: &str) -> Vec<String> {
    let script = "return [...document.querySelectorAll(arguments[0])].map(e => e.textContent);";
    let found = phone
        .client
        .execute(script, vec![serde_json::json!(css)])
        .await
        .expect("texts");
    serde_json::from_value(found).expect("strings")
}

async fn wait_for_the_picker_line(phone: &Phone) {
    phone
        .wait_until(WAIT, || async {
            texts(phone, ".game-picker .empty-msg").await == [PICKER_LINE]
        })
        .await
        .expect("the picker never said the folder is missing");
}

/// The page's words, which must never hold a path.
async fn page(phone: &Phone) -> String {
    texts(phone, "body").await.concat()
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_folder_that_is_gone_at_start_is_said_and_not_made() {
    let drive = tempfile::tempdir().unwrap();
    let parent = drive.path().join("unplugged");
    let server = TestServer::spawn_on_rpcs3_folder(&parent.join("rpcs3")).expect("spawn");
    let phone = phone_on_the_picker(&server).await;

    // In place of "no games found", which is all there is otherwise.
    wait_for_the_picker_line(&phone).await;
    let words = page(&phone).await;
    assert!(!words.contains("No Skylanders games"), "{words}");
    assert!(!words.contains("unplugged"), "{words}");
    assert!(!parent.exists(), "the server made the folder");

    phone.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_launch_after_the_folder_went_shows_the_servers_sentence() {
    let drive = tempfile::tempdir().unwrap();
    let folder = drive.path().join("rpcs3");
    std::fs::create_dir(&folder).unwrap();
    // A game in the library with no boot file, so nothing could start one.
    let games = format!("BLUS30968: {}/giants/\n", folder.display());
    std::fs::write(folder.join("games.yml"), games).unwrap();
    let server = TestServer::spawn_on_rpcs3_folder(&folder).expect("spawn");
    let phone = phone_on_the_picker(&server).await;
    let card = phone
        .wait_for(Locator::Css(GIANTS), WAIT)
        .await
        .expect("Giants' card");
    assert_eq!(texts(&phone, ".game-picker .empty-msg").await, [""; 0]);

    std::fs::remove_dir_all(&folder).unwrap();
    card.click().await.expect("tap");

    phone
        .wait_until(WAIT, || async {
            texts(&phone, ".toast-error .toast-msg").await == [PICKER_LINE]
        })
        .await
        .expect("the refusal's sentence never showed");
    wait_for_the_picker_line(&phone).await;
    assert!(!page(&phone).await.contains("HTTP"));
    assert!(!folder.exists(), "the server made the folder");

    phone.close().await.unwrap();
}

const SWAP_FORCE: &str = ".game-card--swap";
const LOOK_AGAIN: &str = ".game-picker .menu-action";

/// What a drive plugged in brings: the folder and, where this system's
/// emulator reads it, a `games.yml`. Its games have no boot file, and no test
/// here may tap one: past the folder check a launch reads this Mac's own
/// firmware.
fn put_games(folder: &Path, serials: &[&str]) {
    let path = games_yml_path(folder, ConfigLayout::HOST);
    // With no file yet the rule names the system's own.
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let body: String = serials
        .iter()
        .map(|s| format!("{s}: {}/{s}/\n", folder.display()))
        .collect();
    std::fs::write(path, body).unwrap();
}

async fn cards(phone: &Phone) -> Vec<String> {
    texts(phone, ".game-card .game-name").await
}

async fn wait_for_cards(phone: &Phone, names: &[&str]) {
    phone
        .wait_until(WAIT, || async { cards(phone).await == names })
        .await
        .unwrap_or_else(|_| panic!("the picker never listed {names:?}"));
}

/// Marks the page, so a reload shows.
async fn mark(phone: &Phone) {
    let script = "window.__unreloaded = true;";
    phone.client.execute(script, vec![]).await.expect("mark");
}

async fn still_marked(phone: &Phone) -> bool {
    let script = "return window.__unreloaded === true;";
    let found = phone.client.execute(script, vec![]).await.expect("marked");
    found.as_bool().expect("a bool")
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_folder_that_comes_back_fills_every_picker_without_a_reload() {
    let drive = tempfile::tempdir().unwrap();
    let folder = drive.path().join("rpcs3");
    let server = TestServer::spawn_on_rpcs3_folder(&folder).expect("spawn");
    let first = phone_on_the_picker(&server).await;
    let second = phone_on_the_picker(&server).await;
    wait_for_the_picker_line(&first).await;
    wait_for_the_picker_line(&second).await;
    mark(&first).await;
    mark(&second).await;

    // Nothing watches: the drive goes in and the pickers stay as they were.
    put_games(&folder, &["BLUS30968"]);
    assert_eq!(cards(&first).await, [""; 0]);
    let config = folder.join(if cfg!(windows) {
        "config/config.yml"
    } else {
        "config.yml"
    });
    assert!(!config.exists());

    first
        .wait_for(Locator::Css(LOOK_AGAIN), WAIT)
        .await
        .expect("LOOK AGAIN")
        .click()
        .await
        .expect("tap");

    // The phone that did nothing gets the list too.
    for phone in [&first, &second] {
        wait_for_cards(phone, &["Giants"]).await;
        assert_eq!(texts(phone, ".game-picker .empty-msg").await, [""; 0]);
        assert_eq!(texts(phone, LOOK_AGAIN).await, [""; 0]);
        assert!(still_marked(phone).await, "the page reloaded");
    }
    let keys = std::fs::read_to_string(config).expect("no config written");
    for key in [
        "DNS address: 8.8.8.8",
        "Internet enabled: Connected",
        "PSN status: Disconnected",
    ] {
        assert!(keys.contains(key), "{keys}");
    }

    first.close().await.unwrap();
    second.close().await.unwrap();
}

/// A phone that slept through the drive going in asks as it reconnects.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_phone_that_reconnects_asks_again() {
    let drive = tempfile::tempdir().unwrap();
    let folder = drive.path().join("rpcs3");
    let server = TestServer::spawn_on_rpcs3_folder(&folder).expect("spawn");
    let phone = phone_on_the_picker(&server).await;
    wait_for_the_picker_line(&phone).await;
    mark(&phone).await;

    set_phone_link(&server.url, false).await.unwrap();
    put_games(&folder, &["BLUS30968"]);
    set_phone_link(&server.url, true).await.unwrap();

    wait_for_cards(&phone, &["Giants"]).await;
    assert!(still_marked(&phone).await, "the page reloaded");
    phone.close().await.unwrap();
}

/// A game added while the folder stays is there when the picker next shows.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_picker_shown_again_lists_a_game_added_since() {
    let drive = tempfile::tempdir().unwrap();
    let folder = drive.path().join("rpcs3");
    put_games(&folder, &["BLUS30968"]);
    let server = TestServer::spawn_on_rpcs3_folder(&folder).expect("spawn");
    let phone = phone_on_the_picker(&server).await;
    wait_for_cards(&phone, &["Giants"]).await;
    mark(&phone).await;

    let playing =
        serde_json::json!({ "serial": "BLUS30968", "display_name": "Skylanders: Giants" });
    set_game(&server.url, Some(playing)).await.unwrap();
    phone
        .wait_for(Locator::Css(".screen-portal"), WAIT)
        .await
        .expect("portal");
    put_games(&folder, &["BLUS30968", "BLUS31076"]);
    set_game(&server.url, None).await.unwrap();

    wait_for_cards(&phone, &["Giants", "SWAP Force"]).await;
    assert_eq!(texts(&phone, SWAP_FORCE).await.len(), 1);
    assert!(still_marked(&phone).await, "the page reloaded");
    phone.close().await.unwrap();
}
