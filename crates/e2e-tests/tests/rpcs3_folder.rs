//! The RPCS3 folder the app was set up with isn't there: a drive not plugged
//! in, a folder moved.
//!
//! These run the real-emulator driver (the mock one needs no folder) and start
//! no emulator. See [`TestServer::spawn_on_rpcs3_folder`].

use std::time::Duration;

use fantoccini::Locator;
use skylander_rpcs3_control::ConfigLayout;
use skylander_rpcs3_control::games_yml::games_yml_path;
use skylander_e2e_tests::{Phone, TestServer, unlock_default_profile};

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

/// Made after the server started, as a drive plugged in late is.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_folder_that_comes_back_lists_its_games() {
    let drive = tempfile::tempdir().unwrap();
    let folder = drive.path().join("rpcs3");
    let server = TestServer::spawn_on_rpcs3_folder(&folder).expect("spawn");
    assert_eq!(games(&server).await, [""; 0]);

    std::fs::create_dir(&folder).unwrap();
    std::fs::create_dir(folder.join("config")).unwrap();
    let list = format!("BLUS30968: {}/giants/\n", folder.display());
    let path = games_yml_path(&folder, ConfigLayout::HOST);
    std::fs::write(path, list).unwrap();
    assert_eq!(games(&server).await, ["BLUS30968"]);
}

async fn games(server: &TestServer) -> Vec<String> {
    let list: Vec<serde_json::Value> = reqwest::get(format!("{}/api/games", server.url))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    list.iter()
        .map(|g| g["serial"].as_str().unwrap().to_string())
        .collect()
}
