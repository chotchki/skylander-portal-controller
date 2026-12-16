//! A puzzle lock's board on the TV's run (openspec AS.1690): the lock's own
//! script stays the original's, the board between its start and its end is
//! the TV's.
//!
//! - **What the original does.** A lock's talk (`PuzzleLock_Template.ai`)
//!   picks its puzzle's data and calls `Lockpuzzle - Start Puzzle`, which
//!   streams the puzzle's archive in and swaps the player's hero for its own
//!   actor; the lock waits until it can take control of that actor (`Char
//!   Stream Replacement Actor`), then until `Game Systems`' `minigame
//!   complete state` reads 1 (won: it bursts and opens the doors by it) or
//!   99 (quit: it stands again, its talk back).
//! - **What the TV does.** A run that plays lock puzzles ([`LockPuzzles::play`],
//!   which only a build with `played-lock-puzzles` calls) answers the start
//!   itself ([`answer`]): nothing streams and the hero stays. At the step's
//!   end ([`step`]) it reads the board off the puzzle data the lock passed
//!   (the size, the start, the three counts and the string's text, at run
//!   time) into [`crate::lock_rules`], hands the lock the control it waits
//!   on ([`hands_control`]), takes the player's turns and back (the TV's
//!   modal screen's [`LockPuzzles::press`], or headless the pads' own read,
//!   [`LockPuzzles::read_pads`], the level reading none meanwhile) and writes
//!   the end the lock reads: 1 once every orb is in and the rating has
//!   shown for [`RATING_STEPS`], 99 on a quit or on a board the rules don't
//!   play, so no kid is left in a board that can't end.
//! - **What it leaves.** A run that doesn't play them answers nothing, and
//!   no lock is on any listing ([`with_locks`] lists the ones that play, for
//!   a build with the feature alone). Stand-in ledger: `lock-board`.

use guac_script::{Halt, Handle, Value, Vm};

use crate::lock_rules::{Board, Puzzle, Rating, Refused, Turn};
use crate::script_engine::Pad;
use crate::scripts::{ScriptWorld, WorldHost, running};

/// The macro a lock's talk calls.
pub const START: &str = "Lockpuzzle - Start Puzzle";
/// The lock's script.
pub const LOCK_SCRIPT: &str = "PuzzleLock_Template.ai";
/// The global the lock reads its end from, and the field.
const GAME_SYSTEMS: &str = "Game Systems";
const COMPLETE: &str = "minigame complete state";
/// What the lock reads as won and as quit.
pub const WON: i32 = 1;
pub const QUIT: i32 = 99;
/// How long a won board shows its rating before the lock is told, steps.
pub const RATING_STEPS: u32 = 120;
/// A stick past this, left or right, turns the board (the original's 0.25).
pub const STICK_TURN: f32 = 0.25;
/// How long the TV says a refused board can't be played, steps (AS.1714).
pub const NOTICE_STEPS: u32 = 240;

/// The locks a run that plays lock puzzles lists, by level and placement:
/// each one's board is one the rules play whole (the hub's game room; level
/// 203's control room, on the story's way, whose board holds teleporters,
/// AS.1692; level 209's first lock, `LP_209_Easy`, on the story's way past
/// its key door, AS.1982, with its casing, which sets its own size and
/// says its line as a player nears the lock; and its second area's lock,
/// `LP_209_Medium_1` by the level's puzzle ids, on the story's way past
/// Setup_007, AS.2376, with its casing; and the vault's two, AS.2661, each
/// with its casing: the fence lock by Setup_008, `Lock_Template_6`, whose
/// win sets the walkway's fence hopping and turns the vault ring, and the
/// vault's own, `Lock_Template_7`, whose win ends the level; the run reads
/// their boards as `LP_209_Medium_2` and `LP_209_Medium_Hard_2`); level
/// 206's first, `LockPuzzle_00_1st`, by the island past Setup_003, live
/// once the Chompy machine is beaten, AS.3296).
pub const LISTED: [(&str, &str); 11] = [
    ("level_hub_2_stage_1", "PuzzleLock"),
    ("level_203_the_machine", "Lock_Template_control_room"),
    ("level_209_giantrobot", "Lock_Template_2"),
    ("level_209_giantrobot", "Lock_Casing01"),
    ("level_209_giantrobot", "Lock_Template_4"),
    ("level_209_giantrobot", "Lock_Casing02"),
    ("level_209_giantrobot", "Lock_Template_6"),
    ("level_209_giantrobot", "Lock_Casing03"),
    ("level_209_giantrobot", "Lock_Template_7"),
    ("level_209_giantrobot", "Lock_Casing04"),
    ("level_206", "Lock_Template_first"),
];

/// The placements [`LISTED`] for `level`.
pub fn listed(level: &str) -> impl Iterator<Item = &'static str> + '_ {
    LISTED
        .iter()
        .filter(move |(l, _)| *l == level)
        .map(|(_, p)| *p)
}

/// `config` with `level`'s listed locks on its placements, for a run that
/// plays them.
pub fn with_locks(mut config: guac_script::Config, level: &str) -> guac_script::Config {
    if let guac_script::Whitelist::Only { placements, .. } = &mut config.whitelist {
        placements.extend(listed(level).map(str::to_owned));
    }
    config
}

/// A press into the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Turn(Turn),
    Back,
}

/// Where a started board is.
#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// Being played.
    Playing,
    /// Won: the rating shows for this many steps more.
    Rating(u32),
    /// The player backed out.
    Quit,
    /// The board the lock passed isn't one the rules play: quit at once.
    Refused(Refused),
}

/// A board the lock started.
#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    pub puzzle: Option<Puzzle>,
    pub phase: Phase,
    /// The lock, once found: its control is handed over.
    pub lock: Option<Handle>,
    /// Whether the lock has taken the control it waits on ([`hands_control`]
    /// answered): only then is it in its third behaviour, reading the end.
    /// An end written before it (a back pressed while the lock still pulls
    /// its camera in) would drop the board under it and leave it waiting on
    /// that control for good, its talk gone.
    pub taken: bool,
    /// Whether the board's hold on the minions and the enemies is on
    /// ([`board_holds`]): set once the lock has taken control.
    pub held: bool,
    /// The puzzle's string, by its object's name (for the log; its text
    /// is never kept).
    pub name: Option<String>,
}

/// The run's lock puzzles.
#[derive(Debug, Clone, Default)]
pub struct LockPuzzles {
    plays: bool,
    /// The puzzle data a start passed, not yet read.
    asked: Option<Value>,
    pub live: Option<Live>,
    /// The step's stick, left or right, and back, as last read.
    held: (i8, bool),
    /// Every end written, in order (for the tests and the log).
    pub ends: Vec<i32>,
    /// Steps left of the TV's line that a lock's board can't be played yet
    /// (AS.1714): set as a refused board's quit is told.
    pub notice: u32,
    /// What the board's start put under designer control ([`board_holds`]): the
    /// players' minions and the level's enemies as they stood, released at
    /// the board's end.
    pub holding: Vec<Value>,
    /// The board's player's creature info and the `invulnerable` it had
    /// before the board shielded him ([`shield`]), given back at its end.
    pub shielded: Option<(Value, Value)>,
    /// The board's player as its hold found him: watched while it's up, so a
    /// board whose player falls quits.
    pub player: Option<Handle>,
    /// Whether [`Self::player`] is shielded yet: a figure put back with the
    /// board up has no creature description for a step or more.
    pub player_held: bool,
    /// The `invulnerable` his creature info had when the board first
    /// shielded him, kept over a figure lifted and put back (whose spawn
    /// raises it for a while) and given back at the board's end.
    pub first_before: Option<Value>,
}

impl LockPuzzles {
    /// Plays them from now: only a build with `played-lock-puzzles`, or a
    /// test.
    pub fn play(&mut self) {
        self.plays = true;
    }

    pub fn plays(&self) -> bool {
        self.plays
    }

    /// Whether a board holds the player's pads (the hero still).
    pub fn holds(&self) -> bool {
        self.live.is_some() || self.asked.is_some()
    }

    /// A press on the board being played; nothing otherwise.
    pub fn press(&mut self, press: Press) {
        let Some(live) = &mut self.live else { return };
        if live.phase != Phase::Playing {
            return;
        }
        let Some(p) = &mut live.puzzle else { return };
        match press {
            Press::Turn(t) => {
                p.turn(t);
                if p.won() {
                    live.phase = Phase::Rating(RATING_STEPS);
                }
            }
            Press::Back => live.phase = Phase::Quit,
        }
    }

    /// The pads' turns and back, each on its press: a stick pushed past
    /// [`STICK_TURN`] from rest turns once, back (the third action) quits.
    pub fn read_pads(&mut self, pads: &[Pad]) {
        let x = pads
            .iter()
            .map(|p| p.stick.x)
            .fold(0.0f32, |a, b| if b.abs() > a.abs() { b } else { a });
        let side = if x > STICK_TURN {
            1
        } else if x < -STICK_TURN {
            -1
        } else {
            0
        };
        let back = pads.iter().any(|p| p.actions[2]);
        let (was_side, was_back) = self.held;
        self.held = (side, back);
        if side != 0 && side != was_side {
            self.press(Press::Turn(if side > 0 { Turn::Right } else { Turn::Left }));
        }
        if back && !was_back {
            self.press(Press::Back);
        }
    }

    /// An end the lock has been told: kept, and a refused board's quit said
    /// on the TV for [`NOTICE_STEPS`].
    pub fn told(&mut self, end: i32, refused: bool) {
        self.ends.push(end);
        if refused {
            self.notice = NOTICE_STEPS;
        }
    }

    /// The rating shown, once won.
    pub fn rating(&self) -> Option<Rating> {
        self.live.as_ref()?.puzzle.as_ref()?.rating()
    }
}

/// Whether `name` is the lock's start, answered for a run that plays lock
/// puzzles: the puzzle data kept for [`step`], the original's start skipped.
pub fn answer(world: &mut ScriptWorld, name: &str, args: &[(&str, Value)]) -> bool {
    if !world.lock_puzzles.plays || !name.eq_ignore_ascii_case(START) {
        return false;
    }
    let data = args
        .iter()
        .find(|(n, _)| *n == "puzzle data")
        .map(|(_, v)| *v)
        .unwrap_or(Value::Null);
    world.lock_puzzles.asked = Some(data);
    world.lock_puzzles.held = (0, true);
    true
}

/// The lock's take of control ran its block: the board's end may be told.
pub fn taken(world: &mut ScriptWorld) {
    if let Some(live) = &mut world.lock_puzzles.live {
        live.taken = true;
    }
}

/// Whether the lock's take of control (`Char Stream Replacement Actor`,
/// none on the TV's run) is to run its block: from the lock alone, while a
/// board it started is live.
pub fn hands_control(world: &ScriptWorld, placement: Handle, first: Option<Value>) -> bool {
    matches!(first, None | Some(Value::Null))
        && world
            .lock_puzzles
            .live
            .as_ref()
            .is_some_and(|l| l.lock == Some(placement))
}

/// A packed screen pair as cells: x the high half, y the low, each with
/// four fraction bits.
pub fn cells_of(v: Value) -> Option<(i32, i32)> {
    let Value::Screen(w) = v else { return None };
    let half = |at: u32| i32::from((w >> at) as u16 as i16) >> 4;
    Some((half(16), half(0)))
}

/// The board the puzzle data names, read at run time.
fn board_of(vm: &Vm, world: &ScriptWorld, data: Value) -> (Result<Board, Refused>, Option<String>) {
    let field = |n: &str| vm.field(data, n).map(|v| vm.value(v));
    let int = |n: &str| field(n).and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32;
    let string = field("puzzle string");
    let name = match string {
        Some(Value::Object(o)) => vm.program().name_of(o).map(str::to_owned),
        _ => None,
    };
    let text = string.and_then(|s| world.text_of(s));
    let (Some(size), Some(start), Some(text)) = (
        field("size").and_then(cells_of),
        field("start location").and_then(cells_of),
        text,
    ) else {
        return (Err(Refused::Unread), name);
    };
    let danger = field("danger ball start loc").and_then(cells_of);
    let counts = [
        int("perfect score"),
        int("excellent score"),
        int("good score"),
    ];
    (Board::parse(&text, size, start, danger, counts), name)
}

/// The lock that started the board: its script's placement with `puzzle
/// active` up.
fn the_lock(vm: &Vm, world: &ScriptWorld) -> Option<Handle> {
    let mut found: Vec<Handle> = world
        .actors
        .iter()
        .filter(|(_, a)| !a.removed)
        .filter(|(_, a)| {
            a.obj
                .and_then(|o| world.templates.get(&o))
                .and_then(|p| p.script.as_deref())
                .is_some_and(|s| s.ends_with(LOCK_SCRIPT))
        })
        .map(|(h, _)| *h)
        .filter(|h| {
            vm.placement_of(*h)
                .and_then(|id| vm.local(id, "puzzle active"))
                .and_then(|v| vm.value(v).as_i32())
                == Some(1)
        })
        .collect();
    found.sort_unstable();
    found.first().copied()
}

fn write_end(vm: &mut Vm, end: i32) -> bool {
    let Some(g) = vm.program().global_named(GAME_SYSTEMS) else {
        return false;
    };
    let Some(systems) = vm.global_peek(g) else {
        return false;
    };
    vm.set_field(systems, COMPLETE, Value::Int(end))
}

/// The macro the stream's board mechanics hold and release creatures by.
const SET_STATE: &str = "Combat - Set Creature State";
/// The state a board holds them in, and the one that releases them.
const UNDER_DESIGNER_CONTROL: &str = "State - Under Designer Control";
const CLEAR_STATE: &str = "_Clear Creature State";
/// The players' minions the board holds, by global.
const PLAYERS: [&str; 2] = ["Minion - Player 1", "Minion - Player 2"];
/// The level's enemies' set.
const ENEMIES: &str = "Enemies";

/// What the original's board holds as it's set up (openspec AS.2880,
/// `Mechanics_LockPuzzle.ai`'s `initialize board`, which the TV's run never
/// links): both players' minions and every member of `Enemies` as they are
/// that step.
pub fn board_holds(vm: &Vm) -> Vec<Value> {
    let program = vm.program();
    let mut out: Vec<Value> = PLAYERS
        .iter()
        .filter_map(|n| program.global_named(n))
        .filter_map(|g| vm.global_peek(g))
        .map(|v| vm.value(v))
        .filter(|v| *v != Value::Null)
        .collect();
    if let Some(set) = program
        .global_named(ENEMIES)
        .and_then(|g| vm.global_peek(g))
        .and_then(|v| vm.set(v))
    {
        out.extend(set.iter().copied());
    }
    out
}

/// A creature's description in `combat control data`'s list, as the
/// scripts' own `Combat - Set Creature State` finds it (its `creature`).
fn description_of(vm: &Vm, creature: Value) -> Option<Value> {
    let g = vm.program().global_named("combat control data")?;
    let ccd = vm.global_peek(g)?;
    let list = vm.set(vm.field(ccd, "creature descriptions")?)?;
    list.iter()
        .copied()
        .find(|d| vm.field(*d, "creature").map(|c| vm.value(c)) == Some(creature))
}

/// The minion of the player who talked to `lock` (its `player activating
/// lock`: 1 the second player's, anything else the first's), if one is
/// joined.
fn board_player(vm: &Vm, lock: Option<Handle>) -> Option<Value> {
    let second = lock
        .and_then(|h| vm.placement_of(h))
        .and_then(|id| vm.local(id, "player activating lock"))
        .and_then(|v| vm.value(v).as_i32())
        == Some(1);
    let g = vm.program().global_named(PLAYERS[usize::from(second)])?;
    Some(vm.value(vm.global_peek(g)?)).filter(|v| *v != Value::Null)
}

/// Whether `player` is among `portal control data`'s `players dying`, the
/// set the portal manager puts a falling player's joined data in: his
/// creature description's `creature info` is the joined data's own.
fn dying(vm: &Vm, player: Value) -> bool {
    let mine = description_of(vm, player)
        .and_then(|d| vm.field(d, "creature info"))
        .map(|i| vm.value(i));
    let list = vm
        .program()
        .global_named("portal control data")
        .and_then(|g| vm.global_peek(g))
        .and_then(|pcd| vm.field(pcd, "players dying"))
        .and_then(|s| vm.set(s));
    let (Some(mine), Some(list)) = (mine, list) else {
        return false;
    };
    list.iter().any(|d| {
        vm.field(*d, "player")
            .and_then(|j| vm.field(j, "creature info"))
            .map(|i| vm.value(i))
            == Some(mine)
    })
}

/// The board's player kept from every hurt while it's up (openspec
/// AS.2880): in the original his figure has left the field for the
/// board's own actor (`Portal - Load Replacement Character Stream`'s exit),
/// so nothing there can reach him; ours stays where he talked, so his
/// creature info's `invulnerable` is up, as the lock's own cutscene leaves
/// it the moment before. Returns his creature info and what it held.
fn shield(vm: &mut Vm, player: Value) -> Option<(Value, Value)> {
    let info = vm.field(description_of(vm, player)?, "creature info")?;
    let before = vm.value(vm.field(info, "invulnerable")?);
    vm.set_field(info, "invulnerable", Value::Int(1))
        .then_some((info, before))
}

/// `state` set on each of `held` by the scripts' own `Combat - Set Creature
/// State` (state -1, no magnitude, no duration), in the game systems' name:
/// the board's hold ([`UNDER_DESIGNER_CONTROL`]) or its release
/// ([`CLEAR_STATE`]), as the original's board mechanics set and clear it.
fn set_state(
    vm: &mut Vm,
    host: &mut WorldHost<'_, '_>,
    held: &[Value],
    state: &str,
) -> Result<(), Halt> {
    let Some(gs) = running(vm, host.world, GAME_SYSTEMS_SCRIPT) else {
        return Ok(());
    };
    let (Some(_), Some(def)) = (
        vm.program().macro_named(SET_STATE),
        vm.program().macro_named(state),
    ) else {
        return Ok(());
    };
    let state = Value::Object(vm.program().defs[def as usize].obj);
    for creature in held {
        vm.call_for(
            gs,
            SET_STATE,
            &[
                ("creature", *creature),
                ("state macro", state),
                ("state", Value::Int(-1)),
                ("magnitude", Value::Int(0)),
                ("duration", Value::Int(0)),
            ],
            &[],
            host,
        )?;
    }
    Ok(())
}

/// What the original's stream does as it ends (`GeneralBoardSetup.ai`'s
/// shutdown), which the TV's run never streams: the player's HUD, the
/// announcements and the dialogue shown again (1 shows, 0 leaves, as `UI -
/// Adjust UI Visibility` reads them; the lock hid the HUD as its talk began).
pub const SHOW_AGAIN: [(&str, i32); 7] = [
    ("gameplay container", 0),
    ("player hud container", 1),
    ("player hud message container", 0),
    ("announce container", 1),
    ("dialogue container", 1),
    ("portal container", 0),
    ("menu container", 0),
];
const ADJUST_UI: &str = "UI - Adjust UI Visibility";
/// The game systems' script, in whose name the TV runs the stream's end.
const GAME_SYSTEMS_SCRIPT: &str = "GameSystems.ai";

/// The step's end for the board: a start read into a board (or refused),
/// the lock found, and once the board is done the end the lock waits on
/// written and the HUD shown again ([`SHOW_AGAIN`]).
pub fn step(vm: &mut Vm, host: &mut WorldHost<'_, '_>) -> Result<(), Halt> {
    let world = &mut *host.world;
    if !world.lock_puzzles.plays {
        return Ok(());
    }
    world.lock_puzzles.notice = world.lock_puzzles.notice.saturating_sub(1);
    if let Some(data) = world.lock_puzzles.asked.take() {
        let (board, name) = board_of(vm, world, data);
        // The original's start clears the end first.
        write_end(vm, 0);
        let (puzzle, phase) = match board {
            Ok(b) => (Some(Puzzle::new(b)), Phase::Playing),
            Err(why) => {
                tracing::info!(
                    puzzle = name.as_deref().unwrap_or("?"),
                    "a lock's board holds what the TV doesn't play yet ({why:?}): quit"
                );
                (None, Phase::Refused(why))
            }
        };
        // The fewest turns that win it, for the log and a driver: the
        // turns as letters, the board itself never written.
        let fewest = puzzle.as_ref().and_then(Puzzle::solve).map(|w| {
            w.iter()
                .map(|t| if *t == Turn::Left { 'L' } else { 'R' })
                .collect::<String>()
        });
        tracing::info!(
            puzzle = name.as_deref().unwrap_or("?"),
            fewest = fewest.as_deref().unwrap_or("-"),
            "a lock's board starts"
        );
        world.lock_puzzles.live = Some(Live {
            puzzle,
            phase,
            lock: None,
            taken: false,
            held: false,
            name,
        });
    }
    let Some(live) = world.lock_puzzles.live.as_ref() else {
        return Ok(());
    };
    if live.lock.is_none() {
        let lock = the_lock(vm, world);
        if let Some(l) = &mut world.lock_puzzles.live {
            l.lock = lock;
        }
    }
    // The board's mechanics hold the minions and the enemies while it's up
    // (openspec AS.2880), from when its actor would be there to take: the
    // lock's take of control. Held at the start, the lock's own cutscene
    // end, at its camera pull's close, would clear them again at once.
    if world
        .lock_puzzles
        .live
        .as_ref()
        .is_some_and(|l| l.taken && !l.held)
    {
        let held = board_holds(vm);
        set_state(vm, host, &held, UNDER_DESIGNER_CONTROL)?;
        let lock = host.world.lock_puzzles.live.as_ref().and_then(|l| l.lock);
        let player = board_player(vm, lock);
        host.world.lock_puzzles.shielded = player.and_then(|p| shield(vm, p));
        host.world.lock_puzzles.first_before = host.world.lock_puzzles.shielded.map(|(_, b)| b);
        host.world.lock_puzzles.player_held = host.world.lock_puzzles.shielded.is_some();
        host.world.lock_puzzles.player = match player {
            Some(Value::Entity(h)) => Some(h),
            _ => None,
        };
        host.world.lock_puzzles.holding = held;
        if let Some(l) = &mut host.world.lock_puzzles.live {
            l.held = true;
        }
    }
    // The shield kept up while the board is, whatever the step wrote.
    if let Some((info, _)) = host.world.lock_puzzles.shielded {
        vm.set_field(info, "invulnerable", Value::Int(1));
    }
    // His figure swapped or put back with the board up (AS.1681 keeps the
    // board his): the new minion shielded in the old one's place once his
    // creature description is there. Not held: the board's mechanics hold
    // the players once, at its start, and the new minion's own entry
    // clears a state set on it (the pads are the board's meanwhile).
    if host
        .world
        .lock_puzzles
        .live
        .as_ref()
        .is_some_and(|l| l.held)
    {
        let lock = host.world.lock_puzzles.live.as_ref().and_then(|l| l.lock);
        let now = match board_player(vm, lock) {
            Some(Value::Entity(h)) => Some(h),
            _ => None,
        };
        let lp = &mut host.world.lock_puzzles;
        if now.is_some() && now != lp.player {
            lp.player = now;
            lp.player_held = false;
        }
        if let Some(h) = lp.player.filter(|_| !lp.player_held)
            && description_of(vm, Value::Entity(h)).is_some()
        {
            let first = lp.first_before;
            let old = lp.shielded;
            lp.shielded = shield(vm, Value::Entity(h)).map(|(i, b)| (i, first.unwrap_or(b)));
            // The figure swapped off gets back what the board took of his
            // own creature info: a figure's info is his, not the player's.
            if let Some((info, before)) = old
                && lp.shielded.is_none_or(|(now, _)| now != info)
            {
                vm.set_field(info, "invulnerable", before);
            }
            lp.player_held = true;
        }
    }
    // A board whose player falls (by a path the shield doesn't cover)
    // quits, so the level's defeat runs as anywhere. His figure lifted off
    // is no fall: the board waits for him.
    let gone = host.world.lock_puzzles.live.is_some()
        && host
            .world
            .lock_puzzles
            .player
            .is_some_and(|h| dying(vm, Value::Entity(h)));
    let world = &mut *host.world;
    let Some(live) = &mut world.lock_puzzles.live else {
        return Ok(());
    };
    if gone && matches!(live.phase, Phase::Playing | Phase::Rating(_)) {
        tracing::info!(
            puzzle = live.name.as_deref().unwrap_or("?"),
            "a lock's board's player has gone: quit"
        );
        live.phase = Phase::Quit;
    }
    let end = match &mut live.phase {
        Phase::Playing => None,
        Phase::Rating(0) => Some(WON),
        Phase::Rating(n) => {
            *n -= 1;
            None
        }
        Phase::Quit | Phase::Refused(_) => Some(QUIT),
    };
    // The lock reads the end in its third behaviour, once it has taken
    // control: the end waits for that take, the board kept live until it
    // (a quit or a refused board told earlier left the lock in its camera's
    // pull for good).
    if let Some(end) = end
        && live.taken
    {
        tracing::info!(
            puzzle = live.name.as_deref().unwrap_or("?"),
            turns = live.puzzle.as_ref().map(|p| p.turns),
            "a lock's board ends: {}",
            if end == WON { "won" } else { "quit" }
        );
        let refused = matches!(live.phase, Phase::Refused(_));
        write_end(vm, end);
        world.lock_puzzles.told(end, refused);
        world.lock_puzzles.live = None;
        // Its win and its shutdown let them go (openspec AS.2880).
        let held = std::mem::take(&mut world.lock_puzzles.holding);
        world.lock_puzzles.player = None;
        world.lock_puzzles.player_held = false;
        world.lock_puzzles.first_before = None;
        if let Some((info, before)) = world.lock_puzzles.shielded.take() {
            vm.set_field(info, "invulnerable", before);
        }
        set_state(vm, host, &held, CLEAR_STATE)?;
        if let Some(gs) = running(vm, host.world, GAME_SYSTEMS_SCRIPT) {
            let args: Vec<(&str, Value)> = SHOW_AGAIN
                .iter()
                .map(|(n, v)| (*n, Value::Int(*v)))
                .collect();
            vm.call_for(gs, ADJUST_UI, &args, &[], host)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use guac_motion::stick::Stick;

    use super::*;

    fn pad(x: f32, back: bool) -> Pad {
        Pad {
            stick: Stick::new(x, 0.0),
            actions: [false, false, back, false],
            connected: true,
        }
    }

    fn playing() -> LockPuzzles {
        let b = Board::parse(
            "######\n#   l#\n# w  #\n#    #\n######",
            (6, 5),
            (1, 2),
            None,
            [2, 3, 4],
        )
        .unwrap();
        let mut l = LockPuzzles::default();
        l.play();
        l.live = Some(Live {
            puzzle: Some(Puzzle::new(b)),
            phase: Phase::Playing,
            lock: Some(7),
            taken: true,
            held: false,
            name: None,
        });
        l
    }

    fn turns(l: &LockPuzzles) -> u32 {
        l.live.as_ref().unwrap().puzzle.as_ref().unwrap().turns
    }

    #[test]
    fn a_stick_past_a_quarter_turns_once_a_push() {
        let mut l = playing();
        l.read_pads(&[pad(0.2, false)]);
        assert_eq!(turns(&l), 0, "under a quarter");
        l.read_pads(&[pad(0.9, false)]);
        l.read_pads(&[pad(0.9, false)]);
        assert_eq!(turns(&l), 1, "held is one turn");
        l.read_pads(&[pad(0.0, false)]);
        l.read_pads(&[pad(-0.9, false)]);
        assert_eq!(turns(&l), 2);
        assert_eq!(
            l.live.as_ref().unwrap().puzzle.as_ref().unwrap().rotation,
            3
        );
    }

    #[test]
    fn right_turns_right() {
        let mut l = playing();
        l.read_pads(&[pad(0.9, false)]);
        assert_eq!(
            l.live.as_ref().unwrap().puzzle.as_ref().unwrap().rotation,
            0
        );
    }

    #[test]
    fn the_second_pad_turns_it_too() {
        let mut l = playing();
        l.read_pads(&[pad(0.0, false), pad(-0.9, false)]);
        assert_eq!(turns(&l), 1);
    }

    #[test]
    fn back_quits_on_its_press() {
        let mut l = playing();
        l.read_pads(&[pad(0.0, true)]);
        assert_eq!(l.live.as_ref().unwrap().phase, Phase::Quit);
    }

    #[test]
    fn back_held_from_the_talk_quits_nothing() {
        let mut l = playing();
        l.held = (0, true);
        l.read_pads(&[pad(0.0, true)]);
        assert_eq!(l.live.as_ref().unwrap().phase, Phase::Playing);
    }

    #[test]
    fn the_last_orb_shows_the_rating_then_wins() {
        let mut l = playing();
        l.press(Press::Turn(Turn::Right));
        l.press(Press::Turn(Turn::Right));
        assert_eq!(l.live.as_ref().unwrap().phase, Phase::Rating(RATING_STEPS));
        assert_eq!(l.rating(), Some(Rating::Perfect));
        // A press after the win changes nothing.
        l.press(Press::Back);
        assert_eq!(l.live.as_ref().unwrap().phase, Phase::Rating(RATING_STEPS));
    }

    #[test]
    fn nothing_holds_the_pads_without_a_board() {
        let mut l = LockPuzzles::default();
        assert!(!l.holds());
        l.asked = Some(Value::Null);
        assert!(l.holds());
    }

    #[test]
    fn a_refused_boards_quit_is_said_and_a_players_isnt() {
        let mut l = LockPuzzles::default();
        l.told(QUIT, false);
        assert_eq!(l.notice, 0, "his own back says nothing");
        l.told(QUIT, true);
        assert_eq!(l.notice, NOTICE_STEPS);
        assert_eq!(l.ends, vec![QUIT, QUIT]);
    }

    #[test]
    fn a_screen_pair_reads_as_cells_x_high() {
        assert_eq!(cells_of(Value::Screen(0x0010_0060)), Some((1, 6)));
        assert_eq!(cells_of(Value::Screen(0x0080_00C0)), Some((8, 12)));
        assert_eq!(cells_of(Value::Screen(0xFFF0_FFF0)), Some((-1, -1)));
        assert_eq!(cells_of(Value::Int(3)), None);
    }

    #[test]
    fn the_hubs_lock_203s_control_room_and_209s_four_locks_are_listed() {
        assert_eq!(
            listed("level_hub_2_stage_1").collect::<Vec<_>>(),
            vec!["PuzzleLock"]
        );
        assert_eq!(
            listed("level_203_the_machine").collect::<Vec<_>>(),
            vec!["Lock_Template_control_room"]
        );
        // AS.1982: 209's first lock and its casing; AS.2376: its second
        // area's lock and casing; AS.2661: the vault's fence lock and its
        // casing, and the vault's own lock and casing; the leg treasure's
        // stays off.
        assert_eq!(
            listed("level_209_giantrobot").collect::<Vec<_>>(),
            vec![
                "Lock_Template_2",
                "Lock_Casing01",
                "Lock_Template_4",
                "Lock_Casing02",
                "Lock_Template_6",
                "Lock_Casing03",
                "Lock_Template_7",
                "Lock_Casing04"
            ]
        );
        assert_eq!(listed("level_hub_2_stage_2").count(), 0);
        assert_eq!(listed("level_201").count(), 0);
    }

    #[test]
    fn a_start_is_answered_only_when_it_plays() {
        let mut l = LockPuzzles::default();
        assert!(!l.plays());
        l.play();
        assert!(l.plays());
    }
}
