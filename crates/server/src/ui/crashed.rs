//! Crash-recovery screen (PLAN 4.15.10).
//!
//! RPCS3 died unexpectedly — the `spawn_crash_watchdog` task in
//! [`crate::state`] flipped `LauncherStatus.screen` to
//! `LauncherScreen::Crashed { message }` and broadcast `Event::GameCrashed`
//! to phones. The launcher shows a round-badge "SOMETHING / WENT /
//! WRONG" surface with the watchdog's diagnostic message and a gold
//! RESTART button.
//!
//! The badge spin-in is driven by the dispatcher's `ScreenIntro` so
//! the crash card lands the same way the QR card does on a fresh
//! intro — visual continuity across surfaces. When the crash arrives
//! from an in-game session the vortex wasn't visible at all; the
//! dispatcher pairs the badge spin with an iris reveal so the
//! launcher reasserts itself rather than snapping in opaque.

use std::sync::{Arc, Mutex};

use super::launch_phase::ScreenIntro;
use super::main_screen::{BackFace, paint_centered_3d_back_card, with_alpha};
use crate::state::LauncherStatus;
use crate::{fonts, palette};

pub(super) fn render(
    ui: &mut egui::Ui,
    status: &Arc<Mutex<LauncherStatus>>,
    badge_rig: Arc<Mutex<Option<crate::badge::BadgeRig>>>,
    message: &str,
    intro: ScreenIntro,
) {
    let badge_scale = intro.badge_scale();
    let badge_alpha = intro.badge_alpha();
    let text_alpha = intro.content_alpha();

    ui.vertical_centered(|ui| {
        paint_centered_3d_back_card(ui, BackFace::Crashed, badge_rig, badge_scale, badge_alpha);

        ui.add_space(24.0);

        // Diagnostic message — italic dim, fades in with the rest of
        // the card content so it isn't readable mid-spin.
        let max_w = (ui.available_width() * 0.7).min(900.0);
        ui.allocate_ui_with_layout(
            egui::vec2(max_w, 0.0),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new(message)
                        .size(palette::SUBHEAD)
                        .italics()
                        .color(with_alpha(palette::TEXT_DIM, text_alpha)),
                );
            },
        );

        // Push the RESTART button toward the bottom — same placement
        // pattern as render_main's Exit button + server_error's exit.
        let remaining = ui.available_height();
        ui.add_space((remaining * 0.55).max(48.0));

        let btn = egui::Button::new(
            egui::RichText::new("RESTART")
                .size(palette::HEADING)
                .color(with_alpha(palette::GOLD_INK, text_alpha))
                .family(egui::FontFamily::Name(fonts::TITAN_ONE.into())),
        )
        .fill(with_alpha(palette::GOLD, text_alpha))
        .rounding(egui::Rounding::same(16.0))
        .min_size(egui::vec2(260.0, 60.0));
        if ui.add(btn).clicked() {
            // TODO(4.15.10 follow-up): respawn RPCS3 with the last
            // booted game's serial once we persist a "last game"
            // memory. For now flipping back to Main is sufficient —
            // the user sees the QR again and can reconnect + re-pick.
            if let Ok(mut st) = status.lock() {
                st.end_crash();
                // The watchdog already cleared these, but be
                // defensive — the restart-while-still-running case
                // becomes possible once auto-respawn lands.
                st.rpcs3_running = false;
                st.current_game = None;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One headless egui frame of the crash screen, no window and no GPU.
    fn frame(
        ctx: &egui::Context,
        status: &Arc<Mutex<LauncherStatus>>,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1920.0, 1080.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render(
                    ui,
                    status,
                    Default::default(),
                    "Giants exited unexpectedly",
                    ScreenIntro { elapsed_s: 60.0 },
                );
            });
        })
    }

    /// Where the word is drawn, out of everything the frame painted.
    fn drawn_at(shape: &egui::Shape, word: &str) -> Option<egui::Pos2> {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == word => {
                Some(t.galley.rect.translate(t.pos.to_vec2()).center())
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| drawn_at(s, word)),
            _ => None,
        }
    }

    #[test]
    fn a_click_on_restart_takes_the_tv_off_the_crash_screen() {
        let ctx = egui::Context::default();
        fonts::register(&ctx);
        let status = Arc::new(Mutex::new(LauncherStatus::default()));
        status.lock().unwrap().crash("exited".into());

        let out = frame(&ctx, &status, Vec::new());
        let pos = out
            .shapes
            .iter()
            .find_map(|s| drawn_at(&s.shape, "RESTART"))
            .expect("no RESTART drawn");
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(&ctx, &status, vec![egui::Event::PointerMoved(pos)]);
        assert!(
            status.lock().unwrap().game_trouble.is_some(),
            "not yet clicked"
        );
        frame(&ctx, &status, vec![button(true)]);
        frame(&ctx, &status, vec![button(false)]);

        let st = status.lock().unwrap();
        assert!(
            matches!(st.screen, crate::state::LauncherScreen::Main),
            "{:?}",
            st.screen
        );
        assert!(st.game_trouble.is_none());
    }
}
