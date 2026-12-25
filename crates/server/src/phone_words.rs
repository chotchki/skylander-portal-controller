//! What a phone is told when something inside the server fails.
//!
//! An error's text names whatever it tripped on (files, folders, the
//! emulator's socket), and a phone is never to see those. [`say`] is the one
//! way from an error to a phone: the log gets the error, the phone gets a
//! sentence made from [`Failed`], which holds only names and slot numbers.
//! `every_toast_is_built_here` keeps `Event::Error` from being built anywhere
//! else.

use std::fmt::Display;
use std::time::Duration;

use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use skylander_core::{Event, SlotIndex};
use tokio::sync::broadcast;
use tracing::error;

/// What the server was doing when it failed.
#[derive(Debug, Clone)]
pub(crate) enum Failed {
    Load { figure: String, slot: SlotIndex },
    Clear { slot: SlotIndex },
    Refresh,
    Window,
    Start,
    SetUp { figure: String },
    Reset { figure: String },
    ReadSave { figure: String },
    Profiles,
    Settings,
    SaveStats { figure: String },
    WindowMode,
    Render2x,
}

impl Failed {
    /// Never takes the error, so no part of one can end up in it.
    fn sentence(&self) -> String {
        match self {
            Self::Load { figure, slot } => format!(
                "Couldn't put {figure} on the portal (slot {}). Try again.",
                slot.display()
            ),
            Self::Clear { slot } => format!(
                "Couldn't take the figure off slot {}. Try again.",
                slot.display()
            ),
            Self::Refresh => "Couldn't check the portal. Try again.".into(),
            Self::Window => "Couldn't move the game's window on the TV.".into(),
            Self::Start => "Couldn't start the game. Try again.".into(),
            Self::SetUp { figure } => format!("Couldn't set up {figure}. Try again."),
            Self::Reset { figure } => format!("Couldn't reset {figure}. Try again."),
            Self::ReadSave { figure } => format!("Couldn't read {figure}'s save."),
            Self::Profiles => "Couldn't do that with the profiles. Try again.".into(),
            Self::Settings => "Couldn't open the emulator's settings on the TV.".into(),
            Self::SaveStats { figure } => format!("Couldn't save {figure}'s changes. Try again."),
            Self::WindowMode => "Couldn't save the window setting. Try again.".into(),
            Self::Render2x => "Couldn't save the 2\u{d7} picture setting. Try again.".into(),
        }
    }
}

/// Log `error` whole, paths and all, and return what a phone may read.
pub(crate) fn say(doing: &Failed, error: &dyn Display) -> String {
    error!(?doing, "{error:#}");
    doing.sentence()
}

/// Put a failure on every phone as a toast.
pub(crate) fn toast(events: &broadcast::Sender<Event>, doing: &Failed, error: &dyn Display) {
    let _ = events.send(Event::Error {
        message: say(doing, error),
    });
}

/// Answer the phone that asked, as `{"message": …}`.
pub(crate) fn reply(status: StatusCode, doing: &Failed, error: &dyn Display) -> Response {
    let body = serde_json::json!({ "message": say(doing, error) });
    (status, axum::Json(body)).into_response()
}

/// A request the server turns down, with no error of its own behind it. Each
/// is read by a child: what happened, and what to do next where there is
/// something to do.
#[derive(Debug, Clone)]
pub(crate) enum Refusal {
    /// The phone never sends one.
    NoSuchSlot,
    UnknownFigure,
    /// The driver worker is gone, so nothing more reaches the portal.
    PortalStopped,
    LockedSession,
    /// An edit or a reset of a figure that is on the portal.
    OnPortal {
        figure: String,
    },
    NothingToReset {
        figure: String,
    },
    NothingToEdit {
        figure: String,
    },
    LevelOutOfRange {
        figure: String,
        max: u8,
    },
    DamagedSave {
        figure: String,
    },
    ProfileGone,
    Restarting,
    StillStarting,
    NoSettingsInDemo,
    GameRunning,
    SettingsBusy,
}

impl Refusal {
    fn status(&self) -> StatusCode {
        match self {
            Self::NoSuchSlot => StatusCode::BAD_REQUEST,
            Self::UnknownFigure | Self::ProfileGone => StatusCode::NOT_FOUND,
            Self::PortalStopped => StatusCode::SERVICE_UNAVAILABLE,
            Self::LockedSession => StatusCode::FORBIDDEN,
            Self::NothingToReset { .. }
            | Self::NothingToEdit { .. }
            | Self::LevelOutOfRange { .. }
            | Self::DamagedSave { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::OnPortal { .. }
            | Self::Restarting
            | Self::StillStarting
            | Self::NoSettingsInDemo
            | Self::GameRunning
            | Self::SettingsBusy => StatusCode::CONFLICT,
        }
    }

    fn sentence(&self) -> String {
        match self {
            Self::NoSuchSlot => "That spot isn't on the portal.".into(),
            Self::UnknownFigure => "That figure isn't in the list any more. Pick another one.".into(),
            Self::PortalStopped => {
                "The portal has stopped. Ask a grown-up to close the app on the TV and open it again."
                    .into()
            }
            Self::LockedSession => "Unlock your profile first.".into(),
            Self::OnPortal { figure } => {
                format!("Take {figure} off the portal first, then try again.")
            }
            Self::NothingToReset { figure } => format!("{figure} can't be reset."),
            Self::NothingToEdit { figure } => format!("{figure} has no level or gold to change."),
            Self::LevelOutOfRange { figure, max } => {
                format!("{figure} can only be level 1 to {max}. Pick one of those.")
            }
            Self::DamagedSave { figure } => {
                format!("{figure}'s save is damaged. Ask a grown-up to help.")
            }
            Self::ProfileGone => "That profile isn't there any more. Pick another one.".into(),
            Self::Restarting => "The game is starting again. Wait a moment, then try again.".into(),
            Self::StillStarting => {
                "The game is still starting. Wait until it's on the TV, then try again.".into()
            }
            Self::NoSettingsInDemo => "Demo mode has no game settings.".into(),
            Self::GameRunning => "Quit the game first, then open the settings.".into(),
            Self::SettingsBusy => {
                "A game is starting or closing. Wait a moment, then try again.".into()
            }
        }
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let body = serde_json::json!({ "message": self.sentence() });
        (self.status(), axum::Json(body)).into_response()
    }
}

/// Read by a child who mistyped: no blame, and what to do next.
const WRONG_PIN: &str = "That PIN didn't work. Try again.";

/// Answer a PIN that doesn't open the profile. `403`, because `401` is the
/// pairing gate's alone, and no seconds field, which only a lockout has.
pub(crate) fn wrong_pin() -> Response {
    let body = serde_json::json!({ "message": WRONG_PIN });
    (StatusCode::FORBIDDEN, axum::Json(body)).into_response()
}

/// Answer a profile asked for when there is no spot left.
pub(crate) fn profiles_full(max: usize) -> Response {
    let message = format!("All {max} profile spots are taken. Delete one to make room.");
    let body = serde_json::json!({ "message": message });
    (StatusCode::CONFLICT, axum::Json(body)).into_response()
}

const LOCKED_OUT: &str = "Locked after wrong PINs. Wait for the countdown, then try again.";

/// Answer a PIN that a lockout refuses, or that started one. The phone counts
/// down from `retry_after_secs`, whose presence is how it tells this from a
/// wrong PIN; the sentence holds no number for it to read. `403`, because
/// `401` is the pairing gate's alone.
pub(crate) fn locked_out(left: Duration) -> Response {
    // Rounded up: a count that ends early sends the next PIN into the lockout.
    let secs = (left.as_millis().div_ceil(1000) as u64).max(1);
    let body = serde_json::json!({ "message": LOCKED_OUT, "retry_after_secs": secs });
    (
        StatusCode::FORBIDDEN,
        [(header::RETRY_AFTER, secs.to_string())],
        axum::Json(body),
    )
        .into_response()
}

/// The toast for a connection the takeover cooldown turns away. No error is
/// behind it; it is here because every toast is.
pub(crate) fn cooling_down(secs: u64) -> Event {
    Event::Error {
        message: format!("Portal is full and a takeover just happened. Try again in {secs}s."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The phone cuts a refusal at 200 characters.
    #[test]
    fn every_sentence_fits_and_names_no_path() {
        let catalogue: serde_json::Value =
            serde_json::from_str(include_str!("../../../data/catalogue.json")).unwrap();
        let mut names = Vec::new();
        collect_names(&catalogue, &mut names);
        assert!(names.len() > 400, "{}", names.len());
        let slot = SlotIndex::from_display(8).unwrap();
        for figure in names {
            for doing in [
                Failed::Load {
                    figure: figure.clone(),
                    slot,
                },
                Failed::SetUp {
                    figure: figure.clone(),
                },
                Failed::Reset {
                    figure: figure.clone(),
                },
                Failed::ReadSave {
                    figure: figure.clone(),
                },
            ] {
                let said = doing.sentence();
                assert!(said.contains(&figure), "{said}");
                assert!(said.chars().count() <= 200, "{said}");
                assert!(!said.contains(['/', '\\']), "{said}");
            }
            let save = Failed::SaveStats {
                figure: figure.clone(),
            }
            .sentence();
            assert!(save.contains(&figure), "{save}");
            assert!(save.chars().count() <= 200, "{save}");
            let named = |figure: &str| {
                let figure = figure.to_string();
                [
                    Refusal::OnPortal {
                        figure: figure.clone(),
                    },
                    Refusal::NothingToReset {
                        figure: figure.clone(),
                    },
                    Refusal::NothingToEdit {
                        figure: figure.clone(),
                    },
                    Refusal::LevelOutOfRange {
                        figure: figure.clone(),
                        max: 20,
                    },
                    Refusal::DamagedSave { figure },
                ]
            };
            for refusal in named(&figure) {
                let said = refusal.sentence();
                assert!(said.contains(&figure), "{said}");
                assert!(said.chars().count() <= 200, "{said}");
                assert!(!said.contains(['/', '\\']), "{said}");
            }
        }
    }

    #[tokio::test]
    async fn a_lockout_says_the_seconds_left_beside_its_sentence() {
        for (left, secs) in [(5000, 5), (4001, 5), (4000, 4), (1, 1), (0, 1)] {
            let response = locked_out(Duration::from_millis(left));
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
            assert_eq!(response.headers()[header::RETRY_AFTER], secs.to_string());
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(
                body,
                serde_json::json!({ "message": LOCKED_OUT, "retry_after_secs": secs }),
                "{left} ms"
            );
        }
        // A v1.11.0 page starts a 30 s count of its own on these words.
        assert!(!LOCKED_OUT.to_lowercase().contains("too many"));
    }

    async fn read(response: Response) -> (StatusCode, serde_json::Value) {
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    /// The whole body: a seconds field here would start the phone's count.
    #[tokio::test]
    async fn a_wrong_pin_is_a_sentence_and_nothing_else() {
        let (status, body) = read(wrong_pin()).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body, serde_json::json!({ "message": WRONG_PIN }));
        assert!(!WRONG_PIN.contains(|c: char| c.is_ascii_digit()));
        // A v1.11.0 page starts a 30 s count of its own on these words.
        assert!(!WRONG_PIN.to_lowercase().contains("too many"));
    }

    fn collect_names(value: &serde_json::Value, into: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                if let Some(name) = map.get("name").and_then(|n| n.as_str()) {
                    into.push(name.to_string());
                }
                map.values().for_each(|v| collect_names(v, into));
            }
            serde_json::Value::Array(all) => all.iter().for_each(|v| collect_names(v, into)),
            _ => {}
        }
    }

    /// The sentence leaves the cause out, so the log has to have all of it.
    #[test]
    fn the_log_gets_the_whole_error() {
        let error = anyhow::anyhow!("no space left").context("copy a.sky \u{2192} b.sky");
        let doing = Failed::Reset {
            figure: "Gill Grunt".into(),
        };
        let (said, log) = crate::test_log::logged(|| say(&doing, &error));
        assert_eq!(said, "Couldn't reset Gill Grunt. Try again.");
        for part in ["a.sky", "b.sky", "no space left", "Gill Grunt"] {
            assert!(log.contains(part), "{part:?} isn't in the log: {log}");
        }
    }

    /// A toast built anywhere else could carry an error's own text.
    #[test]
    fn every_toast_is_built_here() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut dirs = vec![src];
        let mut read = 0;
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                if !name.ends_with(".rs") || name.ends_with("_tests.rs") || name == "phone_words.rs"
                {
                    continue;
                }
                read += 1;
                let text = std::fs::read_to_string(&path).unwrap().replace('\r', "");
                // The unit tests at the foot of a file build what they like.
                let product = text.split("\n#[cfg(test)]\nmod ").next().unwrap();
                for (n, line) in product.lines().enumerate() {
                    let built =
                        line.contains("Event::Error {") && !line.contains("Event::Error { .. }");
                    assert!(!built, "{name}:{}: use phone_words", n + 1);
                }
            }
        }
        assert!(read > 20, "read {read} files");
    }

    /// Replies a phone never puts in a toast, by the function that makes them.
    const NO_TOAST: &[&str] = &[
        // Pictures, the manifest and the icons: fetched by the browser itself.
        "figure_image",
        "serve_game_image",
        "join_qr",
        "serve_icon",
        "serve_manifest",
        // The STATS read: the figure's screen shows its placeholder instead.
        "get_figure_stats",
        // The 409 that names the game already starting, which the phone reads.
        "starting",
        // Built only under `test-hooks`.
        "ws_handler",
        "inject_load",
        "inject_profile",
        "layout_testhook",
        "set_session_profile_testhook",
        "unlock_session_testhook",
        "fire_kaos_taunt_testhook",
    ];

    /// A status that says no has to come with a sentence: from [`Refusal`],
    /// [`reply`] or `http::refused`. A plain-text one reads "HTTP 409" on a
    /// child's phone.
    #[test]
    fn no_route_refuses_in_plain_text() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut plain = Vec::new();
        let mut seen = 0;
        let mut exempted = std::collections::BTreeSet::new();
        let mut paths = vec![src];
        while let Some(path) = paths.pop() {
            if path.is_dir() {
                paths.extend(std::fs::read_dir(path).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".rs")
                || name.ends_with("_tests.rs")
                || name == "phone_words.rs"
                // The phone's own files, asked for by the browser.
                || name == "embedded_assets.rs"
            {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap().replace('\r', "");
            let product = text.split("\n#[cfg(test)]\nmod ").next().unwrap();
            let mut function = String::new();
            let mut before = String::new();
            for (n, line) in product.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                if let Some((head, rest)) = line.split_once("fn ")
                    && (head.is_empty() || head.ends_with(' '))
                {
                    function = rest
                        .split(|c: char| !c.is_alphanumeric() && c != '_')
                        .next()
                        .unwrap()
                        .to_string();
                }
                let mut parts = line.split("StatusCode::");
                before.push_str(parts.next().unwrap().trim());
                for part in parts {
                    let status: String = part
                        .chars()
                        .take_while(|c| c.is_ascii_uppercase() || *c == '_')
                        .collect();
                    let fine = matches!(
                        status.as_str(),
                        "OK" | "CREATED" | "ACCEPTED" | "NO_CONTENT" | "SEE_OTHER"
                    );
                    if !fine {
                        seen += 1;
                        let built = before.ends_with("refused(") || before.ends_with("reply(");
                        // A busy slot's 429 is told apart by its number and
                        // shows no toast.
                        let busy = status == "TOO_MANY_REQUESTS" && part.contains("\"slot busy\"");
                        if !built && !busy && NO_TOAST.contains(&function.as_str()) {
                            exempted.insert(function.clone());
                        } else if !built && !busy {
                            plain.push(format!("{name}:{}: {function}: {status}", n + 1));
                        }
                    }
                    before.push_str("StatusCode::");
                    before.push_str(part.trim());
                }
            }
        }
        assert!(plain.is_empty(), "plain-text refusals: {plain:#?}");
        assert!(seen > 25, "read {seen} refusals");
        for name in NO_TOAST {
            assert!(exempted.contains(*name), "{name} no longer needs its pass");
        }
    }
}
