//! A puzzle lock's board on the TV (openspec AS.1690), in a build with
//! `played-lock-puzzles`: a modal over the level while
//! [`guacamole::lock_puzzle`] plays a board, drawn in the TV's own look
//! until AS.1693 brings the original's pieces (stand-in ledger:
//! `lock-board`).
//!
//! - **The pads.** The router hands the modal the frame: left or right
//!   (the D-pad, the arrows, the left stick, a posted `left` or `right`)
//!   turns the board, back (B, Esc, a posted `east`) quits. Every move the
//!   router hands it is a turn, in order: each fresh press, and a held
//!   direction at the router's own repeat (`input::REPEAT_DELAY`, then
//!   `input::REPEAT_EVERY`). The board turns and settles at once, so
//!   there is no turn in flight to wait for. A 450 ms gate on top of that
//!   dropped a quick tapper's presses without a sign (AS.3565).
//! - **The look.** The board is drawn turned so its down points down the
//!   screen ([`screen_cell`]): a turn right brings what was on the right
//!   down. Solid cells gold, orbs gold rings until taken, teleporters a
//!   diamond in their digit's colour (a pair shares one), the gremlin a
//!   green disc; the turns under it, and once won the rating. The panel
//!   keeps one width, so its lines changing don't shift it sideways.
//! - **A board that can't be played** (a piece the rules don't take yet)
//!   quits at once; a line says so for
//!   [`guacamole::lock_puzzle::NOTICE_STEPS`] (AS.1714).

use bevy::math::CompassOctant;
use bevy::prelude::*;
use guacamole::lock_puzzle::{Live, Phase, Press};
use guacamole::lock_rules::{Cell, Puzzle, Turn};
use guacamole::scripts::ScriptWorld;

use crate::input::TvInput;
use crate::theme::{Role, Step, TvTheme};
use crate::tv_state::{Pen, Redrawn, TvAssets};

/// Over the yes/no question (955), under the corner join code (960).
pub(crate) const BOARD_Z: i32 = 956;

/// The board's longest side on the TV's design pixels.
const BOARD_PX: f32 = 760.0;

const SOLID: Color = Color::srgb(0.78, 0.6, 0.22);
const EMPTY: Color = Color::srgba(0.03, 0.05, 0.16, 0.92);
const ORB: Color = Color::srgb(1.0, 0.85, 0.3);
const GREMLIN: Color = Color::srgb(0.35, 0.85, 0.35);
/// A teleporter pair's colour, by its digit (1 to 3).
const TELEPORTER: [Color; 3] = [
    Color::srgb(0.75, 0.35, 0.95),
    Color::srgb(0.2, 0.75, 0.95),
    Color::srgb(0.95, 0.35, 0.55),
];

/// The line a refused board's quit shows, in our own words.
pub(crate) const REFUSED_LINE: &str = "This lock's puzzle can't be played here yet";

/// What a cell draws on top of its fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    None,
    Orb,
    /// A teleporter, by its digit.
    Teleporter(u8),
}

/// A board cell's fill and mark; an orb taken draws as empty.
pub(crate) fn look_of(cell: Option<Cell>, taken: bool) -> (Color, Mark) {
    match cell {
        Some(Cell::Solid) => (SOLID, Mark::None),
        Some(Cell::Orb) if !taken => (EMPTY, Mark::Orb),
        Some(Cell::Teleporter(d)) => (EMPTY, Mark::Teleporter(d)),
        _ => (EMPTY, Mark::None),
    }
}

/// Whether the refused board's line shows: its steps not run out, no board
/// up over it.
pub(crate) fn notice_up(board_open: bool, notice: u32) -> bool {
    !board_open && notice > 0
}

/// The board is up: the router hands it the pads.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LockBoardOpen(pub(crate) bool);

/// The drawn board's root.
#[derive(Component, Debug)]
struct LockBoardScreen;

pub(crate) struct LockScreenPlugin;

impl Plugin for LockScreenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LockBoardOpen>()
            .add_message::<TvInput>()
            .add_systems(Update, (open, moves, show, show_notice).chain());
    }
}

/// Whether the board is up: a board played or rated, on a level that shows
/// and isn't standing still. Under the portal's hold (his figure taken off)
/// or a pause the board steps aside, so the level's own prompt (put a
/// figure on, press to play) shows and takes the pads, and it comes back as
/// the level goes on; drawn over them, it hid them and took their press.
pub(crate) fn board_up(shows: bool, waiting: bool, live: Option<&Live>) -> bool {
    shows
        && !waiting
        && live.is_some_and(|l| {
            l.puzzle.is_some() && matches!(l.phase, Phase::Playing | Phase::Rating(_))
        })
}

fn open(
    world: Option<Res<ScriptWorld>>,
    pads: Option<Res<crate::pad::LevelPads>>,
    mut open: ResMut<LockBoardOpen>,
) {
    let (shows, waiting) = pads.map_or((false, false), |p| (p.shows(), p.waiting()));
    let up = board_up(
        shows,
        waiting,
        world.as_ref().and_then(|w| w.lock_puzzles.live.as_ref()),
    );
    if open.0 != up {
        open.0 = up;
    }
}

/// The press a frame's input makes on the board, if any.
pub(crate) fn press_of(input: TvInput) -> Option<Press> {
    match input {
        TvInput::Move(
            CompassOctant::West | CompassOctant::NorthWest | CompassOctant::SouthWest,
        ) => Some(Press::Turn(Turn::Left)),
        TvInput::Move(
            CompassOctant::East | CompassOctant::NorthEast | CompassOctant::SouthEast,
        ) => Some(Press::Turn(Turn::Right)),
        TvInput::Back => Some(Press::Back),
        _ => None,
    }
}

fn moves(
    mut inputs: MessageReader<TvInput>,
    open: Res<LockBoardOpen>,
    world: Option<ResMut<ScriptWorld>>,
) {
    let read: Vec<TvInput> = inputs.read().copied().collect();
    let (true, Some(mut world)) = (open.0, world) else {
        return;
    };
    for input in read {
        match press_of(input) {
            Some(Press::Turn(t)) => {
                info!(?t, "the lock's board turned");
                world.lock_puzzles.press(Press::Turn(t));
            }
            Some(Press::Back) => {
                info!("the lock's board quit by back");
                world.lock_puzzles.press(Press::Back);
            }
            _ => {}
        }
    }
}

/// Where grid cell `at` draws on a `(columns, rows)` screen grid with
/// `rotation`'s down pointing down the screen.
pub(crate) fn screen_cell(p: &Puzzle, at: (i32, i32)) -> (i32, i32) {
    let (w, h) = (p.board.width, p.board.height);
    let (x, y) = at;
    match p.rotation % 4 {
        // Down -y: the board as its string reads.
        3 => (x, h - 1 - y),
        // Down +x: what was on the right is at the bottom, the bottom at
        // the left (a quarter turn clockwise).
        0 => (y, x),
        // Down +y: upside down.
        1 => (w - 1 - x, y),
        // Down -x.
        _ => (h - 1 - y, w - 1 - x),
    }
}

/// The screen grid's size, `(columns, rows)`, at `p`'s rotation.
pub(crate) fn screen_size(p: &Puzzle) -> (i32, i32) {
    if p.rotation % 2 == 1 {
        (p.board.width, p.board.height)
    } else {
        (p.board.height, p.board.width)
    }
}

/// The line under a won board: his turns against the fewest the board
/// allows, in our own words (the original rates a win with its own report
/// words, which stay on the disc).
pub(crate) fn won_line(p: &Puzzle) -> String {
    let fewest = Puzzle::new(p.board.clone()).solve().map(|w| w.len());
    match fewest {
        Some(f) => format!("Solved in {} turns · fewest possible {f}", p.turns),
        None => format!("Solved in {} turns", p.turns),
    }
}

type Drawn = Option<(Puzzle, bool)>;

fn show(
    mut commands: Commands,
    open: Res<LockBoardOpen>,
    world: Option<Res<ScriptWorld>>,
    (assets, theme): (Option<Res<TvAssets>>, Option<Res<TvTheme>>),
    mut redrawn: MessageWriter<Redrawn>,
    mut shown: Local<Option<(Drawn, Entity)>>,
) {
    let want: Drawn = world
        .as_ref()
        .filter(|_| open.0)
        .and_then(|w| w.lock_puzzles.live.as_ref())
        .and_then(|l| Some((l.puzzle.clone()?, matches!(l.phase, Phase::Rating(_)))));
    if shown.as_ref().map(|(d, _)| d) == Some(&want) || (shown.is_none() && want.is_none()) {
        return;
    }
    if let Some((_, entity)) = shown.take()
        && let Ok(mut root) = commands.get_entity(entity)
    {
        root.despawn();
        redrawn.write(Redrawn::Alert);
    }
    let (Some((puzzle, won)), Some(assets), Some(theme)) = (want.clone(), assets, theme) else {
        return;
    };
    let pen = Pen::new(&assets, &theme);
    let entity = spawn(&mut commands, &pen, &puzzle, won);
    *shown = Some((want, entity));
    redrawn.write(Redrawn::Alert);
}

fn spawn(commands: &mut Commands, pen: &Pen, p: &Puzzle, won: bool) -> Entity {
    let theme = &pen.theme;
    let (cols, rows) = screen_size(p);
    let cell = (BOARD_PX / cols.max(rows) as f32).floor();
    let mut grid = vec![(EMPTY, Mark::None); (cols * rows) as usize];
    for y in 0..p.board.height {
        for x in 0..p.board.width {
            let (c, r) = screen_cell(p, (x, y));
            let at = (r * cols + c) as usize;
            grid[at] = look_of(p.board.cell((x, y)), p.collected.contains(&(x, y)));
        }
    }
    let gremlin = screen_cell(p, p.at);
    let line = if won && p.won() {
        won_line(p)
    } else {
        format!("Turns: {}", p.turns)
    };
    commands
        .spawn((
            LockBoardScreen,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(theme.shadow.with_alpha(0.6)),
            GlobalZIndex(BOARD_Z),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    width: px(BOARD_PX + 88.0),
                    row_gap: px(28),
                    padding: UiRect::all(px(40)),
                    border: UiRect::all(px(4)),
                    border_radius: BorderRadius::all(px(32)),
                    ..default()
                },
                BackgroundColor(theme.panel[1]),
                BorderColor::all(theme.gold),
            ))
            .with_children(|panel| {
                panel
                    .spawn(Node {
                        width: px(cell * cols as f32),
                        height: px(cell * rows as f32),
                        display: Display::Grid,
                        grid_template_columns: RepeatedGridTrack::px(cols as u16, cell),
                        grid_template_rows: RepeatedGridTrack::px(rows as u16, cell),
                        ..default()
                    })
                    .with_children(|g| {
                        for (k, (fill, mark)) in grid.iter().enumerate() {
                            let here = (k as i32 % cols, k as i32 / cols);
                            g.spawn((
                                Node {
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    ..default()
                                },
                                BackgroundColor(*fill),
                            ))
                            .with_children(|c| {
                                if here == gremlin {
                                    c.spawn((
                                        Node {
                                            width: px(cell * 0.8),
                                            height: px(cell * 0.8),
                                            border_radius: BorderRadius::all(percent(50)),
                                            ..default()
                                        },
                                        BackgroundColor(GREMLIN),
                                    ));
                                } else if let Mark::Teleporter(d) = *mark {
                                    let colour = TELEPORTER[usize::from(d.clamp(1, 3) - 1)];
                                    c.spawn((
                                        Node {
                                            width: px(cell * 0.5),
                                            height: px(cell * 0.5),
                                            ..default()
                                        },
                                        BackgroundColor(colour),
                                        UiTransform::from_rotation(Rot2::degrees(45.0)),
                                    ));
                                } else if *mark == Mark::Orb {
                                    c.spawn((
                                        Node {
                                            width: px(cell * 0.5),
                                            height: px(cell * 0.5),
                                            border: UiRect::all(px((cell * 0.1).max(2.0))),
                                            border_radius: BorderRadius::all(percent(50)),
                                            ..default()
                                        },
                                        BorderColor::all(ORB),
                                    ));
                                }
                            });
                        }
                    });
                panel.spawn(pen.text(&line, Step::Lg, Role::Accent));
                if !won {
                    panel.spawn(pen.text(
                        "Left or right turns the board · Back quits",
                        Step::Md,
                        Role::Muted,
                    ));
                }
            });
        })
        .id()
}

/// The notice's root.
#[derive(Component, Debug)]
struct LockNotice;

fn show_notice(
    mut commands: Commands,
    open: Res<LockBoardOpen>,
    world: Option<Res<ScriptWorld>>,
    (assets, theme): (Option<Res<TvAssets>>, Option<Res<TvTheme>>),
    mut redrawn: MessageWriter<Redrawn>,
    mut shown: Local<Option<Entity>>,
) {
    let up = notice_up(open.0, world.as_ref().map_or(0, |w| w.lock_puzzles.notice));
    if up == shown.is_some() {
        return;
    }
    if let Some(entity) = shown.take() {
        if let Ok(mut root) = commands.get_entity(entity) {
            root.despawn();
        }
        redrawn.write(Redrawn::Alert);
        return;
    }
    let (Some(assets), Some(theme)) = (assets, theme) else {
        return;
    };
    let pen = Pen::new(&assets, &theme);
    let theme = &pen.theme;
    let entity = commands
        .spawn((
            LockNotice,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                bottom: percent(18),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(BOARD_Z),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    padding: UiRect::axes(px(40), px(20)),
                    border: UiRect::all(px(4)),
                    border_radius: BorderRadius::all(px(24)),
                    ..default()
                },
                BackgroundColor(theme.panel[1]),
                BorderColor::all(theme.gold),
            ))
            .with_children(|panel| {
                panel.spawn(pen.text(REFUSED_LINE, Step::Lg, Role::Accent));
            });
        })
        .id();
    *shown = Some(entity);
    redrawn.write(Redrawn::Alert);
}

#[cfg(test)]
mod tests {
    use guacamole::lock_puzzle::NOTICE_STEPS;
    use guacamole::lock_rules::Board;

    use super::*;

    fn puzzle() -> Puzzle {
        // 4 wide, 3 tall, our own: one orb in the top right.
        Puzzle::new(Board::parse("####\n# l#\n####", (4, 3), (1, 1), None, [1, 1, 1]).unwrap())
    }

    #[test]
    fn the_board_draws_as_its_string_reads_at_the_start() {
        let p = puzzle();
        assert_eq!(screen_size(&p), (4, 3));
        assert_eq!(
            screen_cell(&p, (0, 2)),
            (0, 0),
            "the first row's first cell top left"
        );
        assert_eq!(screen_cell(&p, (3, 0)), (3, 2));
    }

    #[test]
    fn down_draws_down_at_every_rotation() {
        let mut p = puzzle();
        for _ in 0..4 {
            let (dx, dy) = p.down();
            let a = screen_cell(&p, (1, 1));
            let b = screen_cell(&p, (1 + dx, 1 + dy));
            assert_eq!((b.0 - a.0, b.1 - a.1), (0, 1), "rotation {}", p.rotation);
            let (cols, rows) = screen_size(&p);
            for y in 0..p.board.height {
                for x in 0..p.board.width {
                    let (c, r) = screen_cell(&p, (x, y));
                    assert!((0..cols).contains(&c) && (0..rows).contains(&r));
                }
            }
            p.rotation = (p.rotation + 1) % 4;
        }
    }

    /// Each rotation is a turn of the board, never its mirror: the screen's
    /// right is down turned a quarter.
    #[test]
    fn the_board_is_turned_never_mirrored() {
        let mut p = puzzle();
        for _ in 0..4 {
            let (dx, dy) = p.down();
            let a = screen_cell(&p, (1, 1));
            let b = screen_cell(&p, (1 - dy, 1 + dx));
            assert_eq!((b.0 - a.0, b.1 - a.1), (1, 0), "rotation {}", p.rotation);
            p.rotation = (p.rotation + 1) % 4;
        }
    }

    #[test]
    fn a_turn_right_brings_the_right_side_down() {
        let mut p = puzzle();
        let right_before = screen_cell(&p, (3, 1));
        assert_eq!(right_before.0, 3);
        p.rotation = 0;
        let (_, rows) = screen_size(&p);
        assert_eq!(screen_cell(&p, (3, 1)).1, rows - 1);
    }

    #[test]
    fn left_and_right_turn_and_back_quits() {
        assert_eq!(
            press_of(TvInput::Move(CompassOctant::West)),
            Some(Press::Turn(Turn::Left))
        );
        assert_eq!(
            press_of(TvInput::Move(CompassOctant::East)),
            Some(Press::Turn(Turn::Right))
        );
        assert_eq!(press_of(TvInput::Back), Some(Press::Back));
        assert_eq!(press_of(TvInput::Activate), None);
        assert_eq!(press_of(TvInput::Move(CompassOctant::North)), None);
    }

    #[test]
    fn the_board_steps_aside_while_the_level_stands_still() {
        let live = Live {
            puzzle: Some(puzzle()),
            phase: Phase::Playing,
            lock: Some(7),
            taken: true,
            held: false,
            name: None,
        };
        assert!(board_up(true, false, Some(&live)));
        assert!(!board_up(true, true, Some(&live)), "held or paused");
        assert!(!board_up(false, false, Some(&live)), "no level");
        assert!(!board_up(true, false, None));
        let quit = Live {
            phase: Phase::Quit,
            ..live
        };
        assert!(!board_up(true, false, Some(&quit)));
    }

    #[test]
    fn a_win_reads_its_turns_against_the_fewest() {
        let mut p = puzzle();
        // Our own board: right then right takes the orb (2 turns at best).
        p.turn(Turn::Left);
        p.turn(Turn::Right);
        p.turn(Turn::Right);
        p.turn(Turn::Right);
        assert!(p.won(), "{p:?}");
        let fewest = Puzzle::new(p.board.clone()).solve().unwrap().len();
        assert_eq!(
            won_line(&p),
            format!("Solved in {} turns · fewest possible {fewest}", p.turns)
        );
    }

    #[test]
    fn a_teleporter_draws_its_digits_mark_an_orb_its_ring_until_taken() {
        assert_eq!(look_of(Some(Cell::Solid), false), (SOLID, Mark::None));
        assert_eq!(look_of(Some(Cell::Orb), false), (EMPTY, Mark::Orb));
        assert_eq!(look_of(Some(Cell::Orb), true), (EMPTY, Mark::None));
        assert_eq!(
            look_of(Some(Cell::Teleporter(2)), false),
            (EMPTY, Mark::Teleporter(2))
        );
        assert_eq!(look_of(Some(Cell::Empty), false), (EMPTY, Mark::None));
        assert_ne!(TELEPORTER[0], ORB);
        assert_ne!(TELEPORTER[0], SOLID);
    }

    #[test]
    fn the_refused_line_shows_only_without_a_board_and_while_it_lasts() {
        assert!(notice_up(false, NOTICE_STEPS));
        assert!(!notice_up(true, NOTICE_STEPS), "a board over it");
        assert!(!notice_up(false, 0), "run out");
    }

    /// The TV's router and the board's plugin over a board that can't be
    /// won (its one orb walled off), the level shown and the clock
    /// [`FRAME`] a frame: what a kid's taps and holds turn.
    const FRAME: std::time::Duration = std::time::Duration::from_millis(25);

    fn board_app() -> App {
        use bevy::time::TimeUpdateStrategy;
        use guac_server::config::WindowMode;
        use std::collections::HashMap;

        let mut app = crate::test_support::tv::portal_app(
            1920,
            1080,
            WindowMode::Tv,
            crate::cards::PortalCards::default(),
        );
        app.add_plugins(LockScreenPlugin)
            .insert_resource(crate::input::PostedPresses::default())
            .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME));
        let mut world = ScriptWorld::new(
            &guacamole::scripts::Files::default(),
            &HashMap::new(),
            [1, 2, 3, 4, 5, 6, 7],
        );
        world.lock_puzzles.play();
        world.lock_puzzles.live = Some(Live {
            puzzle: Some(Puzzle::new(
                Board::parse("#####\n# #l#\n#####", (5, 3), (1, 1), None, [1, 1, 1]).unwrap(),
            )),
            phase: Phase::Playing,
            lock: Some(7),
            taken: true,
            held: false,
            name: None,
        });
        app.insert_resource(world);
        // A pad connected, so the level starts with it walking, not paused.
        crate::test_support::tv::pad(&mut app);
        app.world_mut()
            .resource_mut::<crate::pad::LevelPads>()
            .show();
        // Two frames in: the clock past its first zero step, the board up.
        app.update();
        app.update();
        assert!(app.world().resource::<LockBoardOpen>().0, "the board is up");
        app
    }

    fn board_turns(app: &App) -> u32 {
        let live = app
            .world()
            .resource::<ScriptWorld>()
            .lock_puzzles
            .live
            .clone();
        live.and_then(|l| l.puzzle).map_or(0, |p| p.turns)
    }

    fn key(app: &mut App, down: bool) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        if down {
            keys.press(KeyCode::ArrowRight);
        } else {
            keys.release(KeyCode::ArrowRight);
        }
    }

    #[test]
    fn taps_125_ms_apart_each_turn_the_board() {
        let mut app = board_app();
        // Eight taps a second: down two frames, up three.
        for _ in 0..8 {
            key(&mut app, true);
            app.update();
            app.update();
            key(&mut app, false);
            app.update();
            app.update();
            app.update();
        }
        assert_eq!(board_turns(&app), 8, "every tap a turn");
    }

    #[test]
    fn posted_taps_one_a_frame_each_turn_the_board() {
        let mut app = board_app();
        let presses = app
            .world()
            .resource::<crate::input::PostedPresses>()
            .clone();
        for _ in 0..6 {
            presses.push(crate::input::TestPress::Right);
        }
        for _ in 0..8 {
            app.update();
        }
        assert_eq!(board_turns(&app), 6);
    }

    #[test]
    fn a_held_direction_turns_at_the_routers_pace() {
        use crate::input::{REPEAT_DELAY, REPEAT_EVERY};
        let mut app = board_app();
        key(&mut app, true);
        // Held 1 s: the press, then the repeat at its delay and on its
        // interval (0, 400, 550, 700, 850, 1000 ms).
        let frames = 1000 / FRAME.as_millis() as u32;
        for _ in 0..=frames {
            app.update();
        }
        let repeats = (1000 - REPEAT_DELAY.as_millis()) / REPEAT_EVERY.as_millis() + 1;
        assert_eq!(board_turns(&app), 1 + repeats as u32);
    }

    #[test]
    fn a_press_under_the_wins_hold_turns_nothing_and_is_not_kept() {
        let mut app = board_app();
        app.world_mut()
            .resource_mut::<ScriptWorld>()
            .lock_puzzles
            .live
            .as_mut()
            .unwrap()
            .phase = Phase::Rating(30);
        let presses = app
            .world()
            .resource::<crate::input::PostedPresses>()
            .clone();
        for _ in 0..3 {
            presses.push(crate::input::TestPress::Right);
        }
        for _ in 0..4 {
            app.update();
        }
        assert!(
            app.world().resource::<LockBoardOpen>().0,
            "up under its hold"
        );
        assert_eq!(board_turns(&app), 0, "the won board takes no turn");
        // The board ends: nothing pressed under it is left to come out.
        app.world_mut()
            .resource_mut::<ScriptWorld>()
            .lock_puzzles
            .live = None;
        app.update();
        assert!(!app.world().resource::<LockBoardOpen>().0);
        assert_eq!(presses.pop(), None, "the presses went under the board");
    }
}
