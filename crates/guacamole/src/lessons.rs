//! The player notifications the scripts put up, on the TV (openspec
//! AS.1910): a level's lessons (209's war machine tells a kid to fire, punch,
//! turn and use the shockwave), a skipped scene's line, a turret game lost.
//! Read off the run ([`guacamole::announcements::lessons`]), the scripts
//! owning when each shows and goes, and drawn in the TV's own look in a box
//! of their own at the screen's top, under the hints' box where one stands,
//! as the original stacks its pokes under its hints (stand-in ledger:
//! `level-words`). Hidden as the hints are: while the level doesn't show,
//! under a portal alert, and while the scripts hide the announcements. The
//! voice that goes with a lesson is the level's own play, not this box's.

use bevy::prelude::*;
use bevy::ui::ComputedNode;
use guacamole::announcements::lessons;
use guacamole::scripts::{ScriptRuntime, ScriptWorld};
use serde::Serialize;

use crate::announce::{Announcement, wanted};
use crate::pad::LevelPads;
use crate::play::{Play, PlaySystems};
use crate::theme::{Role, Step};
use crate::tv_state::{Pen, TvAssets};

/// With the hints: over the HUD's numbers, under the darkness, the pause
/// overlay, the completion screen, the portal's alert and the modals.
const LESSON_Z: i32 = 860;
/// The box's top with no hint box up, logical pixels: the hints' own top.
const LESSON_TOP: f32 = 40.0;
/// Between the hints' box and this one.
const GAP: f32 = 12.0;

/// Marks the lessons' box, which the shots and the mirror find it by.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lesson;

/// What's drawn, its part of `/api/_test/tv`.
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize)]
pub struct LessonReport {
    /// Each line up now, oldest first.
    pub lines: Vec<String>,
    /// How many lines have come up since the run began.
    pub shown: u32,
    /// The box's top now, logical pixels.
    pub top: f32,
}

pub(crate) struct LessonsPlugin;

impl Plugin for LessonsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LessonReport>()
            .add_systems(Update, (show, place).chain().after(PlaySystems));
    }
}

/// Where the box's top goes: under the hints' box (its top and height)
/// where one stands, else at the hints' own top.
pub(crate) fn lesson_top(hints: Option<(f32, f32)>) -> f32 {
    match hints {
        Some((top, height)) if height > 0.0 => top + height + GAP,
        _ => LESSON_TOP,
    }
}

#[allow(clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    pads: Res<LevelPads>,
    play: Option<Res<Play>>,
    runtime: Option<Res<ScriptRuntime>>,
    world: Option<Res<ScriptWorld>>,
    pen: (Option<Res<TvAssets>>, Option<Res<crate::theme::TvTheme>>),
    mut report: ResMut<LessonReport>,
    mut shown: Local<Option<(Vec<String>, Entity)>>,
) {
    let lines = match (runtime.as_deref(), world.as_deref()) {
        (Some(rt), Some(w)) => lessons(&rt.vm, w),
        _ => Vec::new(),
    };
    let want = wanted(
        pads.shows(),
        play.as_deref().and_then(Play::alert).is_some(),
        None,
        lines,
    )
    .1;
    let drawn = shown.as_ref().map(|(w, _)| w);
    if drawn == Some(&want) || (drawn.is_none() && want.is_empty()) {
        return;
    }
    let before = drawn.cloned().unwrap_or_default();
    report.shown += want.iter().filter(|l| !before.contains(l)).count() as u32;
    report.lines = want.clone();
    if let Some((_, e)) = shown.take()
        && let Ok(mut root) = commands.get_entity(e)
    {
        root.despawn();
    }
    let (Some(assets), Some(theme)) = pen else {
        return;
    };
    if want.is_empty() {
        return;
    }
    let pen = Pen::new(&assets, &theme);
    let e = spawn_lessons(&mut commands, &pen, &want);
    *shown = Some((want, e));
}

/// Each frame, the box's top under the hints' box as it lays out now: the
/// hints' box is the announcement placed from the top (the card's is
/// placed from the foot).
fn place(
    hints: Query<(&Node, &ComputedNode), (With<Announcement>, Without<Lesson>)>,
    mut boxes: Query<&mut Node, With<Lesson>>,
    mut report: ResMut<LessonReport>,
) {
    let hint = hints.iter().find_map(|(node, computed)| match node.top {
        Val::Px(top) => Some((top, computed.size().y * computed.inverse_scale_factor())),
        _ => None,
    });
    let top = lesson_top(hint);
    for mut node in &mut boxes {
        if node.top != Val::Px(top) {
            node.top = px(top);
        }
    }
    if report.top != top {
        report.top = top;
    }
}

/// The lines, one under another, in a box at the screen's top, a size up
/// from the hints' so a kid reads them from the couch.
fn spawn_lessons(commands: &mut Commands, pen: &Pen, lines: &[String]) -> Entity {
    commands
        .spawn((
            Lesson,
            Node {
                position_type: PositionType::Absolute,
                top: px(LESSON_TOP),
                left: percent(20),
                width: percent(60),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(8),
                padding: UiRect::all(px(18)),
                border: UiRect::all(px(3)),
                border_radius: BorderRadius::all(px(18)),
                ..default()
            },
            BackgroundColor(pen.theme.shadow.with_alpha(0.78)),
            BorderColor::all(pen.theme.gold),
            GlobalZIndex(LESSON_Z),
        ))
        .with_children(|b| {
            for line in lines {
                b.spawn(pen.text(line, Step::Md, Role::Primary));
            }
        })
        .id()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// openspec AS.1910: the lessons sit with the hints, over the HUD and
    /// under what takes the screen.
    #[test]
    fn the_lessons_sit_with_the_hints_under_what_takes_the_screen() {
        for under in [crate::hud::HUD_Z, crate::hud::DAMAGE_Z] {
            assert!(LESSON_Z > under, "{under}");
        }
        for over in [
            crate::pause::OVERLAY_Z,
            crate::completion::COMPLETION_Z,
            crate::alert::ALERT_Z,
        ] {
            assert!(LESSON_Z < over, "{over}");
        }
    }

    /// openspec AS.1910: the box goes under the hints' box where one
    /// stands, at the hints' top where none does.
    #[test]
    fn the_lessons_go_under_the_hints_box() {
        assert_eq!(lesson_top(None), LESSON_TOP);
        assert_eq!(lesson_top(Some((40.0, 0.0))), LESSON_TOP, "not laid out");
        assert_eq!(lesson_top(Some((40.0, 70.0))), 40.0 + 70.0 + GAP);
    }
}
