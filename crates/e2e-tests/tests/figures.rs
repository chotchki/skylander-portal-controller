//! Where a figure's first file comes from (OpenSpec BA.10), through the phone.

use std::path::Path;
use std::time::Duration;

use fantoccini::Locator;
use serde_json::json;

use skylander_core::TagVariant;
use skylander_e2e_tests::{
    Phone, TestServer, inject_load_outcomes, launch_giants, set_game, unlock_default_profile,
};
use skylander_sky_parser::{BlankSerial, blank_figure};

const SPROCKET_TOY: u16 = 111;
const SPROCKET_ID: &str = "00006f-0000";
/// Not in the pack.
const FRIGHT_RIDER_TOY: u16 = 115;
const FRIGHT_RIDER_ID: &str = "000073-0000";

/// A pack of one made figure. Its serial is one the server wouldn't pick, so
/// a copy of this file can't be mistaken for a new one.
fn pack_with_sprocket(root: &Path) -> Vec<u8> {
    let dir = root.join("Skylanders Giants").join("Tech");
    std::fs::create_dir_all(&dir).unwrap();
    let file = blank_figure(
        SPROCKET_TOY,
        TagVariant::new(0),
        BlankSerial([0xa1, 0xb2, 0xc3, 0xd4]),
    );
    std::fs::write(dir.join("Sprocket.sky"), file).unwrap();
    file.to_vec()
}

/// The text of the first `selector` once it can be read: an element still
/// sliding in reads as empty.
async fn shown(phone: &Phone, selector: &str) -> String {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(el) = phone.client.find(Locator::Css(selector)).await
            && let Ok(text) = el.text().await
            && !text.is_empty()
        {
            return text;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "nothing to read in {selector}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Saves a picture of the page where `E2E_SHOTS` names a folder, for a look.
async fn shot(phone: &Phone, name: &str) {
    if let Some(dir) = std::env::var_os("E2E_SHOTS") {
        let png = phone.client.screenshot().await.unwrap();
        std::fs::write(Path::new(&dir).join(name), png).unwrap();
    }
}

async fn open_figure(phone: &Phone, name: &str) {
    phone.open_search().await.unwrap();
    phone.search(name).await.unwrap();
    phone
        .wait_until(Duration::from_secs(5), || async {
            let cards = phone.client.find_all(Locator::Css(".fig-card-p4")).await;
            cards.is_ok_and(|c| c.len() == 1)
        })
        .await
        .unwrap();
    phone
        .client
        .find(Locator::Css(".fig-card-p4"))
        .await
        .unwrap()
        .click()
        .await
        .unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_pack_figure_is_placed_and_one_with_no_file_says_why() {
    let pack = tempfile::tempdir().unwrap();
    let dumped = pack_with_sprocket(pack.path());
    let server = TestServer::spawn_with_pack_and_real_kinds(pack.path()).expect("spawn");
    let profile = unlock_default_profile(&server.url).await.unwrap();
    launch_giants(&server.url).await.unwrap();
    inject_load_outcomes(&server.url, json!([{"kind": "ok"}]))
        .await
        .unwrap();
    let phone = Phone::new(&server.phone_url().await.unwrap(), &server.chromedriver_url)
        .await
        .unwrap();
    phone
        .wait_for_portal(Duration::from_secs(10))
        .await
        .unwrap();

    open_figure(&phone, "Fright Rider").await;
    let why = shown(&phone, ".detail-unavailable").await;
    assert!(why.starts_with("Fright Rider can't be placed yet"), "{why}");
    shot(&phone, "refused.png").await;
    assert!(
        phone
            .client
            .find(Locator::Css(".detail-btn-primary"))
            .await
            .is_err(),
        "PLACE is offered for a figure with no file"
    );

    // A new phone, so the search box is empty again.
    phone.close().await.unwrap();
    let phone = Phone::new(&server.phone_url().await.unwrap(), &server.chromedriver_url)
        .await
        .unwrap();
    unlock_default_profile(&server.url).await.unwrap();
    phone
        .wait_for_portal(Duration::from_secs(10))
        .await
        .unwrap();
    open_figure(&phone, "Sprocket").await;
    phone
        .wait_for(Locator::Css(".detail-btn-primary"), Duration::from_secs(5))
        .await
        .unwrap()
        .click()
        .await
        .unwrap();
    phone
        .wait_until(Duration::from_secs(5), || async {
            phone
                .slot_text(1)
                .await
                .is_ok_and(|t| t.to_lowercase().contains("sprocket"))
        })
        .await
        .unwrap();
    let working = server
        .dev_data_dir()
        .join("working")
        .join(&profile)
        .join(format!("{SPROCKET_ID}.sky"));
    assert!(
        std::fs::read(&working).unwrap() == dumped,
        "the working copy isn't the pack's file"
    );
    phone.close().await.unwrap();
}

/// A played figure with nothing to start it over from: RESET is refused, and
/// the toast is the server's sentence and not a status.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_refused_reset_shows_the_servers_sentence() {
    let pack = tempfile::tempdir().unwrap();
    pack_with_sprocket(pack.path());
    let server = TestServer::spawn_with_pack_and_real_kinds(pack.path()).expect("spawn");
    let profile = unlock_default_profile(&server.url).await.unwrap();
    let played = blank_figure(
        FRIGHT_RIDER_TOY,
        TagVariant::new(0),
        BlankSerial([0xa1, 0xb2, 0xc3, 0xd4]),
    );
    let working = server.dev_data_dir().join("working").join(&profile);
    std::fs::create_dir_all(&working).unwrap();
    let working = working.join(format!("{FRIGHT_RIDER_ID}.sky"));
    std::fs::write(&working, played).unwrap();
    launch_giants(&server.url).await.unwrap();
    let phone = Phone::new(&server.phone_url().await.unwrap(), &server.chromedriver_url)
        .await
        .unwrap();
    phone
        .wait_for_portal(Duration::from_secs(10))
        .await
        .unwrap();

    open_figure(&phone, "Fright Rider").await;
    let reset = ".detail-action-btn[aria-label=\"Reset to pack-fresh\"]:not(:disabled)";
    phone
        .wait_for(Locator::Css(reset), Duration::from_secs(5))
        .await
        .expect("RESET is offered for a figure with a file");
    assert!(phone.js_click(reset).await.unwrap());
    let hold = ".reset-btn-danger";
    phone
        .wait_for(Locator::Css(hold), Duration::from_secs(5))
        .await
        .unwrap();
    // Pressed and never let go: the button fires by itself.
    let press = "document.querySelector(arguments[0])
        .dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));";
    phone
        .client
        .execute(press, vec![json!(hold)])
        .await
        .unwrap();

    let said = shown(&phone, ".toast-error .toast-msg").await;
    assert!(
        said.starts_with("Reset failed: Fright Rider can't be started over"),
        "{said}"
    );
    assert!(std::fs::read(&working).unwrap() == played);
    phone.close().await.unwrap();
}

/// With no pack at all, a mock server makes the file, and a figure with no
/// portrait shows its element's name.
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn a_figure_with_no_portrait_shows_its_element() {
    let server = TestServer::spawn().expect("spawn");
    unlock_default_profile(&server.url).await.unwrap();
    set_game(
        &server.url,
        Some(json!({"serial": "BLUS31442", "display_name": "Skylanders: Trap Team"})),
    )
    .await
    .unwrap();
    let phone = Phone::new(&server.phone_url().await.unwrap(), &server.chromedriver_url)
        .await
        .unwrap();
    phone
        .wait_for_portal(Duration::from_secs(10))
        .await
        .unwrap();
    open_figure(&phone, "Banded Boulder").await;
    assert_eq!(shown(&phone, ".element-fallback").await, "EARTH");
    shot(&phone, "element-fallback.png").await;
    phone.close().await.unwrap();
}
