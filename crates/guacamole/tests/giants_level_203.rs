//! Level 203 (openspec AS.703), headless with guacamole's host on the TV's
//! listing for the level: Eruptor joined at its start, its intro played to
//! its end or skipped as a player skips it, then the stick his. Ignored by
//! default; they read `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_level_203 -- --ignored --nocapture`
//!
//! No recording of 203 exists: every step is the level's own scripts.

use std::collections::HashMap;

use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::Mode;
use guacamole::script_engine::Pad;

mod common;

use common::*;

const LEVEL_203: &str = "level_203_the_machine";

/// Where the intro walks the first player in to: `203_Intro_P1_WP`'s last
/// waypoint, by the start area's Molekin.
const HAND_OVER: Vec3 = Vec3::new(-165.180, 17.136, -225.177);

/// The control room's lock (`PuzzleLock_Template.ai`): off the TV's
/// listing, on it in a build with `played-lock-puzzles` (AS.1692).
const LOCK: &str = "Lock_Template_control_room";

thread_local! {
    /// This test's run lists the control room's lock and plays its board, as
    /// a build with `played-lock-puzzles` does.
    static LOCK_PLAYED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// This test's walk stands among Setup_010's first Chompies until one
    /// bites (openspec AS.2150, [`level_203s_setup_010s_chompies_bite_a_hero_who_stands_among_them`]).
    static STAND_FOR_A_BITE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// This test's run draws from this stream, whatever `GUAC_TEST_STREAM`
    /// says ([`Setup::stream`], openspec AS.2330).
    static STREAM: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
    /// The story save session a host's run serves after each step, as the
    /// TV's save system does, with the store's rows: none where a test
    /// doesn't ask for it (openspec AS.1821).
    static SAVES: std::cell::RefCell<Option<(guacamole::story_save::Session, Vec<guac_server::saves::SaveValues>)>> =
        const { std::cell::RefCell::new(None) };
}

/// The TV's listing with the props, sounds and interface, and the rigs posed
/// as the TV poses them (the landing pod's riders hang on its rig); the
/// control room's lock too where this test plays it ([`LOCK_PLAYED`]).
fn setup() -> Setup {
    Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
        static_nodes: true,
        placements: if LOCK_PLAYED.get() { &[LOCK] } else { &[] },
        stream: STREAM.get(),
        ..Setup::default()
    }
}

fn step(run: &mut Run, stops: &mut Vec<String>, stick: Stick, actions: [bool; 4]) {
    run.bench.pads[0] = Pad {
        stick,
        actions,
        connected: true,
    };
    stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    serve_saves(run);
}

/// The save system's requests answered after a step as the TV's system
/// answers them, each write stored at once, where [`SAVES`] holds a session.
fn serve_saves(run: &mut Run) {
    SAVES.with_borrow_mut(|saves| {
        let Some((session, rows)) = saves.as_mut() else {
            return;
        };
        let mut spawn = guacamole::scripts::headless_spawner(1 << 50);
        let mut engine = guacamole::script_engine::NoEngine;
        let mut host = guacamole::scripts::WorldHost {
            world: &mut run.world,
            engine: &mut engine,
            generator: &mut run.generator,
            spawn: &mut spawn,
        };
        guacamole::story_save::serve(&mut run.vm, &mut host, session, LEVEL_203)
            .unwrap_or_else(|h| panic!("{h}"));
        if let Some((_, _, values)) = session.take_write() {
            rows.push(values);
            session.written(&mut run.world.save, Ok(()));
        }
    });
}

fn still(run: &mut Run, stops: &mut Vec<String>, actions: [bool; 4]) {
    step(run, stops, Stick::new(0.0, 0.0), actions);
}

/// The run joined at its start, its intro held until the join lets it go.
fn joined_203(stops: &mut Vec<String>) -> Run {
    let (mut run, _) = run_on_level(Mode::Play, LEVEL_203, setup());
    if LOCK_PLAYED.get() {
        run.world.lock_puzzles.play();
    }
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    run
}

/// The intro's own placement taken off by its end, as it ends either way.
fn intro_off(run: &Run) -> bool {
    run.vm.removed(run.placement("203_Intro_IGC"))
}

/// After the intro: the HUD back, him on the ground, and the stick walking
/// him on from where he stands.
fn walks_on(run: &mut Run, stops: &mut Vec<String>) {
    for _ in 0..120 {
        still(run, stops, [false; 4]);
    }
    assert!(
        !guacamole::scripts::player_hud_hidden(&run.vm),
        "the HUD back"
    );
    assert!(run.hero().footing.supported, "on the ground");
    let at = run.hero().pivot;
    for _ in 0..200 {
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    let moved = run.hero().pivot.distance(at);
    println!("walked {moved:.2} m from {at}");
    assert!(moved > 3.0, "{moved}");
}

/// openspec AS.703: 203's intro played to its end: him hung on the landing
/// pod as it flies in, walked in along his path and handed over at its end
/// by the start area's Molekin, the intro off, then walking on. Nothing
/// stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_intro_plays_to_its_end_and_hands_him_over() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_203(&mut stops);
    let (mut scenes, mut cast, mut hung) = (Vec::new(), Vec::new(), 0);
    let mut ended = None;
    let mut played = false;
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        hung += u32::from(run.hero().hung);
        played |= cutscene_name(&run).is_some();
        if let Some((i, n)) = scene_of(&run)
            && scenes.last() != Some(&(i, n))
        {
            scenes.push((i, n));
        }
        for a in scene_actors(&run).into_iter().flatten() {
            if !cast.contains(&a) {
                cast.push(a);
            }
        }
        if k > 200
            && played
            && scene_of(&run).is_none()
            && !guacamole::anchors::scene_holds(&run.vm)
        {
            ended = Some(run.steps);
            break;
        }
    }
    let at = run.hero().pivot;
    println!("scenes {scenes:?}, cast {cast:?}, hung {hung} steps, over at {ended:?}: {at}");
    assert!(played, "its intro ran");
    assert!(ended.is_some(), "it ends");
    assert_eq!(
        scenes,
        (0..4).map(|i| (i, 4)).collect::<Vec<_>>(),
        "its four scenes"
    );
    for who in ["203_Intro_Lander", "Flynn_NPC"] {
        assert!(cast.iter().any(|a| a == who), "{who} in its scenes");
    }
    assert!(hung > 100, "{hung}");
    assert!(!run.hero().hung);
    assert!(
        at.distance(HAND_OVER) < 1.5,
        "where it hands him over: {at}"
    );
    assert!(intro_off(&run), "the intro off");
    walks_on(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.703: 203's start read off its intro's walk-in, the intro
/// held for the hero and skipped by △: him set down at the path's end, the
/// HUD back, walking on the stick. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_intro_skipped_hands_him_over_and_he_walks() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_203(&mut stops);
    let start = run.hero().pivot;
    println!("his start {start}");
    assert!(
        start.distance(HAND_OVER) < 0.1,
        "where the TV starts him: {start}"
    );
    let mut played = false;
    for k in 0..3000u32 {
        still(
            &mut run,
            &mut stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
        played |= cutscene_name(&run).is_some();
        if k > 200 && played && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    assert!(played, "its intro ran");
    let at = run.hero().pivot;
    println!("set down at {at}");
    assert!(at.distance(HAND_OVER) < 0.5, "set down at its place: {at}");
    assert!(intro_off(&run), "the intro off");
    walks_on(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Skipped by △ once it plays, then the stick his: the run past its intro.
fn past_intro(stops: &mut Vec<String>) -> Run {
    let mut run = joined_203(stops);
    for k in 0..3000u32 {
        still(
            &mut run,
            stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
        if k > 200 && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    assert!(intro_off(&run), "the intro off");
    run
}

/// A placement's behaviour now: `removed`, `asleep`, or its own.
fn behaviour(run: &Run, name: &str) -> String {
    let h = run.placed(name).0;
    match run.vm.placement_of(h) {
        None => "-".to_owned(),
        Some(id) if run.vm.removed(id) => "removed".to_owned(),
        Some(id) if run.vm.asleep(id) => "asleep".to_owned(),
        Some(id) => run.vm.behaviour(id).unwrap_or("?").to_ascii_lowercase(),
    }
}

/// A placement's place now.
fn at(run: &Run, name: &str) -> Vec3 {
    let h = run.placed(name).0;
    run.world.actor(h).map(|a| a.position).expect(name)
}

/// The way along the start area's conveyors to its gate: the first
/// conveyor's foot, the second's, the gate.
const ALONG: [(f32, f32); 3] = [(-143.6, -221.6), (-115.5, -252.9), (-98.0, -222.0)];

/// The start area's gate, Setup_001's fight's.
const GATE: &str = "enemy_gate_start_area";

/// The start area's two crushers.
const CRUSHERS: [&str; 2] = ["203_Crusher_begining_a", "203_Crusher_begining_b"];

/// The stick toward each of `goals` in turn, held at each until within
/// 1.5 m across the ground; cutscenes wait with it let go. Each step
/// `each` sees the run. Fails on a stall: 3 s with him moved under 0.3 m.
fn walk(run: &mut Run, stops: &mut Vec<String>, goals: &[(f32, f32)], each: &mut dyn FnMut(&Run)) {
    for &(gx, gz) in goals {
        let (mut last, mut still_for) = (run.hero().pivot, 0);
        for k in 0..2400u32 {
            each(run);
            let me = run.hero().pivot;
            if Vec3::new(me.x - gx, 0.0, me.z - gz).length() < 1.5 {
                break;
            }
            let held = cutscene_name(run).is_some();
            run.bench.view = (gx - me.x).atan2(gz - me.z).to_degrees();
            run.bench.hold_view = true;
            step(
                run,
                stops,
                Stick::new(0.0, if held { 0.0 } else { 1.0 }),
                [false; 4],
            );
            if k % 180 == 179 {
                let m = run.hero().pivot;
                still_for = if m.distance(last) < 0.3 && !held {
                    still_for + 1
                } else {
                    0
                };
                last = m;
                assert!(still_for < 1, "held at {m} toward {gx},{gz}");
            }
        }
        let me = run.hero().pivot;
        assert!(
            Vec3::new(me.x - gx, 0.0, me.z - gz).length() < 1.5,
            "short of {gx},{gz}: {me}"
        );
        println!("at {gx},{gz} step {}", run.steps);
    }
}

/// openspec AS.704: from where the intro hands him over, the stick along
/// the start area's two conveyors down to its gate: the Molekin at his
/// talk, the two crushers dropping and lifting on their trigger's timer,
/// each conveyor running while he's on it. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_start_area_runs_and_he_walks_to_its_gate() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = past_intro(&mut stops);
    let mut seen: HashMap<String, Vec<String>> = HashMap::new();
    let mut heights: HashMap<&str, (f32, f32)> = HashMap::new();
    let watched = [
        "molekin_at_start",
        "_TRIGGER_crushers_begining",
        "new_conveyor",
        "new_conveyor(1)",
        CRUSHERS[0],
        CRUSHERS[1],
        GATE,
    ];
    let mut ran = std::collections::HashSet::new();
    let mut watch = |run: &Run| {
        for n in guacamole::level_203::START {
            if !matches!(behaviour(run, n).as_str(), "-" | "asleep" | "removed") {
                ran.insert(n);
            }
        }
        for n in watched {
            let b = behaviour(run, n);
            let e = seen.entry(n.to_owned()).or_default();
            if e.last() != Some(&b) {
                e.push(b);
            }
        }
        for c in CRUSHERS {
            let y = at(run, c).y;
            let e = heights.entry(c).or_insert((y, y));
            *e = (e.0.min(y), e.1.max(y));
        }
    };
    walk(&mut run, &mut stops, &ALONG[..2], &mut watch);
    // Down both conveyors unhurt; the yard past the second's foot is in
    // the riveter Troll's sight (he wakes by his own range and, seeing him
    // there, shoots: `lifted-reference` on 203, as-203-walkway).
    let conveyors = run.health();
    walk(&mut run, &mut stops, &ALONG[2..], &mut watch);
    println!("behaviours {seen:#?} crushers' heights {heights:?}");
    assert!(
        seen["molekin_at_start"]
            .iter()
            .any(|b| b == "norticus end talker")
    );
    for c in ["new_conveyor", "new_conveyor(1)"] {
        assert!(seen[c].iter().any(|b| b == "escalate"), "{c} ran under him");
    }
    for c in CRUSHERS {
        let (lo, hi) = heights[c];
        assert!(hi - lo > 4.0, "{c} dropped and lifted: {lo}..{hi}");
        assert!(seen[c].iter().any(|b| b == "drop"), "{c}");
        assert!(seen[c].iter().any(|b| b == "lift"), "{c}");
    }
    assert_eq!(seen[GATE], ["wait to be opened"], "the gate shut");
    // Every listing before the gate runs its script on the way (the
    // as-203-start review: 17 of the level file's 36 names' removal went
    // unnoticed, seven of them doing nothing).
    println!("ran {ran:?}");
    for n in guacamole::level_203::START {
        if PAST_THE_GATE.contains(&n) {
            continue;
        }
        assert!(ran.contains(n), "{n} listed and idle");
    }
    assert_eq!(conveyors, Some(290.0), "unhurt down the conveyors");
    println!("health at the gate {:?}", run.health());
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Setup_001's trigger, at the second conveyor's foot.
const TRIGGER: (f32, f32) = (-106.4, -253.2);

/// Setup_001's fight: the Troll, the three Fire Chompies in the yard and
/// the five its Chompy pipe sends.
const FOES: [&str; 9] = [
    "Enemy_Troll_BFG(1)",
    "Enemy_Chompy_Fire(1)",
    "Enemy_Chompy_Fire(2)",
    "Enemy_Chompy_Fire(3)",
    "Enemy_Chompy_Fire(4)",
    "Enemy_Chompy_Fire(5)",
    "Enemy_Chompy_Fire(66)",
    "Enemy_Chompy_Fire(67)",
    "Enemy_Chompy_Fire(68)",
];

/// What else the fight touches: its controller, its pipe and the gate.
const FIGHT_WATCH: [&str; 3] = ["Setup_001_Controller", "GasJet_Pipe(13)", GATE];

/// What a fight did ([`fight_to`]).
#[derive(Debug, Default)]
struct Fought {
    /// Each watched placement's behaviour as it changed: step, name, state.
    log: Vec<(u32, String, String)>,
    /// The hero's health at the fight's start and his lowest in it.
    health: (f32, f32),
    /// Whether `done` held before the cap.
    ended: bool,
    /// Where he stood every quarter second.
    trail: Vec<Vec3>,
    /// Each clone template's count of clones seen, by name.
    clones: HashMap<String, usize>,
    /// How many times his health was topped up in it.
    topped: u32,
    /// How many steps his health fell on (each hurt).
    hurt: u32,
}

/// A fight as a kid fights it (giants_level_208's): the nearest of `foes`
/// awake within 40 m and 12 m of his height chased over the flood's cells
/// and hit, stepping back out after 4 s pressed into one; with none awake
/// near, on to `goal`. His health topped up below 90 (a kid's food; the
/// fight's foes outlast a level-1 hero who only swings), each top-up counted
/// in [`Fought::topped`] for the test to bound. Over once `done` holds or
/// after `cap` steps.
#[allow(clippy::too_many_arguments)]
fn fight_to(
    run: &mut Run,
    stops: &mut Vec<String>,
    foes: &[&str],
    watched: &[&str],
    goal: Vec3,
    cap: u32,
    done: &dyn Fn(&Run) -> bool,
) -> Fought {
    fight_first(run, stops, &|_| Vec::new(), foes, watched, goal, cap, done)
}

/// [`fight_to`] with `first`'s places hit before any foe while one is near:
/// what a kid goes for first when the fight shows it (the crystal golem's
/// shield crystals, AS.1667).
#[allow(clippy::too_many_arguments)]
fn fight_first(
    run: &mut Run,
    stops: &mut Vec<String>,
    first: &dyn Fn(&Run) -> Vec<Vec3>,
    foes: &[&str],
    watched: &[&str],
    goal: Vec3,
    cap: u32,
    done: &dyn Fn(&Run) -> bool,
) -> Fought {
    fight_with(run, stops, first, foes, watched, goal, cap, done, None)
}

/// [`fight_to`] as a kid fights it with a thrower who keeps clear: he
/// stands about `standoff` m off the nearest foe, backing off a foe come
/// closer than a metre inside it and turning to face it, and throws from
/// there (openspec AS.2330: Eruptor's lob, whose solid doesn't meet actors,
/// passes a foe it's thrown from against, as the flag reads).
#[allow(clippy::too_many_arguments)]
fn fight_clear_to(
    run: &mut Run,
    stops: &mut Vec<String>,
    foes: &[&str],
    watched: &[&str],
    goal: Vec3,
    cap: u32,
    done: &dyn Fn(&Run) -> bool,
    standoff: f32,
) -> Fought {
    let first = |_: &Run| Vec::new();
    fight_with(
        run,
        stops,
        &first,
        foes,
        watched,
        goal,
        cap,
        done,
        Some(standoff),
    )
}

/// [`fight_first`], pressing into the nearest foe, or with `standoff`
/// keeping clear of it ([`fight_clear_to`]).
#[allow(clippy::too_many_arguments)]
fn fight_with(
    run: &mut Run,
    stops: &mut Vec<String>,
    first: &dyn Fn(&Run) -> Vec<Vec3>,
    foes: &[&str],
    watched: &[&str],
    goal: Vec3,
    cap: u32,
    done: &dyn Fn(&Run) -> bool,
    standoff: Option<f32>,
) -> Fought {
    let mut fought = Fought::default();
    let hp = run.health().unwrap_or(0.0);
    fought.health = (hp, hp);
    let mut seen_hp = hp;
    let mut last: HashMap<String, String> = HashMap::new();
    let mut seen_clones = std::collections::HashSet::new();
    let (mut pressed, start) = (0u32, run.steps);
    let (mut route, mut routed, mut next): (Vec<Vec3>, u32, usize) = (Vec::new(), 0, 0);
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    loop {
        for n in foes.iter().chain(watched) {
            let b = behaviour(run, n);
            if last.get(*n) != Some(&b) {
                fought.log.push((run.steps, (*n).to_owned(), b.clone()));
                last.insert((*n).to_owned(), b);
            }
        }
        if let Some(hp) = run.health() {
            fought.health.1 = fought.health.1.min(hp);
            fought.hurt += u32::from(hp < seen_hp);
            seen_hp = hp;
        }
        for h in run.world.clones() {
            let n = run.world.name(h).to_owned();
            if seen_clones.insert(h) {
                *fought.clones.entry(n).or_default() += 1;
            }
        }
        if (run.steps - start).is_multiple_of(15) {
            fought.trail.push(run.hero().pivot);
        }
        if done(run) {
            fought.ended = true;
            return fought;
        }
        if run.steps >= start + cap {
            return fought;
        }
        if top_up(run) {
            fought.topped += 1;
            seen_hp = run.health().unwrap_or(seen_hp);
        }
        if cutscene_name(run).is_some() || guacamole::anchors::scene_holds(&run.vm) {
            still(run, stops, [false; 4]);
            continue;
        }
        let me = run.hero().pivot;
        let near = foes
            .iter()
            .map(|n| run.placed(n).0)
            .filter(|h| {
                run.vm
                    .placement_of(*h)
                    .is_some_and(|i| !run.vm.removed(i) && !run.vm.asleep(i))
            })
            .filter_map(|h| {
                run.world
                    .actor(h)
                    .filter(|a| !a.removed)
                    .map(|a| a.position)
            })
            .filter(|p| (p.y - me.y).abs() < 12.0 && flat(*p, me) < 40.0)
            .min_by(|a, b| a.distance(me).total_cmp(&b.distance(me)));
        let near = first(run)
            .into_iter()
            .filter(|p| (p.y - me.y).abs() < 12.0 && flat(*p, me) < 40.0)
            .min_by(|a, b| a.distance(me).total_cmp(&b.distance(me)))
            .or(near);
        let target = near.unwrap_or(goal);
        let far = flat(target, me);
        if near.is_none() && far < 1.0 {
            still(run, stops, [false; 4]);
            continue;
        }
        let stale = route.last().is_none_or(|e: &Vec3| e.distance(target) > 3.0);
        if routed + 90 <= run.steps || stale {
            route = way_to(run, me, target).0;
            (routed, next) = (run.steps, 0);
        }
        let aim = if far <= 4.0 || route.is_empty() {
            target
        } else {
            next = (next..(next + 6).min(route.len()))
                .min_by(|a, b| flat(me, route[*a]).total_cmp(&flat(me, route[*b])))
                .unwrap_or(next);
            route[next..]
                .iter()
                .find(|c| flat(me, **c) > 1.5)
                .copied()
                .unwrap_or(target)
        };
        // Keeping clear: inside the band he backs off or stands, turning
        // to face the foe with a push past the stick's dead zone.
        if let (Some(d), Some(at)) = (standoff, near)
            && far <= d + 0.5
        {
            let toward = (at.x - me.x).atan2(at.z - me.z).to_degrees();
            let off = (toward - run.hero().facing + 540.0).rem_euclid(360.0) - 180.0;
            let (view, push) = if far < d - 1.0 {
                (toward + 180.0, 1.0)
            } else if off.abs() > 20.0 {
                (toward, 0.3)
            } else {
                (toward, 0.0)
            };
            run.bench.view = view;
            run.bench.hold_view = true;
            let swing = run.steps.is_multiple_of(20);
            step(
                run,
                stops,
                Stick::new(0.0, push),
                [swing, false, false, false],
            );
            continue;
        }
        pressed = if near.is_some() && far <= 2.5 {
            pressed + 1
        } else {
            0
        };
        let to = if pressed > 240 {
            if pressed > 270 {
                pressed = 0;
            }
            Vec3::new(me.x * 2.0 - aim.x, me.y, me.z * 2.0 - aim.z)
        } else {
            aim
        };
        run.bench.view = (to.x - me.x).atan2(to.z - me.z).to_degrees();
        run.bench.hold_view = true;
        let push = if far > 2.5 || pressed > 240 {
            1.0
        } else {
            0.35
        };
        let swing = near.is_some() && far <= 5.0 && run.steps.is_multiple_of(20);
        step(
            run,
            stops,
            Stick::new(0.0, push),
            [swing, false, false, false],
        );
    }
}

/// Whether `name` fought before it went: in `log`, beaten (removed) after
/// being in some state past waking and going down (`asleep`, `spawn`,
/// `idle`, `disabled`, `death`, `removed`), so a foe the fight's own checks
/// took off unfought doesn't count as beaten.
fn fought_then_gone(log: &[(u32, String, String)], name: &str) -> bool {
    const QUIET: [&str; 6] = ["asleep", "spawn", "idle", "disabled", "death", "removed"];
    let mine = || log.iter().filter(|(_, n, _)| n == name);
    mine().any(|(_, _, b)| !QUIET.contains(&b.as_str())) && mine().any(|(_, _, b)| b == "removed")
}

/// The step `name` was first in one of `states`, from `log`.
fn first_in(log: &[(u32, String, String)], name: &str, states: &[&str]) -> Option<u32> {
    log.iter()
        .find(|(_, n, b)| n == name && states.contains(&b.as_str()))
        .map(|e| e.0)
}

/// Past the intro, down the conveyors to Setup_001's trigger and the fight
/// fought to the gate's opening: what it did.
fn fought_open(stops: &mut Vec<String>) -> (Run, Fought) {
    let mut run = past_intro(stops);
    walk(&mut run, stops, &[ALONG[0], ALONG[1], TRIGGER], &mut |_| {});
    let gate = |run: &Run| behaviour(run, GATE) != "wait to be opened";
    let out = fight_to(
        &mut run,
        stops,
        &FOES,
        &FIGHT_WATCH,
        Vec3::new(-100.0, 7.7, -238.0),
        12000,
        &gate,
    );
    (run, out)
}

/// openspec AS.705: Setup_001's fight by its own trigger. Down the start
/// area's conveyors to the trigger at the second's foot, the Troll comes
/// down his path and shoots and the three Fire Chompies in the yard wake;
/// with them beaten the pipe sends five more one at a time; with all
/// beaten the controller takes itself off and the gate lowers. Nothing
/// stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_first_fight_opens_the_start_areas_gate() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let (run, out) = fought_open(&mut stops);
    for e in &out.log {
        println!("  {e:?}");
    }
    println!("clones {:?}", out.clones);
    println!(
        "ended {} at step {}, health {:?}, at {}",
        out.ended,
        run.steps,
        out.health,
        run.hero().pivot
    );
    assert!(out.ended, "the gate opened");
    assert_eq!(out.topped, 0, "the first fight on his own health");
    assert_eq!(behaviour(&run, GATE), "lower spikes");
    for f in FOES {
        assert!(first_in(&out.log, f, &["removed"]).is_some(), "{f} beaten");
    }
    assert!(first_in(&out.log, "Setup_001_Controller", &["removed"]).is_some());
    assert!(
        out.clones.get("Troll_BFG_Bullet").copied().unwrap_or(0) > 0,
        "the Troll shoots"
    );

    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// What [`guacamole::level_203::START`] lists past the gate.
const PAST_THE_GATE: [&str; 7] = [
    "new_conveyor(2)",
    "new_conveyor(3)",
    "reset_point_ON_2",
    "reset_point_OFF_2",
    "TeleporterStart_introduction",
    "TeleporterEnd_introduction",
    "TeleporterHelper",
];

/// Past the gate: the two conveyors east, then south onto the introduction
/// teleporter's start.
const PAST_GATE: [(f32, f32); 3] = [(-87.0, -219.6), (-73.6, -226.8), (-73.7, -249.0)];

/// Where the introduction teleporter sets him down: its end's place.
const TELEPORTER_END: Vec3 = Vec3::new(-10.811, 2.346, -245.256);

/// openspec AS.706: past the opened gate, along the next two conveyors
/// onto the introduction teleporter's start, which carries him to its end
/// on the lower walkway. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_introduction_teleporter_takes_him_on() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let (mut run, out) = fought_open(&mut stops);
    assert!(out.ended, "the gate opened");
    let mut carried: HashMap<&str, bool> = HashMap::new();
    walk(&mut run, &mut stops, &PAST_GATE, &mut |run| {
        for c in &PAST_THE_GATE[..2] {
            *carried.entry(c).or_default() |= behaviour(run, c) == "escalate";
        }
        for r in &PAST_THE_GATE[2..4] {
            *carried.entry(r).or_default() |=
                !matches!(behaviour(run, r).as_str(), "-" | "asleep" | "removed");
        }
    });
    for c in &PAST_THE_GATE[..4] {
        assert!(carried[c], "{c} ran as he passed");
    }
    let start = run.steps;
    let mut arrived = None;
    // 300 steps: Setup_002's first Fire Chompy reaches him after that
    // (AS.765) and its blast moves him.
    for _ in 0..300u32 {
        still(&mut run, &mut stops, [false; 4]);
        if arrived.is_none() && run.hero().pivot.distance(TELEPORTER_END) < 1.0 {
            arrived = Some(run.steps - start);
        }
    }
    let at = run.hero().pivot;
    println!("arrived after {arrived:?} steps, at {at}");
    assert!(arrived.is_some(), "carried to its end");
    assert!(at.distance(TELEPORTER_END) < 1.0, "stays there: {at}");
    assert!(run.hero().footing.supported, "on the ground");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The name of the template `h` was cloned from, `""` for none.
fn template_of(run: &Run, h: guac_script::Handle) -> String {
    run.world
        .actor(h)
        .and_then(|a| a.template)
        .and_then(|t| run.vm.program().name_of(t).map(str::to_owned))
        .unwrap_or_default()
}

/// His health topped up to 270 below 90 (a kid's food: a level-1 hero
/// standing in a fight outlasts none of it); true when it did.
fn top_up(run: &mut Run) -> bool {
    match run.minion {
        Some(m) if run.health().is_some_and(|h| h > 0.0 && h < 90.0) => {
            guacamole::scripts::set_health(&mut run.vm, m, 270)
        }
        _ => false,
    }
}

/// In the yard in the riveter Troll's line, past Setup_001's trigger.
const IN_THE_YARD: (f32, f32) = (-101.0, -234.0);

/// openspec AS.766, AS.787: Setup_001's fight with him standing in the
/// yard in the riveter Troll's line. The Chompy pipe by the gate launches
/// the controller's five, two flame clones at its node each time; each of
/// the Troll's bullets runs its own STARTUP (its glow clone) and flies on
/// the scripts' projectile manager, which hurts him with one that meets
/// him and takes every bullet off once it's done.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_first_fights_pipe_flames_and_the_trolls_shots_land() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = past_intro(&mut stops);
    walk(
        &mut run,
        &mut stops,
        &[ALONG[0], ALONG[1], TRIGGER, IN_THE_YARD],
        &mut |_| {},
    );
    let pipe = run.placement("GasJet_Pipe(13)");
    let mut seen = std::collections::HashSet::new();
    let mut bullets: Vec<(guac_script::Handle, u32)> = Vec::new();
    let (mut glows, mut flames, mut launches, mut hits, mut topups) = (0, 0, 0, 0, 0);
    let mut was_launching = false;
    let mut hp = run.health();
    let mut flying: Vec<guac_script::Handle> = Vec::new();
    for _ in 0..2400u32 {
        still(&mut run, &mut stops, [false; 4]);
        for h in run.world.clones() {
            if !seen.insert(h) {
                continue;
            }
            let t = template_of(&run, h);
            match t.as_str() {
                "Troll_BFG_Bullet" => {
                    bullets.push((h, run.steps));
                    flying.push(h);
                }
                "Troll_BFG_BulletGlow" => glows += 1,
                t if t.starts_with("203_Chompy_Pipe_Fire") => flames += 1,
                _ => {}
            }
        }
        let launching = run.vm.local(pipe, "state") == Some(guac_script::Value::Int(1));
        launches += u32::from(launching && !was_launching);
        was_launching = launching;
        // A bullet taken off this step within reach of him as his health
        // falls is a shot that met him.
        let now = run.health();
        let fell = now.zip(hp).is_some_and(|(n, h)| n < h);
        let me = run.hero().pivot;
        flying.retain(|h| {
            let a = run.world.actor(*h);
            let gone = a.is_none_or(|a| a.removed);
            if gone && fell && a.is_some_and(|a| a.position.distance(me) < 2.5) {
                hits += 1;
            }
            !gone
        });
        hp = now;
        if top_up(&mut run) {
            topups += 1;
            hp = run.health();
        }
        if launches >= 5 && hits >= 1 && run.vm.removed(run.placement("Setup_001_Controller")) {
            break;
        }
    }
    // Every bullet out 2 s or more is off: none left in the world.
    for _ in 0..150u32 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let left = bullets
        .iter()
        .filter(|(h, _)| run.world.actor(*h).is_some_and(|a| !a.removed))
        .count();
    println!(
        "launches {launches}, flames {flames}, bullets {}, glows {glows}, shots that met him {hits}, left {left}, top-ups {topups}, step {}",
        bullets.len(),
        run.steps
    );
    assert_eq!(launches, 5, "the pipe's five");
    assert!(flames >= 2 * launches, "two flames a launch: {flames}");
    assert!(!bullets.is_empty(), "the Troll shoots");
    assert_eq!(glows, bullets.len(), "each bullet's own STARTUP");
    assert!(hits >= 1, "a shot hurts him");
    assert_eq!(left, 0, "every bullet taken off");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Setup_002's fight (`level_203::WAY_2`): the nine Fire Chompies.
const CHOMPIES_2: [&str; 9] = [
    "Enemy_Chompy_Fire(70)",
    "Enemy_Chompy_Fire(71)",
    "Enemy_Chompy_Fire(72)",
    "Enemy_Chompy_Fire(18)",
    "Enemy_Chompy_Fire(19)",
    "Enemy_Chompy_Fire(20)",
    "Enemy_Chompy_Fire(21)",
    "Enemy_Chompy_Fire(22)",
    "Enemy_Chompy_Fire(23)",
];

/// Setup_002's lobber, on the ledge past the lower gate's side ramp.
const LOBBER: &str = "Enemy_PandoranLobber(1)";

/// The lower walkway's gate.
const GATE_2: &str = "enemy_gate_lower_conveyor_01";

/// Down the side ramp west of the gate into the trench below the lobber's
/// ledge, where its sight clears the ledge's lip.
const DOWN_THE_RAMP: [(f32, f32); 3] = [(-15.0, -256.0), (-15.0, -266.0), (-15.0, -272.0)];

/// The trench's south end under the lobber's ledge, 8.5 m from its spot.
const TRENCH_END: (f32, f32) = (-15.0, -284.3);

/// Back from the trench up the ramp and through the opened gate to the
/// reset point at the foot of the conveyor under the lower crushers.
const THROUGH_THE_GATE: [(f32, f32); 4] =
    [(-15.0, -280.0), (-15.0, -262.0), (-12.0, -256.0), RESET_AB];

/// openspec AS.765, AS.990, AS.1001: the lower walkway past the
/// introduction teleporter, by his own play from its end. As he lands the
/// start's sets are taken off, the lower crushers are back on their timer
/// and the Molekin by the first crusher talks; Setup_002's controller sends
/// its nine Fire Chompies out of its pipe (two flames a launch) and they're
/// fought down; its lobber, woken, throws its bombs at him once he's down
/// the side ramp in its sight; its gate waits on it. At the trench's end
/// under its ledge a bomb that meets him sticks (`PandoranLobber_BombSticky`)
/// and blows up on its timer for the lobber's own damage, 55-62 (the TV's
/// run lost 56-60 a bomb), unless his armour turns it (AS.992: the hurt's
/// own roll, which a listing's change moves), when the next is let blow;
/// the next he shakes off by mashing the top face
/// button (the gesture its manager asks), it's thrown back and kills the
/// lobber, the controller ends and the gate lowers its spikes, and he walks
/// back up and through it, then up the conveyor under crushers a and b while
/// both are up (AS.1261). No put on the ledge, nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_lower_walkways_fight_then_its_gate_by_his_own_play() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let run = through_the_lower_gate(&mut stops);
    println!("through at {} step {}", run.hero().pivot, run.steps);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The way [`level_203s_lower_walkways_fight_then_its_gate_by_his_own_play`]
/// walks, each of its checks on the way: from the level's start by his own
/// play through the lower walkway's gate onto the conveyor past it.
fn through_the_lower_gate(stops: &mut Vec<String>) -> Run {
    let (mut run, out) = fought_open(stops);
    assert!(out.ended, "the first gate opened");
    walk(&mut run, stops, &PAST_GATE, &mut |_| {});
    for _ in 0..60u32 {
        still(&mut run, stops, [false; 4]);
    }
    assert!(run.hero().pivot.distance(TELEPORTER_END) < 1.5, "landed");
    // The start's clean-up: its conveyors and crushers off.
    for n in ["new_conveyor", "203_Crusher_begining_a", "molekin_at_start"] {
        assert_eq!(behaviour(&run, n), "removed", "{n} taken off");
    }
    let mut seen = std::collections::HashSet::new();
    let mut flames = 0;
    let watched = ["Setup_002_Controller", "GasJet_Pipe(14)", GATE_2, LOBBER];
    let chompies_gone = |run: &Run| CHOMPIES_2.iter().all(|n| behaviour(run, n) == "removed");
    let fight = fight_to(
        &mut run,
        stops,
        &CHOMPIES_2,
        &watched,
        TELEPORTER_END,
        6000,
        &|run| chompies_gone(run),
    );
    for e in &fight.log {
        println!("  {e:?}");
    }
    for h in run.world.clones() {
        if seen.insert(h) && template_of(&run, h).starts_with("203_Chompy_Pipe_Fire") {
            flames += 1;
        }
    }
    println!(
        "Chompies beaten {} at step {}, health {:?}, topped {}, pipe flames {flames}",
        fight.ended, run.steps, fight.health, fight.topped
    );
    assert!(fight.ended, "the nine beaten");
    assert_eq!(fight.topped, 0, "the walkway's fight on his own health");
    assert!(flames >= 18, "two flames a launch: {flames}");
    assert!(
        first_in(&fight.log, LOBBER, &["idle"]).is_some(),
        "the lobber woken"
    );
    assert_eq!(
        behaviour(&run, GATE_2),
        "wait to be opened",
        "it waits on the lobber"
    );
    // Down the side ramp into the lobber's sight: it throws its bombs at him.
    let seen_lobber: std::cell::RefCell<Vec<String>> = Default::default();
    let (talked, dropped) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let mut each = |run: &Run| {
        if behaviour(run, "molekin_first_crusher") == "norticus end talker" {
            talked.set(true);
        }
        if behaviour(run, "203_Crusher_lower_a") == "drop" {
            dropped.set(true);
        }
        let b = behaviour(run, LOBBER);
        let mut s = seen_lobber.borrow_mut();
        if s.last() != Some(&b) {
            s.push(b);
        }
    };
    walk(&mut run, stops, &DOWN_THE_RAMP, &mut each);
    let before = run.health();
    for _ in 0..600u32 {
        still(&mut run, stops, [false; 4]);
        each(&run);
        top_up(&mut run);
    }
    println!(
        "the lobber {:?}, him {before:?} -> {:?}",
        seen_lobber.borrow(),
        run.health()
    );
    assert!(
        seen_lobber.borrow().iter().any(|b| b == "throwbomb"),
        "it throws its bombs at him"
    );
    assert_eq!(behaviour(&run, GATE_2), "wait to be opened");
    // To the trench's end under its ledge (AS.990).
    walk(&mut run, stops, &[TRENCH_END], &mut each);
    let stuck = |run: &Run| {
        run.world.clones().into_iter().any(|h| {
            run.world.name(h) == "PandoranLobber_BombSticky"
                && run.world.actor(h).is_some_and(|a| !a.removed)
        })
    };
    // The bombs that stick, let blow (AS.1001) on his full health until one
    // hurts him. A blast his armour turns takes nothing: `Combat - Hurt
    // Creature` rolls half his armour as a percent against a draw of 100 for
    // every hit (its `am immune` 2, a shield icon), so which bomb lands
    // moves with the session's draws.
    if let Some(m) = run.minion {
        guacamole::scripts::set_health(&mut run.vm, m, 270);
    }
    let mut blasts = Vec::new();
    let mut was_stuck = false;
    for _ in 0..3600u32 {
        let before = run.health();
        still(&mut run, stops, [false; 4]);
        let now = stuck(&run);
        if was_stuck && !now {
            blasts.push((before, run.health()));
            if run.health() != before {
                break;
            }
        }
        was_stuck = now;
    }
    println!("sticky bombs blown: {blasts:?}");
    let Some(&(Some(before), Some(after))) = blasts.last() else {
        panic!("a bomb stuck and blew, his health read: {blasts:?}")
    };
    assert!(
        (55.0..=62.0).contains(&(before - after)),
        "the blast hurts him as on the TV: {before} -> {after}"
    );
    assert!(
        blasts.len() <= 3 && blasts[..blasts.len() - 1].iter().all(|(b, a)| b == a),
        "only his armour turns one: {blasts:?}"
    );
    top_up(&mut run);
    // The next, shaken off: the top face button mashed while it's on him.
    let mut thrown_at = None;
    let mut gone_at = None;
    for k in 0..2400u32 {
        let on = stuck(&run);
        let mash = on && k % 8 < 2;
        if on && thrown_at.is_none() {
            thrown_at = Some(k);
        }
        still(&mut run, stops, [false, false, false, mash]);
        each(&run);
        top_up(&mut run);
        if behaviour(&run, LOBBER) == "removed" && gone_at.is_none() {
            gone_at = Some(k);
        }
        if behaviour(&run, GATE_2) != "wait to be opened" {
            break;
        }
    }
    println!(
        "a bomb stuck at {thrown_at:?}, the lobber gone at {gone_at:?}, the gate {} at step {}",
        behaviour(&run, GATE_2),
        run.steps
    );
    assert!(thrown_at.is_some(), "another bomb stuck");
    assert!(gone_at.is_some(), "the lobber beaten by its own bomb");
    assert_eq!(
        behaviour(&run, "Setup_002_Controller"),
        "removed",
        "the controller off"
    );
    assert_eq!(behaviour(&run, GATE_2), "lower spikes");
    walk(&mut run, stops, &THROUGH_THE_GATE, &mut each);
    // From the reset point up the conveyor under crushers a and b
    // while both are up, as a kid waits for them (AS.1261: walked as they
    // came, each put him back 60-65 down, twice a pass).
    let lost_ab = cross_both(
        &mut run,
        stops,
        &[(-4.3, -270.0), (-4.3, -290.0)],
        &mut each,
    );
    assert_eq!(lost_ab, 0.0, "under crushers a and b while they're up");
    let (molekin, crushed) = (talked.get(), dropped.get());
    println!(
        "through at {} step {}, molekin talked {molekin}, crusher dropped {crushed}",
        run.hero().pivot,
        run.steps
    );
    assert!(
        run.hero().pivot.z < -285.0,
        "past the gate and the crushers"
    );
    assert!(molekin, "the Molekin by the first crusher talks");
    assert!(crushed, "the lower crushers on their timer");
    run
}

/// The platform at the top of the conveyor past the lower gate, its way on
/// held by the first conveyor block and its handrail.
const UP_TO_THE_PLATFORM: [(f32, f32); 3] = [(-4.3, -270.0), (-4.3, -290.0), (-6.0, -296.0)];

/// Off the platform's west edge onto the lobber's ledge, 9.5 m down, and
/// onto its floor button.
const ONTO_THE_BUTTON: [(f32, f32); 2] = [(-12.0, -293.0), (-15.8, -291.3)];

/// Off the ledge into the trench, up its side ramp and the walkway, up the
/// conveyor to the platform again and down the ramp west to the reset point
/// before the third crusher.
const BACK_ROUND_AND_WEST: [(f32, f32); 11] = [
    (-15.0, -280.0),
    (-15.0, -262.0),
    (-12.0, -256.0),
    (-4.3, -256.0),
    (-4.3, -270.0),
    (-4.3, -290.0),
    (-6.0, -296.0),
    (-10.0, -302.0),
    (-20.0, -302.0),
    (-25.0, -302.5),
    (-27.6, -302.4),
];

/// Under the third crusher and up the next conveyor to the fourth's foot.
const UNDER_C: [(f32, f32); 3] = [(-28.0, -312.0), (-28.0, -318.0), (-28.0, -322.0)];

/// Under the fourth crusher, west along the walk and down into Setup_003's
/// yard by its first trigger.
const UNDER_D: [(f32, f32); 5] = [
    (-28.0, -332.0),
    (-33.0, -332.0),
    (-36.0, -332.0),
    (-40.0, -332.0),
    (-38.0, -330.0),
];

/// Setup_003's foes (`level_203::WAY_3`).
const FOES_3: [&str; 6] = [
    "Enemy_PandoranLobber(2)",
    "Enemy_PandoranLobber(3)",
    "Enemy_Shield_Swarmer(1)",
    "Enemy_Shield_Swarmer(2)",
    "Enemy_Shield_Swarmer(3)",
    "Enemy_Shield_Swarmer(4)",
];

/// The second gate, Setup_003's.
const GATE_3: &str = "enemy_gate_second_blocker_b";

/// Through the second gate and down the conveyor to the lower floor, by
/// Setup_004's trigger at its foot.
const DOWN_TO_THE_FLOOR: [(f32, f32); 3] = [(-41.0, -300.0), (-41.0, -292.0), (-41.0, -286.0)];

/// Stands him toward `at` (still once within 0.6 m, so a conveyor under him
/// doesn't carry him off) until `done` holds; fails past `cap` steps.
fn hold_until(
    run: &mut Run,
    stops: &mut Vec<String>,
    at: (f32, f32),
    cap: u32,
    done: &mut dyn FnMut(&Run) -> bool,
) -> u32 {
    for k in 0..cap {
        if done(run) {
            return k;
        }
        let me = run.hero().pivot;
        let off = Vec3::new(at.0 - me.x, 0.0, at.1 - me.z);
        run.bench.view = off.x.atan2(off.z).to_degrees();
        run.bench.hold_view = true;
        let push = if off.length() > 0.6 { 1.0 } else { 0.0 };
        step(run, stops, Stick::new(0.0, push), [false; 4]);
    }
    panic!("held at {at:?} {cap} steps for nothing");
}

/// The reset point before crushers a and b, where one of them puts him back.
const RESET_AB: (f32, f32) = (-4.3, -255.5);

/// Holds him at [`RESET_AB`] until crushers a and b stand at their top at
/// once (after either was seen below), then walks `goals` under them.
/// Returns his health lost on the way.
fn cross_both(
    run: &mut Run,
    stops: &mut Vec<String>,
    goals: &[(f32, f32)],
    each: &mut dyn FnMut(&Run),
) -> f32 {
    let up = |run: &Run| {
        ["203_Crusher_lower_a", "203_Crusher_lower_b"]
            .iter()
            .all(|c| crusher_y(run, c) >= 11.2)
    };
    let mut below = !up(run);
    let waited = hold_until(run, stops, RESET_AB, 3000, &mut |run| {
        each(run);
        let u = up(run);
        let arrived = u && below;
        below |= !u;
        arrived
    });
    let before = run.health().unwrap_or(0.0);
    walk(run, stops, goals, each);
    let lost = before - run.health().unwrap_or(0.0);
    println!("crushers a and b up after {waited} steps, crossed losing {lost}");
    lost
}

/// A crusher's head height now.
fn crusher_y(run: &Run, name: &str) -> f32 {
    at(run, name).y
}

/// Holds him at `wait` until `crusher` rises to its top (within 0.3 m of
/// `top`), then walks `goals` under it while it holds there (a crusher comes
/// down on a hero under it: hurt and put back at the reset point he last
/// passed, by its own damage zone). Returns his health lost on the way.
fn cross_under(
    run: &mut Run,
    stops: &mut Vec<String>,
    crusher: &str,
    top: f32,
    wait: (f32, f32),
    goals: &[(f32, f32)],
) -> f32 {
    let mut below = crusher_y(run, crusher) < top - 0.3;
    let waited = hold_until(run, stops, wait, 1500, &mut |run| {
        let up = crusher_y(run, crusher) >= top - 0.3;
        let arrived = up && below;
        below |= !up;
        arrived
    });
    let before = run.health().unwrap_or(0.0);
    walk(run, stops, goals, &mut |_| {});
    let lost = before - run.health().unwrap_or(0.0);
    println!("{crusher} up after {waited} steps, crossed losing {lost}");
    lost
}

/// The run [`through_the_lower_gate`] leaves, up past the platform by the
/// first conveyor block's button, back under crushers a and b while both
/// are up, west under the third and fourth crushers
/// and through Setup_003's fight to its gate's opening: what it did.
fn to_the_second_gate(stops: &mut Vec<String>) -> (Run, Fought) {
    let mut run = through_the_lower_gate(stops);
    let blocker = "drill_block_conveyor_blocker_a";
    let rail = "drill_block_small_handrail_a";
    let (b0, r0) = (at(&run, blocker).y, at(&run, rail).y);
    walk(&mut run, stops, &UP_TO_THE_PLATFORM[1..], &mut |_| {});
    // The ramp west held by the handrail: 3 s of the stick at it.
    for _ in 0..180u32 {
        let me = run.hero().pivot;
        run.bench.view = (-10.0 - me.x).atan2(-302.0 - me.z).to_degrees();
        run.bench.hold_view = true;
        step(&mut run, stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    let held = run.hero().pivot;
    println!("held on the platform at {held}");
    assert!(held.x > -8.0 && held.y > 7.0, "the ramp west held: {held}");
    assert_eq!(behaviour(&run, blocker), "wait for trigger");
    let mut pan = false;
    walk(&mut run, stops, &ONTO_THE_BUTTON, &mut |run| {
        pan |= behaviour(run, "button_first_conveyor_block") == "simple camera pan";
    });
    hold_until(&mut run, stops, ONTO_THE_BUTTON[1], 600, &mut |run| {
        pan |= behaviour(run, "button_first_conveyor_block") == "simple camera pan";
        behaviour(run, blocker) == "wait forever" && behaviour(run, rail) == "wait forever"
    });
    let (b1, r1) = (at(&run, blocker).y, at(&run, rail).y);
    println!("the button: pan {pan}, blocker {b0} -> {b1}, rail {r0} -> {r1}");
    assert!(pan, "its pan to the block");
    assert!(
        (b0 - b1 - 3.35).abs() < 0.1,
        "the block 11 ft down: {b0} -> {b1}"
    );
    assert!(
        (r1 - r0 - 2.44).abs() < 0.1,
        "its rail 8 ft up: {r0} -> {r1}"
    );
    top_up(&mut run);
    let mut started = false;
    let mut start = |run: &Run| {
        started |= behaviour(run, "trigger_lower_crushers_no_reset_00") == "start crushers";
    };
    walk(&mut run, stops, &BACK_ROUND_AND_WEST[..3], &mut start);
    walk(&mut run, stops, &[RESET_AB], &mut start);
    let lost_ab = cross_both(&mut run, stops, &BACK_ROUND_AND_WEST[4..6], &mut start);
    walk(&mut run, stops, &BACK_ROUND_AND_WEST[6..], &mut start);
    assert_eq!(lost_ab, 0.0, "back under crushers a and b while they're up");
    assert!(started, "the ramp's trigger starts crushers c and d");
    top_up(&mut run);
    let lost_c = cross_under(
        &mut run,
        stops,
        "203_Crusher_lower_c",
        11.59,
        (-27.6, -302.4),
        &UNDER_C,
    );
    let lost_d = cross_under(
        &mut run,
        stops,
        "203_Crusher_lower_d",
        16.78,
        UNDER_C[2],
        &UNDER_D,
    );
    assert_eq!((lost_c, lost_d), (0.0, 0.0), "under each while it's up");
    // Each shield's behaviour while it's out, by its handle.
    let shields: std::cell::RefCell<HashMap<guac_script::Handle, String>> = Default::default();
    let gate = |run: &Run| {
        for h in run.world.clones() {
            if template_of(run, h) == "shield_swarmer_shield"
                && run.world.actor(h).is_some_and(|a| !a.removed)
            {
                let b = run.vm.placement_of(h).and_then(|id| run.vm.behaviour(id));
                shields
                    .borrow_mut()
                    .insert(h, b.unwrap_or("-").to_ascii_lowercase());
            }
        }
        behaviour(run, GATE_3) != "wait to be opened"
    };
    // Eruptor keeps clear of the swarmers and lobs (AS.2330): pressed
    // against one, his lob flies on through it.
    let fought = fight_clear_to(
        &mut run,
        stops,
        &FOES_3,
        &["Setup_003_Controller", GATE_3],
        Vec3::new(-41.0, 0.3, -305.0),
        9000,
        &gate,
        2.5,
    );
    let shields: Vec<String> = shields.into_inner().into_values().collect();
    println!("shields {shields:?}");
    assert_eq!(shields.len(), 4, "a shield each");
    assert!(
        shields.iter().all(|b| b == "disabled"),
        "each shield's own script: {shields:?}"
    );
    (run, fought)
}

/// openspec AS.992: past the lower gate to the second gate, by his own play.
/// Up the conveyor the platform's way on is held; he drops onto the lobber's
/// ledge and its floor button, whose pan plays as the first conveyor block
/// slides 11 ft down and its handrail 8 ft up; back up by the trench he goes down the
/// ramp west, whose trigger starts the third and fourth crushers, and under
/// each while it's up; in the yard Setup_003's trigger wakes the four
/// shield swarmers (each with its shield, which runs its own script) and
/// sends the two lobbers in; with all six beaten the second gate lowers its
/// spikes and he walks through. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_past_the_lower_gate_to_the_second_gate_by_his_own_play() {
    past_the_lower_gate_to_the_second_gate();
}

/// The same walk on the session's draw stream 1 (openspec AS.2330), where
/// the yard is dearest: pressed into the swarmers as before, Eruptor's lobs
/// passing them, it took three top-ups; standing clear, one.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_past_the_lower_gate_to_the_second_gate_on_another_stream() {
    STREAM.set(Some(1));
    past_the_lower_gate_to_the_second_gate();
}

fn past_the_lower_gate_to_the_second_gate() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let (mut run, out) = to_the_second_gate(&mut stops);
    for e in &out.log {
        println!("  {e:?}");
    }
    println!(
        "ended {} at step {}, health {:?}, topped {}, clones {:?}",
        out.ended, run.steps, out.health, out.topped, out.clones
    );
    assert!(out.ended, "the second gate opened");
    // AS.1261: level-1 Eruptor doesn't win the yard on his own health: with
    // no top-up, from 290 at the stretch's start, the lobbers' bombs (55-56)
    // and the swarmers' swings (28-33) took him out. The top-ups are the debt
    // this test carries, bounded so a harder yard shows: one or two over the
    // five draw streams, on f6af0773's driver and engine (1, 2, 1, 2, 1) and
    // on this one (AS.2330: 1, 1, 2, 2, 1).
    assert!(out.topped <= 2, "the yard's top-ups: {}", out.topped);
    assert_eq!(behaviour(&run, GATE_3), "lower spikes");
    for f in FOES_3 {
        assert!(first_in(&out.log, f, &["removed"]).is_some(), "{f} beaten");
    }
    for s in &FOES_3[2..] {
        assert!(
            first_in(&out.log, s, &["shield down"]).is_some(),
            "{s} planted its shield"
        );
    }
    walk(&mut run, &mut stops, &DOWN_TO_THE_FLOOR[..2], &mut |_| {});
    println!("through at {} step {}", run.hero().pivot, run.steps);
    assert!(run.hero().pivot.z > -295.0, "past the second gate");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Setup_004's foes (`level_203::WAY_4`): the flamethrower and its Chompies.
const FOES_4: [&str; 15] = [
    "_Enemy_Flamethrower(1)",
    "Enemy_Chompy_Fire(62)",
    "Enemy_Chompy_Fire(63)",
    "Enemy_Chompy_Fire(64)",
    "Enemy_Chompy_Fire(65)",
    "Enemy_Chompy_Fire(24)",
    "Enemy_Chompy_Fire(25)",
    "Enemy_Chompy_Fire(26)",
    "Enemy_Chompy_Fire(27)",
    "Enemy_Chompy_Fire(28)",
    "Enemy_Chompy_Fire(29)",
    "Enemy_Chompy_Fire(58)",
    "Enemy_Chompy_Fire(59)",
    "Enemy_Chompy_Fire(60)",
    "Enemy_Chompy_Fire(61)",
];

/// Round the lower floor's channel by its west end to the jump pad, onto
/// it, and off its arc on the shelf to the second conveyor block's button.
const TO_THE_PAD: [(f32, f32); 6] = [
    (-50.0, -262.0),
    (-50.0, -245.0),
    (-50.0, -232.0),
    (-40.0, -231.0),
    (-30.0, -231.0),
    (-23.3, -230.5),
];

/// openspec AS.992: down to the lower floor, by his own play from the
/// second gate. The flamethrower's reveal plays as he comes down, Setup_004
/// sends its 14 Fire Chompies out of pipes (8) and (9), each pipe throwing
/// along its own facing onto the floor (AS.1230: off its facing, pipe (8)'s
/// flew off the floor's north edge and fell out of the level), the
/// flamethrower burns him; with all beaten the jump pad's activator pans
/// and wakes the pad, which throws him up onto the shelf, where the second
/// conveyor block's button pans to it as it slides down. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_lower_floors_fight_then_the_pad_to_the_second_button_by_his_own_play() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let (mut run, out) = to_the_second_gate(&mut stops);
    assert!(out.ended, "the second gate opened");
    let mut scene = false;
    walk(&mut run, &mut stops, &DOWN_TO_THE_FLOOR, &mut |run| {
        scene |= behaviour(run, "IGC_Flamethrower") == "cutscene out";
    });
    let lowest: std::cell::RefCell<HashMap<&str, f32>> = Default::default();
    let pad = "_Jumpad_Activator_lower_transition";
    let done = |run: &Run| {
        let mut low = lowest.borrow_mut();
        for f in &FOES_4[1..] {
            let h = run.placed(f).0;
            if let (Some(id), Some(a)) = (run.vm.placement_of(h), run.world.actor(h))
                && !run.vm.removed(id)
                && !run.vm.asleep(id)
            {
                let e = low.entry(f).or_insert(a.position.y);
                *e = e.min(a.position.y);
            }
        }
        behaviour(run, pad) == "removed"
    };
    // Stood among them with the stick let go until one of them hurts him
    // (openspec AS.2150): fought from the off, the session's draws decide
    // whether the flame or a bite lands before they fall, and with 203's
    // spike rows whole at each wake none did. A stall, no foe awake within
    // 20 m for 600 steps, fails here.
    let on_the_floor = run.health().unwrap_or(0.0);
    let (mut hurt_to, mut alone) = (on_the_floor, 0u32);
    for _ in 0..3000 {
        done(&run);
        hurt_to = hurt_to.min(run.health().unwrap_or(hurt_to));
        if hurt_to < on_the_floor {
            break;
        }
        let me = run.hero().pivot;
        let near = FOES_4.iter().any(|f| {
            let h = run.placed(f).0;
            run.vm
                .placement_of(h)
                .is_some_and(|id| !run.vm.removed(id) && !run.vm.asleep(id))
                && run
                    .world
                    .actor(h)
                    .is_some_and(|a| a.position.distance(me) < 20.0)
        });
        alone = if near { 0 } else { alone + 1 };
        assert!(alone < 600, "no foe near him on the floor at {me}");
        still(&mut run, &mut stops, [false; 4]);
    }
    println!(
        "stood among them: {on_the_floor} to {hurt_to} by step {}",
        run.steps
    );
    let fought = fight_to(
        &mut run,
        &mut stops,
        &FOES_4,
        &["Setup_004_Controller", "IGC_Flamethrower", pad],
        Vec3::new(-41.0, -7.2, -270.0),
        12000,
        &done,
    );
    for e in &fought.log {
        println!("  {e:?}");
    }
    let low = lowest.borrow().clone();
    println!(
        "ended {} at step {}, health {:?}, topped {}, lowest {low:?}",
        fought.ended, run.steps, fought.health, fought.topped
    );
    assert!(
        scene || first_in(&fought.log, "IGC_Flamethrower", &["removed"]).is_some(),
        "the reveal played"
    );
    assert!(fought.ended, "the pad's activator done");
    // AS.1261: the flame's 9-12 every 15 steps; bounded as the yard's are.
    assert!(
        fought.topped <= 2,
        "the lower floor's top-ups: {}",
        fought.topped
    );
    for f in FOES_4 {
        assert!(
            first_in(&fought.log, f, &["removed"]).is_some(),
            "{f} beaten"
        );
    }
    assert_eq!(low.len(), 14, "each Chompy came out: {low:?}");
    for (f, y) in &low {
        assert!(*y > -9.0, "{f} on the floor, not fallen off it: {y}");
    }
    assert!(
        hurt_to.min(fought.health.1) < on_the_floor,
        "the fight hurts him: {on_the_floor} to {hurt_to}, then {:?}",
        fought.health
    );
    top_up(&mut run);
    let mut top = f32::MIN;
    walk(&mut run, &mut stops, &TO_THE_PAD, &mut |_| {});
    let (mut pan, mut lowered) = (false, false);
    let button = "button_second_conveyor_block";
    let mut each = |run: &Run| {
        top = top.max(run.hero().pivot.y);
        pan |= behaviour(run, button) == "simple camera pan";
        lowered |= behaviour(run, "drill_block_conveyor_blocker_b") == "slide_barrier_down";
    };
    walk(
        &mut run,
        &mut stops,
        &[(-17.0, -231.0), (-11.0, -230.6)],
        &mut each,
    );
    for _ in 0..240u32 {
        still(&mut run, &mut stops, [false; 4]);
        each(&run);
    }
    println!(
        "on the shelf at {} (top {top}), pan {pan}, blocker {}, step {}",
        run.hero().pivot,
        behaviour(&run, "drill_block_conveyor_blocker_b"),
        run.steps
    );
    assert!(run.hero().pivot.y > 5.0, "up on the shelf");
    assert!(pan && lowered, "the second block's button");
    assert_eq!(
        behaviour(&run, "drill_block_conveyor_blocker_b"),
        "wait forever"
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1262: crushers a and b from their reset point (a: 5 s a
/// cycle, at its top 2 s; b: 6.5 s), a walk up the conveyor started at each
/// quarter second of a's cycle, his health full before each: every hurt
/// comes with him under a crusher whose drawn head is down on him (16 ft
/// along the conveyor, its pivot under 4.5 m), and most walks lose nothing.
/// Each crusher's damage zone (12 x 22 ft, spawned at facing 0 and hung on
/// its crusher, which faces 90) is read turned with its crusher, as it's
/// drawn: read at 0 its 22 ft lay along the conveyor, past the drawn head on
/// each side, and walks were hit at a's spot with a at its top and b down
/// 4.4 m away.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_crushers_a_and_b_hurt_only_under_their_heads() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = through_the_lower_gate(&mut stops);
    walk(&mut run, &mut stops, &[RESET_AB], &mut |_| {});
    let ab = ["203_Crusher_lower_a", "203_Crusher_lower_b"];
    let mut clean = 0;
    let mut wrong = Vec::new();
    for d in (0..300u32).step_by(15) {
        // a's rise: up from its base.
        let (mut last, mut low) = (crusher_y(&run, ab[0]), false);
        hold_until(&mut run, &mut stops, RESET_AB, 1200, &mut |run| {
            let y = crusher_y(run, ab[0]);
            low |= y < 4.0;
            let up = low && y > last + 0.001;
            last = y;
            up
        });
        let mut waited = 0;
        hold_until(&mut run, &mut stops, RESET_AB, d + 1, &mut |_| {
            waited += 1;
            waited > d
        });
        if let Some(m) = run.minion {
            guacamole::scripts::set_health(&mut run.vm, m, 290);
        }
        let mut hp = run.health().unwrap_or(0.0);
        let mut was = run.hero().pivot.z;
        let mut hurts = Vec::new();
        walk(
            &mut run,
            &mut stops,
            &[(-4.3, -270.0), (-4.3, -290.0)],
            &mut |run| {
                let now = run.health().unwrap_or(0.0);
                // Where he stood as the step began: a crusher's hurt puts
                // him back at the reset point in the same step.
                let z = std::mem::replace(&mut was, run.hero().pivot.z);
                if now < hp {
                    let under = ab.iter().any(|c| {
                        let at = at(run, c);
                        (z - at.z).abs() <= 2.44 + 0.6 && at.y < 4.5
                    });
                    hurts.push((z, crusher_y(run, ab[0]), crusher_y(run, ab[1]), under));
                }
                hp = now;
            },
        );
        println!("{d} steps after a rose: hurts {hurts:?}");
        clean += usize::from(hurts.is_empty());
        wrong.extend(hurts.into_iter().filter(|h| !h.3).map(|h| (d, h)));
        run.put(Vec3::new(RESET_AB.0, 2.4, RESET_AB.1), 180.0);
        for _ in 0..30 {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    println!("clean {clean} of 20");
    assert!(wrong.is_empty(), "hurt clear of the heads: {wrong:?}");
    assert!(clean >= 12, "clean {clean} of 20");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Setup_006's foes (`level_203::WAY_6`): its two riveter Trolls and its
/// twelve Fire Chompies.
const FOES_6: [&str; 14] = [
    "Enemy_Troll_BFG(2)",
    "Enemy_Troll_BFG(3)",
    "Enemy_Chompy_Fire(30)",
    "Enemy_Chompy_Fire(31)",
    "Enemy_Chompy_Fire(32)",
    "Enemy_Chompy_Fire(33)",
    "Enemy_Chompy_Fire(34)",
    "Enemy_Chompy_Fire(35)",
    "Enemy_Chompy_Fire(36)",
    "Enemy_Chompy_Fire(37)",
    "Enemy_Chompy_Fire(38)",
    "Enemy_Chompy_Fire(39)",
    "Enemy_Chompy_Fire(44)",
    "Enemy_Chompy_Fire(45)",
];

/// Setup_007's foes (`level_203::WAY_7`): four riveter Trolls, two lobbers.
const FOES_7: [&str; 6] = [
    "Enemy_Troll_BFG(4)",
    "Enemy_Troll_BFG(5)",
    "Enemy_Troll_BFG(6)",
    "Enemy_Troll_BFG(7)",
    "Enemy_PandoranLobber(4)",
    "Enemy_PandoranLobber(5)",
];

/// Setup_008's foes (`level_203::WAY_8`): the second flamethrower and three
/// shield swarmers.
const FOES_8: [&str; 4] = [
    "_Enemy_Flamethrower(2)",
    "Enemy_Shield_Swarmer(5)",
    "Enemy_Shield_Swarmer(6)",
    "Enemy_Shield_Swarmer(7)",
];

/// The five middle crushers over the conveyors to Setup_008, north to south.
const MIDDLE: [&str; 5] = [
    "203_Crusher_middle_a",
    "203_Crusher_middle_b",
    "203_Crusher_middle_c",
    "203_Crusher_middle_d",
    "203_Crusher_middle_e",
];

/// Holds him at `wait` until every one of `crushers` stands at or over its
/// `top` at once, after one was seen below, then walks `goals` under them.
/// Returns his health lost on the way.
fn cross_all(
    run: &mut Run,
    stops: &mut Vec<String>,
    crushers: &[(&str, f32)],
    wait: (f32, f32),
    goals: &[(f32, f32)],
) -> f32 {
    let up = |run: &Run| crushers.iter().all(|(c, top)| crusher_y(run, c) >= *top);
    let mut below = !up(run);
    let waited = hold_until(run, stops, wait, 6000, &mut |run| {
        let u = up(run);
        let arrived = u && below;
        below |= !u;
        arrived
    });
    let before = run.health().unwrap_or(0.0);
    walk(run, stops, goals, &mut |_| {});
    let lost = before - run.health().unwrap_or(0.0);
    let names: Vec<&str> = crushers.iter().map(|c| c.0).collect();
    println!("{names:?} up after {waited} steps, crossed losing {lost}");
    lost
}

/// From where the second button's pad lands him, back to the second
/// conveyor block's corner by a kid's way: off the shelf's south lip onto
/// the walkway, under crushers a and b, up past the platform and the ramp
/// west, under c and d, each crossed while up.
fn back_to_the_block(stops: &mut Vec<String>) -> Run {
    let (mut run, out) = to_the_second_gate(stops);
    assert!(out.ended, "the second gate opened");
    walk(&mut run, stops, &DOWN_TO_THE_FLOOR, &mut |_| {});
    let pad = "_Jumpad_Activator_lower_transition";
    let done = |run: &Run| behaviour(run, pad) == "removed";
    let fought = fight_to(
        &mut run,
        stops,
        &FOES_4,
        &["Setup_004_Controller", "IGC_Flamethrower", pad],
        Vec3::new(-41.0, -7.2, -270.0),
        12000,
        &done,
    );
    assert!(fought.ended, "the lower floor's pad");
    top_up(&mut run);
    walk(&mut run, stops, &TO_THE_PAD, &mut |_| {});
    walk(
        &mut run,
        stops,
        &[(-17.0, -231.0), (-11.0, -230.6)],
        &mut |_| {},
    );
    hold_until(&mut run, stops, (-11.0, -230.6), 600, &mut |run| {
        behaviour(run, "drill_block_conveyor_blocker_b") == "wait forever"
    });
    assert!(run.hero().pivot.y > 5.0, "up on the shelf");
    top_up(&mut run);
    walk(
        &mut run,
        stops,
        &[(-10.0, -238.0), (-10.0, -245.0), (-10.0, -252.0), RESET_AB],
        &mut |_| {},
    );
    let ab = cross_both(&mut run, stops, &BACK_ROUND_AND_WEST[4..6], &mut |_| {});
    walk(&mut run, stops, &BACK_ROUND_AND_WEST[6..], &mut |_| {});
    let c = cross_under(
        &mut run,
        stops,
        "203_Crusher_lower_c",
        11.59,
        (-27.6, -302.4),
        &UNDER_C,
    );
    let d = cross_under(
        &mut run,
        stops,
        "203_Crusher_lower_d",
        16.78,
        UNDER_C[2],
        &UNDER_D[..1],
    );
    assert_eq!((ab, c, d), (0.0, 0.0, 0.0), "each crusher crossed while up");
    println!(
        "at the block's corner {} step {}",
        run.hero().pivot,
        run.steps
    );
    run
}

/// openspec AS.1233: past the second conveyor block to Setup_008's gate, by
/// his own play from the level's start. South through the lowered block,
/// `Trigger_03_middle` brings back the middle area the level's start took
/// off (the mid pad's activator awake again); under crusher e while it's up
/// and down the conveyor to Setup_006's floor, where its trigger wakes the
/// two riveters and pipes (7) and (10) send their twelve Chompies, each on
/// the floor; with all 14 gone the mid pad's activator pans to the pad and
/// wakes it, and it throws him up to the middle deck. There Setup_007's
/// trigger sends the riveters up (each mine one drops blows on its fuse) and
/// with its six gone `enemy_gate_mid_01` lowers its spikes; through it the
/// middle crushers' triggers start them and he crosses under a and b, then
/// c, d and e, while they're up; Setup_008's four beaten lower
/// `enemy_gate_mid_02`, and past it the back-track trigger takes the first
/// gate off. Nothing stops. Each fight hurts him, and each foe counts as
/// beaten only if it fought before it went, but for the two riveters the
/// scripts' fall check takes in their jump (AS.1440); a top-up (to 270 below
/// 90) comes only in a fight, counted there and bounded.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_past_the_second_block_to_setup_008s_gate_by_his_own_play() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    through_setup_008s_gate(&mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// [`level_203s_past_the_second_block_to_setup_008s_gate_by_his_own_play`]'s
/// walk, its asserts with it: from the level's start to past
/// `enemy_gate_mid_02`.
fn through_setup_008s_gate(stops: &mut Vec<String>) -> Run {
    let mut run = back_to_the_block(stops);
    let pad = "_Jumpad_Activator_mid_transition";
    assert_eq!(
        behaviour(&run, pad),
        "removed",
        "off from the level's start"
    );
    walk(
        &mut run,
        stops,
        &[(-28.0, -345.0), (-28.0, -352.0)],
        &mut |_| {},
    );
    assert_eq!(behaviour(&run, "Trigger_03_middle"), "removed");
    assert_eq!(behaviour(&run, pad), "wait", "the middle area brought back");
    // Crusher e (16.78 m at its top): a hero under its lowered head is hurt
    // and put back at `reset_point_ON_6`.
    let lost_e = cross_under(
        &mut run,
        stops,
        "203_Crusher_lower_e",
        16.78,
        (-28.0, -358.5),
        &[
            (-28.0, -366.0),
            (-28.0, -376.0),
            (-28.0, -386.0),
            (-20.0, -395.0),
        ],
    );
    assert_eq!(lost_e, 0.0, "under crusher e while it's up");
    assert!(!top_up(&mut run), "between fights here he stays over 90");
    let lowest: std::cell::RefCell<HashMap<&str, f32>> = Default::default();
    let done = |run: &Run| {
        let mut low = lowest.borrow_mut();
        for f in &FOES_6[2..] {
            let h = run.placed(f).0;
            if let (Some(id), Some(a)) = (run.vm.placement_of(h), run.world.actor(h))
                && !run.vm.removed(id)
                && !run.vm.asleep(id)
            {
                let e = low.entry(f).or_insert(a.position.y);
                *e = e.min(a.position.y);
            }
        }
        behaviour(run, pad) == "removed"
    };
    let six = fight_to(
        &mut run,
        stops,
        &FOES_6,
        &["Setup_006_Controller", pad, "Trigger_kill_02_lower_PLUS"],
        Vec3::new(-15.0, 2.5, -400.0),
        12000,
        &done,
    );
    for e in &six.log {
        println!("  {e:?}");
    }
    let low = lowest.borrow().clone();
    println!(
        "Setup_006 ended {} at step {}, health {:?}, topped {}, lowest {low:?}",
        six.ended, run.steps, six.health, six.topped
    );
    assert!(six.ended, "the mid pad's activator done");
    assert!(
        first_in(&six.log, pad, &["simple pan"]).is_some(),
        "its pan"
    );
    for f in FOES_6 {
        assert!(fought_then_gone(&six.log, f), "{f} fought and beaten");
    }
    assert!(six.health.1 < six.health.0, "Setup_006 hurt him");
    assert_eq!(low.len(), 12, "each Chompy came out: {low:?}");
    for (f, y) in &low {
        assert!(*y > 1.5, "{f} on the floor: {y}");
    }
    assert!(six.topped <= 2, "Setup_006's top-ups: {}", six.topped);
    assert!(!top_up(&mut run), "between fights here he stays over 90");
    let mut top = f32::MIN;
    walk(
        &mut run,
        stops,
        &[(-5.0, -403.6), (1.6, -403.6)],
        &mut |run| top = top.max(run.hero().pivot.y),
    );
    for _ in 0..120u32 {
        still(&mut run, stops, [false; 4]);
        top = top.max(run.hero().pivot.y);
    }
    println!("off the mid pad at {} (top {top})", run.hero().pivot);
    assert!(run.hero().pivot.y > 11.0, "up on the middle deck");
    // Setup_007: its trigger, then the riveters and lobbers to the gate.
    walk(
        &mut run,
        stops,
        &[(12.0, -397.4), (13.0, -397.4)],
        &mut |_| {},
    );
    let gate = "enemy_gate_mid_01";
    let mines: std::cell::RefCell<HashMap<guac_script::Handle, (u32, Option<u32>)>> =
        Default::default();
    let opened = |run: &Run| {
        let mut m = mines.borrow_mut();
        for h in run.world.clones() {
            if template_of(run, h) == "Troll_BFG_Mine" {
                let e = m.entry(h).or_insert((run.steps, None));
                if e.1.is_none() && run.world.actor(h).is_none_or(|a| a.removed) {
                    e.1 = Some(run.steps);
                }
            }
        }
        !["wait to be opened", "asleep"].contains(&behaviour(run, gate).as_str())
    };
    let seven = fight_to(
        &mut run,
        stops,
        &FOES_7,
        &["Setup_007_Controller", gate],
        Vec3::new(30.0, 11.4, -369.0),
        12000,
        &opened,
    );
    for e in &seven.log {
        println!("  {e:?}");
    }
    let mines = mines.into_inner();
    println!(
        "Setup_007 ended {} at step {}, health {:?}, topped {}, mines {mines:?}",
        seven.ended, run.steps, seven.health, seven.topped
    );
    assert!(seven.ended, "enemy_gate_mid_01 opened");
    assert_eq!(behaviour(&run, gate), "lower spikes");
    // Riveters (4) and (7), sent up path C1, die in their own jump unfought:
    // the scripts' fall check (`Combat - Creature Prescript`, every 0.3 s)
    // meets the deck hole's no-walk rim under him (AS.1440). The four others
    // fight and are beaten.
    for f in FOES_7 {
        if ["Enemy_Troll_BFG(4)", "Enemy_Troll_BFG(7)"].contains(&f) {
            let states: Vec<&str> = seven
                .log
                .iter()
                .filter(|(_, n, _)| n == f)
                .map(|e| e.2.as_str())
                .collect();
            assert!(
                states.contains(&"removed")
                    && states
                        .iter()
                        .all(|b| ["asleep", "spawn", "disabled", "removed"].contains(b)),
                "{f} falls in its jump, unfought (AS.1440): {states:?}"
            );
        } else {
            assert!(fought_then_gone(&seven.log, f), "{f} fought and beaten");
        }
    }
    assert!(seven.health.1 < seven.health.0, "Setup_007 hurt him");
    for (made, gone) in mines.values() {
        assert!(
            gone.is_some_and(|g| g - made <= 150),
            "each mine blows on its fuse: {mines:?}"
        );
    }
    assert!(seven.topped <= 2, "Setup_007's top-ups: {}", seven.topped);
    assert!(!top_up(&mut run), "between fights here he stays over 90");
    // Through the gate; the crushers' triggers bring them back and start
    // them.
    let mut started = false;
    walk(
        &mut run,
        stops,
        &[
            (30.0, -369.0),
            (37.0, -369.0),
            (43.7, -368.6),
            (51.4, -372.0),
        ],
        &mut |run| {
            started |= behaviour(run, "Trigger_crushers_middle") == "start crushers";
        },
    );
    assert!(started, "the middle crushers started");
    let at_top = |c: &'static str| (c, 25.0);
    let lost_ab = cross_all(
        &mut run,
        stops,
        &[at_top(MIDDLE[0]), at_top(MIDDLE[1])],
        (51.4, -385.0),
        &[(51.4, -395.0), (51.4, -404.0)],
    );
    let lost_cde = cross_all(
        &mut run,
        stops,
        &[at_top(MIDDLE[2]), at_top(MIDDLE[3]), at_top(MIDDLE[4])],
        (51.4, -404.0),
        &[(51.4, -415.0), (51.5, -428.0)],
    );
    assert_eq!((lost_ab, lost_cde), (0.0, 0.0), "under each while it's up");
    walk(&mut run, stops, &[(51.0, -440.0)], &mut |_| {});
    assert!(!top_up(&mut run), "between fights here he stays over 90");
    let gate_2 = "enemy_gate_mid_02";
    let opened_2 =
        |run: &Run| !["wait to be opened", "asleep"].contains(&behaviour(run, gate_2).as_str());
    let eight = fight_to(
        &mut run,
        stops,
        &FOES_8,
        &["Setup_008_Controller", gate_2],
        Vec3::new(51.0, 16.2, -448.0),
        12000,
        &opened_2,
    );
    for e in &eight.log {
        println!("  {e:?}");
    }
    println!(
        "Setup_008 ended {} at step {}, health {:?}, topped {}",
        eight.ended, run.steps, eight.health, eight.topped
    );
    assert!(eight.ended, "enemy_gate_mid_02 opened");
    assert_eq!(behaviour(&run, gate_2), "lower spikes");
    for f in FOES_8 {
        assert!(fought_then_gone(&eight.log, f), "{f} fought and beaten");
    }
    assert!(eight.health.1 < eight.health.0, "Setup_008 hurt him");
    // AS.1261's yard again: the swarmers' shields turn his frontal hits while
    // the flamethrower burns him (5 top-ups on the run that set this).
    assert!(eight.topped <= 6, "Setup_008's top-ups: {}", eight.topped);
    walk(
        &mut run,
        stops,
        &[(58.0, -452.5), (63.0, -452.8)],
        &mut |_| {},
    );
    println!("through at {} step {}", run.hero().pivot, run.steps);
    assert!(run.hero().pivot.x > 60.0, "past enemy_gate_mid_02");
    assert_eq!(behaviour(&run, gate), "removed", "the back-track trigger");
    run
}

/// Setup_009's Chompies (`level_203::WAY_9`) that it sends out of pipe (15):
/// (11) twice, so six placements.
const FOES_9: [&str; 6] = [
    "Enemy_Chompy_Fire(6)",
    "Enemy_Chompy_Fire(7)",
    "Enemy_Chompy_Fire(8)",
    "Enemy_Chompy_Fire(9)",
    "Enemy_Chompy_Fire(10)",
    "Enemy_Chompy_Fire(11)",
];

/// The seven top crushers over the walk north from the earth corner, south
/// to north: a-c over the low walk (32.3 m at the top, 23.1 down), d-g past
/// the conveyor up (36.6 m at the top, 27.4 down).
const TOP_CRUSHERS: [&str; 7] = [
    "203_Crusher_top_a",
    "203_Crusher_top_b",
    "203_Crusher_top_c",
    "203_Crusher_top_d",
    "203_Crusher_top_e",
    "203_Crusher_top_f",
    "203_Crusher_top_g",
];

/// The snake blocks, east to west.
const SNAKE: [&str; 8] = [
    "drill_block_snake_block_a",
    "drill_block_snake_block_b",
    "drill_block_snake_block_c",
    "drill_block_snake_block_d",
    "drill_block_snake_block_e",
    "drill_block_snake_block_f",
    "drill_block_snake_block_g",
    "drill_block_snake_block_h",
];

/// From the level's start by his own play over the top crushers to the
/// stairs' foot north of them, the top's lower sets brought back
/// (openspec AS.1540's walk, shared with AS.1543's).
fn past_the_top_crushers(stops: &mut Vec<String>) -> Run {
    let mut run = through_setup_008s_gate(stops);
    for c in TOP_CRUSHERS {
        assert_eq!(behaviour(&run, c), "removed", "{c} off from the start");
    }
    let (mut started, mut carried) = (false, false);
    walk(
        &mut run,
        stops,
        &[(70.0, -452.8), (78.9, -453.2)],
        &mut |run| {
            started |= behaviour(run, "Trigger_crushers_04") == "start crushers";
            carried |= behaviour(run, "new_conveyor(18)") == "escalate";
        },
    );
    assert!(started, "Trigger_crushers_04 started the top crushers");
    assert!(carried, "new_conveyor(18) runs under him");
    assert_eq!(behaviour(&run, "Trigger_crushers_beta_once"), "removed");
    walk(
        &mut run,
        stops,
        &[(87.2, -445.0), (87.2, -432.0)],
        &mut |_| {},
    );
    let at_top = |c: &'static str, top: f32| (c, top);
    let lost_abc = cross_all(
        &mut run,
        stops,
        &[
            at_top(TOP_CRUSHERS[0], 32.0),
            at_top(TOP_CRUSHERS[1], 32.0),
            at_top(TOP_CRUSHERS[2], 32.0),
        ],
        (87.2, -432.0),
        &[(87.3, -420.0), (87.3, -409.0), (87.3, -404.0)],
    );
    // d-g on the next walk drop in a wave (d, f, then e and g) and seldom
    // stand at their tops together: he goes from short of d once every
    // head is clear of him (5 m over the walk; a head reaches a hero under
    // about 4.5 m, AS.1262) and crosses all four in one go.
    let mut carried = false;
    walk(&mut run, stops, &[(87.3, -396.5)], &mut |run| {
        carried |= behaviour(run, "new_conveyor(19)") == "escalate";
    });
    assert!(carried, "new_conveyor(19) runs under him");
    let lost_dg = cross_all(
        &mut run,
        stops,
        &[
            at_top(TOP_CRUSHERS[3], 32.5),
            at_top(TOP_CRUSHERS[4], 32.5),
            at_top(TOP_CRUSHERS[5], 32.5),
            at_top(TOP_CRUSHERS[6], 32.5),
        ],
        (87.3, -396.5),
        &[(87.3, -385.0), (87.3, -370.5)],
    );
    assert_eq!((lost_abc, lost_dg), (0.0, 0.0), "under each while it's up");
    assert_eq!(behaviour(&run, "Trigger_reset_05_top_lower_b"), "removed");
    assert_ne!(
        behaviour(&run, "PvP_JumpPad_top_stairs"),
        "removed",
        "the top's lower sets brought back"
    );
    assert!(!top_up(&mut run), "between fights here he stays over 90");
    run
}

/// openspec AS.1543: Setup_009's Chompies come round the stairs' wall. He
/// stands behind the 6.3 m wall at the stairs' foot (x 81-82, z -345 to
/// -360.5), east of where the pipe drops them; each runs straight at him,
/// stands pressed against the wall and, its way round found
/// (`guac_motion::route`), walks round its south end to him, and a bite
/// lands. Ends as soon as every Chompy out stands still 400 steps.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_setup_009s_chompies_come_round_the_stairs_wall() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = past_the_top_crushers(&mut stops);
    let behind = (83.3, -355.6);
    walk(&mut run, &mut stops, &[(87.3, -365.0), behind], &mut |_| {});
    let before = run.health().unwrap_or(0.0);
    let mut last: HashMap<&str, Vec3> = HashMap::new();
    let (mut still, mut round, mut out) = (0u32, Vec::new(), 0usize);
    let bitten = hold_until(&mut run, &mut stops, behind, 3000, &mut |run| {
        let mut moved = 0.0f32;
        out = 0;
        for f in &FOES_9 {
            let h = run.placed(f).0;
            let live = run
                .vm
                .placement_of(h)
                .is_some_and(|id| !run.vm.removed(id) && !run.vm.asleep(id));
            let Some(a) = run.world.actor(h).filter(|_| live) else {
                continue;
            };
            out += 1;
            let p = a.position;
            if let Some(was) = last.insert(f, p) {
                moved = moved.max(Vec3::new(p.x - was.x, 0.0, p.z - was.z).length());
            }
            let way = a.walker.as_ref().and_then(|w| w.way.route.as_ref());
            if let Some(r) = way
                && r.points.iter().any(|q| q.z < -360.5 && q.x < 84.0)
                && !round.contains(f)
            {
                println!(
                    "step {}: {f} walks round from {p}: {:?}",
                    run.steps, r.points
                );
                round.push(*f);
            }
        }
        still = if out > 0 && moved < 0.02 {
            still + 1
        } else {
            0
        };
        assert!(
            still < 400,
            "{out} Chompies out stood still 400 steps at {}",
            run.steps
        );
        run.health().unwrap_or(0.0) < before
    });
    let bite = before - run.health().unwrap_or(0.0);
    println!("bitten {bite} after {bitten} steps behind the wall; round: {round:?}");
    assert!(bite > 5.0, "a Chompy's bite lands: {bite}");
    assert!(
        !round.is_empty(),
        "a Chompy walked round the wall's south end"
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1540: past Setup_008's gate over the top to the top-mid
/// trigger, by his own play from the level's start. Up the conveyor east,
/// the top crushers come back and start; he crosses a-c, then d-g, while
/// they're up. Past them `Trigger_reset_05_top_lower_b` brings the top's
/// lower sets back (the stairs pad, the snake blocks). At the stairs' foot
/// Setup_009 sends six Chompies out of pipe (15), each landing on the floor;
/// the first, let come, bites him, and all six are fought there. The stairs pad, walked onto facing north with the stick
/// held, throws him up onto the alcove, whose back-track trigger raises the
/// last crushers' back gate behind him. Off its west lip, stepped onto the
/// first snake block as it holds out, he walks west over the blocks, block
/// d's pad throwing him over the gap, to the west ledge, and
/// `Trigger_06_top_mid` fires. Nothing stops; the fight hurts him, its
/// top-ups counted and bounded, none between.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_past_setup_008s_gate_over_the_top_to_the_top_mid_by_his_own_play() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    to_the_top_mid(&mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// [`level_203s_past_setup_008s_gate_over_the_top_to_the_top_mid_by_his_own_play`]'s
/// walk, its asserts with it: from the level's start to the west ledge past
/// `Trigger_06_top_mid`.
fn to_the_top_mid(stops: &mut Vec<String>) -> Run {
    let mut run = past_the_top_crushers(stops);
    // Setup_009 at the stairs' foot. He waits for the first Chompy unswung:
    // its bite has to land. Each Chompy's states and lowest height are kept
    // from here through the fight.
    walk(&mut run, stops, &[(87.3, -365.0)], &mut |_| {});
    let lowest: std::cell::RefCell<HashMap<&str, f32>> = Default::default();
    let states: std::cell::RefCell<Vec<(u32, String, String)>> = Default::default();
    let note = |run: &Run| {
        let mut low = lowest.borrow_mut();
        let mut log = states.borrow_mut();
        for f in FOES_9.iter().chain(&["GasJet_Pipe(15)"]) {
            let b = behaviour(run, f);
            if log
                .iter()
                .rev()
                .find(|e| e.1 == *f)
                .is_none_or(|e| e.2 != b)
            {
                log.push((run.steps, (*f).to_owned(), b));
            }
        }
        for f in &FOES_9 {
            let h = run.placed(f).0;
            if let (Some(id), Some(a)) = (run.vm.placement_of(h), run.world.actor(h))
                && !run.vm.removed(id)
                && !run.vm.asleep(id)
            {
                let e = low.entry(f).or_insert(a.position.y);
                *e = e.min(a.position.y);
            }
        }
    };
    let before_bite = run.health().unwrap_or(0.0);
    let bitten = hold_until(&mut run, stops, (87.3, -362.0), 1500, &mut |run| {
        note(run);
        run.health().unwrap_or(0.0) < before_bite
    });
    let bite = before_bite - run.health().unwrap_or(0.0);
    println!("the first Chompy bit him {bite} after {bitten} steps");
    assert!(bite > 5.0, "a Chompy's bite hurts: {bite}");
    let done = |run: &Run| {
        note(run);
        FOES_9.iter().all(|f| behaviour(run, f) == "removed")
    };
    let nine = fight_to(
        &mut run,
        stops,
        &FOES_9,
        &["Setup_009_Controller", "GasJet_Pipe(15)"],
        Vec3::new(87.5, 27.3, -358.0),
        12000,
        &done,
    );
    let log = states.into_inner();
    for e in &log {
        println!("  {e:?}");
    }
    let low = lowest.borrow().clone();
    println!(
        "Setup_009 ended {} at step {}, health {:?}, topped {}, lowest {low:?}",
        nine.ended, run.steps, nine.health, nine.topped
    );
    assert!(nine.ended, "Setup_009's six beaten");
    assert_eq!(behaviour(&run, "Setup_009_Controller"), "removed");
    for f in FOES_9 {
        assert!(fought_then_gone(&log, f), "{f} fought and beaten");
    }
    assert_eq!(low.len(), 6, "each Chompy came out: {low:?}");
    for (f, y) in &low {
        assert!(*y > 26.0, "{f} on the floor: {y}");
    }
    // The pipe runs its own script: each launch goes through its trigger
    // state, as pipe (13)'s does in the first fight.
    assert!(
        log.iter()
            .any(|e| e.1 == "GasJet_Pipe(15)" && e.2 == "wait for trigger"),
        "pipe (15) ran its script"
    );
    assert!(nine.topped <= 2, "Setup_009's top-ups: {}", nine.topped);
    assert!(!top_up(&mut run), "between fights here he stays over 90");
    // The stairs pad, the stick held north. To it over the flood's way from
    // wherever the fight left him (openspec AS.2150): with the spike rows
    // whole at each wake the session's draws ended the fight with him west
    // of the stairs' rail, and a straight stick at the pad held him there.
    let to_pad = Vec3::new(87.5, 27.3, -357.0);
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let at_pad = fight_to(&mut run, stops, &[], &[], to_pad, 2400, &|run: &Run| {
        flat(run.hero().pivot, to_pad) < 1.5
    });
    assert!(
        at_pad.ended,
        "short of the stairs pad: {}",
        run.hero().pivot
    );
    let mut top = f32::MIN;
    for _ in 0..180u32 {
        run.bench.view = 0.0;
        run.bench.hold_view = true;
        step(&mut run, stops, Stick::new(0.0, 1.0), [false; 4]);
        top = top.max(run.hero().pivot.y);
        if run.hero().pivot.z > -343.5 && run.hero().footing.supported {
            break;
        }
    }
    println!("off the stairs pad at {} (top {top})", run.hero().pivot);
    assert!(top > 36.0, "the pad threw him: {top}");
    assert!(run.hero().pivot.y > 34.0, "up on the alcove");
    assert_eq!(
        behaviour(&run, "Trigger_enemy_gate_top_backtrack_PLUS"),
        "removed",
        "the alcove's back-track trigger"
    );
    assert_eq!(
        behaviour(&run, "enemy_gate_last_crushers_BACK"),
        "wait to be opened",
        "the back gate behind him"
    );
    // West along the alcove to its lip, then onto the snake as block a holds
    // out.
    walk(
        &mut run,
        stops,
        &[(84.7, -343.2), (81.1, -341.2), (78.5, -339.0)],
        &mut |_| {},
    );
    let a = SNAKE[0];
    let mut seen_out = false;
    hold_until(&mut run, stops, (78.5, -339.0), 1200, &mut |run| {
        seen_out |= behaviour(run, a) == "move_out";
        seen_out && behaviour(run, a) == "time_delay_out"
    });
    let (mut top, mut low, mut fired) = (f32::MIN, f32::MAX, None);
    let before = run.health().unwrap_or(0.0);
    for k in 0..900u32 {
        if run.hero().pivot.x < 35.0 {
            break;
        }
        run.bench.view = -90.0;
        run.bench.hold_view = true;
        step(&mut run, stops, Stick::new(0.0, 1.0), [false; 4]);
        let me = run.hero().pivot;
        (top, low) = (top.max(me.y), low.min(me.y));
        if fired.is_none() && behaviour(&run, "Trigger_06_top_mid") == "removed" {
            fired = Some((k, me));
        }
    }
    println!(
        "over the snake to {} step {}, top {top}, low {low}, top-mid at {fired:?}",
        run.hero().pivot,
        run.steps
    );
    assert!(
        run.hero().pivot.x < 35.0,
        "over the snake to the west ledge"
    );
    assert!(low > 33.5, "never off the blocks: {low}");
    assert!(top > 40.0, "block d's pad threw him over the gap: {top}");
    assert!(fired.is_some(), "Trigger_06_top_mid fired");
    assert_eq!(
        run.health().unwrap_or(0.0),
        before,
        "the snake hurts no one"
    );
    // Setup_009's controller woke the four by the snake's far end (`WAY_9`):
    // on the floor 7 m under the west ledge they stand idle, the next
    // stretch's to meet.
    for f in [
        "Enemy_Chompy_Fire(40)",
        "Enemy_Chompy_Fire(41)",
        "Enemy_Chompy_Fire(42)",
        "Enemy_Chompy_Fire(43)",
    ] {
        assert_eq!(behaviour(&run, f), "idle", "{f} woken by Setup_009");
    }
    run
}

/// Holds the stick toward `view` (degrees) up to `cap` steps until `done`;
/// returns the highest he got. Fails past `cap`.
fn hold_toward(
    run: &mut Run,
    stops: &mut Vec<String>,
    view: f32,
    cap: u32,
    done: &mut dyn FnMut(&Run) -> bool,
) -> f32 {
    let mut top = f32::MIN;
    for _ in 0..cap {
        if done(run) {
            return top;
        }
        run.bench.view = view;
        run.bench.hold_view = true;
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        top = top.max(run.hero().pivot.y);
    }
    panic!(
        "held toward {view} {cap} steps for nothing, at {}",
        run.hero().pivot
    );
}

/// The control room's door, up until its lock is solved.
const ROOM_DOOR: &str = "Spike_Gate_203_control_room";

/// [`to_the_top_mid`]'s run on to the control room's door, its asserts with
/// it: west along the ledge onto its pad, the middle moving blocks' pads up
/// to the plateau and `Trigger_07_top_high`, down to Setup_010's floor.
fn to_the_control_rooms_door(stops: &mut Vec<String>) -> Run {
    let mut run = to_the_top_mid(stops);
    let blocks = ["drill_block_middle_block_a", "drill_block_middle_block_b"];
    for b in blocks {
        assert_eq!(behaviour(&run, b), "check_out", "{b} brought back, out");
    }
    for (name, state) in [
        ("Trigger_07_top_high", "asleep"),
        (ROOM_DOOR, "removed"),
        ("_Jumpad_Activator_top_moving_blocks", "removed"),
    ] {
        assert_eq!(behaviour(&run, name), state, "{name} at the ledge");
    }
    // West along the ledge's corridor, north onto its pad: thrown onto the
    // first block's pad, the second's, the plateau.
    walk(&mut run, stops, &[(24.0, -338.8)], &mut |_| {});
    let before = run.health().unwrap_or(0.0);
    let top = hold_toward(&mut run, stops, 0.0, 900, &mut |run| {
        let me = run.hero().pivot;
        me.z > -305.0 && me.y > 37.0 && run.hero().footing.supported
    });
    println!("onto the plateau at {} (top {top})", run.hero().pivot);
    assert!(top > 48.0, "the blocks' pads threw him: {top}");
    for b in blocks {
        assert_eq!(
            behaviour(&run, b),
            "wait here forever",
            "{b} out and holding"
        );
    }
    // Trigger_07_top_high, just ahead, brings the top-high sets back.
    walk(&mut run, stops, &[(24.3, -300.0)], &mut |_| {});
    assert_eq!(behaviour(&run, "Trigger_07_top_high"), "removed");
    assert_eq!(behaviour(&run, ROOM_DOOR), "wait to be opened");
    assert_eq!(behaviour(&run, "Setup_010_Controller"), "check stage");
    // North down the ramp, its conveyor running under him, east down to the
    // floor and the door.
    let mut carried = false;
    walk(
        &mut run,
        stops,
        &[
            (24.0, -283.0),
            (26.0, -278.0),
            (35.0, -278.0),
            (42.0, -280.0),
        ],
        &mut |run| carried |= behaviour(run, "new_conveyor(22)") == "escalate",
    );
    assert!(carried, "new_conveyor(22) runs under him");
    // With the lock played its sphere holds him at about 5 m from it, short
    // of the door, inside its talk's reach (AS.1697).
    let by_the_door: &[(f32, f32)] = if LOCK_PLAYED.get() {
        &[(45.0, -291.0)]
    } else {
        &[(45.0, -291.0), (46.7, -294.2)]
    };
    walk(&mut run, stops, by_the_door, &mut |_| {});
    assert!(run.hero().pivot.y < 28.0, "on Setup_010's floor");
    assert_eq!(
        run.health().unwrap_or(0.0),
        before,
        "nothing on the way hurts"
    );
    run
}

/// openspec AS.1660: past the top-mid trigger by his own play from the
/// level's start: west along the ledge onto its pad, which throws him onto
/// the first middle moving block, whose pad throws him onto the second, whose
/// pad throws him onto the plateau; `Trigger_07_top_high` brings back the
/// top-high sets; down the ramp and east to Setup_010's floor. There the
/// control room's door holds (its lock, a puzzle the TV doesn't have, is
/// off the listing, AS.1661) and Setup_010 waits on the room's button: a
/// small hero goes no further (a Giant is taken in by the room's interior,
/// AS.1684). Nothing stops, no put.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_past_the_top_mid_to_the_control_rooms_door_by_his_own_play() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = to_the_control_rooms_door(&mut stops);
    // Pressing on into the door: it holds, and the fight never starts.
    let mut far = f32::MIN;
    for _ in 0..300u32 {
        let me = run.hero().pivot;
        run.bench.view = (47.3 - me.x).atan2(-299.5 - me.z).to_degrees();
        run.bench.hold_view = true;
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
        far = far.max(-run.hero().pivot.z);
    }
    println!("at the door {} (deepest z {})", run.hero().pivot, -far);
    assert!(-far > -296.5, "the door holds him: {far}");
    assert_eq!(behaviour(&run, ROOM_DOOR), "wait to be opened");
    assert_eq!(behaviour(&run, "Setup_010_Controller"), "check stage");
    assert_ne!(
        behaviour(&run, "Lock_Template_control_room"),
        "removed",
        "the lock stands"
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Setup_010's foes (`level_203::WAY_10`).
const FOES_10: [&str; 10] = [
    "Enemy_Crystal_Golem(1)",
    "Enemy_Chompy_Fire(46)",
    "Enemy_Chompy_Fire(47)",
    "Enemy_Chompy_Fire(48)",
    "Enemy_Chompy_Fire(49)",
    "Enemy_Chompy_Fire(50)",
    "Enemy_Chompy_Fire(51)",
    "Enemy_Chompy_Fire(52)",
    "Enemy_Chompy_Fire(53)",
    "Enemy_Chompy_Fire(54)",
];

/// openspec AS.1662, a HOOK, not a kid's play: the control room's lock is
/// solved by the test (the lock taken off and the door's `open` written,
/// what the door's own open path writes; nothing on the TV does this, the
/// lock puzzle is AS.1661), so the stretch behind it can be read. Then by his own
/// play: into the room, up its south ramp onto the button (the final blocks
/// slide out, Setup_010 let go); out again into Setup_010's trigger: the
/// golem's reveal, the gate behind him, the golem and nine Fire Chompies
/// fought; the activator wakes the final blocks' pad; back up to the plateau,
/// the pad and the three blocks' pads up to the apex, its back trigger
/// behind him; down onto the boss floor and in until `TEMP_trigger_boss`
/// wakes. Nothing stops; Setup_010's hurts and top-ups counted and bounded.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_past_the_control_rooms_lock_solved_by_the_test_to_the_boss_floor() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let (mut run, _) = to_the_boss_floor(&mut stops);
    for _ in 0..300u32 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert_eq!(
        behaviour(&run, "TEMP_trigger_boss"),
        "wait",
        "the level waits on the boss's end"
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.2150: Setup_010's Fire Chompies hurt a hero who stands among
/// them. [`level_203s_past_the_control_rooms_lock_solved_by_the_test_to_the_boss_floor`]'s
/// walk, which in Setup_010 fights until the first Chompies come at him,
/// stands with the stick let go until one bites, then fights on; split from
/// the walks through Setup_010, whose fight hurts him or not by the
/// session's draws.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_setup_010s_chompies_bite_a_hero_who_stands_among_them() {
    println!("load at start: {}", load());
    STAND_FOR_A_BITE.set(true);
    let mut stops = Vec::new();
    let (run, _) = to_the_boss_floor(&mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
    println!(
        "on the boss floor at step {}; load at end: {}",
        run.steps,
        load()
    );
}

/// [`level_203s_past_the_control_rooms_lock_solved_by_the_test_to_the_boss_floor`]'s
/// walk, its asserts with it, to the step `TEMP_trigger_boss` wakes on the
/// boss floor (a HOOK solves the control room's lock, AS.1661), with where
/// he stood the step before it woke.
fn to_the_boss_floor(stops: &mut Vec<String>) -> (Run, Vec3) {
    let mut run = to_the_control_rooms_door(stops);
    if LOCK_PLAYED.get() {
        // Its board played by posted turns, the door its own script's
        // (openspec AS.1821): no hook.
        talk_to_the_lock(&mut run, stops);
        solve_the_board(&mut run, stops);
        won_and_the_door_lowers(&mut run, stops);
    } else {
        // The hook.
        let lock = run.placed("Lock_Template_control_room").0;
        assert!(run.vm.remove(lock), "the lock taken off");
        let door = run.placement(ROOM_DOOR);
        assert!(run.vm.set_local(door, "open", guac_script::Value::Int(1)));
        let mut lowered = false;
        for _ in 0..60u32 {
            still(&mut run, stops, [false; 4]);
            lowered |= behaviour(&run, ROOM_DOOR) == "lower spikes";
        }
        assert!(lowered, "the door lowers");
    }
    // Into the room, its fade carrying him to the interior.
    walk(&mut run, stops, &[(47.3, -295.5)], &mut |_| {});
    hold_toward(&mut run, stops, 180.0, 600, &mut |run| {
        run.hero().pivot.x < -200.0
    });
    println!("in the control room at {}", run.hero().pivot);
    let finals = [
        "drill_block_final_block_a",
        "drill_block_final_block_b",
        "drill_block_final_block_c",
    ];
    for f in finals {
        assert_eq!(behaviour(&run, f), "removed", "{f} off until the button");
    }
    let mut pressed = false;
    walk(
        &mut run,
        stops,
        &[
            (-279.0, -486.0),
            (-294.0, -486.0),
            (-295.0, -479.0),
            (-296.3, -476.8),
        ],
        &mut |run| pressed |= behaviour(run, "button_control_room") == "simple camera pan",
    );
    assert!(pressed, "the button pressed");
    let stage = run.vm.local(run.placement("Setup_010_Controller"), "stage");
    assert_eq!(stage, Some(guac_script::Value::Int(1)), "Setup_010 let go");
    for f in finals {
        assert_ne!(behaviour(&run, f), "removed", "{f} brought back");
    }
    // Out by the same door: Setup_010's trigger is by it.
    walk(
        &mut run,
        stops,
        &[
            (-295.0, -479.0),
            (-294.0, -486.0),
            (-279.0, -486.0),
            (-272.0, -476.8),
        ],
        &mut |_| {},
    );
    hold_toward(&mut run, stops, 90.0, 600, &mut |run| {
        run.hero().pivot.x > 0.0
    });
    println!("out of the room at {}", run.hero().pivot);
    assert!(!top_up(&mut run), "between fights here he stays over 90");
    let gate = "Spike_Gate_203_start";
    let watched = [
        "Setup_010_Controller",
        gate,
        "GasJet_Pipe(11)",
        "GasJet_Pipe(12)",
        "_Jumpad_Activator_top_moving_blocks",
    ];
    let done = |run: &Run| behaviour(run, "Setup_010_Controller") == "removed";
    // The golem's shield crystals first, as its reveal's hint says (AS.1667):
    // each one broken hurts the golem and lets the next three Chompies out,
    // and with all six gone its shield drops.
    let golem = run.placement("Enemy_Crystal_Golem(1)");
    let crystals = |run: &Run| -> Vec<Vec3> {
        let Some(set) = run.vm.local(golem, "crystal shield") else {
            return Vec::new();
        };
        run.vm
            .set(set)
            .unwrap_or_default()
            .iter()
            .filter_map(|v| match run.vm.value(*v) {
                guac_script::Value::Entity(h) => run.world.actor(h),
                _ => None,
            })
            .filter(|a| !a.removed)
            .map(|a| a.position)
            .collect()
    };
    let shield = |run: &Run| run.vm.local(golem, "shieldactive").map(|v| run.vm.value(v));
    let shield_gone = std::cell::Cell::new(None);
    let first = |run: &Run| {
        if shield_gone.get().is_none() && shield(run) == Some(guac_script::Value::Int(0)) {
            shield_gone.set(Some(run.steps));
        }
        crystals(run)
    };
    // Fought straight through; or, where [`STAND_FOR_A_BITE`] asks, fought
    // until the first Chompies come at him, stood among them with the stick
    // let go until one of them hurts him, then fought on (openspec AS.2150:
    // whether a bite lands in the fight is the session's draws', and with
    // 203's spike rows whole at each wake two walks met a fight that never
    // hurt him; a bite forced on every walk moved the draws of six others
    // past their top-up bound). A stall, no Chompy awake within 20 m for
    // 600 steps, fails there.
    let stand = STAND_FOR_A_BITE.get();
    let chompies = &FOES_10[1..];
    let biting = |run: &Run| {
        chompies.iter().any(|f| {
            let b = behaviour(run, f);
            b == "battle" || b.starts_with("attack")
        })
    };
    let opening = fight_first(
        &mut run,
        stops,
        &first,
        &FOES_10,
        &watched,
        Vec3::new(52.0, 27.3, -268.0),
        16000,
        &|run: &Run| done(run) || (stand && biting(run)),
    );
    let (mut stood_hurt, mut alone, mut stood) = (0u32, 0u32, 0u32);
    let mut seen = run.health().unwrap_or(0.0);
    while stand && stood_hurt == 0 && !done(&run) {
        // Bounded as the lower floor's stand is: Chompies by him that never
        // bite fail here, not at no cap at all.
        stood += 1;
        assert!(stood < 3000, "no Chompy bit him in 3,000 steps among them");
        let me = run.hero().pivot;
        let near = chompies.iter().any(|f| {
            let h = run.placed(f).0;
            run.vm
                .placement_of(h)
                .is_some_and(|id| !run.vm.removed(id) && !run.vm.asleep(id))
                && run
                    .world
                    .actor(h)
                    .is_some_and(|a| a.position.distance(me) < 20.0)
        });
        alone = if near { 0 } else { alone + 1 };
        assert!(alone < 600, "no Chompy near him in Setup_010 at {me}");
        still(&mut run, stops, [false; 4]);
        let hp = run.health().unwrap_or(seen);
        stood_hurt += u32::from(hp < seen);
        seen = hp;
    }
    if stand {
        println!(
            "stood among Setup_010's Chompies: hurt {stood_hurt} by step {}",
            run.steps
        );
    }
    let mut ten = fight_first(
        &mut run,
        stops,
        &first,
        &FOES_10,
        &watched,
        Vec3::new(52.0, 27.3, -268.0),
        16000,
        &done,
    );
    let mut log = opening.log;
    log.append(&mut ten.log);
    ten.log = log;
    ten.hurt += opening.hurt + stood_hurt;
    ten.topped += opening.topped;
    ten.health = (opening.health.0, opening.health.1.min(ten.health.1));
    for e in &ten.log {
        println!("  {e:?}");
    }
    println!(
        "Setup_010 ended {} at step {}, health {:?}, hurt {}, topped {}",
        ten.ended, run.steps, ten.health, ten.hurt, ten.topped
    );
    assert!(ten.ended, "Setup_010 done");
    assert!(
        first_in(&ten.log, gate, &["wait to be opened"]).is_some(),
        "the gate raised behind him"
    );
    // The gate lowers once the controller's clean-up has run.
    hold_until(&mut run, stops, (50.0, -270.0), 120, &mut |run| {
        behaviour(run, gate) == "spikes in down position - wait to be raised"
    });
    for f in FOES_10 {
        assert!(fought_then_gone(&ten.log, f), "{f} fought and beaten");
    }
    for p in ["GasJet_Pipe(11)", "GasJet_Pipe(12)"] {
        assert!(
            first_in(&ten.log, p, &["wait for trigger"]).is_some(),
            "{p} ran its script"
        );
    }
    // Its foes' hurts, where he stood for a bite ([`STAND_FOR_A_BITE`]).
    if stand {
        assert!(ten.hurt >= 1, "Setup_010 hurt him");
    }
    // Crystals first: the first set of Chompies out while the golem stands,
    // its shield gone before it dies, the fight over in about 4,200 steps
    // (4 hurts, 1 top-up, lowest 75 on the run that set this). Swinging at
    // the golem alone, every hit cut to an eighth by the shield, took 6,800
    // steps of golem before any Chompy came, 54 hurts and 8 top-ups.
    let golem_died = first_in(&ten.log, "Enemy_Crystal_Golem(1)", &["death"]);
    let first_set = first_in(&ten.log, "Enemy_Chompy_Fire(46)", &["idle"]);
    let shield_gone = shield_gone.get();
    println!(
        "shield gone at {shield_gone:?}, golem died at {golem_died:?}, (46) out at {first_set:?}"
    );
    let died = golem_died.expect("the golem died");
    assert!(
        first_set.is_some_and(|s| s < died),
        "the first set out with the golem standing"
    );
    assert!(
        shield_gone.is_some_and(|s| s < died),
        "his shield gone before he died"
    );
    // Bounded where he fights it straight through; standing for a bite
    // takes bites a kid's fight needn't.
    if !stand {
        assert!(ten.topped <= 2, "Setup_010's top-ups: {}", ten.topped);
    }
    // The activator wakes the final blocks' pad, then goes.
    let pad = "PvP_JumpPad_ON_to_final_moving_blocks";
    hold_until(&mut run, stops, (50.0, -270.0), 600, &mut |run| {
        behaviour(run, "_Jumpad_Activator_top_moving_blocks") == "removed"
    });
    assert!(
        !["asleep", "removed"].contains(&behaviour(&run, pad).as_str()),
        "the final pad woken: {}",
        behaviour(&run, pad)
    );
    assert!(!top_up(&mut run), "between fights here he stays over 90");
    // Back up to the plateau, onto the pad, east over the final blocks.
    walk(
        &mut run,
        stops,
        &[
            (42.0, -280.0),
            (35.0, -278.0),
            (26.0, -278.0),
            (24.0, -284.0),
            (26.0, -292.0),
            (28.5, -292.8),
        ],
        &mut |_| {},
    );
    let before = run.health().unwrap_or(0.0);
    let mut back = false;
    let top = hold_toward(&mut run, stops, 90.0, 900, &mut |run| {
        // The apex's back trigger takes the middle blocks off (and wakes
        // the back gates); it stays itself.
        back |= behaviour(run, "drill_block_middle_block_a") == "removed";
        let me = run.hero().pivot;
        me.x > 75.0 && me.y > 51.5 && run.hero().footing.supported
    });
    println!("on the apex at {} (top {top})", run.hero().pivot);
    assert!(top > 55.0, "the final blocks' pads threw him: {top}");
    assert!(back, "the apex's back trigger behind him");
    assert!(
        run.health().unwrap_or(0.0) >= before,
        "the blocks hurt no one"
    );
    // Down onto the boss floor and west until its trigger wakes.
    let woke = |run: &Run| behaviour(run, "TEMP_trigger_boss") == "wait";
    walk(
        &mut run,
        stops,
        &[
            (84.5, -300.0),
            (84.5, -308.0),
            (84.5, -313.0),
            (80.0, -314.5),
        ],
        &mut |_| {},
    );
    let mut before = run.hero().pivot;
    hold_toward(&mut run, stops, -90.0, 600, &mut |run| {
        let done = woke(run);
        if !done {
            before = run.hero().pivot;
        }
        done
    });
    println!(
        "on the boss floor at {}, its trigger woke at step {}",
        run.hero().pivot,
        run.steps
    );
    assert!(run.hero().pivot.y > 57.0, "on the boss floor");
    assert!(stops.is_empty(), "{stops:#?}");
    (run, before)
}

/// Setup_010's floor by the control room's door, put there past the intro
/// with `character` (none: Eruptor), the stick pressed at the door for 600
/// steps: where he ends and whether the room's interior took him in.
fn pressed_at_the_control_rooms_door(character: Option<Character>) -> (Run, bool) {
    let mut stops = Vec::new();
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_203,
        Setup {
            character,
            ..setup()
        },
    );
    if LOCK_PLAYED.get() {
        run.world.lock_puzzles.play();
    }
    for _ in 0..2 {
        still(&mut run, &mut stops, [false; 4]);
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    for k in 0..3000u32 {
        still(
            &mut run,
            &mut stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
        if k > 200 && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    // Onto the plateau by `Trigger_07_top_high`, which brings the room's
    // lock and door back, then by the door.
    run.put(Vec3::new(24.3, 37.7, -302.0), 0.0);
    for _ in 0..120u32 {
        still(&mut run, &mut stops, [false; 4]);
        if behaviour(&run, "Trigger_07_top_high") == "removed" {
            break;
        }
    }
    assert_eq!(behaviour(&run, "Trigger_07_top_high"), "removed");
    for _ in 0..60u32 {
        still(&mut run, &mut stops, [false; 4]);
    }
    run.put(Vec3::new(46.7, 27.3, -294.2), 180.0);
    for _ in 0..300u32 {
        still(&mut run, &mut stops, [false; 4]);
        if behaviour(&run, ROOM_DOOR) == "wait to be opened" {
            break;
        }
    }
    println!(
        "door {}, lock {}",
        behaviour(&run, ROOM_DOOR),
        behaviour(&run, "Lock_Template_control_room")
    );
    assert_eq!(
        behaviour(&run, ROOM_DOOR),
        "wait to be opened",
        "the door up"
    );
    let mut inside = false;
    for _ in 0..600u32 {
        let me = run.hero().pivot;
        inside |= me.x < -200.0;
        if inside {
            still(&mut run, &mut stops, [false; 4]);
            continue;
        }
        run.bench.view = (47.3 - me.x).atan2(-299.5 - me.z).to_degrees();
        run.bench.hold_view = true;
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    assert!(stops.is_empty(), "{stops:#?}");
    (run, inside)
}

/// openspec AS.1684: the control room's door holds a small hero, but its
/// interior's controller (`Interior_Controller.ai`) takes a Giant in by its
/// facing check (within its box's length and 6 ft, facing it) whatever the
/// door's spikes and lock, as its scripts have it: its lock-out reads the
/// script's own `undefined` and never holds. So a Giant gets past the lock
/// puzzle (AS.1661) into the room and on to its button.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_control_room_takes_a_giant_in_past_its_lock() {
    println!("load at start: {}", load());
    let (run, inside) = pressed_at_the_control_rooms_door(Some(TREE_REX));
    println!("Tree Rex at {} inside {inside}", run.hero().pivot);
    assert!(inside, "the interior took the Giant in");
    assert_eq!(
        behaviour(&run, "Interior_control_room"),
        "3. wait for exit",
        "in the room"
    );
    for name in ["Lock_Template_control_room", ROOM_DOOR] {
        assert_ne!(behaviour(&run, name), "removed", "{name} stands");
    }
    let (run, inside) = pressed_at_the_control_rooms_door(None);
    println!("Eruptor at {} inside {inside}", run.hero().pivot);
    assert!(!inside, "the door holds a small hero");
    assert!(
        run.hero().pivot.z > -296.5,
        "at the door: {}",
        run.hero().pivot
    );
    println!("load at end: {}", load());
}

/// The drill boss's master (`boss_drill_master`, a clone of the template
/// `TEMP_trigger_boss`'s start makes), with its placement, while it stands.
fn master(run: &Run) -> Option<(guac_script::Handle, guac_script::PlacementId)> {
    run.world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h) == "boss_drill_master")
        .filter(|h| run.world.actor(*h).is_some_and(|a| !a.removed))
        .find_map(|h| run.vm.placement_of(h).map(|id| (h, id)))
}

/// The master's behaviour now, its `current phase` and `attack stage`.
fn master_state(run: &Run) -> Option<(String, String, String)> {
    let (_, id) = master(run)?;
    let local = |n: &str| {
        run.vm
            .local(id, n)
            .map(|v| format!("{:?}", run.vm.value(v)))
            .unwrap_or_default()
    };
    Some((
        run.vm.behaviour(id).unwrap_or("?").to_owned(),
        local("current phase"),
        local("attack stage"),
    ))
}

/// The master's health (`boss creature info`'s `hp`).
fn master_hp(run: &Run) -> Option<i64> {
    let (_, id) = master(run)?;
    let info = run
        .vm
        .local(id, "boss creature info")
        .map(|v| run.vm.value(v))?;
    match run.vm.field(info, "hp").map(|v| run.vm.value(v))? {
        guac_script::Value::Int(i) => Some(i64::from(i)),
        guac_script::Value::Float(f) => Some(f as i64),
        _ => None,
    }
}

/// The live clones of `template`, by place.
fn clones_at(run: &Run, template: &str) -> Vec<Vec3> {
    run.world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h) == template)
        .filter_map(|h| {
            run.world
                .actor(h)
                .filter(|a| !a.removed)
                .map(|a| a.position)
        })
        .collect()
}

/// openspec AS.1663: the drill boss started from the boss floor's trigger.
/// The trigger's start clones the master and puts him on the arena's
/// centre (15.9 m in one step), and the master's first tick brings its
/// intro scene up the same step, so the move lands under the scene; its own
/// gate rises behind him, the top's sets go (the alcove's gate and its
/// teleporters with them, AS.1542), the intro's effects controller plays
/// the drill's landing, the boss's health bar is made, and with the scene
/// over the master goes to its first phase's slam. Nothing hurts him in the
/// intro; nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_drill_boss_starts_under_its_intro() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let (mut run, before) = to_the_boss_floor(&mut stops);
    // The step the trigger woke: the master cloned, the intro up, him on
    // the arena's centre.
    let moved = run.hero().pivot.distance(before);
    println!(
        "woke at {}: moved {moved:.2} m from {before} to {}, scene {:?}, HUD hidden {}",
        run.steps,
        run.hero().pivot,
        cutscene_name(&run),
        guacamole::scripts::player_hud_hidden(&run.vm)
    );
    assert!(
        moved > 10.0 && moved < 20.0,
        "the arena centre's move: {moved}"
    );
    assert_eq!(
        cutscene_name(&run).as_deref(),
        Some("203 drill boss - P1 CS"),
        "the move under the intro"
    );
    assert!(guacamole::anchors::scene_holds(&run.vm));
    assert!(master(&run).is_some(), "the master cloned");
    let hp = run.health();
    let mut states = Vec::new();
    let mut fx = Vec::new();
    for _ in 0..2400u32 {
        if let Some(s) = master_state(&run)
            && states.last() != Some(&s)
        {
            println!("  {} master {s:?}", run.steps);
            states.push(s);
        }
        for h in run.world.clones() {
            if run.world.name(h) == "203_IntroFXs_Controller"
                && let Some(id) = run.vm.placement_of(h)
                && let Some(b) = run.vm.behaviour(id)
                && fx.last().map(String::as_str) != Some(b)
            {
                fx.push(b.to_owned());
            }
        }
        if states
            .last()
            .is_some_and(|s| s.0 == "attack - p1 drill slam")
        {
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    println!("fx {fx:?}");
    let names: Vec<&str> = states.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "weak ai",
            "delay before starting anything",
            "weak ai",
            "attack - p1 drill slam"
        ],
        "{states:?}"
    );
    assert_eq!(states.last().unwrap().1, "Int(1)", "the first phase");
    for b in ["right claw lands", "drill lands", "drill pullout"] {
        assert!(
            fx.iter().any(|f| f == b),
            "the intro's effects: {b} in {fx:?}"
        );
    }
    assert_eq!(
        behaviour(&run, "enemy_gate_BOSS_Drill"),
        "wait to be opened"
    );
    for gone in [
        "enemy_gate_BOSS",
        "enemy_gate_aux_alcove",
        "TeleporterStart(1)",
        "TeleporterEnd(1)",
    ] {
        assert_eq!(behaviour(&run, gone), "removed", "{gone}");
    }
    let (_, id) = master(&run).expect("the master");
    let meter = run.vm.local(id, "health meter").map(|v| run.vm.value(v));
    assert!(
        !matches!(meter, None | Some(guac_script::Value::Null)),
        "the boss's health bar made: {meter:?}"
    );
    assert_eq!(master_hp(&run), Some(3500), "the boss's health");
    assert!(cutscene_name(&run).is_none(), "the scene over");
    assert_eq!(run.health(), hp, "nothing hurt him in the intro");
    // The slam's first stage marks where it will land.
    for _ in 0..5u32 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert_eq!(
        clones_at(&run, "boss_reticle").len(),
        1,
        "the slam's reticle"
    );
    // The HUD back after the scene.
    let slam = run.steps;
    let mut back = None;
    for _ in 0..1200u32 {
        if !guacamole::scripts::player_hud_hidden(&run.vm) {
            back = Some(run.steps);
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    println!("HUD back at {back:?}, the slam's reticle at {slam}");
    assert!(back.is_some(), "the HUD back");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The drill boss's dummies a hero's hits pass to it, each phase's (the
/// third's are on its listing from AS.1666).
const BOSS_DUMMIES: [&str; 7] = [
    "203_phase1_damage_dummy",
    "203_phase2_damage_dummyA",
    "203_phase2_damage_dummyB",
    "203_phase2_damage_dummyC",
    "203_phase3_damage_dummyA",
    "203_phase3_damage_dummyB",
    "203_phase3_damage_dummyC",
];

/// What a fight with the drill boss did ([`fight_the_boss`]).
#[derive(Debug, Default)]
struct BossFought {
    /// The master's behaviour and phase as they changed: step, behaviour,
    /// `current phase`.
    states: Vec<(u32, String, String)>,
    /// Each hurt he took: step and how much.
    hurts: Vec<(u32, f32)>,
    /// The test's write-backs of his health to 270 below 90 (the arena
    /// gives no food: a kid swaps figures instead).
    topped: u32,
    /// The boss's health after each change: step, health.
    hp: Vec<(u32, i64)>,
    /// Each slam's landing (its damage dummy made): step and his distance
    /// from it across the floor then.
    slams: Vec<(u32, f32)>,
    /// Whether `done` held before the cap.
    ended: bool,
    /// Each music track that started playing, in order (AS.1723).
    music: Vec<String>,
}

/// The music tracks (`mu_*`) playing with a rate past 0.
fn music_playing(run: &Run) -> Vec<String> {
    run.world
        .plays()
        .iter()
        .filter(|p| run.world.sequences()[p.sequence as usize].rate > 0.0)
        .filter_map(|p| p.name.clone().filter(|n| n.starts_with("mu_")))
        .collect()
}

/// The drill boss fought by a kid's rule until `done` or `cap` steps: with
/// a slam's warning sphere up he runs out from the master along his line
/// to 31 m (the slam lands 23.7 m out and hurts within 20 ft of it); else
/// to the nearest of the boss's dummies standing, hitting it (from 7 m off
/// one hung high, his lob arcing up to it), else the nearest Fire Chompy
/// near; his health written back to 270 by the test below 90, each
/// counted (not food: the arena drops none, so a kid swaps figures).
fn fight_the_boss(
    run: &mut Run,
    stops: &mut Vec<String>,
    cap: u32,
    done: &dyn Fn(&Run) -> bool,
) -> BossFought {
    let mut out = BossFought::default();
    let start = run.steps;
    let mut seen_hp = run.health().unwrap_or(0.0);
    let mut landed = false;
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    loop {
        if let Some((b, phase, _)) = master_state(run)
            && out.states.last().is_none_or(|s| s.1 != b || s.2 != phase)
        {
            out.states.push((run.steps, b, phase));
        }
        if let Some(h) = master_hp(run)
            && out.hp.last().is_none_or(|l| l.1 != h)
        {
            out.hp.push((run.steps, h));
        }
        for m in music_playing(run) {
            if !out.music.contains(&m) {
                out.music.push(m);
            }
        }
        let me = run.hero().pivot;
        if let Some(hp) = run.health() {
            if hp < seen_hp {
                out.hurts.push((run.steps, seen_hp - hp));
            }
            seen_hp = hp;
        }
        if done(run) {
            out.ended = true;
            return out;
        }
        if run.steps >= start + cap {
            return out;
        }
        if top_up(run) {
            out.topped += 1;
            seen_hp = run.health().unwrap_or(seen_hp);
        }
        if cutscene_name(run).is_some() || guacamole::anchors::scene_holds(&run.vm) {
            still(run, stops, [false; 4]);
            continue;
        }
        let master_at = master(run).and_then(|(h, _)| run.world.actor(h).map(|a| a.position));
        let sphere = clones_at(run, "boss_warning_sphere");
        match clones_at(run, "203_phase1_damage_dummy").first() {
            Some(d) if !landed => {
                landed = true;
                out.slams.push((run.steps, flat(*d, me)));
            }
            None => landed = false,
            _ => {}
        }
        let aim = |run: &mut Run, to: Vec3| {
            let me = run.hero().pivot;
            run.bench.view = (to.x - me.x).atan2(to.z - me.z).to_degrees();
            run.bench.hold_view = true;
        };
        if let (false, Some(m)) = (sphere.is_empty(), master_at) {
            let out_to = m + Vec3::new(me.x - m.x, 0.0, me.z - m.z).normalize_or_zero() * 31.0;
            aim(run, out_to);
            let push = if flat(out_to, me) > 0.8 { 1.0 } else { 0.0 };
            step(run, stops, Stick::new(0.0, push), [false; 4]);
            continue;
        }
        let nearest = |run: &Run, names: &[&str]| {
            names
                .iter()
                .flat_map(|n| clones_at(run, n))
                .filter(|p| (p.y - me.y).abs() < 8.0 && flat(*p, me) < 60.0)
                .min_by(|a, b| flat(*a, me).total_cmp(&flat(*b, me)))
        };
        let swing = run.steps.is_multiple_of(20);
        if let Some(d) = nearest(run, &BOSS_DUMMIES) {
            let far = flat(d, me);
            if d.y - me.y > 2.5 {
                // One hung high: stood 7 m off it, lobbing.
                let back = Vec3::new(me.x - d.x, 0.0, me.z - d.z).normalize_or_zero();
                let back = if back.length() < 0.5 {
                    Vec3::new(0.0, 0.0, 1.0)
                } else {
                    back
                };
                // 7 m off, and another distance each 400 steps his lob
                // hasn't moved the boss's health (openspec AS.2150: from 7 m
                // Tree Rex's lob missed a dummy hung over the floor for
                // 15,000 steps at a time, on one stream of the session's
                // draws as on another).
                let since = run.steps - out.hp.last().map_or(start, |h| h.0.max(start));
                let off = [7.0, 5.0, 9.5, 3.5][(since / 400) as usize % 4];
                let spot = d + back * off;
                if (far - off).abs() > 0.7 && flat(spot, me) > 0.7 {
                    aim(run, spot);
                    step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
                } else {
                    aim(run, d);
                    step(
                        run,
                        stops,
                        Stick::new(0.0, 0.15),
                        [swing, false, false, false],
                    );
                }
            } else {
                aim(run, d);
                let push = if far > 2.5 { 1.0 } else { 0.3 };
                step(
                    run,
                    stops,
                    Stick::new(0.0, push),
                    [far <= 5.0 && swing, false, false, false],
                );
            }
            continue;
        }
        if let Some(c) = nearest(run, &["Enemy_Chompy_Fire"]) {
            let far = flat(c, me);
            aim(run, c);
            let push = if far > 2.5 { 1.0 } else { 0.3 };
            step(
                run,
                stops,
                Stick::new(0.0, push),
                [far <= 5.0 && swing, false, false, false],
            );
            continue;
        }
        still(run, stops, [false; 4]);
    }
}

/// [`to_the_boss_floor`]'s run on through the drill boss's intro to its
/// first slam.
fn to_the_first_slam(stops: &mut Vec<String>) -> Run {
    let (mut run, _) = to_the_boss_floor(stops);
    for _ in 0..2400u32 {
        if master_state(&run).is_some_and(|s| s.0 == "attack - p1 drill slam") {
            return run;
        }
        still(&mut run, stops, [false; 4]);
    }
    panic!("no slam by step {}", run.steps);
}

/// openspec AS.1664: the drill boss's first phase fought by a kid's rule
/// from its first slam. Each slam's reticle follows him along his line from
/// the master, 23.7 m out, under a warning sphere that grows 3 s; run out
/// past it, he isn't caught. The drill sticks in the floor with its damage
/// dummy and a hero's hits on the dummy go to the boss; while it's stuck
/// rocks fly out of the hole, the closets let three Fire Chompies out and a
/// laser crosses the arena. Under 70% the master plays the change: its
/// scene, then the jump pads where the two covers stood. Hurts and the
/// test's health write-backs counted.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_drill_boss_first_phase_fought_to_its_pads() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = to_the_first_slam(&mut stops);
    let mut scene = None;
    let fought = fight_the_boss(&mut run, &mut stops, 9000, &|run| {
        master_state(run).is_some_and(|s| s.0 == "transition delay")
    });
    for _ in 0..1200u32 {
        if scene.is_none() && cutscene_name(&run).as_deref() == Some("203 drill boss - P2 CS") {
            scene = Some(run.steps);
        }
        if clones_at(&run, "203_boss_jumppad_L").len() == 1 {
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    println!("states {:?}", fought.states);
    println!("hp {:?}", fought.hp.iter().step_by(10).collect::<Vec<_>>());
    println!("slams {:?}", fought.slams);
    println!("hurts {:?} topped {}", fought.hurts, fought.topped);
    assert!(fought.ended, "phase 1 over");
    let slams = fought
        .states
        .iter()
        .filter(|s| s.1 == "attack - p1 drill slam")
        .count();
    assert!(slams >= 2, "slams: {slams}");
    assert!(
        fought.slams.len() == slams && fought.slams.iter().all(|s| s.1 > 6.1),
        "run out past each slam's 20 ft: {:?}",
        fought.slams
    );
    assert!(
        fought.hurts.iter().all(|h| h.1 < 60.0),
        "rocks and bites only: {:?}",
        fought.hurts
    );
    let hp = fought.hp.last().map(|h| h.1).unwrap_or(i64::MAX);
    assert!(hp <= 2450 && hp > 2000, "under 70% of 3500: {hp}");
    assert!(
        fought.topped <= 3,
        "the test's health write-backs: {}",
        fought.topped
    );
    // The change: its scene, the pads where the covers stood.
    assert!(scene.is_some(), "the change's scene");
    for (pad, at) in [
        ("203_boss_jumppad_L", Vec3::new(42.95, 57.68, -305.16)),
        ("203_boss_jumppad_R", Vec3::new(58.53, 57.76, -310.02)),
    ] {
        let p = clones_at(&run, pad);
        assert!(p.len() == 1 && p[0].distance(at) < 1.0, "{pad} at {p:?}");
        // Its own script running (a pad's has no named behaviour), not an
        // inert clone.
        let inert = run.vm.inert();
        let runs = run.world.clones().into_iter().any(|h| {
            run.world.name(h) == pad && run.vm.placement_of(h).is_some() && !inert.contains(&h)
        });
        assert!(runs, "{pad} runs its script");
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1665: the drill boss's second phase fought by a kid's rule,
/// on from the first (AS.1664's fight). Each sweep lays the drill along one
/// side with its three damage dummies on it 3-6 m up; from 7 m off he lobs
/// at them and the hits go to the boss, the drill staying down through the
/// window though the boss flinches (its flinch additive, AS.1742); the lasers and the closets'
/// foes come between. Under 40% of its health the third phase's scene, then
/// the whip. Hurts and the test's health write-backs counted.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_drill_boss_second_phase_fought_to_its_whip() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = to_the_first_slam(&mut stops);
    let first = fight_the_boss(&mut run, &mut stops, 9000, &|run| {
        master_state(run).is_some_and(|s| s.0 == "transition delay")
    });
    assert!(first.ended, "phase 1 over");
    let second = fight_the_boss(&mut run, &mut stops, 30000, &|run| {
        master_state(run).is_some_and(|s| s.0 == "attack - p3 drill whip")
    });
    let sweeps = second
        .states
        .iter()
        .filter(|s| s.1 == "attack - p2 drill sweep")
        .count();
    let hp_at = |at: u32| second.hp.iter().rev().find(|h| h.0 <= at).map(|h| h.1);
    let p3 = second.states.iter().find(|s| s.2 == "Int(3)").map(|s| s.0);
    println!("states {:?}", second.states);
    println!("hp {:?}", second.hp.iter().step_by(10).collect::<Vec<_>>());
    println!(
        "hurts {} (max {:?}) topped {}",
        second.hurts.len(),
        second.hurts.iter().map(|h| h.1 as i32).max(),
        second.topped
    );
    assert!(second.ended, "the whip reached");
    assert!(sweeps >= 2, "sweeps: {sweeps}");
    let low = second.hp.iter().map(|h| h.1).min().unwrap_or(i64::MAX);
    assert!(low <= 1400 && low > 900, "under 40% of 3500: {low}");
    // Each window's hits stood: the boss fought down a sweep at a time.
    let mut down = 0;
    for w in second.states.windows(2) {
        if w[0].1 == "attack - p2 drill sweep"
            && let (Some(a), Some(b)) = (hp_at(w[0].0), hp_at(w[1].0))
        {
            down = down.max(a - b);
        }
    }
    assert!(down >= 150, "a sweep's window fought down: {down}");
    assert!(
        second.states.iter().any(|s| s.1 == "transition delay"),
        "the change to the third phase"
    );
    assert!(p3.is_some(), "the third phase");
    assert!(
        second.topped <= 8,
        "the test's health write-backs: {}",
        second.topped
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1666: the drill boss fought by a kid's rule from its first
/// slam to its death and the level's end. The third phase's whip slams
/// three places, each leaving a damage dummy on the floor; the closets let
/// Fire Chompies and a shield swarmer out. At none of its health its death
/// scene and the final fall; the master, its voice player done, takes
/// itself off, and `TEMP_trigger_boss`, which waits on that, takes itself
/// off, records the level's end and the switch goes to the hub. Hurts and
/// the test's health write-backs (no food: a kid swaps figures) counted
/// over the whole fight.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_drill_boss_fought_to_its_death_and_the_levels_end() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = to_the_first_slam(&mut stops);
    let start = run.steps;
    let fought = fight_the_boss(&mut run, &mut stops, 45000, &|run| {
        master_state(run).is_some_and(|s| s.0 == "new death")
    });
    let died = run.steps;
    println!(
        "states {:?}",
        fought
            .states
            .iter()
            .filter(|s| s.1 != "weak ai")
            .collect::<Vec<_>>()
    );
    println!(
        "hurts {} (max {:?}) topped {}, the death at {died} ({} steps of fight)",
        fought.hurts.len(),
        fought.hurts.iter().map(|h| h.1 as i32).max(),
        fought.topped,
        died - start
    );
    assert!(fought.ended, "the boss died");
    assert_eq!(master_hp(&run), Some(0), "at none of its health");
    for phase in [
        "attack - p1 drill slam",
        "attack - p2 drill sweep",
        "attack - p3 drill whip",
    ] {
        assert!(fought.states.iter().any(|s| s.1 == phase), "{phase}");
    }
    assert!(
        fought.topped <= 20,
        "the test's health write-backs: {}",
        fought.topped
    );
    // The death's scene, the final fall, the master gone, the level ended.
    let (mut scene, mut fall, mut gone, mut recorded) = (None, None, None, None);
    let mut music = fought.music.clone();
    while run.world.level_change().is_none() {
        for m in music_playing(&run) {
            if !music.contains(&m) {
                music.push(m);
            }
        }
        assert!(
            run.steps < died + 3000,
            "no level change by step {}",
            run.steps
        );
        if scene.is_none() && cutscene_name(&run).as_deref() == Some("203 drill boss - P4 CS") {
            scene = Some(run.steps);
        }
        if fall.is_none() && !clones_at(&run, "203_FinalFallFXs_Controller").is_empty() {
            fall = Some(run.steps);
        }
        if gone.is_none() && master(&run).is_none() {
            gone = Some(run.steps);
        }
        if recorded.is_none() && guacamole::level_end::recorded(&run.vm).is_some() {
            recorded = Some(run.steps);
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    let change = run.world.level_change().cloned().unwrap();
    println!(
        "scene {scene:?}, fall {fall:?}, master gone {gone:?}, recorded {recorded:?}, change at {}: {change:?}",
        run.steps
    );
    // AS.1723: the boss's own music, a track a phase, its outro at the
    // death, and none left playing at the change.
    println!("music {music:?}, at the change {:?}", music_playing(&run));
    for track in [
        "mu_203_drill_boss_03_stage1_156bpm",
        "mu_203_drill_boss_05_stage2_156bpm",
        "mu_203_drill_boss_06_stage3_176bpm",
        "mu_203_drill_boss_07_igc_outro_bed",
    ] {
        assert!(music.iter().any(|m| m == track), "{track} in {music:?}");
    }
    assert!(
        music_playing(&run).is_empty(),
        "the music over at the change"
    );
    assert!(scene.is_some(), "the death's scene");
    assert!(fall.is_some(), "the final fall's effects");
    assert!(gone.is_some(), "the master took itself off");
    assert_eq!(behaviour(&run, "TEMP_trigger_boss"), "removed");
    assert!(recorded.is_some(), "the level end recorded");
    assert_eq!(change.name, "level_hub_2_stage_1", "back to the hub");
    let to = guacamole::level_end::recorded(&run.vm).expect("the level end");
    assert_eq!(change.value, to, "the level end's own string");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The hero a `Combat - Hurt Creature` call names as its target.
fn hurt_target(call: &guac_script::CallRecord) -> Option<guac_script::Handle> {
    match call.var("target")? {
        guac_script::Recorded::Value(guac_script::Value::Entity(h)) => Some(*h),
        guac_script::Recorded::Fields(f) => f.iter().find_map(|(k, v)| match v {
            guac_script::Value::Entity(h) if k == "creature" => Some(*h),
            _ => None,
        }),
        _ => None,
    }
}

/// openspec AS.1740: the drill slam's go-here arrows point at the two
/// covers, and a hero behind the nearer one, on its side away from where
/// the slam lands, is reached by neither its shockwave (the master's hurt
/// as its units cross the floor) nor its rocks (each a projectile that
/// detonates on walls, about 140 a slam, run by the portal manager): both
/// stop at the cover. Two slams, from the first; the hurts counted by the
/// script that called the hurt.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_drill_slam_is_hidden_from_behind_the_cover() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = to_the_first_slam(&mut stops);
    assert!(
        run.vm.watch_call("Combat - Hurt Creature"),
        "the hurt macro"
    );
    // 2.5 m past the cover's middle.
    let behind = 2.5f32;
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let covers = [at(&run, "boss_pipe_ML"), at(&run, "boss_pipe_MR")];
    let mut read_to = run.vm.steps();
    let mut rocks = std::collections::HashSet::new();
    let mut hurts: Vec<(u32, String)> = Vec::new();
    let (mut slams, mut landed, mut stuck) = (0u32, false, None);
    let start = run.steps;
    while run.steps < start + 4000 {
        for c in run.vm.watched_calls() {
            if c.step > read_to
                && c.def.trim() == "Combat - Hurt Creature"
                && hurt_target(c) == Some(run.hero)
            {
                hurts.push((run.steps, run.world.name(c.placement).to_string()));
            }
        }
        read_to = run.vm.steps();
        for h in run.world.clones() {
            if run.world.name(h) == "boss_drill_rock" {
                rocks.insert(h);
            }
        }
        match clones_at(&run, "203_phase1_damage_dummy").first() {
            Some(_) if !landed => {
                landed = true;
                slams += 1;
            }
            None => landed = false,
            _ => {}
        }
        let stage = master_state(&run).map(|s| s.2).unwrap_or_default();
        if slams == 2 && stage == "Int(31)" {
            stuck = Some(run.steps);
            break;
        }
        // Behind the nearer cover, away from where it lands (the reticle,
        // then the stuck drill's dummy; before either, the master).
        let me = run.hero().pivot;
        let hole = clones_at(&run, "boss_reticle")
            .first()
            .copied()
            .or_else(|| clones_at(&run, "203_phase1_damage_dummy").first().copied())
            .or_else(|| master(&run).and_then(|(h, _)| run.world.actor(h).map(|a| a.position)));
        let Some(hole) = hole else {
            still(&mut run, &mut stops, [false; 4]);
            continue;
        };
        let c = if flat(covers[0], me) < flat(covers[1], me) {
            covers[0]
        } else {
            covers[1]
        };
        let spot = c + Vec3::new(c.x - hole.x, 0.0, c.z - hole.z).normalize_or_zero() * behind;
        run.bench.view = (spot.x - me.x).atan2(spot.z - me.z).to_degrees();
        run.bench.hold_view = true;
        let push = if flat(spot, me) > 0.6 { 1.0 } else { 0.0 };
        step(&mut run, &mut stops, Stick::new(0.0, push), [false; 4]);
    }
    println!(
        "slams {slams}, rocks {}, stuck at {stuck:?}, hurts {hurts:?}",
        rocks.len()
    );
    assert!(stuck.is_some(), "two slams landed and stuck");
    assert!(rocks.len() >= 200, "the rocks flew: {}", rocks.len());
    let by_slam: Vec<_> = hurts
        .iter()
        .filter(|h| h.1 == "boss_drill_master" || h.1 == "Spyro_PortalManager")
        .collect();
    assert!(by_slam.is_empty(), "the slam reached him: {by_slam:?}");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// A Giant put onto the boss floor and on to the master's first slam,
/// past the intro: puts on the plateau and the apex's ramp (the control
/// room's lock and Setup_010 aren't this test's), then walked to the
/// trigger. He stands on the solid his own scripts set, as every bench hero
/// does since AS.1872.
fn giant_to_the_first_slam(stops: &mut Vec<String>) -> Run {
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_203,
        Setup {
            character: Some(TREE_REX),
            ..setup()
        },
    );
    for _ in 0..2 {
        still(&mut run, stops, [false; 4]);
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    for k in 0..3000u32 {
        still(
            &mut run,
            stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
        if k > 200 && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    run.put(Vec3::new(24.3, 37.7, -302.0), 0.0);
    for _ in 0..180u32 {
        still(&mut run, stops, [false; 4]);
    }
    run.put(Vec3::new(84.5, 57.7, -300.0), 180.0);
    for _ in 0..30u32 {
        still(&mut run, stops, [false; 4]);
    }
    walk(
        &mut run,
        stops,
        &[(84.5, -308.0), (84.5, -313.0), (80.0, -314.5)],
        &mut |_| {},
    );
    hold_toward(&mut run, stops, -90.0, 900, &mut |run| {
        behaviour(run, "TEMP_trigger_boss") == "wait"
    });
    for _ in 0..2600u32 {
        if master_state(&run).is_some_and(|s| s.0 == "attack - p1 drill slam") {
            return run;
        }
        still(&mut run, stops, [false; 4]);
    }
    panic!("no slam by step {}", run.steps);
}

/// openspec AS.1873: Tree Rex at his own size beats the drill boss by the
/// rule a kid could follow ([`fight_the_boss`]: out of the slam's warning
/// sphere, else at the nearest of the boss's dummies hitting it, one hung
/// high from 7 m off, else the nearest Fire Chompy). His first attack
/// reaches a dummy hung 5.6-5.9 m up from under it to 7 m off (28-42 a hit),
/// so nothing a Giant lacks stands between him and the death. Put onto the
/// boss floor ([`giant_to_the_first_slam`]); his health written back to 270
/// below 90 by the test, each write counted and printed beside the fight's
/// length, for Eruptor's on the same rule (27,406 steps, 12 write-backs).
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_drill_boss_fought_to_its_death_by_a_giant_at_his_own_size() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = giant_to_the_first_slam(&mut stops);
    assert!(
        matches!(
            run.hero().solid().shape,
            guac_motion::seam::Shape::Capsule { radius, .. } if radius > 2.0
        ),
        "on his scripts' capsule: {:?}",
        run.hero().solid()
    );
    let start = run.steps;
    let fought = fight_the_boss(&mut run, &mut stops, 60000, &|run| {
        master_state(run).is_some_and(|s| s.0 == "new death")
    });
    let phases: Vec<&str> = fought.states.iter().map(|s| s.2.as_str()).collect();
    println!(
        "the death at {}: {} steps of fight, hurts {} ({} lost), write-backs {}, slams {:?}, boss health {:?}",
        run.steps,
        run.steps - start,
        fought.hurts.len(),
        fought.hurts.iter().map(|h| h.1).sum::<f32>(),
        fought.topped,
        fought.slams,
        fought.hp
    );
    assert!(fought.ended, "the boss died by step {}", run.steps);
    assert_eq!(master_hp(&run), Some(0));
    for p in ["Int(1)", "Int(2)", "Int(3)"] {
        assert!(phases.contains(&p), "phase {p}: {phases:?}");
    }
    assert!(fought.topped <= 30, "write-backs {}", fought.topped);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1871 (split from AS.1743): the slam's rocks against a Giant
/// at his own size. Tree Rex's scripts give him a capsule of about 2 m
/// across the middle, where the bench gave every hero Eruptor's 0.86 m
/// sphere; on the TV, which sets his scripts' solid, he took about 34 rocks
/// walking onto the hole after a slam, and on the bench 5. Run out from the
/// sphere by the kid's rule, then onto the hole as it lands; the portal
/// manager's hurts on him counted over the 200 steps from the landing.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_slam_rocks_hit_a_giant_at_his_own_size() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = giant_to_the_first_slam(&mut stops);
    assert!(
        run.vm.watch_call("Combat - Hurt Creature"),
        "the hurt macro"
    );
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let mut read_to = run.vm.steps();
    let mut landed = None;
    let mut rocks = 0u32;
    let start = run.steps;
    while run.steps < start + 2400 {
        for c in run.vm.watched_calls() {
            if c.step > read_to
                && c.def.trim() == "Combat - Hurt Creature"
                && hurt_target(c) == Some(run.hero)
                && run.world.name(c.placement) == "Spyro_PortalManager"
                && landed.is_some()
            {
                rocks += 1;
            }
        }
        read_to = run.vm.steps();
        top_up(&mut run);
        let hole = clones_at(&run, "203_phase1_damage_dummy").first().copied();
        match (hole, landed) {
            (Some(_), None) => landed = Some(run.steps),
            (_, Some(l)) if run.steps > l + 200 => break,
            _ => {}
        }
        let Some(hole) = hole else {
            let _ = fight_the_boss(&mut run, &mut stops, 1, &|_| false);
            continue;
        };
        let me = run.hero().pivot;
        run.bench.view = (hole.x - me.x).atan2(hole.z - me.z).to_degrees();
        run.bench.hold_view = true;
        let push = if flat(hole, me) > 0.5 { 1.0 } else { 0.0 };
        step(&mut run, &mut stops, Stick::new(0.0, push), [false; 4]);
    }
    println!(
        "landed {landed:?}, rock hurts {rocks}, solid {:?}",
        run.hero().solid()
    );
    assert!(landed.is_some(), "the slam landed");
    assert!(rocks >= 12, "rocks on a Giant his size: {rocks}");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1723: level 203's music by its own scripts: its music
/// controller, dynamic sound controller and beat watcher listed, strict
/// from the level's start, the explore track playing from the start and
/// nothing stopped. Off the listing the level played no music at all.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_music_plays_from_its_start() {
    println!("load at start: {}", load());
    let (mut run, _) = run_on_level(Mode::Strict, LEVEL_203, setup());
    for _ in 0..2 {
        run.step().unwrap_or_else(|h| panic!("{h}"));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let mut first = None;
    for _ in 0..600u32 {
        run.step().unwrap_or_else(|h| panic!("{h}"));
        if first.is_none()
            && music_playing(&run)
                .iter()
                .any(|m| m == "mu_203_explore_w_sfx")
        {
            first = Some(run.steps);
        }
    }
    println!("explore from {first:?}, playing {:?}", music_playing(&run));
    assert!(
        first.is_some_and(|s| s < 60),
        "the explore track from the start"
    );
    assert_eq!(music_playing(&run), ["mu_203_explore_w_sfx"]);
    // Each of the three running its own script (openspec AS.1822): the
    // dynamic controller starts the explore track too, so the track alone
    // doesn't say the music controller is listed.
    let inert = run.vm.inert();
    for name in [
        "Music_Level_Controller",
        "dynamic_sound_controller",
        "particle_beat watcher",
    ] {
        let (h, _) = run.placed(name);
        assert!(!inert.contains(&h), "{name} inert");
        assert!(
            !["asleep", "removed"].contains(&behaviour(&run, name).as_str()),
            "{name}: {}",
            behaviour(&run, name)
        );
    }
    println!("load at end: {}", load());
}

/// The lock's standing behaviour, its talk's, and its last.
const LOCK_STANDS: &str = "1. manage external lock ";
const LOCK_GONE: &str = "5. destroy_lock";

/// Whether the board this run plays is up, the lock found for it.
fn board_up(run: &Run) -> bool {
    let lock = run.placed(LOCK).0;
    run.world
        .lock_puzzles
        .live
        .as_ref()
        .is_some_and(|l| l.puzzle.is_some() && l.lock == Some(lock))
}

/// The talk button and the first action pressed in turn every 20 steps
/// (the lock's yes-or-no answered yes) until the board is up.
fn talk_to_the_lock(run: &mut Run, stops: &mut Vec<String>) {
    assert_eq!(behaviour(run, LOCK), LOCK_STANDS, "the lock standing");
    for k in 0..900u32 {
        let press = match k % 40 {
            0 => [false, false, false, true],
            20 => [true, false, false, false],
            _ => [false; 4],
        };
        still(run, stops, press);
        if board_up(run) {
            still(run, stops, [false; 4]);
            return;
        }
    }
    panic!(
        "no board in 900 steps of talk: the lock {}, the board {:?}, him at {}",
        behaviour(run, LOCK),
        run.world
            .lock_puzzles
            .live
            .as_ref()
            .map(|l| l.phase.clone()),
        run.hero().pivot
    );
}

/// Steps with the pads at rest until `done`, failing on 600 steps of
/// nothing.
fn until_203(
    run: &mut Run,
    stops: &mut Vec<String>,
    what: &str,
    done: impl Fn(&Run) -> bool,
) -> u32 {
    let from = run.steps;
    while !done(run) {
        assert!(run.steps - from < 600, "{what}: nothing in 600 steps");
        still(run, stops, [false; 4]);
    }
    run.steps - from
}

/// The board solved by its fewest turns, each a full stick pushed 8 steps
/// and let go 8, as a pad posts it: the turns against the board's own
/// perfect count, and him held while it's up.
fn solve_the_board(run: &mut Run, stops: &mut Vec<String>) {
    let (way, counts) = {
        let p = run
            .world
            .lock_puzzles
            .live
            .as_ref()
            .unwrap()
            .puzzle
            .as_ref()
            .unwrap();
        (p.solve().expect("the board wins"), p.board.counts)
    };
    println!(
        "the board's fewest turns {} against perfect {}",
        way.len(),
        counts[0]
    );
    assert!(way.len() as u32 <= counts[0], "the fewest rate perfect");
    let at = run.hero().pivot;
    let health = run.health();
    for t in &way {
        let x = if *t == guacamole::lock_rules::Turn::Right {
            1.0
        } else {
            -1.0
        };
        for _ in 0..8 {
            step(run, stops, Stick::new(x, 0.0), [false; 4]);
        }
        for _ in 0..8 {
            still(run, stops, [false; 4]);
        }
    }
    let turns = run
        .world
        .lock_puzzles
        .live
        .as_ref()
        .unwrap()
        .puzzle
        .as_ref()
        .unwrap()
        .turns;
    assert_eq!(turns as usize, way.len(), "one turn a push");
    assert!(run.hero().pivot.distance(at) < 0.05, "the board holds him");
    assert_eq!(run.health(), health, "nothing reaches him at the board");
}

/// The quit by back, after a turn or `at_once`: told 99, the lock standing
/// again with its talk, the door still up, him walking.
fn quit_the_board(run: &mut Run, stops: &mut Vec<String>, at_once: bool) {
    if !at_once {
        for _ in 0..8 {
            step(run, stops, Stick::new(1.0, 0.0), [false; 4]);
        }
        for _ in 0..8 {
            still(run, stops, [false; 4]);
        }
    }
    let ends = run.world.lock_puzzles.ends.len();
    for _ in 0..4 {
        still(run, stops, [false, false, true, false]);
    }
    until_203(run, stops, "the quit told", |r| {
        r.world.lock_puzzles.ends.len() > ends
    });
    assert_eq!(
        run.world.lock_puzzles.ends.last(),
        Some(&guacamole::lock_puzzle::QUIT)
    );
    let back = until_203(run, stops, "the lock standing again", |r| {
        behaviour(r, LOCK) == LOCK_STANDS
    });
    println!("quit (at once {at_once}): the lock standing {back} steps on");
    assert_eq!(behaviour(run, ROOM_DOOR), "wait to be opened");
    assert!(!run.world.lock_puzzles.holds());
    assert!(run.health().is_some(), "his health read");
    assert!(
        !guacamole::scripts::player_hud_hidden(&run.vm),
        "the HUD back"
    );
}

/// The win told 1, the lock's own script bursting it and its door's own
/// open path lowering the spikes.
fn won_and_the_door_lowers(run: &mut Run, stops: &mut Vec<String>) {
    let told = until_203(run, stops, "the win told", |r| {
        r.world.lock_puzzles.ends.last() == Some(&guacamole::lock_puzzle::WON)
    });
    let burst = until_203(run, stops, "the lock's burst", |r| {
        behaviour(r, LOCK) == LOCK_GONE || behaviour(r, LOCK) == "removed"
    });
    let lowered = until_203(run, stops, "the door off its wait", |r| {
        behaviour(r, ROOM_DOOR) != "wait to be opened"
    });
    println!(
        "won: told {told} steps after the last turn, the lock bursting {burst} on, the door {} {lowered} after",
        behaviour(run, ROOM_DOOR)
    );
    for _ in 0..120 {
        still(run, stops, [false; 4]);
    }
    assert!(run.health().is_some(), "his health read");
    assert!(
        !guacamole::scripts::player_hud_hidden(&run.vm),
        "the HUD back"
    );
}

/// openspec AS.1683, AS.1692: a level-1 Eruptor by his own play from the
/// level's start to the control room's door, its lock listed and played as
/// a build with `played-lock-puzzles` does: the talk, the board solved by
/// posted turns, the lock bursting and the door lowering by their own
/// scripts (no hook), into the room and onto its button.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_control_rooms_lock_won_on_its_board_and_into_the_room() {
    println!("load at start: {}", load());
    LOCK_PLAYED.set(true);
    let mut stops = Vec::new();
    let mut run = to_the_control_rooms_door(&mut stops);
    let (_, lock_at) = run.placed(LOCK);
    println!("the lock at {} (him at {})", run.at(LOCK), run.hero().pivot);
    let _ = lock_at;
    talk_to_the_lock(&mut run, &mut stops);
    solve_the_board(&mut run, &mut stops);
    won_and_the_door_lowers(&mut run, &mut stops);
    walk(&mut run, &mut stops, &[(47.3, -295.5)], &mut |_| {});
    hold_toward(&mut run, &mut stops, 180.0, 600, &mut |run| {
        run.hero().pivot.x < -200.0
    });
    println!("in the control room at {}", run.hero().pivot);
    let mut pressed = false;
    walk(
        &mut run,
        &mut stops,
        &[
            (-279.0, -486.0),
            (-294.0, -486.0),
            (-295.0, -479.0),
            (-296.3, -476.8),
        ],
        &mut |run| pressed |= behaviour(run, "button_control_room") == "simple camera pan",
    );
    assert!(pressed, "the button pressed");
    // openspec AS.2407: the lock's burst pieces fly and go. Off the listing
    // each stood where the lock burst.
    let pieces: Vec<(String, bool)> = run
        .world
        .clones()
        .into_iter()
        .map(|c| (run.world.name(c), run.world.removed(c)))
        .filter(|(n, _)| n.starts_with("Destroyed_Part_"))
        .collect();
    println!("the lock's pieces (name, gone): {pieces:?}");
    assert!(!pieces.is_empty(), "no piece made");
    assert!(pieces.iter().all(|(_, gone)| *gone), "{pieces:?}");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.2880: a board opens by the talk button alone. A level-1
/// Eruptor by his own play to the control room's door, its lock listed and
/// played: attack mashed (pressed 4 steps in 8) there for 600 steps opens
/// no board; the talk button then does.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_control_rooms_lock_opens_by_the_talk_button_and_never_by_attack() {
    println!("load at start: {}", load());
    LOCK_PLAYED.set(true);
    let mut stops = Vec::new();
    let mut run = to_the_control_rooms_door(&mut stops);
    let mut up = 0;
    for k in 0..600u32 {
        still(&mut run, &mut stops, [k % 8 < 4, false, false, false]);
        up += u32::from(run.world.lock_puzzles.live.is_some());
    }
    println!(
        "a board up {up} of 600 mashed steps, him at {}",
        run.hero().pivot
    );
    assert_eq!(up, 0, "no board while attack is mashed");
    talk_to_the_lock(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The level's `Enemies` standing (not asleep, dead or gone), and those of
/// them under `State - Under Designer Control`.
fn enemies_held(run: &Run) -> (Vec<String>, Vec<String>) {
    let vm = &run.vm;
    let all: Vec<guac_script::Handle> = vm
        .program()
        .global_named("Enemies")
        .and_then(|g| vm.global_peek(g))
        .and_then(|s| vm.set(s))
        .map(|l| {
            l.iter()
                .filter_map(|v| match vm.value(*v) {
                    guac_script::Value::Entity(h) => Some(h),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let standing: Vec<guac_script::Handle> = all
        .into_iter()
        .filter(|h| {
            vm.placement_of(*h)
                .is_some_and(|id| !vm.removed(id) && !vm.asleep(id))
                && state_of(run, *h).as_deref() != Some("State - Dead")
        })
        .collect();
    let held = standing
        .iter()
        .filter(|h| state_of(run, **h).as_deref() == Some("State - Under Designer Control"))
        .map(|h| run.world.name(*h).to_string())
        .collect();
    (
        standing
            .iter()
            .map(|h| run.world.name(*h).to_string())
            .collect(),
        held,
    )
}

/// openspec AS.2880: the control room's lock talked to by a level-1 Eruptor
/// who walked there, its lock listed and played: 20 steps into the board
/// every enemy standing in the level is under designer control, nothing
/// hurts him while it's up, and a hit put through the scripts with his
/// `invulnerable` cleared takes nothing; back quits it, the enemies go
/// free and his shield is given back.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_control_rooms_board_holds_the_enemies_and_shields_him() {
    println!("load at start: {}", load());
    LOCK_PLAYED.set(true);
    let mut stops = Vec::new();
    let mut run = to_the_control_rooms_door(&mut stops);
    talk_to_the_lock(&mut run, &mut stops);
    let (mut standing, mut held, mut lost, mut hit) = (Vec::new(), Vec::new(), 0.0f32, None);
    for t in 1..=600u32 {
        if t == 99 {
            set_invulnerable(&mut run, 0);
        }
        if t == 100 {
            let before = run.health().unwrap_or(0.0);
            scripted_hit(&mut run, LOCK, 40.0);
            hit = Some(before - run.health().unwrap_or(0.0));
        }
        let hp0 = run.health().unwrap_or(0.0);
        still(&mut run, &mut stops, [false; 4]);
        lost += (hp0 - run.health().unwrap_or(0.0)).max(0.0);
        if t == 20 {
            (standing, held) = enemies_held(&run);
        }
    }
    println!("standing {standing:?}, held {held:?}, lost {lost}, the hit took {hit:?}");
    assert!(!standing.is_empty(), "enemies standing");
    assert_eq!(held, standing, "every enemy standing held");
    assert_eq!(lost, 0.0, "nothing hurt him with the board up");
    assert_eq!(hit, Some(0.0), "the scripted hit took nothing");
    run.world
        .lock_puzzles
        .press(guacamole::lock_puzzle::Press::Back);
    until_203(&mut run, &mut stops, "the board quit", |r| {
        r.world.lock_puzzles.live.is_none()
    });
    for _ in 0..30 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let (_, kept) = enemies_held(&run);
    assert!(kept.is_empty(), "the enemies let go: {kept:?}");
    assert_eq!(invulnerable(&run), Some(0), "his shield given back");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1681, AS.1692: a level-1 Eruptor PUT by the control room's
/// door (as [`pressed_at_the_control_rooms_door`] puts him) with its lock
/// listed and played: a quit after a turn, a back the moment the board is
/// up, his figure taken off and put back with the board up, each leaving
/// the lock standing and him walking; then the board won and the door down.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_control_rooms_lock_quit_figure_off_then_won_from_a_put() {
    println!("load at start: {}", load());
    LOCK_PLAYED.set(true);
    let mut stops = Vec::new();
    let (mut run, _) = run_on_level(Mode::Play, LEVEL_203, setup());
    run.world.lock_puzzles.play();
    for _ in 0..2 {
        still(&mut run, &mut stops, [false; 4]);
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    for k in 0..3000u32 {
        still(
            &mut run,
            &mut stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
        if k > 200 && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    // The put: onto the plateau by `Trigger_07_top_high`, which brings the
    // lock and the door back, then by the door.
    run.put(Vec3::new(24.3, 37.7, -302.0), 0.0);
    until_203(&mut run, &mut stops, "the top-high trigger", |r| {
        behaviour(r, "Trigger_07_top_high") == "removed"
    });
    for _ in 0..60u32 {
        still(&mut run, &mut stops, [false; 4]);
    }
    run.put(Vec3::new(46.7, 27.3, -294.2), 180.0);
    until_203(&mut run, &mut stops, "the door up", |r| {
        behaviour(r, ROOM_DOOR) == "wait to be opened"
    });
    println!("the lock at {} (him at {})", run.at(LOCK), run.hero().pivot);
    talk_to_the_lock(&mut run, &mut stops);
    quit_the_board(&mut run, &mut stops, false);
    talk_to_the_lock(&mut run, &mut stops);
    quit_the_board(&mut run, &mut stops, true);
    // His figure off with the board up, then back: the board stays his.
    talk_to_the_lock(&mut run, &mut stops);
    run.deactivate().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    until_203(&mut run, &mut stops, "him back", |r| r.health().is_some());
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(
        board_up(&run),
        "the board up again after his figure came back"
    );
    solve_the_board(&mut run, &mut stops);
    won_and_the_door_lowers(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1684 with the lock listed and played: Tree Rex's scripts on
/// Eruptor's body in the seam (as [`Setup::character`] gives them) are still
/// taken into the room by the interior's facing check, the lock standing,
/// and a small hero is still held. A Giant's own body on the TV is held by
/// the lock's sphere about 6.6 m out and doesn't get in (the as-lock-pieces
/// review's Mac run): this pins the interior's check, not the TV.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_control_room_takes_a_giant_past_its_played_lock() {
    println!("load at start: {}", load());
    LOCK_PLAYED.set(true);
    let (run, inside) = pressed_at_the_control_rooms_door(Some(TREE_REX));
    println!("Tree Rex at {} inside {inside}", run.hero().pivot);
    assert!(inside, "the interior took the Giant in");
    assert_ne!(behaviour(&run, LOCK), "removed", "the lock standing");
    let (run, inside) = pressed_at_the_control_rooms_door(None);
    println!("Eruptor at {} inside {inside}", run.hero().pivot);
    assert!(!inside, "the door holds a small hero");
    println!("load at end: {}", load());
}

/// openspec AS.1821: level 203 from its start to the hub with no put and no
/// hook, for a host profile whose save session is served each step as the
/// TV serves it: a level-1 Eruptor by his own play to the control room's
/// door, its lock listed and played (the talk, the board solved by posted
/// turns, its own burst and door), the room, the golem's fight, the pads
/// onto the boss floor, and the drill boss fought by
/// [`fight_the_boss`]'s rule to its death and the level's change to the hub.
/// The test's health write-backs (below 90 back to 270 on the walk and in
/// the fight) are its only writes, the fight's counted. A phone's quit at
/// the change makes the pause menu's save off the run: 203's adventure done
/// in it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_from_its_start_through_its_lock_to_the_boss_death_and_the_hub() {
    println!("load at start: {}", load());
    LOCK_PLAYED.set(true);
    SAVES.set(Some((
        guacamole::story_save::Session::new(Some("01HOSTPROFILE".into())),
        Vec::new(),
    )));
    let mut stops = Vec::new();
    let mut run = to_the_first_slam(&mut stops);
    assert!(
        run.world
            .lock_puzzles
            .ends
            .contains(&guacamole::lock_puzzle::WON),
        "the lock won on its board"
    );
    let adventure = match run.vm.global_peek(
        run.vm
            .program()
            .global_named("Current Adventure Title")
            .unwrap(),
    ) {
        Some(guac_script::Value::Object(o)) => run.vm.program().name_of(o).map(str::to_owned),
        _ => None,
    }
    .expect("203's adventure");
    let fought = fight_the_boss(&mut run, &mut stops, 45000, &|run| {
        master_state(run).is_some_and(|s| s.0 == "new death")
    });
    let died = run.steps;
    println!(
        "the death at {died}: hurts {} topped {}",
        fought.hurts.len(),
        fought.topped
    );
    assert!(fought.ended, "the boss died");
    assert_eq!(master_hp(&run), Some(0));
    assert!(
        fought.topped <= 20,
        "the test's health write-backs: {}",
        fought.topped
    );
    while run.world.level_change().is_none() {
        assert!(run.steps < died + 3000, "no change by step {}", run.steps);
        still(&mut run, &mut stops, [false; 4]);
    }
    let change = run.world.level_change().cloned().unwrap();
    assert_eq!(change.name, "level_hub_2_stage_1", "back to the hub");
    let rows = SAVES.with_borrow(|s| s.as_ref().map_or(0, |s| s.1.len()));
    println!(
        "{adventure}: {rows} saves written by the change at {}",
        run.steps
    );
    assert!(rows >= 1, "the start's save");
    // The pause menu's quit at the hub's door, off the run.
    let mut quitting = SAVES.with_borrow(|s| s.as_ref().unwrap().0.clone());
    let quit = {
        let mut spawn = guacamole::scripts::headless_spawner(1 << 50);
        let mut engine = guacamole::script_engine::NoEngine;
        let mut host = guacamole::scripts::WorldHost {
            world: &mut run.world,
            engine: &mut engine,
            generator: &mut run.generator,
            spawn: &mut spawn,
        };
        assert!(guacamole::story_save::quit_save_run(
            &mut run.vm,
            &mut host,
            &mut quitting
        ));
        quitting.take_write().expect("the quit's save").2
    };
    assert!(
        guacamole::story_save::done(&quit, &adventure),
        "{adventure} done in the quit's save"
    );
    println!(
        "the quit's save: {adventure} done, resume {:?}",
        guacamole::story_save::resume(Some(&quit))
    );
    assert!(stops.is_empty(), "{stops:#?}");
    SAVES.set(None);
    println!("load at end: {}", load());
}

/// What AS.1782's edges check after the boss's death: the level's change to
/// the hub within 4,000 steps, the hero joined on his feet with health, the
/// HUD up and no scene holding him. Returns the change's step.
fn on_to_the_hub_whole(run: &mut Run, stops: &mut Vec<String>, label: &str) -> u32 {
    let died = run.steps;
    while run.world.level_change().is_none() {
        assert!(
            run.steps < died + 4000,
            "{label}: no change by step {}",
            run.steps
        );
        still(run, stops, [false; 4]);
    }
    println!(
        "{label}: died {died}, change at {} to {:?}, him at {} supported {} health {:?}",
        run.steps,
        run.world.level_change().map(|c| c.name.clone()),
        run.hero().pivot,
        run.hero().footing.supported,
        run.health()
    );
    assert_eq!(
        run.world.level_change().map(|c| c.name.as_str()),
        Some("level_hub_2_stage_1"),
        "{label}"
    );
    assert!(run.minion.is_some(), "{label}: joined");
    assert!(run.hero().footing.supported, "{label}: on his feet");
    assert!(run.health().is_some_and(|h| h > 0.0), "{label}: alive");
    assert!(
        !guacamole::scripts::player_hud_hidden(&run.vm),
        "{label}: the HUD up"
    );
    assert!(
        !guacamole::anchors::scene_holds(&run.vm),
        "{label}: not held"
    );
    run.steps
}

/// The drill boss in its third phase, its health set to 5 by the test so
/// the hero's next hits kill it ([`fight_the_boss`] to its death): where an
/// edge's timing is the death's step.
fn boss_dead_by_the_next_hit(run: &mut Run, stops: &mut Vec<String>) {
    let _ = fight_the_boss(run, stops, 70000, &|run| {
        master_state(run).is_some_and(|s| s.1 == "Int(3)")
    });
    let (_, id) = master(run).expect("the master");
    let info = run
        .vm
        .local(id, "boss creature info")
        .map(|v| run.vm.value(v))
        .expect("its info");
    assert!(run.vm.set_field(info, "hp", guac_script::Value::Int(5)));
    let f = fight_the_boss(run, stops, 20000, &|run| {
        master_state(run).is_some_and(|s| s.0 == "new death")
    });
    assert!(f.ended, "the boss died");
}

/// openspec AS.1782: the boss dying while the hero is in the air (lifted
/// 6 m and thrown up as its death begins, where a jump pad's throw leaves
/// him) and while his figure is mid-swap (off as its death begins, the
/// spare, Tree Rex, on 120 steps later): each lands or comes in, and the
/// level goes on to the hub with him on his feet, health, the HUD up and no
/// scene holding him. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_drill_boss_dies_with_him_in_the_air_or_mid_swap() {
    println!("load at start: {}", load());
    for edge in ["air", "swap"] {
        let mut stops = Vec::new();
        let (mut run, _) = run_on_level(
            Mode::Play,
            LEVEL_203,
            Setup {
                spare: Some(TREE_REX),
                ..setup()
            },
        );
        for _ in 0..2 {
            still(&mut run, &mut stops, [false; 4]);
        }
        run.join().unwrap_or_else(|h| panic!("{h}"));
        for k in 0..3000u32 {
            still(
                &mut run,
                &mut stops,
                [false, false, false, k > 120 && k % 20 == 10],
            );
            if k > 200 && !guacamole::anchors::scene_holds(&run.vm) {
                break;
            }
        }
        run.put(Vec3::new(24.3, 37.7, -302.0), 0.0);
        for _ in 0..180u32 {
            still(&mut run, &mut stops, [false; 4]);
        }
        run.put(Vec3::new(84.5, 57.7, -300.0), 180.0);
        for _ in 0..30u32 {
            still(&mut run, &mut stops, [false; 4]);
        }
        walk(
            &mut run,
            &mut stops,
            &[(84.5, -308.0), (84.5, -313.0), (80.0, -314.5)],
            &mut |_| {},
        );
        hold_toward(&mut run, &mut stops, -90.0, 900, &mut |run| {
            behaviour(run, "TEMP_trigger_boss") == "wait"
        });
        boss_dead_by_the_next_hit(&mut run, &mut stops);
        if edge == "air" {
            let up = run.hero().pivot + Vec3::new(0.0, 6.0, 0.0);
            run.hero_mut().pivot = up;
            run.hero_mut().walk.velocity = Vec3::new(0.0, 8.0, 0.0);
            still(&mut run, &mut stops, [false; 4]);
            assert!(!run.hero().footing.supported, "up in the air");
        } else {
            let _ = run.deactivate();
            for _ in 0..120u32 {
                still(&mut run, &mut stops, [false; 4]);
            }
            run.swap_to().unwrap_or_else(|h| panic!("{h}"));
        }
        on_to_the_hub_whole(&mut run, &mut stops, edge);
        assert!(stops.is_empty(), "{edge}: {stops:#?}");
    }
    println!("load at end: {}", load());
}

/// openspec AS.1782: a fresh figure put on mid-fight in a run that played
/// the control room's lock on its board: in the second phase his figure
/// comes off and back on, and he comes back where he stood, inside the
/// boss's gate, his HUD up; the boss is hurt again within 3,000 steps of
/// the kid's rule, fought to its death, and the level goes on to the hub.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_fresh_figure_mid_fight_after_the_played_lock() {
    println!("load at start: {}", load());
    LOCK_PLAYED.set(true);
    let mut stops = Vec::new();
    let mut run = to_the_first_slam(&mut stops);
    let _ = fight_the_boss(&mut run, &mut stops, 60000, &|run| {
        master_state(run).is_some_and(|s| s.1 == "Int(2)")
    });
    let _ = fight_the_boss(&mut run, &mut stops, 300, &|_| false);
    let before = run.hero().pivot;
    let _ = run.deactivate();
    for _ in 0..90u32 {
        still(&mut run, &mut stops, [false; 4]);
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..60u32 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let back = run.hero().pivot;
    let gate = at(&run, "enemy_gate_BOSS_Drill");
    println!("off at {before}, back at {back}, the gate at x {}", gate.x);
    assert!(back.distance(before) < 1.0, "back where he stood: {back}");
    assert!(back.x < gate.x, "inside the boss's gate");
    assert!(
        !guacamole::scripts::player_hud_hidden(&run.vm),
        "the HUD up"
    );
    let hp0 = master_hp(&run);
    let _ = fight_the_boss(&mut run, &mut stops, 3000, &|_| false);
    println!("the boss {hp0:?} -> {:?} in 3,000 steps", master_hp(&run));
    assert!(master_hp(&run) < hp0, "the boss hurt again");
    let f = fight_the_boss(&mut run, &mut stops, 60000, &|run| {
        master_state(run).is_some_and(|s| s.0 == "new death")
    });
    assert!(f.ended, "the boss died");
    on_to_the_hub_whole(&mut run, &mut stops, "fresh");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.2480: every jump pad 203 places awake, found by its script
/// and not its name (eleven stood inert before, named by no list: of them
/// `_optional`, `_big_block`, `_by_secret_corner`, `_start_hidden` and
/// `_behind_start_hidden` stand placed with a range), met once the intro is
/// over, a pad a script holds asleep printed as parked: walked over along its own facing, it throws him
/// up and lands him on ground he walks on from. Where each sends him
/// printed.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_every_jump_pad_throws() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_203(&mut stops);
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && intro_off(&run) && scene_of(&run).is_none() {
            break;
        }
    }
    assert!(intro_off(&run), "the intro over");
    let pads = pads::placed_running(&run, "/PR_PvP_jumpPad.ai");
    println!("{} pads standing awake: {pads:?}", pads.len());
    for name in [
        "PvP_JumpPad_start_hidden",
        "PvP_JumpPad_behind_start_hidden",
    ] {
        assert!(pads.iter().any(|p| p == name), "{name} in {pads:?}");
    }
    let full = run.health().unwrap() as i32;
    let met = pads::throw_each(&mut run, &mut stops, &pads, full);
    for name in [
        "PvP_JumpPad_start_hidden",
        "PvP_JumpPad_behind_start_hidden",
    ] {
        assert!(met.iter().any(|t| t.pad == name), "{name} met");
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}
