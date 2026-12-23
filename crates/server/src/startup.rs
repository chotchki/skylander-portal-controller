//! Loading the config with a log already open, and telling a person when it
//! can't be done (openspec BB.10).
//!
//! The release build has no console on Windows and the wizard runs inside the
//! loader, so a failure here used to end the process without a word.

use std::path::{Path, PathBuf};

use anyhow::Result;
use tracing_appender::non_blocking::WorkerGuard;

use crate::{logging, palette, test_hidden};

/// The log folder `config.json` asks for, read without trusting the rest of the
/// file: the point of logging is a config that doesn't load.
fn saved_log_dir(config_path: &Path) -> Option<PathBuf> {
    let raw = std::fs::read_to_string(config_path).ok()?;
    let json: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let dir = json.get("log_dir")?.as_str()?;
    (!dir.is_empty()).then(|| PathBuf::from(dir))
}

/// Open the log in `saved` if it's there and can be written, else in `default`.
/// Returns the folder that was opened. `init` is a parameter because the real one
/// sets a process-wide subscriber.
fn open_log<G>(
    saved: Option<PathBuf>,
    default: &Path,
    init: impl Fn(&Path) -> Result<G>,
) -> Result<(G, PathBuf)> {
    if let Some(dir) = saved
        && let Ok(guard) = init(&dir)
    {
        return Ok((guard, dir));
    }
    Ok((init(default)?, default.to_path_buf()))
}

/// Open the log, then run `load`. A failure is logged and handed to `show` with
/// the log's folder before it's returned.
///
/// The log folder is the saved config's when it can be read and written, else
/// `default_log_dir`, which needs no config to know.
pub fn load_logged<T>(
    config_path: Option<&Path>,
    default_log_dir: &Path,
    load: impl FnOnce() -> Result<T>,
    show: impl FnOnce(&str, &Path),
) -> Result<(T, WorkerGuard)> {
    let saved = config_path.and_then(saved_log_dir);
    let (guard, log_dir) = match open_log(saved, default_log_dir, logging::init) {
        Ok(open) => open,
        Err(e) => {
            show(&format!("can't write a log: {e:#}"), default_log_dir);
            return Err(e);
        }
    };

    match load() {
        Ok(value) => Ok((value, guard)),
        Err(e) => {
            tracing::error!("startup failed: {e:#}");
            show(&format!("{e:#}"), &log_dir);
            Err(e)
        }
    }
}

/// Dev builds have a terminal and the e2e's launchers are hidden: neither ever
/// opens a window.
fn window_allowed(dev_build: bool, hidden: bool) -> bool {
    !dev_build && !hidden
}

/// The window a release build shows before it exits. Blocks until it's closed.
pub fn show_failure(reason: &str, log_dir: &Path) {
    if !window_allowed(cfg!(feature = "dev-tools"), test_hidden::active()) {
        return;
    }
    let log_dir = std::path::absolute(log_dir).unwrap_or_else(|_| log_dir.to_path_buf());
    let window = FailureWindow {
        reason: reason.to_string(),
        log_dir: log_dir.display().to_string(),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Skylander Portal Controller")
            .with_inner_size([720.0, 420.0])
            .with_always_on_top(),
        centered: true,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "skylander-portal-controller-failure",
        options,
        Box::new(move |cc| {
            palette::apply(&cc.egui_ctx);
            Ok(Box::new(window))
        }),
    ) {
        tracing::error!("couldn't open the failure window: {e}");
    }
}

struct FailureWindow {
    reason: String,
    log_dir: String,
}

impl eframe::App for FailureWindow {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Skylander Portal Controller can't start");
            ui.add_space(16.0);
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .show(ui, |ui| {
                    ui.add(egui::Label::new(&self.reason).wrap());
                });
            ui.add_space(16.0);
            ui.label("The log is in:");
            ui.add(egui::Label::new(&self.log_dir).wrap());
            ui.add_space(16.0);
            if ui.button("CLOSE").clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_shipped_launcher_opens_a_window() {
        assert!(window_allowed(false, false));
        assert!(!window_allowed(true, false), "dev build");
        assert!(!window_allowed(false, true), "hidden run");
        assert!(!window_allowed(true, true));
    }

    #[test]
    fn the_saved_log_folder_is_read_from_a_config_that_wont_load() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("config.json");
        // JSON, but not a config: most fields are missing.
        std::fs::write(&path, r#"{ "log_dir": "elsewhere" }"#).unwrap();
        assert_eq!(saved_log_dir(&path), Some(PathBuf::from("elsewhere")));
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(saved_log_dir(&path), None);
        std::fs::write(&path, r#"{ "log_dir": "" }"#).unwrap();
        assert_eq!(saved_log_dir(&path), None);
    }

    #[test]
    fn the_log_opens_in_the_saved_folder_else_the_default() {
        let (saved, default) = (PathBuf::from("saved"), Path::new("default"));
        let open = |dir: Option<&PathBuf>, bad: &[&str]| {
            open_log(dir.cloned(), default, |d| {
                anyhow::ensure!(!bad.iter().any(|b| d == Path::new(b)), "can't write");
                Ok(())
            })
            .map(|(_, dir)| dir)
        };
        assert_eq!(open(Some(&saved), &[]).unwrap(), saved);
        assert_eq!(open(Some(&saved), &["saved"]).unwrap(), default);
        assert_eq!(open(None, &[]).unwrap(), default);
        assert!(open(Some(&saved), &["saved", "default"]).is_err());
    }
}
