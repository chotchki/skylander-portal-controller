//! Every refusal a phone can put in a toast, asked for over the router: its
//! status and its whole body, so an id or a path can't ride along.
//!
//! The words are written out here rather than taken from `phone_words`: a
//! sentence that changes has to be changed twice, on purpose.

use axum::body::Body;
use skylander_core::{
    Category, Element, Figure, FigureId, GameLaunched, GameOfOrigin, GameSerial, SlotState,
    TagVariant,
};
use tower::ServiceExt;

use super::path_rule_tests::Room;
use super::test_requests::paired;
use super::ws_handshake_tests::app_state;
use super::*;
use crate::config::DriverKind;
use crate::library::Library;
use crate::profiles::LockoutCheck;
use crate::state::{BootClaim, Booter};

/// The id of the figure [`Room::new`] holds, and of the ones made here.
const ID: &str = "00000e-0805";

fn said(sentence: &str) -> String {
    serde_json::json!({ "message": sentence }).to_string()
}

#[track_caller]
fn refuses(reply: (StatusCode, String), status: StatusCode, sentence: &str) {
    assert_eq!(reply, (status, said(sentence)));
}

async fn ask(room: &Room, method: &str, uri: &str, body: &str) -> (StatusCode, String) {
    room.send(method, uri, &[], body).await
}

fn figure_body(id: &str) -> String {
    format!(r#"{{"figure_id":"{id}"}}"#)
}

async fn put_on_portal(room: &Room) {
    room.state.portal.lock().await[0] = SlotState::Loaded {
        figure_id: Some(FigureId::new(ID)),
        display_name: "Gill Grunt".into(),
        placed_by: None,
    };
}

/// A library of one figure of `category`, with no pack.
async fn room_of(category: Category, name: &str) -> Room {
    let figure = Figure {
        id: FigureId::new(ID),
        canonical_name: name.into(),
        variant_group: name.into(),
        variant_tag: "base".into(),
        game: GameOfOrigin::SpyrosAdventure,
        element: Some(Element::Water),
        category,
        vehicle_terrain: None,
        toy_id: 14,
        variant: TagVariant::new(0x2805),
        in_pack: false,
    };
    Room::with(Library::of(vec![(figure, None)])).await
}

#[tokio::test]
async fn placing_says_why_it_was_refused() {
    let mut room = Room::new().await;
    for verb in ["load", "reset"] {
        refuses(
            ask(
                &room,
                "POST",
                &format!("/api/portal/slot/1/{verb}"),
                &figure_body("ffffff-0000"),
            )
            .await,
            StatusCode::NOT_FOUND,
            "That figure isn't in the list any more. Pick another one.",
        );
        refuses(
            ask(
                &room,
                "POST",
                &format!("/api/portal/slot/9/{verb}"),
                &figure_body(ID),
            )
            .await,
            StatusCode::BAD_REQUEST,
            "That spot isn't on the portal.",
        );
    }
    refuses(
        ask(&room, "POST", "/api/portal/slot/9/clear", "").await,
        StatusCode::BAD_REQUEST,
        "That spot isn't on the portal.",
    );

    room.state.sessions.set_profile(room.session(), None).await;
    refuses(
        ask(&room, "POST", "/api/portal/slot/1/reset", &figure_body(ID)).await,
        StatusCode::FORBIDDEN,
        "Unlock your profile first.",
    );
    let mine = room.mine.clone();
    room.unlock(&mine).await;

    // The driver worker's end of the queue goes.
    room.jobs.close();
    const STOPPED: &str =
        "The portal has stopped. Ask a grown-up to close the app on the TV and open it again.";
    for (slot, verb) in [(1, "load"), (2, "reset"), (3, "clear")] {
        refuses(
            ask(
                &room,
                "POST",
                &format!("/api/portal/slot/{slot}/{verb}"),
                &figure_body(ID),
            )
            .await,
            StatusCode::SERVICE_UNAVAILABLE,
            STOPPED,
        );
    }
    refuses(
        ask(&room, "POST", "/api/portal/refresh", "").await,
        StatusCode::SERVICE_UNAVAILABLE,
        STOPPED,
    );
}

#[cfg(feature = "sky-stats")]
fn stats(room: &Room, last: &str) -> String {
    format!("/api/profiles/{}/figures/{ID}/{last}", room.mine)
}

#[cfg(feature = "sky-stats")]
const EDIT: &str = r#"{"level":5,"gold":7}"#;

#[cfg(feature = "sky-stats")]
#[tokio::test]
async fn an_edit_or_a_reset_of_a_figure_on_the_portal_says_to_take_it_off() {
    let room = Room::new().await;
    put_on_portal(&room).await;
    for (last, body) in [("edit", EDIT), ("reset", "")] {
        refuses(
            ask(&room, "POST", &stats(&room, last), body).await,
            StatusCode::CONFLICT,
            "Take Gill Grunt off the portal first, then try again.",
        );
    }
}

#[cfg(feature = "sky-stats")]
#[tokio::test]
async fn an_edit_or_a_reset_that_cant_be_done_says_why() {
    let room = Room::new().await;
    for (last, body) in [("edit", EDIT), ("reset", "")] {
        let uri = format!("/api/profiles/{}/figures/ffffff-0000/{last}", room.mine);
        refuses(
            ask(&room, "POST", &uri, body).await,
            StatusCode::NOT_FOUND,
            "That figure isn't in the list any more. Pick another one.",
        );
    }
    for level in [0, 11] {
        refuses(
            ask(
                &room,
                "POST",
                &stats(&room, "edit"),
                &format!(r#"{{"level":{level},"gold":7}}"#),
            )
            .await,
            StatusCode::UNPROCESSABLE_ENTITY,
            "Gill Grunt can only be level 1 to 10. Pick one of those.",
        );
    }

    let room = room_of(Category::Trap, "Kaos Trap").await;
    refuses(
        ask(&room, "POST", &stats(&room, "edit"), EDIT).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "Kaos Trap has no level or gold to change.",
    );
    refuses(
        ask(&room, "POST", &stats(&room, "reset"), "").await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "Kaos Trap can't be reset.",
    );
}

#[cfg(feature = "sky-stats")]
#[tokio::test]
async fn an_edit_that_cant_read_or_write_the_save_says_so_without_naming_it() {
    let room = Room::new().await;
    // The first edit makes the working copy wherever this server keeps it.
    let (status, body) = ask(&room, "POST", &stats(&room, "edit"), EDIT).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let holder = crate::holder::Holder::Profile(ProfileId::parse(&room.mine).unwrap());
    let figure = room.state.lookup_figure(&FigureId::new(ID)).unwrap();
    let path = crate::working_copies::copy_path(&room.state.library, &holder, figure).unwrap();
    assert!(path.is_file());

    // A folder where the new bytes are written first.
    std::fs::create_dir(path.with_extension("sky.tmp")).unwrap();
    refuses(
        ask(&room, "POST", &stats(&room, "edit"), EDIT).await,
        StatusCode::INTERNAL_SERVER_ERROR,
        "Couldn't save Gill Grunt's changes. Try again.",
    );

    std::fs::write(&path, b"short").unwrap();
    refuses(
        ask(&room, "POST", &stats(&room, "edit"), EDIT).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "Gill Grunt's save is damaged. Ask a grown-up to help.",
    );

    // A folder where the save is: there, and not to be read.
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    refuses(
        ask(&room, "POST", &stats(&room, "edit"), EDIT).await,
        StatusCode::INTERNAL_SERVER_ERROR,
        "Couldn't save Gill Grunt's changes. Try again.",
    );
}

/// A server that has a real emulator's driver, its folder there.
async fn settings_state(dir: &std::path::Path) -> Arc<AppState> {
    let mut state = app_state().await;
    let s = Arc::get_mut(&mut state).expect("not shared yet");
    s.driver_kind = DriverKind::Ipc;
    s.config_dir = dir.to_path_buf();
    state
}

async fn post(state: &Arc<AppState>, uri: &str) -> (StatusCode, String) {
    let request = paired(state, "POST", uri).body(Body::empty()).unwrap();
    let response = router(state.clone(), Default::default())
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

fn giants() -> GameLaunched {
    GameLaunched {
        serial: GameSerial::new("BLUS30968"),
        display_name: "Skylanders Giants".into(),
    }
}

async fn claim(state: &AppState, who: Booter) -> BootClaim {
    state.rpcs3.lock().await.boot.claim(who).expect("free")
}

#[tokio::test]
async fn a_quit_that_comes_too_early_says_to_wait() {
    let state = app_state().await;
    let held = claim(&state, Booter::Recovery).await;
    refuses(
        post(&state, "/api/quit").await,
        StatusCode::CONFLICT,
        "The game is starting again. Wait a moment, then try again.",
    );
    drop(held);

    state.rpcs3.lock().await.current = Some(giants());
    let _held = claim(&state, Booter::Launch).await;
    refuses(
        post(&state, "/api/quit").await,
        StatusCode::CONFLICT,
        "The game is still starting. Wait until it's on the TV, then try again.",
    );
}

#[tokio::test]
async fn the_settings_window_says_why_it_stays_shut() {
    const SETTINGS: &str = "/api/rpcs3/settings";
    refuses(
        post(&app_state().await, SETTINGS).await,
        StatusCode::CONFLICT,
        "Demo mode has no game settings.",
    );

    let dir = tempfile::tempdir().unwrap();
    let state = settings_state(dir.path()).await;
    state.rpcs3.lock().await.current = Some(giants());
    refuses(
        post(&state, SETTINGS).await,
        StatusCode::CONFLICT,
        "Quit the game first, then open the settings.",
    );

    state.rpcs3.lock().await.current = None;
    let _held = claim(&state, Booter::Quit).await;
    refuses(
        post(&state, SETTINGS).await,
        StatusCode::CONFLICT,
        "A game is starting or closing. Wait a moment, then try again.",
    );
}

/// A `config.json` that reads and won't take a write.
#[tokio::test]
async fn a_setting_that_cant_be_saved_says_which() {
    let room = Room::new().await;
    let path = crate::paths::config_json_path().unwrap();
    let config = serde_json::json!({
        "rpcs3_exe": "a", "firmware_pack_root": "b", "bind_port": 1,
        "driver_kind": "mock", "log_dir": "c", "phone_dist_dir": "d", "data_root": "e",
    });
    std::fs::write(&path, config.to_string()).unwrap();
    crate::wizard::PersistedConfig::read(&path).expect("reads");
    let mut shut = std::fs::metadata(&path).unwrap().permissions();
    shut.set_readonly(true);
    std::fs::set_permissions(&path, shut).unwrap();

    refuses(
        ask(
            &room,
            "POST",
            "/api/launcher/window-mode",
            r#"{"window_mode":"desktop"}"#,
        )
        .await,
        StatusCode::INTERNAL_SERVER_ERROR,
        "Couldn't save the window setting. Try again.",
    );
    refuses(
        ask(
            &room,
            "POST",
            "/api/launcher/render-2x",
            r#"{"render_2x":true}"#,
        )
        .await,
        StatusCode::INTERNAL_SERVER_ERROR,
        "Couldn't save the 2\u{d7} picture setting. Try again.",
    );
}

/// A profile another phone has deleted: no PIN to get wrong, and nothing to
/// lock.
#[tokio::test]
async fn a_deleted_profile_is_said_to_be_gone_and_counts_no_wrong_pin() {
    const GONE: &str = "That profile isn't there any more. Pick another one.";
    let room = Room::new().await;
    let theirs = room.theirs.clone();
    let uri = format!("/api/profiles/{theirs}");
    assert_eq!(ask(&room, "DELETE", &uri, "").await.0, StatusCode::OK);

    // One more than it takes to lock a profile.
    for pin in ["0000", "0000", "0000", "2222"] {
        refuses(
            ask(
                &room,
                "POST",
                &format!("{uri}/unlock"),
                &format!(r#"{{"pin":"{pin}"}}"#),
            )
            .await,
            StatusCode::NOT_FOUND,
            GONE,
        );
    }
    let now = std::time::Instant::now();
    assert!(matches!(
        room.state.profiles.lockouts.check(&theirs, now).await,
        LockoutCheck::Allowed
    ));

    // Nor does a lockout from before it was deleted hide that it is gone.
    while !room
        .state
        .profiles
        .lockouts
        .record_failure(&theirs, now)
        .await
    {}
    refuses(
        ask(&room, "POST", &format!("{uri}/unlock"), r#"{"pin":"2222"}"#).await,
        StatusCode::NOT_FOUND,
        GONE,
    );

    refuses(
        ask(&room, "DELETE", &uri, "").await,
        StatusCode::NOT_FOUND,
        GONE,
    );
    refuses(
        ask(&room, "POST", &format!("{uri}/kaos"), r#"{"enabled":true}"#).await,
        StatusCode::NOT_FOUND,
        GONE,
    );
    refuses(
        ask(
            &room,
            "POST",
            &format!("{uri}/reset_pin"),
            r#"{"new_pin":"3333"}"#,
        )
        .await,
        StatusCode::NOT_FOUND,
        GONE,
    );
}
