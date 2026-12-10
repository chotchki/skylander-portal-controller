//! The chests and hat boxes off the way (openspec AU.39), headless with
//! guacamole's host on the TV's listing for each level, the story save
//! answered as the TV answers it. Ignored by default; they read
//! `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_chests -- --ignored --nocapture --test-threads=1`

use guac_motion::seam::Vec3;
use guac_motion::stick::{DEAD_ZONE, Stick};
use guac_script::{Handle, Mode, Value};
use guac_server::saves::SaveValues;
use guacamole::announcements;
use guacamole::level_end::{ObjectiveKind, Status};
use guacamole::script_engine::Pad;
use guacamole::story_save::{self, Session};

mod common;

use common::*;

const CHAPTER_1: &str = "level_213_tutotial";
const LEVEL_214: &str = "level_214_tutotial_2";
const HOST: &str = "01HOSTPROFILE";
const TRIANGLE: [bool; 4] = [false, false, false, true];

fn setup() -> Setup {
    Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
        ..Setup::default()
    }
}

/// A run with its story save answered and a store stand-in writing at once,
/// the rows kept.
struct Story {
    run: Run,
    session: Session,
    rows: Vec<(String, SaveValues)>,
    level: &'static str,
    stops: Vec<String>,
}

impl Story {
    fn on(level: &'static str, session: Session) -> Self {
        Self::on_with(level, session, setup())
    }

    fn on_with(level: &'static str, session: Session, setup: Setup) -> Self {
        let (run, _found) = run_on_level(Mode::Play, level, setup);
        Self {
            run,
            session,
            rows: Vec::new(),
            level,
            stops: Vec::new(),
        }
    }

    /// The level from its start, its hero joined and settled.
    fn joined(level: &'static str, session: Session) -> Self {
        let mut s = Self::on(level, session);
        for _ in 0..2 {
            s.step([false; 4]);
        }
        s.run.join().unwrap_or_else(|h| panic!("{h}"));
        if level == LEVEL_214 {
            let stops = skip_214s_intro(&mut s.run);
            s.stops.extend(stops.iter().map(ToString::to_string));
        }
        for _ in 0..120 {
            s.step([false; 4]);
        }
        s
    }

    fn step(&mut self, actions: [bool; 4]) {
        self.act(Stick::new(0.0, 0.0), actions);
    }

    /// A step with the stick toward `to` across the ground.
    fn toward(&mut self, to: [f32; 2], actions: [bool; 4]) {
        let at = self.run.hero().pivot;
        let heading = (to[0] - at.x).atan2(to[1] - at.z).to_degrees();
        let stick = stick_for(self.run.bench.view, heading);
        self.act(stick, actions);
    }

    /// On the stick to each point in turn, within 1 m, at most 600 steps a
    /// point.
    fn walk(&mut self, points: &[[f32; 2]]) {
        for &to in points {
            for _ in 0..600 {
                let at = self.run.hero().pivot;
                if (to[0] - at.x).hypot(to[1] - at.z) <= 1.0 {
                    break;
                }
                self.toward(to, [false; 4]);
            }
            let at = self.run.hero().pivot;
            assert!(
                (to[0] - at.x).hypot(to[1] - at.z) <= 1.0,
                "walking to {to:?}: stopped at {at}"
            );
        }
    }

    fn act(&mut self, stick: Stick, actions: [bool; 4]) {
        self.run.bench.pads[0] = Pad {
            stick,
            actions,
            connected: true,
        };
        let stops = self.run.step_play().unwrap();
        self.stops.extend(stops.iter().map(ToString::to_string));
        let (run, session) = (&mut self.run, &mut self.session);
        {
            let mut spawn = guacamole::scripts::headless_spawner(1 << 50);
            let mut engine = guacamole::script_engine::NoEngine;
            let mut host = guacamole::scripts::WorldHost {
                world: &mut run.world,
                engine: &mut engine,
                generator: &mut run.generator,
                spawn: &mut spawn,
            };
            story_save::serve(&mut run.vm, &mut host, session, self.level)
                .unwrap_or_else(|h| panic!("{h}"));
        }
        if let Some((_, layout, values)) = session.take_write() {
            self.rows.push((layout, values));
            session.written(&mut run.world.save, Ok(()));
        }
    }

    fn behaviour(&self, h: Handle) -> Option<String> {
        self.run
            .vm
            .placement_of(h)
            .and_then(|id| self.run.vm.behaviour(id))
            .map(str::to_owned)
    }

    fn local(&self, h: Handle, name: &str) -> Option<Value> {
        let id = self.run.vm.placement_of(h)?;
        self.run.vm.local(id, name).map(|v| self.run.vm.value(v))
    }

    /// The level's saved flags as `Save - Get/Adjust Level Saved Flags`
    /// reads them.
    fn flags(&mut self) -> Vec<(&'static str, i32)> {
        const F: [&str; 5] = ["completed", "chest 1", "chest 2", "chest 3", "chest 4"];
        self.run.with_host(|vm, host| {
            let args: Vec<(&str, Value)> = F.iter().map(|f| (*f, Value::Int(-1))).collect();
            let (_, back) = vm
                .call_with(None, "Save - Get/Adjust Level Saved Flags", &args, &F, host)
                .unwrap();
            F.into_iter()
                .zip(back)
                .map(|(f, v)| {
                    let v = v.map(|v| vm.value(v)).and_then(|v| v.as_i32());
                    (f, v.unwrap_or(-2))
                })
                .collect()
        })
    }

    /// The level's two dares as the same macro reads them.
    fn dare_flags(&mut self) -> Vec<(&'static str, i32)> {
        const F: [&str; 2] = ["achieved target time", "achieved no lives lost"];
        self.run.with_host(|vm, host| {
            let mut args = vec![("completed", Value::Int(-1))];
            args.extend(F.iter().map(|f| (*f, Value::Int(-1))));
            let (_, back) = vm
                .call_with(None, "Save - Get/Adjust Level Saved Flags", &args, &F, host)
                .unwrap();
            F.into_iter()
                .zip(back)
                .map(|(f, v)| {
                    let v = v.map(|v| vm.value(v)).and_then(|v| v.as_i32());
                    (f, v.unwrap_or(-2))
                })
                .collect()
        })
    }

    fn gold(&self) -> u32 {
        self.run.figure_values().map_or(0, |v| v.gold)
    }
}

/// The chest's own behaviours, by name.
const WAITING: &str = "wait for player to collect me";
const AT_THE_APEX: &str = "chest bouncing at apex waiting for player to open me or go out of range";
const PAYING: &str = "shoot treasure at player";

/// △ mashed for a step: down two steps in eight, as a thumb manages, each
/// press inside the gesture's 0.25 s of the last.
fn mash(step: u32) -> [bool; 4] {
    if step % 8 < 2 { TRIANGLE } else { [false; 4] }
}

/// The hero by `chest`, then △ mashed until it leaves the apex: the steps
/// the mashing took.
fn open(s: &mut Story, chest: Handle, at: Vec3) -> u32 {
    s.run.put(at + Vec3::new(2.0, 1.0, 0.0), 0.0);
    let start = s.run.steps;
    while s.behaviour(chest).as_deref() != Some(AT_THE_APEX) {
        assert!(s.run.steps < start + 240, "{:?}", s.behaviour(chest));
        s.step([false; 4]);
    }
    let start = s.run.steps;
    while s.behaviour(chest).as_deref() == Some(AT_THE_APEX) {
        assert!(s.run.steps < start + 600, "never opened");
        let k = s.run.steps - start;
        s.step(mash(k));
    }
    s.run.steps - start
}

/// The chest's treasure in play, each with what it's worth: `lootinplay`'s
/// entries `Loot - Init Loot` made from a chest.
fn treasure(s: &Story) -> Vec<(Handle, Vec3, i32)> {
    let vm = &s.run.vm;
    let ui = guacamole::scripts::running(vm, &s.run.world, "/UI.ai").unwrap();
    let set = vm.local(ui, "lootinplay").map(|v| vm.value(v)).unwrap();
    vm.set(set)
        .map(<[Value]>::to_vec)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| {
            let e = vm.value(e);
            let field = |n: &str| vm.field(e, n).map(|v| vm.value(v));
            let Value::Entity(h) = field("lootactor")? else {
                return None;
            };
            (field("from chest")?.as_i32()? > 0).then(|| {
                let at = s.run.world.actor(h).unwrap().position;
                (h, at, field("monetaryvalue").unwrap().as_i32().unwrap())
            })
        })
        .collect()
}

/// openspec AU.39: chapter 1's first chest. It waits out of reach; a hero
/// in reach sees it rise and hang there with the mash prompt up, a lone tap
/// not opening it; mashing opens it in the script's 3 s, it flings out its
/// treasure, and takes itself off; walked up, the treasure pays his figure;
/// its flag reads set. A restart (the session's words carried, as the TV's
/// Restart chapter carries them) and a later session (the row the quit's
/// save wrote) both find it gone, the level's other chests standing.
#[test]
#[ignore = "reads the Giants dump"]
fn a_chest_opens_pays_and_stays_opened() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut s = Story::joined(CHAPTER_1, Session::new(Some(HOST.into())));
    let (chest, at) = s.run.placed("Chest(1)");
    assert_eq!(s.behaviour(chest).as_deref(), Some(WAITING));
    s.run.put(at + Vec3::new(7.0, 1.0, 0.0), 0.0);
    for _ in 0..60 {
        s.step([false; 4]);
    }
    assert_eq!(s.behaviour(chest).as_deref(), Some(WAITING), "out of reach");
    assert!(announcements::gesture_prompts(&s.run.vm, &s.run.world).is_empty());
    let flags = s.flags();
    assert!(flags.iter().all(|f| f.1 == 0), "{flags:?}");

    // Risen, the prompt up, one tap doing nothing.
    s.run.put(at + Vec3::new(2.0, 1.0, 0.0), 0.0);
    let start = s.run.steps;
    while s.behaviour(chest).as_deref() != Some(AT_THE_APEX) {
        assert!(s.run.steps < start + 240, "{:?}", s.behaviour(chest));
        s.step([false; 4]);
    }
    for _ in 0..30 {
        s.step([false; 4]);
    }
    let prompts = announcements::gesture_prompts(&s.run.vm, &s.run.world);
    assert_eq!(prompts.len(), 1, "{prompts:?}");
    assert!(prompts[0].text.is_some(), "the prompt's words don't read");
    s.step(TRIANGLE);
    for _ in 0..240 {
        s.step([false; 4]);
    }
    assert_eq!(
        s.behaviour(chest).as_deref(),
        Some(AT_THE_APEX),
        "a lone tap"
    );

    let at_open = s.gold();
    let took = open(&mut s, chest, at);
    println!("opened after {took} steps of mashing");
    assert!((170..=200).contains(&took), "{took}");
    assert_eq!(s.behaviour(chest).as_deref(), Some(PAYING));
    assert_eq!(s.local(chest, "coin amount"), Some(Value::Int(63)));
    // Every piece it throws, with its worth, as each comes into play: one
    // thrown past the ledge's rim is out of play while it comes back, so
    // what's in play at any one step can miss it (the au-idle-hats review:
    // two worth 10 were out as the chest went).
    let mut thrown: std::collections::BTreeMap<Handle, i32> = Default::default();
    let start = s.run.steps;
    while !s.run.world.removed(chest) {
        assert!(s.run.steps < start + 900, "{:?}", s.behaviour(chest));
        s.step([false; 4]);
        thrown.extend(treasure(&s).into_iter().map(|p| (p.0, p.2)));
    }
    println!("off {} steps on", s.run.steps - start);
    let before = s.gold();
    let pieces = treasure(&s);
    let worth: i32 = pieces.iter().map(|p| p.2).sum();
    println!(
        "{} pieces worth {worth} in play, gold {before}",
        pieces.len()
    );
    assert!(pieces.len() >= 3, "{pieces:?}");
    // Each piece in play walked up: the hero set down on it and held there
    // until it's his.
    for _ in 0..40 {
        let Some((_, at, _)) = treasure(&s).first().copied() else {
            break;
        };
        s.run.put(at, 0.0);
        for _ in 0..90 {
            s.step([false; 4]);
            thrown.extend(treasure(&s).into_iter().map(|p| (p.0, p.2)));
        }
    }
    assert!(treasure(&s).is_empty());
    let gold = s.gold();
    let all: i32 = thrown.values().sum();
    println!(
        "the chest paid {gold}: {} pieces worth {all} thrown",
        thrown.len()
    );
    assert_eq!(gold as i32, at_open as i32 + all);
    // Its count runs a piece's worth and one more a piece until it passes
    // the level's value, and every piece of it is walked up: one thrown past
    // the ledge's rim comes back (`already corrected trajectory`).
    let thrown = s.local(chest, "loot counter").and_then(|v| v.as_i32());
    let thrown = thrown.expect("the pieces thrown");
    println!("{thrown} pieces thrown");
    assert!(gold as i32 + thrown >= 63, "{gold} of {thrown} pieces");
    let flags = s.flags();
    println!("flags {flags:?}");
    assert_eq!(flags[1], ("chest 1", 1));
    assert!(flags[2..].iter().all(|f| f.1 == 0), "{flags:?}");
    assert!(s.stops.is_empty(), "{:#?}", s.stops);

    // Restart chapter: the session's words carried into a new run.
    let mut session = s.session.clone();
    let mut again = Story::joined(CHAPTER_1, session.clone());
    assert_eq!(again.session.report.start.as_deref(), Some("carried"));
    let (chest, _) = again.run.placed("Chest(1)");
    assert!(again.run.world.removed(chest), "open again on a restart");
    let (other, at) = again.run.placed("Chest(2)");
    again.run.put(at + Vec3::new(0.0, 1.0, -7.0), 0.0);
    again.step([false; 4]);
    again.step([false; 4]);
    assert_eq!(again.behaviour(other).as_deref(), Some(WAITING));

    // A later session: the quit's save read back from the store's row.
    {
        let run = &mut s.run;
        let mut spawn = guacamole::scripts::headless_spawner(1 << 50);
        let mut engine = guacamole::script_engine::NoEngine;
        let mut host = guacamole::scripts::WorldHost {
            world: &mut run.world,
            engine: &mut engine,
            generator: &mut run.generator,
            spawn: &mut spawn,
        };
        assert!(story_save::quit_save_run(
            &mut run.vm,
            &mut host,
            &mut session
        ));
    }
    let (_, layout, saved) = session.take_write().expect("the quit's save");
    let mut later = Session::new(Some(HOST.into()));
    later.stored = Some((layout, saved));
    let again = Story::joined(CHAPTER_1, later);
    assert_eq!(again.session.report.start.as_deref(), Some("stored"));
    let (chest, _) = again.run.placed("Chest(1)");
    assert!(again.run.world.removed(chest), "open again a session on");
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// The story levels past chapter 1 and 214, each holding chests and hat
/// boxes, but for level 212, which has no start the headless run can read.
const LEVELS: [&str; 13] = [
    "level_200",
    "level_201",
    "level_202_arkeyancopter",
    "level_203_the_machine",
    "level_204_choices",
    "level_205_piratecards",
    "level_206",
    "level_207_arkus_adventure",
    "level_208_ice",
    "level_209_giantrobot",
    "level_210_thevillage",
    "level_211_final_level",
    "level_215_enter_arkus",
];

/// The level's first ranged placement running `script`, by name and where
/// it stands.
fn first_ranged(s: &Story, script: &str) -> Option<(Handle, Vec3, String)> {
    let mut found: Vec<_> = s
        .run
        .files
        .placed
        .iter()
        .filter(|p| p.obj.unit == LEVEL && p.activity_state == 4 && p.range > 0.0)
        .filter(|p| p.script.as_deref().is_some_and(|x| x.ends_with(script)))
        .collect();
    found.sort_by_key(|p| p.name.clone());
    let p = found.first()?;
    Some((
        s.run.handles[&p.obj],
        Vec3::from_array(p.position),
        p.name.clone(),
    ))
}

/// Where to set a hero down beside a placement at `at`: the first of eight
/// bearings 2 m off that drops him at its height. A chest on a ledge's rim
/// has ground on one side only (level 209's first hangs him over nothing
/// from the east, 6.5 ft over its ground, out of its 5 ft), and level 210's
/// hat box has a prop to its north he'd stand on.
fn beside(s: &mut Story, at: Vec3) -> Vec3 {
    let spots = (0..8)
        .map(|k| (k as f32 * 45.0).to_radians())
        .map(|a| at + Vec3::new(a.sin() * 2.0, 1.0, a.cos() * 2.0));
    for spot in spots {
        s.run.put(spot, 0.0);
        if (s.run.hero().pivot.y - at.y).abs() < 1.5 {
            return spot;
        }
    }
    at + Vec3::new(2.0, 1.0, 0.0)
}

/// Steps until the level's intro is over: it takes the hero where its own
/// scene ends (level 201's landing), whatever set him down before it. One
/// that hands him into a turret (level 209's war machine, openspec AS.1802)
/// is over once that turret sets him down: its calibration taken on the
/// left stick, its ride fought as a kid rides it, and the first area's
/// arrival played (openspec AS.1842, AS.1803).
fn past_the_intro(s: &mut Story) {
    let cutscene = s.run.vm.program().global_named("Cutscene State").unwrap();
    for _ in 0..3600 {
        let v = s.run.vm.global_peek(cutscene).map(|v| s.run.vm.value(v));
        if v.and_then(|v| v.as_i32()) == Some(0) {
            break;
        }
        s.step([false; 4]);
    }
    for _ in 0..60 {
        s.step([false; 4]);
    }
    let mut rode = false;
    for k in 0..12_000u32 {
        let Some(v) = guacamole::turret::view(&s.run.vm, &s.run.world) else {
            break;
        };
        rode = true;
        // Calibrated by the left stick, then fire held and a punch every
        // 1.5 s, as a kid rides it: since AS.1842 the ledges' turrets take
        // an idle machine back to its start.
        let (stick, actions) = match (v.calibration, v.pointer) {
            (Some(at), Some(p)) => (
                Stick::new(
                    ((at[0] - p[0]) / 40.0).clamp(-1.0, 1.0),
                    (-(at[1] - p[1]) / 40.0).clamp(-1.0, 1.0),
                ),
                [false; 4],
            ),
            _ => (Stick::new(0.0, 0.0), [true, k % 90 == 45, false, false]),
        };
        s.act(stick, actions);
    }
    if !rode {
        return;
    }
    // The arrival the first area's controller plays as the ride sets him
    // down (openspec AS.1803), waited out: after its scene the controller
    // moves a player more than 10 ft off his landing spot back onto it,
    // then settles to wait on the area's lock.
    let area = s.run.placed("AreaSetup_1_First").0;
    for _ in 0..3600 {
        if s.behaviour(area).as_deref() == Some("wait") {
            break;
        }
        s.step([false; 4]);
    }
}

/// Mashes by `h` until it's gone or `steps` have run: the steps it took.
fn mash_off(s: &mut Story, h: Handle, at: Vec3, steps: u32) -> Option<u32> {
    let by = beside(s, at);
    s.run.put(by, 0.0);
    let start = s.run.steps;
    while !s.run.world.removed(h) {
        let k = s.run.steps - start;
        if k > steps {
            return None;
        }
        s.step(mash(k));
    }
    Some(s.run.steps - start)
}

/// openspec AU.39: every story level's chests and hat boxes on the TV's
/// listing. Each level's first of each, a hero set down by it and △ mashed
/// through: nothing stops, on what the level's own start leaves running. A
/// chest's value is its level's (`Loot - Set Treasure Chest Value`), listed.
#[test]
#[ignore = "reads the Giants dump"]
fn every_levels_chest_and_hat_box_run_clean() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let (mut bad, mut unopened) = (Vec::new(), Vec::new());
    for level in [CHAPTER_1, LEVEL_214].into_iter().chain(LEVELS) {
        let t = std::time::Instant::now();
        let mut s = Story::joined(level, Session::new(Some(HOST.into())));
        past_the_intro(&mut s);
        let chest = first_ranged(&s, "/Chest.ai");
        let (mut opened, mut value, mut taken) = (None, None, None);
        if let Some((h, at, _)) = &chest {
            let by = beside(&mut s, *at);
            s.run.put(by, 0.0);
            for _ in 0..4 {
                s.step([false; 4]);
            }
            opened = mash_off(&mut s, *h, *at, 1500);
            value = s.local(*h, "coin amount");
        }
        let hat = first_ranged(&s, "/Hat_Pickup.ai");
        if let Some((h, at, _)) = &hat {
            taken = mash_off(&mut s, *h, *at, 2400);
        }
        println!(
            "{level}: chest {:?} off after {opened:?} steps, worth {value:?}; hat box {:?} off after {taken:?}; stops {}, {:.1} s",
            chest.as_ref().map(|c| &c.2),
            hat.as_ref().map(|c| &c.2),
            s.stops.len(),
            t.elapsed().as_secs_f64(),
        );
        if !s.stops.is_empty() {
            bad.push((level, s.stops.clone()));
        }
        if opened.is_none() {
            unopened.push(level);
        }
        assert!(taken.is_some(), "{level}: its hat box stayed");
    }
    assert!(bad.is_empty(), "{bad:#?}");
    assert!(unopened.is_empty(), "{unopened:?}");
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

const HAT_BOX: &str = "HatBox_Pickup(1)_wind_Area";

/// The stick along `heading`, past the dead zone per axis, against a view
/// looking along `view`.
fn stick_for(view: f32, heading: f32) -> Stick {
    let d = (heading - view).to_radians();
    let raw = |a: f32| {
        if a.abs() < 1e-4 {
            0.0
        } else {
            a.signum() * (DEAD_ZONE + (1.0 - DEAD_ZONE) * a.abs())
        }
    };
    Stick::new(raw(-d.sin()), raw(d.cos()))
}

/// openspec AS.152: chapter 1's air ground, under `Chest(2)` and the first
/// hat box, is walked on. Its material byte reads surface 42, an elemental
/// surface, not one of the 50 and over a walk stops at, and the hero on it
/// is Eruptor, no air hero: on any element's ground every hero walks.
#[test]
#[ignore = "reads the Giants dump"]
fn a_hero_walks_chapter_1s_elemental_ground_to_its_chest() {
    let mut s = Story::joined(CHAPTER_1, Session::new(Some(HOST.into())));
    let (chest, at) = s.run.placed("Chest(2)");
    let from = at + Vec3::new(0.0, 1.0, -7.0);
    s.run.put(from, 0.0);
    for _ in 0..10 {
        s.step([false; 4]);
    }
    let start = s.run.hero().pivot;
    let view = s.run.bench.view;
    for _ in 0..120 {
        s.run.bench.pads[0] = Pad {
            stick: stick_for(view, 0.0),
            actions: [false; 4],
            connected: true,
        };
        let stops = s.run.step_play().unwrap();
        s.stops.extend(stops.iter().map(ToString::to_string));
        if s.behaviour(chest).as_deref() != Some(WAITING) {
            break;
        }
    }
    let walked = (s.run.hero().pivot - start).length();
    println!("walked {walked} m to {:?}", s.behaviour(chest));
    assert!(walked > 1.0, "he turned and stood");
    assert_ne!(s.behaviour(chest).as_deref(), Some(WAITING), "out of reach");
    assert!(s.stops.is_empty(), "{:#?}", s.stops);
}

/// openspec AU.39: chapter 1's first hat box. Mashed open, its hat is taken:
/// the box runs to its end with nothing to press (its report's continue and
/// the wear question answered, stand-in ledger `hats`), the hero freed, the
/// hat collected in the save's memory; on a restart and a session on the box
/// is gone, and the hat worn by no one.
#[test]
#[ignore = "reads the Giants dump"]
fn a_hat_box_gives_its_hat_and_stays_taken() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut s = Story::joined(CHAPTER_1, Session::new(Some(HOST.into())));
    let (hat, at) = s.run.placed(HAT_BOX);
    let id = s.run.world.actor(hat).unwrap().id;
    println!("hat box {id}");
    s.run.put(at + Vec3::new(2.0, 1.0, 0.0), 0.0);
    let start = s.run.steps;
    while s.behaviour(hat).as_deref() != Some("shaking") {
        assert!(s.run.steps < start + 240, "{:?}", s.behaviour(hat));
        s.step([false; 4]);
    }
    for _ in 0..30 {
        s.step([false; 4]);
    }
    assert_eq!(
        announcements::gesture_prompts(&s.run.vm, &s.run.world).len(),
        1
    );
    let start = s.run.steps;
    let mut named = false;
    while !s.run.world.removed(hat) {
        assert!(s.run.steps < start + 1800, "{:?}", s.behaviour(hat));
        let k = s.run.steps - start;
        s.step(mash(k));
        let lines = announcements::hat_reports(&s.run.vm, &s.run.world);
        named |= lines.iter().any(|l| l.text.is_some());
    }
    println!("taken and off {} steps on", s.run.steps - start);
    assert!(named, "its name never read");
    assert!(s.stops.is_empty(), "{:#?}", s.stops);
    // Its hat is nothing the TV draws, never the hero (openspec AS.158): the
    // box's `Remove` of it took him off, the stick dead for good.
    let minion = s.run.minion.expect("the hero left the portal");
    assert!(!s.run.vm.removed(minion), "the box took the hero off");
    assert!(s.run.health().is_some(), "the hero's health gone");
    let from = s.run.hero().pivot;
    for _ in 0..120 {
        s.run.bench.pads[0] = Pad {
            stick: stick_for(s.run.bench.view, 0.0),
            actions: [false; 4],
            connected: true,
        };
        let stops = s.run.step_play().unwrap();
        s.stops.extend(stops.iter().map(ToString::to_string));
    }
    let walked = (s.run.hero().pivot - from).length();
    println!("the stick walks him {walked:.2} after the box");
    assert!(walked > 1.0, "the stick dead after the box: {walked}");
    let collected = |s: &mut Story, id: i32| {
        s.run.with_host(|vm, host| {
            let (_, back) = vm
                .call_with(
                    None,
                    "Save - Collection Get/Set - Hat Collectable",
                    &[("hat id", Value::Int(id)), ("collected", Value::Int(-1))],
                    &["collected"],
                    host,
                )
                .unwrap();
            back[0].map(|v| vm.value(v)).and_then(|v| v.as_i32())
        })
    };
    assert_eq!(collected(&mut s, id), Some(1));
    let cutscene = s.run.vm.program().global_named("Cutscene State").unwrap();
    let held = s.run.vm.global_peek(cutscene).map(|v| s.run.vm.value(v));
    assert_eq!(held.and_then(|v| v.as_i32()), Some(0), "the hero left held");

    let mut again = Story::joined(CHAPTER_1, s.session.clone());
    assert_eq!(again.session.report.start.as_deref(), Some("carried"));
    for _ in 0..30 {
        again.step([false; 4]);
    }
    let (hat, at) = again.run.placed(HAT_BOX);
    again.run.put(at + Vec3::new(2.0, 1.0, 0.0), 0.0);
    for _ in 0..30 {
        again.step([false; 4]);
    }
    assert!(again.run.world.removed(hat), "a box again on a restart");

    // A session on: the quit's save read back from the store's row, the hat
    // still in the collection for AK.
    let mut session = s.session.clone();
    {
        let run = &mut s.run;
        let mut spawn = guacamole::scripts::headless_spawner(1 << 50);
        let mut engine = guacamole::script_engine::NoEngine;
        let mut host = guacamole::scripts::WorldHost {
            world: &mut run.world,
            engine: &mut engine,
            generator: &mut run.generator,
            spawn: &mut spawn,
        };
        assert!(story_save::quit_save_run(
            &mut run.vm,
            &mut host,
            &mut session
        ));
    }
    let (_, layout, saved) = session.take_write().expect("the quit's save");
    let mut later = Session::new(Some(HOST.into()));
    later.stored = Some((layout, saved));
    let mut again = Story::joined(CHAPTER_1, later);
    assert_eq!(again.session.report.start.as_deref(), Some("stored"));
    assert_eq!(collected(&mut again, id), Some(1), "lost a session on");
    let (hat, at) = again.run.placed(HAT_BOX);
    again.run.put(at + Vec3::new(2.0, 1.0, 0.0), 0.0);
    for _ in 0..30 {
        again.step([false; 4]);
    }
    assert!(again.run.world.removed(hat), "a box again a session on");

    // The level's hats objective counts the one taken of its three.
    let (_, r) = clear(again.session.clone(), false);
    let counts: Vec<_> = r
        .objectives
        .iter()
        .filter(|o| o.category == 2)
        .map(|o| (o.kind, o.status, o.count, o.total))
        .collect();
    println!("the collection: {counts:?}");
    assert!(
        counts
            .iter()
            .any(|c| c.0 == ObjectiveKind::Count && c.2 == 1.0 && c.3 == 3.0),
        "{counts:?}"
    );
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// The outro's player waypoint, facing `Temp_Level_Ender`: the dev entry's
/// end anchor.
const END: ([f32; 3], f32) = ([-10.282436, -153.01357, 318.01202], 17.6);

/// Chapter 1 cleared from a joined run on `session`, its clock taken past
/// any target when `late`: the objectives screen's results, and the run at
/// its completion screen.
fn clear(session: Session, late: bool) -> (Story, guacamole::level_end::LevelResults) {
    let mut s = Story::joined(CHAPTER_1, session);
    s.run.world.sequence.shows_completion = true;
    if late {
        let g = s
            .run
            .vm
            .program()
            .global_named("level control data")
            .unwrap();
        let data = s.run.vm.global_peek(g).unwrap();
        let stats = s.run.vm.field(data, "level stat tracking").unwrap();
        assert!(
            s.run
                .vm
                .set_field(stats, "playtime", Value::Float(36_000.0))
        );
    }
    s.run.put(Vec3::from_array(END.0), END.1);
    let (ender, _) = s.run.placed("Temp_Level_Ender");
    assert!(s.run.world.wake(ender));
    let start = s.run.steps;
    while s.run.world.sequence.completion.is_none() {
        assert!(s.run.steps < start + 2400, "no completion screen");
        s.step([false; 4]);
    }
    let shown = s.run.world.sequence.completion.clone().unwrap();
    let results = shown.results.expect("the objectives screen's results");
    (s, results)
}

/// The dares among `r`'s objectives: the time dare and the check beside it
/// in the dares' tab, no lives lost, each with its status.
fn dares(r: &guacamole::level_end::LevelResults) -> Vec<(ObjectiveKind, Status)> {
    r.objectives
        .iter()
        .filter(|o| o.category == 1)
        .map(|o| (o.kind, o.status))
        .collect()
}

/// openspec AS.139: a dare met is saved met. Chapter 1 cleared in time and
/// with no life lost reads both newly done, the flags hold them, and the
/// next clear, on the words the first left, reads them done from before. A
/// dare missed stays open and its flag unset, the other beside it met.
#[test]
#[ignore = "reads the Giants dump"]
fn a_dare_met_is_saved_met_and_reads_done_on_the_next_clear() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let (mut s, r) = clear(Session::new(Some(HOST.into())), false);
    println!("the first clear: {:?}, stars {:?}", dares(&r), r.stars);
    let met = dares(&r);
    assert!(met.iter().any(|d| d.0 == ObjectiveKind::Time), "{met:?}");
    let time =
        |d: &[(ObjectiveKind, Status)]| d.iter().find(|x| x.0 == ObjectiveKind::Time).map(|x| x.1);
    assert_eq!(time(&met), Some(Status::NewlyDone));
    let flags = s.dare_flags();
    println!("its flags {flags:?}");
    assert_eq!(
        flags,
        [("achieved target time", 1), ("achieved no lives lost", 1)]
    );
    assert!(s.stops.is_empty(), "{:#?}", s.stops);

    let (again, r) = clear(s.session.clone(), false);
    assert_eq!(again.session.report.start.as_deref(), Some("carried"));
    println!("the next clear: {:?}, stars {:?}", dares(&r), r.stars);
    assert_eq!(time(&dares(&r)), Some(Status::Done));

    let (mut s, r) = clear(Session::new(Some(HOST.into())), true);
    println!("a late clear: {:?}, stars {:?}", dares(&r), r.stars);
    assert_eq!(time(&dares(&r)), Some(Status::Open));
    assert_eq!(
        s.dare_flags(),
        [("achieved target time", 0), ("achieved no lives lost", 1)]
    );
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// openspec AS.151: chapter 1's Eagle Paint. Walked up to, it takes itself
/// into the collection, spins up through its scene, pays its definition's
/// 100 gold past its report and goes; collected, it's gone at the next
/// start, on the words carried and a session on.
#[test]
#[ignore = "reads the Giants dump"]
fn a_legendary_treasure_pays_out_and_stays_collected() {
    const TREASURE: &str = "Legendary_Treasure_Eagle_Paint(2)";
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut s = Story::joined(CHAPTER_1, Session::new(Some(HOST.into())));
    let (treasure, at) = s.run.placed(TREASURE);
    assert!(!s.run.world.removed(treasure));
    s.run.put(at + Vec3::new(0.0, 1.0, -7.0), 0.0);
    let (start, gold) = (s.run.steps, s.gold());
    let mut named = false;
    let mut rested = 0;
    while !s.run.world.removed(treasure) {
        assert!(s.run.steps < start + 900, "{:?}", s.behaviour(treasure));
        let view = s.run.bench.view;
        let near = s.run.hero().pivot.distance(at) < 3.0;
        s.run.bench.pads[0] = Pad {
            stick: match near {
                true => Stick::new(0.0, 0.0),
                false => stick_for(view, 0.0),
            },
            actions: [false; 4],
            connected: true,
        };
        let stops = s.run.step_play().unwrap();
        s.stops.extend(stops.iter().map(ToString::to_string));
        let lines = announcements::hat_reports(&s.run.vm, &s.run.world);
        named |= lines.iter().any(|l| l.text.is_some());
        rested += usize::from(s.run.world.resting_count() > 0);
    }
    println!(
        "collected {} steps on, {} gold",
        s.run.steps - start,
        s.gold() - gold
    );
    assert_eq!(s.gold() - gold, 100, "its definition's gold");
    assert!(named, "its name never read");
    assert!(s.stops.is_empty(), "{:#?}", s.stops);
    let cutscene = s.run.vm.program().global_named("Cutscene State").unwrap();
    for _ in 0..120 {
        s.step([false; 4]);
        rested += usize::from(s.run.world.resting_count() > 0);
    }
    let held = s.run.vm.global_peek(cutscene).map(|v| s.run.vm.value(v));
    assert_eq!(held.and_then(|v| v.as_i32()), Some(0), "the hero left held");
    // Its report pauses the game at 0 and the level rests under it (openspec
    // AS.205); once it's gone nothing rests and the stick walks him again.
    for _ in 0..600 {
        if s.run.world.resting_count() == 0 {
            break;
        }
        rested += 1;
        s.step([false; 4]);
    }
    let vm_resting = (0u32..)
        .map_while(|id| s.run.vm.handle_of(id).map(|_| id))
        .filter(|&id| s.run.vm.resting(id))
        .count();
    println!("the report rested the level {rested} steps");
    assert!(rested > 0, "its report's pause let nothing rest");
    assert_eq!(
        (s.run.world.resting_count(), vm_resting),
        (0, 0),
        "the rest outlived the report"
    );
    let from = s.run.hero().pivot;
    for _ in 0..60 {
        let view = s.run.bench.view;
        s.act(stick_for(view, 180.0), [false; 4]);
    }
    let walked = s.run.hero().pivot.distance(from);
    assert!(
        walked > 1.0,
        "the stick walked him {walked} m after the report"
    );

    let mut again = Story::joined(CHAPTER_1, s.session.clone());
    assert_eq!(again.session.report.start.as_deref(), Some("carried"));
    let (treasure, _) = again.run.placed(TREASURE);
    again.run.put(at + Vec3::new(0.0, 1.0, -7.0), 0.0);
    for _ in 0..30 {
        again.step([false; 4]);
    }
    assert!(again.run.world.removed(treasure), "back on a restart");

    let mut session = s.session.clone();
    {
        let run = &mut s.run;
        let mut spawn = guacamole::scripts::headless_spawner(1 << 50);
        let mut engine = guacamole::script_engine::NoEngine;
        let mut host = guacamole::scripts::WorldHost {
            world: &mut run.world,
            engine: &mut engine,
            generator: &mut run.generator,
            spawn: &mut spawn,
        };
        assert!(story_save::quit_save_run(
            &mut run.vm,
            &mut host,
            &mut session
        ));
    }
    let (_, layout, saved) = session.take_write().expect("the quit's save");
    let mut later = Session::new(Some(HOST.into()));
    later.stored = Some((layout, saved));
    let mut again = Story::joined(CHAPTER_1, later);
    assert_eq!(again.session.report.start.as_deref(), Some("stored"));
    let (treasure, _) = again.run.placed(TREASURE);
    again.run.put(at + Vec3::new(0.0, 1.0, -7.0), 0.0);
    for _ in 0..30 {
        again.step([false; 4]);
    }
    assert!(again.run.world.removed(treasure), "back a session on");
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// The best of four headings the stick walks the hero, a good second of each.
fn stick_reach(s: &mut Story) -> f32 {
    let from = s.run.hero().pivot;
    let mut best = 0.0f32;
    for heading in [0.0f32, 90.0, 180.0, 270.0] {
        for _ in 0..40 {
            s.run.bench.pads[0] = Pad {
                stick: stick_for(s.run.bench.view, heading),
                actions: [false; 4],
                connected: true,
            };
            let stops = s.run.step_play().unwrap();
            s.stops.extend(stops.iter().map(ToString::to_string));
        }
        best = best.max(s.run.hero().pivot.distance(from));
    }
    best
}

/// The hero on his feet: on the portal, his health read and the scene off
/// him.
fn left_free(s: &mut Story, what: &str) {
    let minion = s.run.minion.expect("the hero left the portal");
    assert!(!s.run.vm.removed(minion), "{what}: the hero's off");
    assert!(s.run.health().is_some(), "{what}: his health gone");
    let cutscene = s.run.vm.program().global_named("Cutscene State").unwrap();
    for _ in 0..600 {
        let held = s.run.vm.global_peek(cutscene).map(|v| s.run.vm.value(v));
        if held.and_then(|v| v.as_i32()) == Some(0) {
            break;
        }
        s.step([false; 4]);
    }
    let held = s.run.vm.global_peek(cutscene).map(|v| s.run.vm.value(v));
    assert_eq!(held.and_then(|v| v.as_i32()), Some(0), "{what}: held");
    let reach = stick_reach(s);
    assert!(reach > 0.5, "{what}: a dead stick, {reach}");
}

/// AS.158's review: a box's stale scratch reached past the first box. Every
/// box on chapter 1 and 214 in one run, the hero swapped between them, each
/// leaves the hero walking: the outfit registered once a run holds for a
/// second box and a second hero. A swap's next hero is a new `Minions` entry
/// on the same run.
#[test]
#[ignore = "reads the Giants dump"]
fn every_box_in_a_run_leaves_each_hero_walking() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    for level in [CHAPTER_1, LEVEL_214] {
        let mut s = Story::joined(level, Session::new(Some(HOST.into())));
        past_the_intro(&mut s);
        let boxes: Vec<(Handle, Vec3, String)> = s
            .run
            .files
            .placed
            .iter()
            .filter(|p| p.obj.unit == LEVEL && p.activity_state == 4)
            .filter(|p| {
                p.script
                    .as_deref()
                    .is_some_and(|x| x.ends_with("/Hat_Pickup.ai"))
            })
            .map(|p| {
                (
                    s.run.handles[&p.obj],
                    Vec3::from_array(p.position),
                    p.name.clone(),
                )
            })
            .collect();
        assert!(!boxes.is_empty(), "{level}");
        for (k, (h, at, name)) in boxes.iter().enumerate() {
            if k % 2 == 1 {
                s.run.deactivate().unwrap();
                for _ in 0..30 {
                    s.step([false; 4]);
                }
                s.run.join().unwrap();
                for _ in 0..120 {
                    s.step([false; 4]);
                }
            }
            let took = mash_off(&mut s, *h, *at, 2400);
            println!("{level} {name}: off after {took:?} steps");
            assert!(took.is_some(), "{level}'s {name} stayed");
            left_free(&mut s, name);
        }
        assert!(s.stops.is_empty(), "{level}: {:#?}", s.stops);
    }
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// AS.2104's review: a box whose hat never joins (no hat linked: an extract
/// the hats part hasn't reached, an archive that didn't read, an id off the
/// disc's) still opens, gives and leaves the hero walking. Before the empty
/// outfit registered at the run's start (AS.158's `answer_hat_load`, kept),
/// its clone copied the hero out of a stale scratch and its give took him
/// off.
#[test]
#[ignore = "reads the Giants dump"]
fn a_box_whose_hat_never_joins_leaves_the_hero_walking() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut s = Story::on_with(
        CHAPTER_1,
        Session::new(Some(HOST.into())),
        Setup {
            no_card_streams: true,
            ..setup()
        },
    );
    for _ in 0..2 {
        s.step([false; 4]);
    }
    s.run.join().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..120 {
        s.step([false; 4]);
    }
    assert!(
        !s.run
            .world
            .card_streams
            .units
            .iter()
            .any(|(a, _)| guacamole::hats::is_hat(a)),
        "no hat linked"
    );
    past_the_intro(&mut s);
    let (h, at) = s
        .run
        .files
        .placed
        .iter()
        .find(|p| p.obj.unit == LEVEL && p.name == HAT_BOX)
        .map(|p| (s.run.handles[&p.obj], Vec3::from_array(p.position)))
        .expect("the box");
    let took = mash_off(&mut s, h, at, 2400);
    println!("{HAT_BOX}: off after {took:?} steps");
    assert!(took.is_some(), "{HAT_BOX} stayed");
    left_free(&mut s, HAT_BOX);
    assert!(s.stops.is_empty(), "{:#?}", s.stops);
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// AS.151's review: every story level's legendary treasure, a hero set down
/// by it. Its scene ends, it pays once, the hero's left free and nothing
/// stops: no level's treasure waits on the menu the TV doesn't have.
#[test]
#[ignore = "reads the Giants dump"]
fn every_levels_legendary_treasure_pays_and_frees_the_hero() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut none = Vec::new();
    for level in [CHAPTER_1, LEVEL_214].into_iter().chain(LEVELS) {
        let mut s = Story::joined(level, Session::new(Some(HOST.into())));
        past_the_intro(&mut s);
        let found: Vec<(Handle, Vec3, String)> = s
            .run
            .files
            .placed
            .iter()
            .filter(|p| p.obj.unit == LEVEL && p.activity_state == 4)
            .filter(|p| {
                p.script
                    .as_deref()
                    .is_some_and(|x| x.ends_with("/Loot_Specials.ai"))
            })
            .map(|p| {
                (
                    s.run.handles[&p.obj],
                    Vec3::from_array(p.position),
                    p.name.clone(),
                )
            })
            .collect();
        if found.is_empty() {
            none.push(level);
        }
        for (h, at, name) in &found {
            let gold = s.gold();
            let by = beside(&mut s, *at);
            s.run.put(by, 0.0);
            // In a room its interior's controller wakes (range 0): as it would.
            s.run.world.wake(*h);
            let start = s.run.steps;
            while !s.run.world.removed(*h) {
                assert!(
                    s.run.steps < start + 1500,
                    "{level}'s {name}: {:?}",
                    s.behaviour(*h)
                );
                s.step([false; 4]);
            }
            let paid = s.gold() - gold;
            println!(
                "{level} {name}: off after {} steps, {paid} gold",
                s.run.steps - start
            );
            assert!(paid > 0, "{level}'s {name} paid nothing");
            left_free(&mut s, name);
        }
        assert!(s.stops.is_empty(), "{level}: {:#?}", s.stops);
    }
    println!(
        "none on {none:?}; {:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// Into one of level 214's rooms by its controller's box, at most 300 steps:
/// where the warp landed him.
fn into_the_room(s: &mut Story, controller: &str) -> Vec3 {
    let (_, box_at) = s.run.placed(controller);
    let landed0 = s.run.world.landed.len();
    s.run.put(box_at, 0.0);
    for _ in 0..300 {
        s.step([false; 4]);
        if s.run.world.landed.len() > landed0 {
            break;
        }
    }
    let landed = s.run.world.landed.get(landed0).expect("into the room").at;
    for _ in 0..120 {
        s.step([false; 4]);
    }
    landed
}

/// The bombs standing.
fn bombs(s: &Story) -> Vec<Handle> {
    s.run
        .world
        .clones()
        .into_iter()
        .filter(|h| s.run.world.name(*h) == "Bomb_Template" && !s.run.world.removed(*h))
        .collect()
}

/// openspec AS.106: what level 214's rooms hold that plays without a screen
/// of its own. In the workshop the pretzel heals a hurt hero who walks into
/// it, and the legendary treasure behind its wall, the wall opened by the
/// room's own bomb (a run's first burst reaches 20 ft, so it takes two:
/// AS.96's review), is taken into the collection for its gold. The south
/// room is two rooms by its two doors, each waking its own actors (the
/// controllers' `interior_set`s): by one the pub, by the other the brewery,
/// whose food heals him too. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_214s_rooms_give_their_treasure_and_food() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut s = Story::joined(LEVEL_214, Session::new(Some(HOST.into())));
    past_the_intro(&mut s);
    // The workshop.
    let landed = into_the_room(&mut s, "Interior_Controller_Island_2_1");
    println!("in the workshop at {landed}");
    // The pretzel, hurt.
    let (pretzel, pretzel_at) = s.run.placed("Food_Pretzle(1)");
    let minion = s.run.minion.expect("joined");
    assert!(guacamole::scripts::set_health(&mut s.run.vm, minion, 100));
    // Round the workbench by the room's north side.
    s.walk(&[[388.0, 224.0], [pretzel_at.x, pretzel_at.z]]);
    for _ in 0..180 {
        if s.run.world.removed(pretzel) {
            break;
        }
        s.step([false; 4]);
    }
    let healed = s.run.health();
    println!(
        "the pretzel eaten {}, health {healed:?}",
        s.run.world.removed(pretzel)
    );
    assert!(s.run.world.removed(pretzel), "the pretzel");
    assert!(healed.is_some_and(|h| h > 100.0), "healed: {healed:?}");
    // The wall, by the room's bomb, twice.
    let (wall, _) = s.run.placed("Breakable_Stone_Wall(1)");
    for k in 0..3 {
        if s.run.world.removed(wall) {
            break;
        }
        let mut bomb = None;
        for _ in 0..900 {
            bomb = bombs(&s)
                .into_iter()
                .find(|b| s.behaviour(*b).as_deref() == Some("following player"));
            if bomb.is_some() {
                break;
            }
            let at = s.run.hero().pivot;
            let far = (at.x - 387.43).hypot(at.z - 216.0) > 0.8;
            match far {
                true => s.toward([387.43, 216.0], [false; 4]),
                false => s.step([false; 4]),
            }
        }
        assert!(bomb.is_some(), "throw {k}: the room's bomb");
        for _ in 0..60 {
            s.step([false; 4]);
        }
        s.run.put(Vec3::new(376.8054, -299.9297, 219.5375), 283.167);
        s.step([false; 4]);
        for j in 0..150u32 {
            s.step([false, false, false, j == 0]);
        }
        println!("throw {k}: the wall {}", s.run.world.removed(wall));
    }
    assert!(s.run.world.removed(wall), "the workshop's wall");
    // The treasure behind it.
    let (treasure, at) = s.run.placed("Legendary_Treasure_Propeller_Roof(2)");
    let gold = s.gold();
    s.walk(&[[366.0, 220.5], [359.0, 221.2]]);
    println!(
        "by the treasure at {} ({:.1} m)",
        s.run.hero().pivot,
        s.run.hero().pivot.distance(at)
    );
    let start = s.run.steps;
    while !s.run.world.removed(treasure) {
        assert!(
            s.run.steps < start + 1500,
            "the treasure: {:?}",
            s.behaviour(treasure)
        );
        s.step([false; 4]);
    }
    let paid = s.gold() - gold;
    println!(
        "the treasure at {at} taken {} steps on, {paid} gold",
        s.run.steps - start
    );
    assert!(paid > 0, "the treasure paid nothing");
    left_free(&mut s, "the treasure");
    // The south room by the brewery's door.
    let landed = into_the_room(&mut s, "Interior_Controller_Island_2_2");
    println!("in the brewery at {landed}");
    let (food, food_at) = s.run.placed("Chinese_Food(1)");
    assert!(guacamole::scripts::set_health(&mut s.run.vm, minion, 100));
    s.walk(&[[380.0, 136.0], [food_at.x, 136.0]]);
    for _ in 0..600 {
        if s.run.world.removed(food) {
            break;
        }
        s.toward([food_at.x, food_at.z], [false; 4]);
    }
    println!(
        "the south room's food ({:?}, {:?} at {food_at}, he at {}) eaten {}, health {:?}; {:.1} s; load at end: {}",
        s.behaviour(food),
        s.run.world.actor(food).map(|a| (a.active, a.removed)),
        s.run.hero().pivot,
        s.run.world.removed(food),
        s.run.health(),
        started.elapsed().as_secs_f64(),
        load()
    );
    assert!(s.run.world.removed(food), "the south room's food");
    assert!(s.stops.is_empty(), "{:#?}", s.stops);
}

/// openspec AS.224: a hat box that slept and woke answers the Giant swapped
/// in after. Level 201's life-area box behind the wall, awake with the hero
/// 12 m off for 25 s (it picks its player every quarter second against its
/// clock), left out of range until it sleeps, woken again with the hero at
/// the wall, then his figure lifted and the same Giant put in through the
/// TV's join and walked up to it: the box wakes with its clock at 0 and its
/// locals made anew, so it picks him and shakes within 4 s; with its
/// deadline held over from the 25 s it still named the hero who left and
/// waited them out (the Mac, 26 s).
#[test]
#[ignore = "reads the Giants dump"]
fn a_hat_box_woken_again_picks_the_giant_swapped_in_after() {
    let setup = Setup {
        character: Some(TREE_REX),
        ..setup()
    };
    let (run, _) = run_on_level(Mode::Play, "level_201", setup);
    let mut s = Story {
        run,
        session: Session::new(Some(HOST.into())),
        rows: Vec::new(),
        level: "level_201",
        stops: Vec::new(),
    };
    for _ in 0..2 {
        s.step([false; 4]);
    }
    s.run.join().unwrap_or_else(|h| panic!("{h}"));
    for k in 0..600u32 {
        s.step([false, false, false, k > 120 && k % 20 == 10]);
    }
    let near = Vec3::new(-11.6, 35.0, -28.08);
    let p = s
        .run
        .files
        .placed
        .iter()
        .filter(|p| {
            p.obj.unit == LEVEL
                && p.script
                    .as_deref()
                    .is_some_and(|x| x.ends_with("/Hat_Pickup.ai"))
        })
        .min_by(|a, b| {
            let d = |p: &guacamole::scripts::Placed| Vec3::from_array(p.position).distance(near);
            d(a).total_cmp(&d(b))
        })
        .expect("the life area's hat box");
    let hat = s.run.handles[&p.obj];
    let id = s.run.vm.placement_of(hat).expect("the box runs");
    let wall = Vec3::new(1.85, 33.0, -26.2);
    let away = Vec3::new(68.5, 29.1, -69.9);
    let by = Vec3::new(-5.75, 33.0, -28.2);
    s.run.put(wall, 0.0);
    for _ in 0..1500 {
        s.step([false; 4]);
    }
    assert_eq!(s.behaviour(hat).as_deref(), Some(WAITING_FOR_PLAYER));
    let ahead = s.run.vm.active_seconds(id).unwrap_or(0.0);
    s.run.put(away, 0.0);
    for _ in 0..120 {
        s.step([false; 4]);
    }
    assert!(!s.run.world.actor(hat).unwrap().active, "out of range");
    s.run.put(wall, 0.0);
    for _ in 0..60 {
        s.step([false; 4]);
    }
    assert!(s.run.world.actor(hat).unwrap().active, "woken");
    s.run.deactivate().unwrap_or_else(|h| panic!("{h}"));
    assert!(s.run.enter().unwrap_or_else(|h| panic!("{h}")), "the beam");
    for _ in 0..60 {
        s.step([false; 4]);
    }
    assert!(s.run.minion.is_some(), "his join is done");
    s.run.put(by, 0.0);
    let start = s.run.steps;
    while s.behaviour(hat).as_deref() != Some("shaking") && s.run.steps < start + 3000 {
        s.step([false; 4]);
    }
    let waited = s.run.steps - start;
    println!("awake {ahead:.1} s before; shaking {waited} steps after he's at the box");
    assert!(
        ahead > 20.0,
        "awake long enough to hold a deadline: {ahead}"
    );
    assert!(waited < 240, "waited {waited} steps");
    assert!(s.stops.is_empty(), "{:#?}", s.stops);
}

/// openspec AS.224's teleporter: level 201's life-area teleporter picks its
/// player from `Minions` by the hat box's quarter-second deadline, but its
/// take doesn't wait on that pick. Awake 25 s with Tree Rex 3 m off its
/// start, left until it sleeps, woken, his figure lifted and put back in
/// through the TV's join: walked onto its start, he is carried to its end
/// within 4 s (65 steps), its locals kept across the sleep as made anew, so
/// it's off the TV's list (`scripts::ANEW_ON_WAKE`).
#[test]
#[ignore = "reads the Giants dump"]
fn a_teleporter_woken_again_takes_the_giant_swapped_in_after() {
    let setup = Setup {
        character: Some(TREE_REX),
        ..setup()
    };
    let (run, _) = run_on_level(Mode::Play, "level_201", setup);
    let mut s = Story {
        run,
        session: Session::new(Some(HOST.into())),
        rows: Vec::new(),
        level: "level_201",
        stops: Vec::new(),
    };
    for _ in 0..2 {
        s.step([false; 4]);
    }
    s.run.join().unwrap_or_else(|h| panic!("{h}"));
    for k in 0..600u32 {
        s.step([false, false, false, k > 120 && k % 20 == 10]);
    }
    let (start_h, start) = s.run.placed("TeleporterStart(1)");
    let id = s.run.vm.placement_of(start_h).expect("its start runs");
    let near = start + Vec3::new(0.0, 1.0, 3.0);
    s.run.put(near, 0.0);
    for _ in 0..1500 {
        s.step([false; 4]);
    }
    let ahead = s.run.vm.active_seconds(id).unwrap_or(0.0);
    s.run.put(Vec3::new(68.5, 29.1, -69.9), 0.0);
    for _ in 0..120 {
        s.step([false; 4]);
    }
    assert!(s.run.vm.asleep(id), "out of range");
    s.run.put(near, 0.0);
    for _ in 0..60 {
        s.step([false; 4]);
    }
    assert!(!s.run.vm.asleep(id), "woken");
    s.run.deactivate().unwrap_or_else(|h| panic!("{h}"));
    assert!(s.run.enter().unwrap_or_else(|h| panic!("{h}")), "the beam");
    for _ in 0..60 {
        s.step([false; 4]);
    }
    assert!(s.run.minion.is_some(), "his join is done");
    let from = s.run.steps;
    let mut taken = None;
    for _ in 0..3000 {
        s.toward([start.x, start.z], [false; 4]);
        if s.run.hero().pivot.distance(start) > 30.0 {
            taken = Some(s.run.steps - from);
            break;
        }
    }
    println!("awake {ahead:.1} s before; carried off {taken:?} steps after he set out");
    assert!(
        ahead > 20.0,
        "awake long enough to hold a deadline: {ahead}"
    );
    assert!(taken.is_some_and(|t| t < 240), "taken {taken:?}");
    assert!(s.stops.is_empty(), "{:#?}", s.stops);
}

const WAITING_FOR_PLAYER: &str = "wait for player";

/// openspec AS.670: a hat's report passes on the player's own accept, the
/// harness's kid off (openspec AS.2105: the TV passes no hat's report).
/// Chapter 1's first hat box mashed open with △: its report comes up and
/// waits with nothing pressed; one press of the bottom face (the joined
/// hero's first action, which the host serves as `accept button`) passes it
/// and the box goes. A few tens of seconds.
#[test]
#[ignore = "reads the Giants dump"]
fn a_hats_report_passes_on_the_players_accept_alone() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut s = Story::joined(CHAPTER_1, Session::new(Some(HOST.into())));
    s.run.hat_kid = HatKid::Off;
    past_the_intro(&mut s);
    let (h, at, name) = first_ranged(&s, "/Hat_Pickup.ai").expect("a hat box");
    let by = beside(&mut s, at);
    s.run.put(by, 0.0);
    let shown = |s: &Story| !guacamole::treasure::hats_shown(&s.run.vm, &s.run.world).is_empty();
    let start = s.run.steps;
    while !shown(&s) {
        let k = s.run.steps - start;
        assert!(k < 2400, "{name}: no report after {k} steps");
        assert!(!s.run.world.removed(h), "{name}: gone without a report");
        s.step(mash(k));
    }
    let up = s.run.steps;
    // Unpressed, it waits.
    for _ in 0..300 {
        s.step([false; 4]);
    }
    assert!(
        shown(&s) && !s.run.world.removed(h),
        "{name}: passed unpressed"
    );
    // One press: the report passes; the kid answers its wear question no
    // (openspec AS.2105) and the box goes.
    s.step([true, false, false, false]);
    s.run.hat_kid = HatKid::Answers { yes: false };
    let pressed = s.run.steps;
    while !s.run.world.removed(h) {
        assert!(
            s.run.steps - pressed < 600,
            "{name}: still up after the press"
        );
        s.step([false; 4]);
    }
    println!(
        "{name}: report up at {up}, waited 300 steps, passed and gone {} steps after the press; stops {}; {:.1} s, load at end: {}",
        s.run.steps - pressed,
        s.stops.len(),
        started.elapsed().as_secs_f64(),
        load()
    );
    assert!(s.stops.is_empty(), "{:?}", s.stops);
}

/// The levels a kid plays today (chapter 1, 214, 201, 203, 205, 208, 209
/// and the hub's first stage), for the hats' reveal (openspec AS.2104).
const LANDED: [&str; 8] = [
    CHAPTER_1,
    LEVEL_214,
    "level_201",
    "level_203_the_machine",
    "level_205_piratecards",
    "level_208_ice",
    "level_209_giantrobot",
    "level_hub_2_stage_1",
];

/// The box's `my hat` as an actor of the run: its handle, the template's
/// object and model path, its uniform scale and whether it's off.
fn my_hat(s: &Story, h: Handle) -> Option<(Handle, guac_script::Obj, String, f32, bool)> {
    let Value::Entity(e) = s.local(h, "my hat")? else {
        return None;
    };
    let act = s.run.world.actor(e)?;
    let t = act.template?;
    let model = s.run.world.template(t).and_then(|p| p.model.clone())?;
    Some((e, t, model, act.scale[0], s.run.world.removed(e)))
}

/// openspec AS.2104: every landed level's boxes, each with the hat its id
/// numbers, and the first opened: its `my hat` a live clone of the hat's own
/// stream's template (the unit the box's hat links as), on that template's
/// model, grown past the 50 % the box clones it at, never the hero, and gone
/// with the box's give. A level placing no box is listed as such.
#[test]
#[ignore = "reads the Giants dump"]
fn every_landed_levels_hat_box_reveals_its_hat() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut with_boxes = 0;
    for level in LANDED {
        let t = std::time::Instant::now();
        let mut s = Story::joined(level, Session::new(Some(HOST.into())));
        let boxes: Vec<(String, i32)> = s
            .run
            .files
            .placed
            .iter()
            .filter(|p| p.obj.unit == LEVEL && p.activity_state != 5)
            .filter(|p| {
                p.script
                    .as_deref()
                    .is_some_and(|x| x.ends_with("/Hat_Pickup.ai"))
            })
            .map(|p| (p.name.clone(), p.id))
            .collect();
        let linked: Vec<&str> = s
            .run
            .world
            .card_streams
            .units
            .iter()
            .map(|(a, _)| *a)
            .filter(|a| guacamole::hats::is_hat(a))
            .collect();
        println!(
            "{level}: boxes {boxes:?}; hats linked {}, first {:?}",
            linked.len(),
            &linked[..boxes.len().min(linked.len())]
        );
        // The boxes' own hats first, then every other hat of the disc's
        // (openspec AS.2105: a figure's own hat joins at his join).
        let mut ids: Vec<i32> = boxes.iter().map(|b| b.1).collect();
        ids.sort_unstable();
        ids.dedup();
        let own: Vec<&str> = ids
            .iter()
            .map(|&i| guacamole::hats::archives()[i as usize])
            .collect();
        assert!(
            own.iter().all(|h| linked[..own.len()].contains(h)),
            "{level}: its boxes' hats not first"
        );
        assert_eq!(linked.len(), guacamole::hats::archives().len(), "{level}");
        past_the_intro(&mut s);
        // The first box still standing: 203's two are off by the time its
        // intro's over (their elements' gates').
        let standing = s
            .run
            .files
            .placed
            .iter()
            .filter(|p| p.obj.unit == LEVEL && p.activity_state == 4 && p.range > 0.0)
            .filter(|p| {
                p.script
                    .as_deref()
                    .is_some_and(|x| x.ends_with("/Hat_Pickup.ai"))
            })
            .filter(|p| !s.run.world.removed(s.run.handles[&p.obj]))
            .min_by_key(|p| p.name.clone())
            .map(|p| {
                (
                    s.run.handles[&p.obj],
                    Vec3::from_array(p.position),
                    p.name.clone(),
                )
            });
        let Some((h, at, name)) = standing else {
            println!("  no box standing past the intro");
            continue;
        };
        with_boxes += 1;
        let id = s.run.world.actor(h).unwrap().id;
        let hat = guacamole::hats::archives()[id as usize];
        let unit = s
            .run
            .world
            .card_streams
            .units
            .iter()
            .find(|(a, _)| *a == hat)
            .map(|(_, u)| *u)
            .unwrap_or_else(|| panic!("{level}: {hat} not linked"));
        let by = beside(&mut s, at);
        s.run.put(by, 0.0);
        let start = s.run.steps;
        let (mut seen, mut grown, mut gone_with_box) = (None, 0.0f32, false);
        let mut passed: Vec<String> = Vec::new();
        while !s.run.world.removed(h) {
            if let Some(b) = s.behaviour(h)
                && passed.last() != Some(&b)
            {
                passed.push(b);
            }
            let k = s.run.steps - start;
            assert!(k < 2400, "{level} {name}: still up, {:?}", s.behaviour(h));
            s.step(mash(k));
            if let Some((e, obj, model, scale, off)) = my_hat(&s, h) {
                assert_ne!(e, s.run.hero, "{level}: the hero");
                assert_eq!(obj.unit, unit, "{level} {name}: a clone of another unit's");
                if !off {
                    grown = grown.max(scale);
                }
                seen.get_or_insert((e, model));
            }
            if let Some((e, _)) = &seen
                && s.behaviour(h).as_deref() == Some("show player")
            {
                gone_with_box |= s.run.world.removed(*e);
            }
        }
        let (_, model) =
            seen.unwrap_or_else(|| panic!("{level} {name}: no hat cloned; it passed {passed:?}"));
        println!(
            "  {name} (hat {id:03}): cloned {} grown to {grown} %, off at the give {gone_with_box}; box off {} steps on; stops {}, {:.1} s",
            model.rsplit('/').next().unwrap_or(&model),
            s.run.steps - start,
            s.stops.len(),
            t.elapsed().as_secs_f64()
        );
        assert!(grown > 50.0, "{level}: the hat never grew: {grown}");
        assert!(gone_with_box, "{level}: the hat outlived its give");
        assert!(s.stops.is_empty(), "{level}: {:#?}", s.stops);
    }
    assert!(with_boxes >= 5, "{with_boxes} levels opened a box");
    println!(
        "{with_boxes} levels' boxes; {:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// A global of the run, read.
fn global_of(s: &Story, name: &str) -> Option<Value> {
    let g = s.run.vm.program().global_named(name)?;
    s.run.vm.global_peek(g).map(|v| s.run.vm.value(v))
}

/// A field of `v`, read.
fn field_of(s: &Story, v: Value, name: &str) -> Option<Value> {
    s.run.vm.field(v, name).map(|f| s.run.vm.value(f))
}

/// The first player's joined data: what his spawn equips through.
fn joined(s: &Story) -> Value {
    let set = global_of(s, "portal control data")
        .and_then(|p| field_of(s, p, "player joined data"))
        .expect("the joined set");
    s.run
        .vm
        .set(set)
        .and_then(|e| e.first().copied())
        .expect("a player joined")
}

/// The hat he wears (`hat` on his joined data) while it's a live actor.
fn worn(s: &Story) -> Option<Handle> {
    match field_of(s, joined(s), "hat")? {
        Value::Entity(e) if !s.run.world.removed(e) => Some(e),
        _ => None,
    }
}

/// The four buffs a hat puts on his totals, as his description holds them
/// (`Minion - Calc Minion Stats`): armor, speed, crit, elemental strength.
fn hat_added(s: &Story) -> [f32; 4] {
    let desc = field_of(s, joined(s), "minion description").expect("his description");
    [
        "hat added armor",
        "hat added speed",
        "hat added crit",
        "hat added ele strength",
    ]
    .map(|n| match field_of(s, desc, n) {
        Some(Value::Int(i)) => i as f32,
        Some(Value::Float(f)) => f,
        _ => 0.0,
    })
}

/// The scripts' own buffs for hat `id` (`System - Get/Set Hat Buff Vals`,
/// read at run time off the table `Game - Set up Hat Buffs` filled), in
/// [`hat_added`]'s order.
fn table_buffs(s: &mut Story, id: i32) -> [f32; 4] {
    let pm = guacamole::scripts::running(&s.run.vm, &s.run.world, "Spyro_PortalManager.ai")
        .expect("the portal manager");
    let names = [
        "real buff armor",
        "real buff speed",
        "real buff crit",
        "real buff elemental power",
    ];
    let (_, got) = s
        .run
        .with_host(|vm, host| {
            vm.call_for(
                pm,
                "System - Get/Set Hat Buff Vals",
                &[("check hat index", Value::Int(id)), ("set", Value::Int(0))],
                &names,
                host,
            )
        })
        .unwrap_or_else(|h| panic!("{h}"));
    let mut out = [0.0; 4];
    for (o, v) in out.iter_mut().zip(got) {
        *o = match v {
            Some(Value::Int(i)) => i as f32,
            Some(Value::Float(f)) => f,
            _ => 0.0,
        };
    }
    out
}

/// Whether hat `id` is in the save's collection.
fn hat_collected(s: &mut Story, id: i32) -> Option<i32> {
    let pm = guacamole::scripts::running(&s.run.vm, &s.run.world, "Spyro_PortalManager.ai")?;
    s.run
        .with_host(|vm, host| {
            vm.call_for(
                pm,
                "Save - Collection Get/Set - Hat Collectable",
                &[("hat id", Value::Int(id)), ("collected", Value::Int(-1))],
                &["collected"],
                host,
            )
        })
        .ok()
        .and_then(|(_, v)| v.first().copied().flatten())
        .and_then(|v| v.as_i32())
}

/// Hat `id`'s stream unit in the run (`guacamole::hats::archives`).
fn hat_unit(s: &Story, id: i32) -> u16 {
    let hat = guacamole::hats::archives()[id as usize];
    s.run
        .world
        .card_streams
        .units
        .iter()
        .find(|(a, _)| *a == hat)
        .map(|(_, u)| *u)
        .unwrap_or_else(|| panic!("{hat} not linked"))
}

/// The worn hat hangs from his node named `hat`, a live clone of hat
/// `id`'s own template, sized; and it's where that node is.
fn hung(s: &Story, e: Handle, id: i32, what: &str) {
    let a = s.run.world.actor(e).expect("the hat's actor");
    assert_eq!(
        a.template.map(|t| t.unit),
        Some(hat_unit(s, id)),
        "{what}: a clone of another unit's"
    );
    let (owner, node) = s
        .run
        .world
        .node_of(a.attach)
        .unwrap_or_else(|| panic!("{what}: hung on no node ({:?})", a.attach));
    assert_eq!(owner, s.run.hero, "{what}: hung on another actor");
    let name = s
        .run
        .rig
        .nodes
        .nodes
        .get(node as usize)
        .and_then(|n| n.name.as_deref());
    assert_eq!(name, Some("hat"), "{what}: on node {node} {name:?}");
    assert!(a.scale[0] > 0.0, "{what}: scale {:?}", a.scale);
}

/// openspec AS.2105: a hat box's report passes on the kid's press, and its
/// wear question is his to answer. A yes puts the box's own hat on his
/// head: the hat's number written to his figure's saved values, its stream
/// joined into his slot, the portal's respawn the TV's, and his spawn's
/// equip hanging a clone of the hat on his `hat` node, the hat's buffs on
/// his totals as the scripts' own table has them; it moves with him. A
/// second box's yes swaps it, the first still collected. Taken off (his
/// saved hat 0 and his figure brought back) it's gone and so are its buffs.
/// A no leaves him bare, the hat collected. A few minutes.
#[test]
#[ignore = "reads the Giants dump"]
fn a_hat_box_yes_hangs_its_hat_on_his_head_and_a_no_leaves_him_bare() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    for yes in [true, false] {
        let mut s = Story::joined(CHAPTER_1, Session::new(Some(HOST.into())));
        s.run.hat_kid = HatKid::Answers { yes };
        past_the_intro(&mut s);
        let mut boxes: Vec<(Handle, Vec3, String)> = s
            .run
            .files
            .placed
            .iter()
            .filter(|p| p.obj.unit == LEVEL && p.activity_state == 4 && p.range > 0.0)
            .filter(|p| {
                p.script
                    .as_deref()
                    .is_some_and(|x| x.ends_with("/Hat_Pickup.ai"))
            })
            .map(|p| {
                (
                    s.run.handles[&p.obj],
                    Vec3::from_array(p.position),
                    p.name.clone(),
                )
            })
            .collect();
        boxes.sort_by(|a, b| a.2.cmp(&b.2));
        let (h, at, name) = boxes[0].clone();
        let id = s.run.world.actor(h).unwrap().id;
        assert_eq!(hat_added(&s), [0.0; 4], "{name}: bare before");
        let took = mash_off(&mut s, h, at, 2400);
        assert!(took.is_some(), "{name} stayed");
        for _ in 0..30 {
            s.step([false; 4]);
        }
        assert_eq!(hat_collected(&mut s, id), Some(1), "{name}: collected");
        if !yes {
            assert_eq!(worn(&s), None, "{name}: a no put a hat on him");
            assert_eq!(hat_added(&s), [0.0; 4], "{name}: a no's buffs");
            left_free(&mut s, &name);
            assert!(s.stops.is_empty(), "{:#?}", s.stops);
            println!("no: {name} (hat {id}) off after {took:?} steps, he walks bare");
            continue;
        }
        let e = worn(&s).unwrap_or_else(|| panic!("{name}: no hat on him"));
        hung(&s, e, id, &name);
        let buffs = hat_added(&s);
        let table = table_buffs(&mut s, id);
        println!(
            "yes: {name} (hat {id}) off after {took:?} steps; buffs {buffs:?}, table {table:?}"
        );
        assert_eq!(buffs, table, "{name}: the hat's buffs");
        assert!(
            buffs.iter().any(|b| *b != 0.0),
            "{name}: a hat with no buff"
        );
        // It moves with him.
        let (hero0, hat0) = (s.run.hero().pivot, s.run.world.actor(e).unwrap().position);
        left_free(&mut s, &name);
        let (hero1, hat1) = (s.run.hero().pivot, s.run.world.actor(e).unwrap().position);
        let (moved, carried) = ((hero1 - hero0).length(), (hat1 - hat0).length());
        println!("  walked {moved:.2}, the hat {carried:.2}");
        assert!(
            moved > 0.5 && (moved - carried).abs() < 0.5,
            "{name}: left behind"
        );
        assert_eq!(worn(&s), Some(e), "{name}: lost walking");
        // Never swept out of the walks while he wears it.
        for k in 0..600 {
            s.step([false; 4]);
            assert!(!s.run.world.removed(e), "{name}: the hat swept at {k}");
        }
        assert_eq!(worn(&s), Some(e), "{name}: lost standing");

        // A second box: its hat on him in place of the first's.
        let (h2, at2, name2) = boxes[1].clone();
        let id2 = s.run.world.actor(h2).unwrap().id;
        let took2 = mash_off(&mut s, h2, at2, 2400);
        assert!(took2.is_some(), "{name2} stayed");
        for _ in 0..30 {
            s.step([false; 4]);
        }
        let e2 = worn(&s).unwrap_or_else(|| panic!("{name2}: no hat on him"));
        hung(&s, e2, id2, &name2);
        assert!(s.run.world.removed(e), "{name2}: the first hat left on");
        assert_eq!(
            hat_added(&s),
            table_buffs(&mut s, id2),
            "{name2}: its buffs"
        );
        assert_eq!(
            hat_collected(&mut s, id),
            Some(1),
            "{name}: out of the collection"
        );
        assert_eq!(hat_collected(&mut s, id2), Some(1), "{name2}: collected");
        println!(
            "second: {name2} (hat {id2}) worn in its place; buffs {:?}",
            hat_added(&s)
        );

        // Taken off: his saved hat 0, his figure brought back.
        let data = s.run.figure.expect("his tag");
        let pp_hat = global_of(&s, "pp_Hat").expect("the hat's save param");
        let pm =
            guacamole::scripts::running(&s.run.vm, &s.run.world, "Spyro_PortalManager.ai").unwrap();
        s.run
            .with_host(|vm, host| {
                vm.call_for(
                    pm,
                    "Save - Get/Set Minion Save Val",
                    &[
                        ("tag data", data),
                        ("save param info", pp_hat),
                        ("set", Value::Int(1)),
                        ("val", Value::Int(0)),
                    ],
                    &[],
                    host,
                )
            })
            .unwrap_or_else(|h| panic!("{h}"));
        let minion = field_of(&s, joined(&s), "minion").unwrap();
        assert!(guacamole::treasure::answer_respawn(
            &mut s.run.world,
            guacamole::treasure::RESPAWN,
            &[("respawn minion", minion)]
        ));
        s.step([false; 4]);
        assert_eq!(worn(&s), None, "taken off, still on him");
        assert!(s.run.world.removed(e2), "taken off, the hat still drawn");
        assert_eq!(hat_added(&s), [0.0; 4], "taken off, its buffs stay");
        left_free(&mut s, "taken off");
        assert!(s.stops.is_empty(), "{:#?}", s.stops);
    }
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// The hats the landed levels' boxes give, by level (openspec AS.2104's
/// list), and what each puts on a wearer's totals, read at run time off the
/// scripts' own table (openspec AS.2105): armor, speed, crit, elemental
/// strength, as `Minion - Calc Minion Stats` adds them. Every one moves at
/// least one. Tens of seconds.
#[test]
#[ignore = "reads the Giants dump"]
fn the_landed_levels_hats_buffs_read_off_the_scripts_table() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut s = Story::joined(CHAPTER_1, Session::new(Some(HOST.into())));
    for (level, ids) in [
        (CHAPTER_1, &[65, 83, 54][..]),
        (LEVEL_214, &[56, 86]),
        ("level_201", &[69, 55]),
        ("level_203_the_machine", &[64, 60]),
        ("level_205_piratecards", &[51, 52]),
        ("level_208_ice", &[49, 57]),
        ("level_209_giantrobot", &[48, 58]),
    ] {
        for &id in ids {
            let b = table_buffs(&mut s, id);
            println!(
                "{level} hat {id}: armor {} speed {} crit {} elemental strength {}",
                b[0], b[1], b[2], b[3]
            );
            assert!(b.iter().any(|v| *v != 0.0), "hat {id}: no buff");
        }
    }
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// Steps until he wears hat `id` (a clone of its unit's template), at most
/// `cap`: the hat, and the steps he wore another first (the last figure's,
/// which his own spawn's equip puts on at a swap's join until his own
/// loads).
fn wears_within(s: &mut Story, id: i32, cap: u32) -> Option<(Handle, u32)> {
    let unit = hat_unit(s, id);
    let mut other = 0;
    for _ in 0..cap {
        match worn(s) {
            Some(e)
                if s.run
                    .world
                    .actor(e)
                    .and_then(|a| a.template)
                    .map(|t| t.unit)
                    == Some(unit) =>
            {
                return Some((e, other));
            }
            Some(_) => other += 1,
            None => {}
        }
        s.step([false; 4]);
    }
    None
}

/// openspec AS.2105: a figure whose saved values hold a hat wears it from
/// his join on any level, its box's or not (the TV's join loads it into his
/// slot and his spawn's equip hangs it), with its buffs: Eruptor joining
/// level 205 with chapter 1's hat 65, then swapped for Tree Rex holding
/// 205's hat 52 (a Giant's own `hat` node), then back, bare where his
/// values say bare. A minute or so.
#[test]
#[ignore = "reads the Giants dump"]
fn a_figure_joining_with_his_saved_hat_wears_it_through_a_swap() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut s = Story::on_with(
        "level_205_piratecards",
        Session::new(Some(HOST.into())),
        Setup {
            spare: Some(TREE_REX),
            ..setup()
        },
    );
    for _ in 0..2 {
        s.step([false; 4]);
    }
    let hat_of = |id: i32| guacamole::figure::Values {
        hat: id as u32 + 1,
        ..Default::default()
    };
    s.run
        .join_with(hat_of(65))
        .unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..120 {
        s.step([false; 4]);
    }
    past_the_intro(&mut s);
    let (e, _) = wears_within(&mut s, 65, 600).expect("Eruptor: his saved hat not on him");
    hung(&s, e, 65, "Eruptor joined");
    let table = table_buffs(&mut s, 65);
    assert_eq!(hat_added(&s), table, "Eruptor's hat's buffs");
    println!(
        "Eruptor with hat 65: scale {:?}, buffs {:?}",
        s.run.world.actor(e).unwrap().scale,
        table
    );

    s.run
        .swap_to_with(hat_of(52))
        .unwrap_or_else(|h| panic!("{h}"));
    let (g, stale) = wears_within(&mut s, 52, 600).expect("Tree Rex: his saved hat not on him");
    assert_ne!(g, e);
    println!("Tree Rex wore the last figure's hat {stale} steps first");
    // His hat loads into his slot before his spawn (openspec AS.2686).
    assert_eq!(stale, 0, "Tree Rex: the last figure's hat {stale} steps");
    hung(&s, g, 52, "Tree Rex");
    assert_eq!(
        hat_added(&s),
        table_buffs(&mut s, 52),
        "Tree Rex's hat's buffs"
    );
    println!(
        "Tree Rex with hat 52: scale {:?}",
        s.run.world.actor(g).unwrap().scale
    );

    s.run
        .swap_back_with(hat_of(65))
        .unwrap_or_else(|h| panic!("{h}"));
    let (back, _) = wears_within(&mut s, 65, 600).expect("Eruptor back: no hat");
    hung(&s, back, 65, "Eruptor back");

    s.run.swap_to().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..300 {
        s.step([false; 4]);
    }
    assert_eq!(worn(&s), None, "Tree Rex bare: a hat on him");
    assert_eq!(hat_added(&s), [0.0; 4], "Tree Rex bare: buffs");
    left_free(&mut s, "Tree Rex bare");
    assert!(s.stops.is_empty(), "{:#?}", s.stops);
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// Which hat he wears now: the unit of his worn clone's template.
fn worn_unit(s: &Story) -> Option<u16> {
    worn(s).map(|e| {
        s.run
            .world
            .actor(e)
            .and_then(|a| a.template)
            .map_or(u16::MAX, |t| t.unit)
    })
}

/// `steps` steps from his join on, each read: none wears a hat but `id`'s
/// (or none, for `None`); the step his own first shows, if it does.
fn only_his_hat(s: &mut Story, id: Option<i32>, steps: u32, who: &str) -> Option<u32> {
    let want = id.map(|id| hat_unit(s, id));
    let mut first = None;
    for k in 0..steps {
        match (worn_unit(s), want) {
            (None, _) => {}
            (Some(u), Some(w)) if u == w => {
                first.get_or_insert(k);
            }
            (Some(u), _) => panic!("{who}: step {k} wears unit {u}'s hat, his is {want:?}"),
        }
        s.step([false; 4]);
    }
    first
}

/// openspec AS.2686: his figure's saved hat goes into his slot before his
/// spawn, as the original's tag load holds the spawn for it, so no step of
/// a join or a swap wears another figure's hat: Eruptor joining level 205
/// with hat 65, Tree Rex swapped in with 52 (hatted after hatted), Eruptor
/// back bare (bare after hatted), Tree Rex again with 52 (hatted after
/// bare). Each figure's own hat shows from his first step. A minute or so.
#[test]
#[ignore = "reads the Giants dump"]
fn no_step_of_a_join_or_a_swap_wears_another_figures_hat() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut s = Story::on_with(
        "level_205_piratecards",
        Session::new(Some(HOST.into())),
        Setup {
            spare: Some(TREE_REX),
            ..setup()
        },
    );
    for _ in 0..2 {
        s.step([false; 4]);
    }
    let hat_of = |id: Option<i32>| guacamole::figure::Values {
        hat: id.map_or(0, |id| id as u32 + 1),
        ..Default::default()
    };
    s.run
        .join_with(hat_of(Some(65)))
        .unwrap_or_else(|h| panic!("{h}"));
    let first = only_his_hat(&mut s, Some(65), 240, "Eruptor joined");
    println!("Eruptor joined with 65: his from step {first:?}");
    assert_eq!(first, Some(0), "Eruptor: his own hat late");
    past_the_intro(&mut s);

    s.run
        .swap_to_with(hat_of(Some(52)))
        .unwrap_or_else(|h| panic!("{h}"));
    let first = only_his_hat(&mut s, Some(52), 240, "Tree Rex after Eruptor's 65");
    println!("Tree Rex with 52 after 65: his from step {first:?}");
    assert_eq!(first, Some(0), "Tree Rex: his own hat late");

    s.run
        .swap_back_with(hat_of(None))
        .unwrap_or_else(|h| panic!("{h}"));
    only_his_hat(&mut s, None, 240, "Eruptor bare after Tree Rex's 52");
    assert_eq!(hat_added(&s), [0.0; 4], "Eruptor bare: buffs");

    s.run
        .swap_to_with(hat_of(Some(52)))
        .unwrap_or_else(|h| panic!("{h}"));
    let first = only_his_hat(&mut s, Some(52), 240, "Tree Rex after Eruptor bare");
    println!("Tree Rex with 52 after bare: his from step {first:?}");
    assert_eq!(first, Some(0), "Tree Rex again: his own hat late");
    assert_eq!(hat_added(&s), table_buffs(&mut s, 52), "Tree Rex's buffs");
    left_free(&mut s, "Tree Rex again");
    assert!(s.stops.is_empty(), "{:#?}", s.stops);
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// openspec AS.2106: a worn hat is kept with his figure across sessions,
/// per profile. Session one: Alice's Eruptor opens chapter 1's first hat
/// box and answers yes; the word his figure's saved values hold after
/// (read back as the TV reads it) goes to guacamole's store through the
/// progress sink and its drain, as the TV hands it over. Session two, a
/// new run of the level: his figure joins with the row's hat and wears it
/// from his first step with its buffs on his totals; Bob's copy of the
/// same figure, whose row holds none, joins bare. A minute or so.
#[test]
#[ignore = "reads the Giants dump"]
fn a_worn_hat_goes_to_the_store_and_comes_back_the_next_session() {
    use guac_server::profiles::ProfileStore;
    use guac_server::progress::{Drainer, ProgressSink, ProgressionSlot};
    use skylander_core::FigureId;

    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    // Session one: the box's yes.
    let mut s = Story::joined(CHAPTER_1, Session::new(Some(HOST.into())));
    s.run.hat_kid = HatKid::Answers { yes: true };
    past_the_intro(&mut s);
    let (h, at) = s
        .run
        .files
        .placed
        .iter()
        .filter(|p| p.obj.unit == LEVEL && p.activity_state == 4 && p.range > 0.0)
        .filter(|p| {
            p.script
                .as_deref()
                .is_some_and(|x| x.ends_with("/Hat_Pickup.ai"))
        })
        .min_by(|a, b| a.name.cmp(&b.name))
        .map(|p| (s.run.handles[&p.obj], Vec3::from_array(p.position)))
        .expect("a hat box");
    let id = s.run.world.actor(h).unwrap().id;
    assert!(mash_off(&mut s, h, at, 2400).is_some(), "the box stayed");
    for _ in 0..30 {
        s.step([false; 4]);
    }
    assert!(worn(&s).is_some(), "the yes put no hat on him");
    let data = s.run.figure.expect("his tag");
    let word = guacamole::treasure::saved_hat(&s.run.world, data).expect("his hat read back");
    assert_eq!(word, id as u32 + 1, "his figure's word");
    let worn_buffs = hat_added(&s);

    // The TV hands it over; the store keeps it, Alice's alone.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (alices, bobs) = rt.block_on(async {
        let store = ProfileStore::open_in_memory(&guac_server::setup::MIGRATOR)
            .await
            .unwrap();
        let alice = store.create("Alice", "1234", "#e63946").await.unwrap();
        let bob = store.create("Bob", "1234", "#457b9d").await.unwrap();
        let row = store
            .instances()
            .fresh(&alice, ERUPTOR_FIGURE)
            .await
            .unwrap();
        store.instances().fresh(&bob, ERUPTOR_FIGURE).await.unwrap();
        let (tx, _rx) = tokio::sync::broadcast::channel(64);
        let sink = ProgressSink::new();
        let mut drainer = Drainer::new(sink.clone(), store.clone(), tx, ProgressionSlot::default());
        let figure = FigureId::new(ERUPTOR_FIGURE);
        sink.send_final(&alice, &figure, row.progress, Some(word));
        drainer.drain().await;
        let read = |p: String| {
            let store = store.clone();
            async move {
                store
                    .instances()
                    .read(&p, ERUPTOR_FIGURE)
                    .await
                    .unwrap()
                    .unwrap()
                    .hat
            }
        };
        (read(alice).await, read(bob).await)
    });
    assert_eq!((alices, bobs), (word, 0), "the rows' hats");
    drop(s);

    // Session two: each profile's figure joins with its own row's hat.
    for (who, hat) in [("Alice", alices), ("Bob", bobs)] {
        let mut s = Story::on(CHAPTER_1, Session::new(Some(HOST.into())));
        for _ in 0..2 {
            s.step([false; 4]);
        }
        s.run
            .join_with(guacamole::figure::Values {
                hat,
                ..Default::default()
            })
            .unwrap_or_else(|h| panic!("{h}"));
        let want = (hat != 0).then_some(id);
        let first = only_his_hat(&mut s, want, 120, who);
        println!("{who}'s Eruptor, row hat {hat}: his from step {first:?}");
        match want {
            Some(_) => {
                assert_eq!(first, Some(0), "{who}: his hat late");
                assert_eq!(hat_added(&s), worn_buffs, "{who}: the hat's buffs");
            }
            None => assert_eq!(hat_added(&s), [0.0; 4], "{who}: buffs bare"),
        }
        assert!(s.stops.is_empty(), "{who}: {:#?}", s.stops);
    }
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// openspec AS.2106: a saved hat word the disc has no hat for (one past its
/// hats: a later game's, a hand-edited row), if it ever reached his tag,
/// holds his join no longer than the TV's cap (its stream, linked nowhere,
/// reads done in a few steps), and he comes in with no hat drawn and walks
/// with nothing stopped. The scripts' buff table still gives some such
/// words a buff, so the TV puts none in his tag
/// (`guacamole::hats::wearable`). Tens of seconds.
#[test]
#[ignore = "reads the Giants dump"]
fn a_hat_word_the_disc_lacks_joins_him_bare() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let word = guac_extract::hats::COUNT as u32 + 1;
    assert!(!guacamole::hats::wearable(word));
    let mut s = Story::on(CHAPTER_1, Session::new(Some(HOST.into())));
    for _ in 0..2 {
        s.step([false; 4]);
    }
    s.run
        .request_tag(guacamole::figure::Tag {
            toy_id: 9,
            ..eruptor_tag(guacamole::figure::Values {
                hat: word,
                ..Default::default()
            })
        })
        .unwrap_or_else(|h| panic!("{h}"));
    s.run.step().unwrap_or_else(|h| panic!("{h}"));
    let waited = s.run.hat_before_spawn().unwrap_or_else(|h| panic!("{h}"));
    s.run.activate().unwrap_or_else(|h| panic!("{h}"));
    println!("word {word}: his join held {waited} steps");
    assert!(waited <= guacamole::treasure::HAT_BEFORE_SPAWN_STEPS);
    for _ in 0..300 {
        s.step([false; 4]);
        assert_eq!(worn(&s), None, "a hat on him");
    }
    // The scripts' buff table reaches past the disc's hat archives, so such
    // a word in his tag would buff him with no hat drawn: the TV's arrival
    // keeps it out (`progress::row_hat`), the row keeping it.
    println!("word {word}: buffs {:?}, no hat drawn", hat_added(&s));
    past_the_intro(&mut s);
    left_free(&mut s, "word past the disc's hats");
    assert!(s.stops.is_empty(), "{:#?}", s.stops);
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// openspec AS.2686 (the as-hat-keep review): how long the hold before his
/// spawn keeps each hat's join, on chapter 1 in its opening scene, for the
/// fifteen hats of the landed levels' boxes and three that draw wrong or
/// nothing (087, 053, 081): never past the cap, his own hat (or none, for
/// one that draws nothing) from his first step, nothing stopped. A few
/// minutes.
#[test]
#[ignore = "reads the Giants dump"]
fn every_hats_join_waits_a_few_steps_and_wears_his_own() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut held = Vec::new();
    for id in [
        65, 83, 54, 56, 86, 69, 55, 64, 60, 51, 52, 49, 57, 48, 58, 87, 53, 81,
    ] {
        let mut s = Story::on(CHAPTER_1, Session::new(Some(HOST.into())));
        for _ in 0..2 {
            s.step([false; 4]);
        }
        s.run
            .request_tag(eruptor_tag(guacamole::figure::Values {
                hat: id as u32 + 1,
                ..Default::default()
            }))
            .unwrap_or_else(|h| panic!("{h}"));
        s.run.step().unwrap_or_else(|h| panic!("{h}"));
        let waited = s.run.hat_before_spawn().unwrap_or_else(|h| panic!("{h}"));
        s.run.activate().unwrap_or_else(|h| panic!("{h}"));
        assert!(s.run.minion.is_some(), "hat {id}: no join");
        // 5 steps for every one of them (the review, 2026-12-10).
        assert!(waited <= 8, "hat {id}: his join held {waited} steps");
        let first = only_his_hat(&mut s, Some(id), 120, &format!("hat {id}"));
        println!("hat {id:03}: held {waited} steps, his own from step {first:?}");
        if id != 87 {
            assert_eq!(first, Some(0), "hat {id}: his own hat late");
        }
        assert!(s.stops.is_empty(), "hat {id}: {:#?}", s.stops);
        held.push((id, waited));
    }
    println!("held: {held:?}");
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}
