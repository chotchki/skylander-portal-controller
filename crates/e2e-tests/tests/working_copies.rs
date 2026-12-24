//! Working-copy + session-resume e2e (PLAN 3.11, 3.12).
//!
//! Mock driver-backed: we assert on server-side state (the file actually
//! existing on disk, the slot-text reflecting the canonical name) rather
//! than poking into RPCS3's UIA. The canonical-name → display thread
//! lands in `DriverJob::LoadFigure.canonical_name` so the mock's
//! file-stem-derived name doesn't leak into the slot-text either.
//!
//! Phase-4 placement model (PLAY_TEST PLAN 8.3): empty portal slots are
//! inert and out of the DOM; placement is via the toy-box lid →
//! `.fig-card-p4` tap → `FigureDetail` → `.detail-btn-primary`. The
//! `Phone::place_figure_named` helper hides the two-step dance.

use std::time::Duration;

use fantoccini::Locator;
use serde_json::json;

use skylander_e2e_tests::{
    Phone, TestServer, inject_load_outcomes, launch_giants, paired_client, unlock_default_profile,
};

// ---- 3.11: working-copy fork + reset ------------------------------------

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn load_uses_canonical_name_not_filename() {
    // Regression guard: when load_slot routes through the per-profile
    // working-copy path, that file is named `<figure_id>.sky` — a hex hash.
    // The displayed name in the slot must still be the figure's canonical
    // name ("Spyro", "Eruptor", ...), not the hash.
    let server = TestServer::spawn().expect("spawn");
    unlock_default_profile(&server.url).await.unwrap();
    launch_giants(&server.url).await.unwrap();
    inject_load_outcomes(&server.url, json!([{"kind": "ok"}]))
        .await
        .unwrap();

    let phone_url = server.phone_url().await.unwrap();
    let phone = Phone::new(&phone_url, &server.chromedriver_url)
        .await
        .unwrap();
    phone
        .wait_for_portal(Duration::from_secs(10))
        .await
        .unwrap();

    // Open lid + search to filter for "Spyro", then place the first
    // matching card. Phase-4 needs the lid open before the search
    // input mounts (PLAN 10.3.6).
    phone.open_search().await.unwrap();
    phone.search("Spyro").await.unwrap();
    // Brief settle so the filtered grid has updated before we read.
    tokio::time::sleep(Duration::from_millis(300)).await;

    // Pick the first matching card (any "Spyro*" hero variant) and
    // place it. Avoids `tap_figure_named("Spyro")` because variants
    // collapse to a group key that isn't always exactly "Spyro".
    let first = phone
        .client
        .find(Locator::Css(".fig-card-p4"))
        .await
        .unwrap();
    first.click().await.unwrap();
    let place = phone
        .wait_for(Locator::Css(".detail-btn-primary"), Duration::from_secs(5))
        .await
        .unwrap();
    place.click().await.unwrap();

    phone
        .wait_until(Duration::from_secs(5), || async {
            phone
                .slot_text(1)
                .await
                .map(|t| t.to_lowercase().contains("spyro"))
                .unwrap_or(false)
        })
        .await
        .expect("slot 1 should display 'Spyro', not a figure_id hash");

    phone.close().await.unwrap();
}

// ---- 3.12: session resume + layout memory -------------------------------

/// The next play day: the server restarts with an empty portal, the player
/// signs in with their PIN and takes the offer to put last time's figure back.
///
/// A page reload is not that: the phone reclaims its ghosted session, the
/// figure never leaves the portal and no prompt is sent (PLAN 8.1.3).
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires chromedriver"]
async fn resume_prompt_offers_prior_layout() {
    let mut server = TestServer::spawn().expect("spawn");
    let profile_id = unlock_default_profile(&server.url).await.unwrap();
    launch_giants(&server.url).await.unwrap();
    inject_load_outcomes(&server.url, json!([{"kind": "ok"}]))
        .await
        .unwrap();

    let phone_url = server.phone_url().await.unwrap();
    let phone = Phone::new(&phone_url, &server.chromedriver_url)
        .await
        .unwrap();
    phone
        .wait_for_portal(Duration::from_secs(10))
        .await
        .unwrap();

    // Place the first figure available, any card will do.
    phone.open_toy_box_lid().await.unwrap();
    let first = phone
        .client
        .find(Locator::Css(".fig-card-p4"))
        .await
        .unwrap();
    first.click().await.unwrap();
    let place = phone
        .wait_for(Locator::Css(".detail-btn-primary"), Duration::from_secs(5))
        .await
        .unwrap();
    place.click().await.unwrap();
    phone
        .wait_until(Duration::from_secs(5), || async {
            phone
                .slot_text(1)
                .await
                .map(|t| !t.is_empty() && t != "empty" && t != "…")
                .unwrap_or(false)
        })
        .await
        .expect("slot 1 should show the placed figure");
    let placed = phone.slot_text(1).await.unwrap();

    // The layout is saved after the slot change is broadcast; wait for it.
    let layout_url = format!("{}/api/_test/layout/{profile_id}", server.url);
    let harness = paired_client(&server.url).await.unwrap();
    phone
        .wait_until(Duration::from_secs(5), || async {
            match harness.get(&layout_url).send().await {
                Ok(r) => r.text().await.is_ok_and(|t| t.contains("loaded")),
                Err(_) => false,
            }
        })
        .await
        .expect("the layout with the figure should be saved");
    phone.close().await.unwrap();

    server.restart_server().expect("restart");
    launch_giants(&server.url).await.unwrap();
    inject_load_outcomes(&server.url, json!([{"kind": "ok"}]))
        .await
        .unwrap();

    let phone_url = server.phone_url().await.unwrap();
    let phone = Phone::new(&phone_url, &server.chromedriver_url)
        .await
        .unwrap();
    phone.sign_in("1234").await.unwrap();

    phone
        .wait_until(Duration::from_secs(10), || async {
            phone
                .client
                .find(Locator::Css(".resume-panel"))
                .await
                .is_ok()
        })
        .await
        .expect("resume modal should appear on sign-in");
    assert!(
        phone.slot_text(1).await.is_err(),
        "the portal should be empty until RESUME is tapped"
    );

    phone
        .client
        .find(Locator::Css(".resume-btn-primary"))
        .await
        .unwrap()
        .click()
        .await
        .unwrap();

    phone
        .wait_until(Duration::from_secs(5), || async {
            phone
                .client
                .find(Locator::Css(".resume-panel"))
                .await
                .is_err()
        })
        .await
        .expect("resume modal should dismiss");
    phone
        .wait_until(Duration::from_secs(8), || async {
            phone.slot_text(1).await.is_ok_and(|t| t == placed)
        })
        .await
        .expect("slot 1 should get the same figure back");

    phone.close().await.unwrap();
}
