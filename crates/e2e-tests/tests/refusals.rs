//! Refusals a phone reads as the server's sentence, with nothing of the
//! phone's in front (OpenSpec AX.155). Each is reached the way a second phone
//! or a grown-up reaches it.
//!
//! Prereqs: chromedriver + built phone SPA. See
//! `crates/e2e-tests/README.md`.

use std::time::Duration;

use fantoccini::Locator;
use serde_json::json;
use skylander_e2e_tests::{Phone, TestServer, launch_giants, unlock_default_profile};

const ON_PORTAL_END: &str = " off the portal first, then try again.";

async fn phone_on_the_portal(server: &TestServer) -> Phone {
    unlock_default_profile(&server.url).await.unwrap();
    launch_giants(&server.url).await.unwrap();
    let phone = Phone::new(&server.phone_url().await.unwrap(), &server.chromedriver_url)
        .await
        .unwrap();
    phone
        .wait_for_portal(Duration::from_secs(10))
        .await
        .unwrap();
    phone
}

/// Opens the first Spyro figure's screen and returns its id, read off the
/// portrait's address.
async fn open_a_figure(phone: &Phone) -> String {
    phone.open_search().await.unwrap();
    phone.search("Spyro").await.unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    phone
        .wait_for(Locator::Css(".fig-card-p4"), Duration::from_secs(3))
        .await
        .unwrap()
        .click()
        .await
        .unwrap();
    let src = phone
        .wait_for(Locator::Css(".detail-hero-image"), Duration::from_secs(5))
        .await
        .unwrap()
        .attr("src")
        .await
        .unwrap()
        .unwrap();
    src.split('/').nth(3).unwrap().to_string()
}

/// Another phone puts the figure down while this one has it open.
async fn place(server: &TestServer, phone: &Phone, figure: &str) {
    let reply = phone
        .http()
        .await
        .unwrap()
        .post(format!("{}/api/portal/slot/1/load", server.url))
        .json(&json!({ "figure_id": figure }))
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), 202);
}

/// The first text `selector` shows, once it can be read.
async fn shown(phone: &Phone, selector: &str) -> String {
    for _ in 0..50 {
        if let Ok(el) = phone.client.find(Locator::Css(selector)).await
            && let Ok(text) = el.text().await
            && !text.trim().is_empty()
        {
            return text.trim().to_string();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("nothing to read in {selector}");
}

fn assert_take_it_off(said: &str) {
    assert!(
        said.starts_with("Take ") && said.ends_with(ON_PORTAL_END) && said.contains("Spyro"),
        "{said:?}"
    );
}

async fn press_and_hold(phone: &Phone, script: &str) {
    phone.client.execute(script, vec![]).await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn saving_stats_of_a_figure_just_placed_says_to_take_it_off() {
    let server = TestServer::spawn().expect("spawn");
    let phone = phone_on_the_portal(&server).await;
    let figure = open_a_figure(&phone).await;
    phone
        .wait_for(
            Locator::Css(".detail-action-btn[aria-label='Edit stats']:not(:disabled)"),
            Duration::from_secs(5),
        )
        .await
        .unwrap()
        .click()
        .await
        .unwrap();
    let save = phone
        .wait_for(Locator::Css(".edit-btn-primary"), Duration::from_secs(3))
        .await
        .unwrap();

    place(&server, &phone, &figure).await;
    save.click().await.unwrap();
    assert_take_it_off(&shown(&phone, ".edit-error").await);

    phone.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn resetting_a_figure_just_placed_says_to_take_it_off() {
    let server = TestServer::spawn().expect("spawn");
    let phone = phone_on_the_portal(&server).await;
    let figure = open_a_figure(&phone).await;
    phone
        .wait_for(
            Locator::Css(".detail-action-btn[aria-label='Reset to pack-fresh']:not(:disabled)"),
            Duration::from_secs(5),
        )
        .await
        .unwrap()
        .click()
        .await
        .unwrap();
    phone
        .wait_for(Locator::Css(".reset-btn-danger"), Duration::from_secs(5))
        .await
        .unwrap();

    place(&server, &phone, &figure).await;
    // Pressed and never let go: the button fires by itself.
    press_and_hold(
        &phone,
        "document.querySelector('.reset-btn-danger')
            .dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));",
    )
    .await;
    assert_take_it_off(&shown(&phone, ".toast-error .toast-msg").await);

    phone.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver + built phone SPA"]
async fn game_settings_in_demo_mode_says_there_are_none() {
    let server = TestServer::spawn().expect("spawn");
    unlock_default_profile(&server.url).await.unwrap();
    let phone = Phone::new(&server.phone_url().await.unwrap(), &server.chromedriver_url)
        .await
        .unwrap();
    phone
        .wait_for(
            Locator::Css(".game-picker .game-card"),
            Duration::from_secs(10),
        )
        .await
        .unwrap();
    phone
        .wait_for(Locator::Css(".kebab-btn"), Duration::from_secs(5))
        .await
        .unwrap()
        .click()
        .await
        .unwrap();
    phone
        .wait_for(
            Locator::XPath("//button[contains(., 'HOLD FOR GAME SETTINGS')]"),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
    press_and_hold(
        &phone,
        "[...document.querySelectorAll('button')]
            .find(b => b.textContent.includes('HOLD FOR GAME SETTINGS'))
            .dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));",
    )
    .await;
    assert_eq!(
        shown(&phone, ".toast-error .toast-msg").await,
        "Demo mode has no game settings."
    );

    phone.close().await.unwrap();
}
