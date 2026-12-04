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
//!
//! A line's button characters (the disc font draws them as PlayStation
//! buttons and sticks, read off its `contemp` atlas) become the walking
//! pad's own glyph for that position, the house rule ([`crate::pad::prompt`],
//! ledger `button-prompt`), and the sticks a ring with their side's letter
//! (stand-in ledger: `level-words`).

use bevy::input::gamepad::Gamepad;
use bevy::prelude::*;
use bevy::ui::ComputedNode;
use guacamole::announcements::lessons;
use guacamole::scripts::{ScriptRuntime, ScriptWorld};
use serde::Serialize;

use crate::announce::{Announcement, wanted};
use crate::pad::{Face, FacesPrinted, Labels, LevelPads, prompt};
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

/// A run of a line as drawn: words, a face button by position, or a stick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Piece {
    Words(String),
    Face(Face),
    /// The left stick (`'L'`) or the right (`'R'`).
    Stick(char),
}

/// What a button character of the disc font's draws (its `contemp` atlas's
/// cells): the cross, square, circle and triangle by position, the two
/// sticks. The font's other wide cells (`*`, `=`, `^`, `~`: select, start
/// and the shoulders' shapes) aren't read and stay as the text has them.
fn button_of(c: char) -> Option<Piece> {
    Some(match c {
        '[' | '<' => Piece::Face(Face::South),
        ']' => Piece::Face(Face::West),
        '{' | '>' => Piece::Face(Face::East),
        '`' | '}' => Piece::Face(Face::North),
        '&' => Piece::Stick('L'),
        '\\' => Piece::Stick('R'),
        _ => return None,
    })
}

/// A line split into its words and its buttons, in order.
pub(crate) fn pieces(line: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut words = String::new();
    for c in line.chars() {
        match button_of(c) {
            Some(b) => {
                if !words.is_empty() {
                    out.push(Piece::Words(std::mem::take(&mut words)));
                }
                out.push(b);
            }
            None => words.push(c),
        }
    }
    if !words.is_empty() {
        out.push(Piece::Words(words));
    }
    out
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
    gamepads: Query<(&Gamepad, Option<&FacesPrinted>)>,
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
    let labels = crate::button_prompt::walking_labels(&pads, &gamepads);
    let e = spawn_lessons(&mut commands, &pen, &want, labels);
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
fn spawn_lessons(commands: &mut Commands, pen: &Pen, lines: &[String], labels: Labels) -> Entity {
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
                b.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    column_gap: px(10),
                    ..default()
                })
                .with_children(|row| {
                    for piece in pieces(line) {
                        match piece {
                            Piece::Words(w) => {
                                row.spawn(pen.text(w.trim(), Step::Md, Role::Primary));
                            }
                            Piece::Face(face) => {
                                crate::pause::glyph(row, pen, prompt(labels, face));
                            }
                            Piece::Stick(side) => stick(row, pen, side),
                        }
                    }
                });
            }
        })
        .id()
}

/// A stick: a dark ring with its side's letter, apart from the face
/// buttons' gold ones.
fn stick(row: &mut ChildSpawnerCommands, pen: &Pen, side: char) {
    let letter = if side == 'L' { "L" } else { "R" };
    row.spawn((
        LessonStick(side),
        Node {
            width: px(48),
            height: px(48),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(px(3)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BorderColor::all(pen.theme.gold_mid),
        BackgroundColor(pen.theme.shadow),
    ))
    .with_child(pen.text(letter, Step::Body, Role::Primary));
}

/// A stick drawn in a line, by its side.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LessonStick(pub(crate) char);

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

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

    /// openspec AS.1910: a line's button characters become the pad's own
    /// buttons by position and the sticks by side, the words between kept.
    #[test]
    fn a_lines_button_characters_become_the_pads_buttons() {
        let w = |s: &str| Piece::Words(s.to_owned());
        assert_eq!(
            pieces("a & b [ c ] d { e } f \\ g < > ` x"),
            vec![
                w("a "),
                Piece::Stick('L'),
                w(" b "),
                Piece::Face(Face::South),
                w(" c "),
                Piece::Face(Face::West),
                w(" d "),
                Piece::Face(Face::East),
                w(" e "),
                Piece::Face(Face::North),
                w(" f "),
                Piece::Stick('R'),
                w(" g "),
                Piece::Face(Face::South),
                w(" "),
                Piece::Face(Face::East),
                w(" "),
                Piece::Face(Face::North),
                w(" x"),
            ]
        );
        assert_eq!(pieces("no buttons"), vec![w("no buttons")]);
        assert_eq!(pieces("* = ^ ~"), vec![w("* = ^ ~")], "unread, kept");
    }

    /// What the box draws, row by row in order: each words run's text, a
    /// face button by its prompt's name, a stick by its side.
    fn drawn(world: &mut World) -> Vec<Vec<String>> {
        fn walk(world: &World, e: Entity, out: &mut Vec<String>) {
            if let Some(t) = world.get::<Text>(e) {
                out.push(t.0.clone());
            }
            if let Some(g) = world.get::<crate::pause::PromptGlyph>(e) {
                out.push(format!("<{}>", g.0.name()));
                return;
            }
            if let Some(s) = world.get::<LessonStick>(e) {
                out.push(format!("<stick {}>", s.0));
                return;
            }
            if let Some(children) = world.get::<Children>(e) {
                for c in children.iter().collect::<Vec<_>>() {
                    walk(world, c, out);
                }
            }
        }
        let root = world
            .query_filtered::<Entity, With<Lesson>>()
            .single(world)
            .expect("one box");
        let rows: Vec<Entity> = world
            .get::<Children>(root)
            .map(|c| c.iter().collect())
            .unwrap_or_default();
        rows.into_iter()
            .map(|r| {
                let mut out = Vec::new();
                walk(world, r, &mut out);
                out
            })
            .collect()
    }

    /// openspec AS.1910 (the as-209-teach review): each line is drawn in a
    /// row of its own with its own words, in the order given, its button
    /// characters as the pad's own labels and the sticks by side.
    #[test]
    fn each_line_draws_its_own_words_in_its_own_row() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
        ));
        let stars =
            crate::starfield::Sprites::new(&mut app.world_mut().resource_mut::<Assets<Image>>());
        app.insert_resource(TvAssets {
            font: Handle::default(),
            qr: None,
            stars,
        })
        .insert_resource(crate::theme::TvTheme::default());
        let lines = vec!["one & two [ three".to_owned(), "four \\ five".to_owned()];
        let spawn = move |mut commands: Commands,
                          assets: Res<TvAssets>,
                          theme: Res<crate::theme::TvTheme>| {
            let pen = Pen::new(&assets, &theme);
            spawn_lessons(&mut commands, &pen, &lines, Labels::Xbox);
        };
        app.world_mut().run_system_once(spawn).unwrap();
        let got = drawn(app.world_mut());
        let got: Vec<Vec<&str>> = got
            .iter()
            .map(|r| r.iter().map(String::as_str).collect())
            .collect();
        assert_eq!(
            got,
            vec![
                vec!["one", "<stick L>", "two", "<A>", "three"],
                vec!["four", "<stick R>", "five"],
            ]
        );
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
