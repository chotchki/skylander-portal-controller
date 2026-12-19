//! Level 208 (openspec AS.343, AS.344, AS.345), headless with guacamole's host on the TV's
//! listing for the level: Eruptor joined at its start, its intro played to
//! its end or skipped as a player skips it, then the stick his. Ignored by
//! default; they read `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_level_208 -- --ignored --nocapture`
//!
//! No recording of 208 exists: every step is the level's own scripts.

use std::collections::{HashMap, VecDeque};

use guac_motion::ground;
use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::Mode;
use guacamole::script_engine::{Engine, Pad};

mod common;
#[path = "drive_lists/level_208.rs"]
mod drive_lists;

use common::one_way::{self, Way};
use common::*;

const LEVEL_208: &str = "level_208_ice";

/// Where the intro walks the first player in to: `208_Intro_P1_WP`'s last
/// waypoint.
const HAND_OVER: Vec3 = Vec3::new(12.085, 10.184, -9.541);

/// The TV's listing with the props, sounds and interface, and the rigs posed
/// as the TV poses them: unposed, the landing pod lets its riders go at the
/// world's origin under the plaza and the walk-ins never arrive.
fn setup() -> Setup {
    Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
        static_nodes: true,
        lightning: true,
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

fn still(run: &mut Run, stops: &mut Vec<String>, actions: [bool; 4]) {
    step(run, stops, Stick::new(0.0, 0.0), actions);
}

/// The run joined at its start, its intro held until the join lets it go.
fn joined_208(stops: &mut Vec<String>) -> Run {
    let (mut run, _) = run_on_level(Mode::Play, LEVEL_208, setup());
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    run
}

/// The intro's own placement taken off by its end, as it ends either way.
fn intro_off(run: &Run) -> bool {
    run.vm.removed(run.placement("208_Intro_IGC"))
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
    for _ in 0..300 {
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    let moved = run.hero().pivot.distance(at);
    println!("walked {moved:.2} m from {at}");
    assert!(moved > 3.0, "{moved}");
}

/// openspec AS.343: 208's intro played to its end: its five scenes in
/// order, the landing pod, Flynn, Cali, the Hermit and the foes of its
/// flyover among their actors, him hung on the pod as it flies in, then
/// walked in along his path and handed over at its end, the intro off.
/// Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_intro_plays_to_its_end_and_hands_him_over() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_208(&mut stops);
    let (mut scenes, mut cast, mut hung) = (Vec::new(), Vec::new(), 0);
    let mut ended = None;
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        hung += u32::from(run.hero().hung);
        if let Some((i, n)) = scene_of(&run)
            && scenes.last() != Some(&i)
        {
            assert_eq!(n, 5, "its five scenes");
            scenes.push(i);
        }
        for a in scene_actors(&run).into_iter().flatten() {
            if !cast.contains(&a) {
                cast.push(a);
            }
        }
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            ended = Some(run.steps);
            break;
        }
    }
    let at = run.hero().pivot;
    println!("scenes {scenes:?}, cast {cast:?}, hung {hung} steps, over at {ended:?}: {at}");
    let pod = pod_at(&run).expect("the landing pod");
    println!("the landing pod played out at {pod}");
    assert!(pod.distance(POD_LANDED) < 0.5, "the pod landed: {pod}");
    assert_eq!(scenes, (0..5).collect::<Vec<_>>());
    assert!(ended.is_some(), "it ends");
    for who in [
        "208_Intro_Landing_Pod",
        "208_Intro_Flynn_NPC",
        "208_Intro_Cali_NPC",
        "208_Intro_Ermit_NPC",
        "Enemy_Biclops_Heavy_01",
    ] {
        assert!(cast.iter().any(|a| a == who), "{who} in its scenes");
    }
    assert!(hung > 300, "{hung}");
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

/// openspec AS.343: 208's start read off its intro's walk-in, the intro
/// held for the hero and skipped by △: him set down at the path's end to
/// the centimetre, the HUD back, walking on the stick. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_intro_skipped_hands_him_over_and_he_walks() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_208(&mut stops);
    let start = run.hero().pivot;
    println!("his start {start}");
    assert!(
        start.distance(HAND_OVER) < 0.1,
        "where it hands him over: {start}"
    );
    let mut played = false;
    for k in 0..3000u32 {
        still(
            &mut run,
            &mut stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
        played |= cutscene_name(&run).as_deref() == Some("208 Intro IGC");
        if k > 200 && played && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    assert!(played, "its intro ran");
    let at = run.hero().pivot;
    assert!(at.distance(HAND_OVER) < 0.1, "set down at its place: {at}");
    assert!(intro_off(&run), "the intro off");
    // openspec AS.702: the landing pod's parts ride the pod where the skip
    // left it, not the camera's eye (on the TV its base stood over the
    // camera as a dark shell). Headless the rule is never reached (the
    // intro's rig reads posed or held), so this reads the same with it
    // undone: `a_rigs_node_unposed_reads_as_its_last` pins the rule, this
    // the outcome.
    let eye = run.world.viewport().eye;
    let parts: Vec<(String, Vec3)> = run
        .world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h).starts_with("LP_"))
        .filter_map(|h| {
            let a = run.world.actor(h)?;
            (!a.removed).then(|| (run.world.name(h).to_owned(), a.position))
        })
        .collect();
    println!("the pod's parts after the skip {parts:?}, the eye {eye}");
    // openspec AS.707: the skip lands the intro's rig on its clip's end (its
    // animator camera shot's `time remaining` written 0), the pod hung on its
    // node with it: where the intro played out leaves it, not in the air
    // where the skip found it.
    let pod = pod_at(&run).expect("the landing pod");
    println!("the landing pod skipped at {pod}");
    assert!(pod.distance(POD_LANDED) < 0.5, "the pod landed: {pod}");
    assert!(!parts.is_empty(), "the pod's parts");
    for (name, p) in &parts {
        assert!(p.distance(eye) > 5.0, "{name} at the camera's eye: {p}");
    }
    walks_on(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Where the intro played to its end leaves its landing pod (openspec
/// AS.707): landed by the plaza, its rig's last clip at its end.
const POD_LANDED: Vec3 = Vec3::new(-18.402, 9.359, 1.941);

/// Where the intro's landing pod stands, its clone in play (openspec AS.707).
fn pod_at(run: &Run) -> Option<Vec3> {
    run.world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h) == "208_Intro_Landing_Pod")
        .filter_map(|h| run.world.actor(h).filter(|a| !a.removed))
        .map(|a| a.position)
        .next()
}

/// Setup_002's controller's place, past the plaza's exit (openspec AS.344).
const SETUP_002: Vec3 = Vec3::new(12.4, 9.0, -49.2);

/// The exit's reveal: its trigger and the cutscene it plays.
const TRIGGER: &str = "Ice_Chompy_IGC_Trigger";
const REVEAL: &str = "IGC_Ice_Chompy_Reveal";

/// The brick wall past the trigger.
const WALL: &str = "Wall_Spawner_Template(5)";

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

/// The wall's bricks still standing (clones of `brick` and `brick2` within
/// 30 m of its place: the river's wall past Setup_002, 50 m off, lays its
/// own, openspec AS.346): how many, and the farthest of each template's
/// from the wall's place.
fn bricks(run: &Run, wall: Vec3) -> (usize, [f32; 2]) {
    let mut n = 0;
    let mut far = [0.0f32; 2];
    for h in run.world.clones() {
        let name = run.world.name(h);
        let Some(k) = ["brick", "brick2"].iter().position(|t| *t == name) else {
            continue;
        };
        if let Some(a) = run
            .world
            .actor(h)
            .filter(|a| !a.removed && a.position.distance(wall) < 30.0)
        {
            n += 1;
            far[k] = far[k].max(a.position.distance(wall));
        }
    }
    (n, far)
}

/// What the walk out of the plaza met ([`walk_out`]).
#[derive(Debug, Default)]
struct WalkedOut {
    /// Each cutscene and its first step.
    scenes: Vec<(u32, String)>,
    /// The step the reveal's trigger took itself off.
    trigger_off: Option<u32>,
    /// The step the wall was beaten (its bricks blown apart).
    beaten: Option<u32>,
    /// The most bricks standing before it was beaten, and the farthest of
    /// each template's (`brick`, `brick2`) flew from it once beaten.
    laid: usize,
    flown: [f32; 2],
    /// How far south he got while the wall stood.
    south_while_standing: f32,
    /// Attacks pressed at the wall.
    swings: u32,
    /// The step he reached Setup_002's place.
    reached: Option<u32>,
    /// The reveal's Chompies ([`CHOMPIES`]) seen fighting him on the way
    /// (in `battle` or `attack - freeze`), each with its first step.
    fought: Vec<(u32, &'static str)>,
}

/// The stick held from where he stands toward Setup_002's place, as a kid
/// heads out of the plaza: cutscenes waited out with the stick let go, and
/// the attack pressed every third of a second while the wall stands within
/// 8 m. Over once he's within 2 m of the place (across the ground) or after
/// `cap` steps.
fn walk_out(run: &mut Run, stops: &mut Vec<String>, cap: u32) -> WalkedOut {
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let wall = run.at(WALL);
    let mut out = WalkedOut {
        south_while_standing: f32::MAX,
        ..WalkedOut::default()
    };
    let start = run.steps;
    let (mut last, mut since) = (run.hero().pivot, 0u32);
    while run.steps < start + cap {
        if out.trigger_off.is_none() && behaviour(run, TRIGGER) == "removed" {
            out.trigger_off = Some(run.steps);
        }
        let wall_now = behaviour(run, WALL);
        let standing = wall_now == "main loop";
        let gone = [
            "wait a few seconds before shutting down",
            "reset",
            "removed",
        ];
        if out.beaten.is_none() && gone.contains(&wall_now.as_str()) {
            out.beaten = Some(run.steps);
        }
        if out.beaten.is_some() {
            let far = bricks(run, wall).1;
            out.flown = [out.flown[0].max(far[0]), out.flown[1].max(far[1])];
        } else {
            out.laid = out.laid.max(bricks(run, wall).0);
        }
        for n in CHOMPIES {
            if !out.fought.iter().any(|f| f.1 == n)
                && ["battle", "attack - freeze"].contains(&behaviour(run, n).as_str())
            {
                out.fought.push((run.steps, n));
            }
        }
        if let Some(cs) = cutscene_name(run) {
            if out.scenes.last().is_none_or(|(_, n)| *n != cs) {
                out.scenes.push((run.steps, cs));
            }
            still(run, stops, [false; 4]);
            continue;
        }
        if guacamole::anchors::scene_holds(&run.vm) {
            still(run, stops, [false; 4]);
            continue;
        }
        let me = run.hero().pivot;
        if standing {
            out.south_while_standing = out.south_while_standing.min(me.z);
        }
        if flat(me, SETUP_002) < 2.0 {
            out.reached = Some(run.steps);
            break;
        }
        run.bench.view = (SETUP_002.x - me.x).atan2(SETUP_002.z - me.z).to_degrees();
        run.bench.hold_view = true;
        let swing = standing && flat(me, wall) < 8.0 && run.steps.is_multiple_of(20);
        out.swings += u32::from(swing);
        // Held a second where he stands (a Chompy idle across the way, as
        // the session's rolls stand them), he hits what holds him.
        if me.distance(last) > 0.05 {
            (last, since) = (me, 0);
        } else {
            since += 1;
        }
        let stuck = since > 60 && run.steps.is_multiple_of(20);
        step(
            run,
            stops,
            Stick::new(0.0, 1.0),
            [swing || stuck, false, false, false],
        );
    }
    out
}

/// openspec AS.344: out of 208's start plaza on its own scripts. The intro
/// played to its end, the stick held from the hand-over toward Setup_002's
/// place: walking into the exit's trigger plays the Ice Chompy's reveal
/// once and takes the trigger off; the wall past it holds him until his
/// attacks beat it, its bricks flying apart; then he walks on to Setup_002's
/// place and the wall takes itself off. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_exit_opens_by_its_reveal_and_its_wall() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_208(&mut stops);
    let mut ended = false;
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            ended = true;
            break;
        }
    }
    assert!(ended && intro_off(&run), "the intro played out");
    let from = run.hero().pivot;
    println!("handed over at step {} at {from}", run.steps);
    let out = walk_out(&mut run, &mut stops, 6000);
    println!("{out:?}, at {}", run.hero().pivot);
    let reveal: Vec<u32> = out
        .scenes
        .iter()
        .filter(|(_, n)| n == REVEAL)
        .map(|(s, _)| *s)
        .collect();
    assert_eq!(reveal.len(), 1, "its reveal once: {:?}", out.scenes);
    assert!(
        out.trigger_off.is_some_and(|s| s > reveal[0]),
        "the trigger off after its reveal"
    );
    let wall = run.at(WALL);
    assert!(
        out.south_while_standing > wall.z,
        "held behind the wall while it stood: {}",
        out.south_while_standing
    );
    assert!(out.laid > 10, "its bricks laid: {}", out.laid);
    assert!(
        out.beaten.is_some() && out.swings > 0,
        "beaten by his attacks"
    );
    // Both templates' bricks fly: either one unlisted, its bricks stand
    // where they were laid (within 6 m) while the other's fly.
    assert!(
        out.flown.iter().all(|f| *f > 10.0),
        "its bricks blown apart, each template's: {:?} m",
        out.flown
    );
    assert!(out.reached.is_some(), "at Setup_002's place");
    for _ in 0..600 {
        if behaviour(&run, WALL) == "removed" {
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    assert_eq!(behaviour(&run, WALL), "removed", "the wall off");
    assert_eq!(bricks(&run, wall).0, 0, "its bricks gone");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Cynder, the undead dragon whose breath is a lightning strike.
const CYNDER: Character = Character {
    archive: "character/032_cynder.bld",
    load_file: "032_Cynder",
    toy: 32,
};

/// Where Cynder stands to breathe at the plaza's wall (openspec AS.1060):
/// 2.1 m in front of its face once she settles, facing its middle, her
/// head clear of it, so her hurt ray meets the wall's own face.
const BEFORE_THE_WALL: (Vec3, f32) = (Vec3::new(13.0, 9.4, -30.0), 154.8);

/// openspec AS.1060: Cynder breaks the plaza's wall from in front of it.
/// Her breath's hurt ray from her lightning to the wall's centre meets
/// the wall's face; her script steps the ray onto that contact and asks
/// whether the wall is on it. Answered no, she hurt it only on the
/// presses her head poked through its face (1 hurt of 40 presses here):
/// on the TV a Cynder never left the plaza. The intro played out, walked
/// to the wall as the exit test walks, then put there, the stick let go
/// and the bottom button every 20 steps: beaten within 12 presses.
#[test]
#[ignore = "reads the Giants dump"]
fn cynders_breath_breaks_the_plaza_wall_from_in_front_of_it() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_208,
        Setup {
            character: Some(CYNDER),
            ..setup()
        },
    );
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let mut ended = false;
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            ended = true;
            break;
        }
    }
    assert!(ended && intro_off(&run), "the intro played out");
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let wall = run.at(WALL);
    let mut there = false;
    for _ in 0..4000 {
        if cutscene_name(&run).is_some() || guacamole::anchors::scene_holds(&run.vm) {
            still(&mut run, &mut stops, [false; 4]);
            continue;
        }
        let me = run.hero().pivot;
        if behaviour(&run, TRIGGER) == "removed" && flat(me, wall) < 7.0 {
            there = true;
            break;
        }
        run.bench.view = (SETUP_002.x - me.x).atan2(SETUP_002.z - me.z).to_degrees();
        run.bench.hold_view = true;
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    run.bench.hold_view = false;
    assert!(there, "at the wall, its reveal over");
    assert_eq!(behaviour(&run, WALL), "main loop", "the wall standing");
    let (at, facing) = BEFORE_THE_WALL;
    run.put(at, facing);
    let mut beaten = None;
    for press in 1..=12u32 {
        for k in 0..20 {
            still(&mut run, &mut stops, [k == 0, false, false, false]);
        }
        if behaviour(&run, WALL) != "main loop" {
            beaten = Some(press);
            break;
        }
    }
    let me = run.hero().pivot;
    println!(
        "beaten at press {beaten:?}, her at {me}, {:.2} m off the wall's centre, load at end: {}",
        flat(me, wall),
        load()
    );
    assert!(
        beaten.is_some(),
        "the wall stood 12 presses: {}",
        behaviour(&run, WALL)
    );
    assert!(stops.is_empty(), "{stops:?}");
}

/// How far from a wall at knee height a cell of [`way_to`]'s lies, metres.
const CLEAR: f32 = 0.6;

/// The ground a hero walks to from `from` as `giants_swap_fit`'s flood has
/// it (giants_level_205's: cells a metre across, a step up to 0.7 m and
/// down to 4 m, none within [`CLEAR`] of a wall at knee height), with the
/// props and the clones standing as the run has them now; the way from
/// `from` to the cell nearest `to`, first to last.
fn way_to(run: &Run, from: Vec3, to: Vec3) -> Vec<Vec3> {
    let key = |p: Vec3| {
        (
            p.x.floor() as i32,
            (p.y / 1.5).floor() as i32,
            p.z.floor() as i32,
        )
    };
    let world = &run.bench.world;
    let mut seen = HashMap::from([(key(from), 0usize)]);
    let (mut cells, mut parent) = (vec![from], vec![0usize]);
    let mut queue = VecDeque::from([0usize]);
    while let Some(at) = queue.pop_front() {
        let p = cells[at];
        for (dx, dz) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let over = p + Vec3::new(dx, 0.7, dz);
            let Some(hit) = ground::ray(world, over, Vec3::NEG_Y, 4.7, &[HERO_BODY]) else {
                continue;
            };
            if hit.normal.y < 0.65 || p.y - hit.point.y > 4.0 {
                continue;
            }
            let to = hit.point;
            let (a, b) = (
                p + Vec3::Y * 0.8,
                Vec3::new(to.x, to.y.max(p.y) + 0.8, to.z),
            );
            if ground::ray(world, a, b - a, (b - a).length(), &[HERO_BODY]).is_some() {
                continue;
            }
            let knee = to + Vec3::Y * 0.8;
            let walled = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
                .iter()
                .any(|d| ground::ray(world, knee, *d, CLEAR, &[HERO_BODY]).is_some());
            if walled {
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(v) = seen.entry(key(to)) {
                v.insert(cells.len());
                cells.push(to);
                parent.push(at);
                queue.push_back(cells.len() - 1);
            }
        }
    }
    let end = (0..cells.len())
        .min_by(|a, b| cells[*a].distance(to).total_cmp(&cells[*b].distance(to)))
        .unwrap();
    let mut way = vec![cells[end]];
    let mut at = end;
    while at != 0 {
        at = parent[at];
        way.push(cells[at]);
    }
    way.reverse();
    way
}

thread_local! {
    /// Whether [`fight_to`] steps away from a foe in its spin attack.
    static DODGE_SPINS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The story save session a run serves after each step, as the TV's
    /// save system does: none where a test doesn't ask for it. The chests
    /// wait for it (openspec AU.39).
    static SAVES: std::cell::RefCell<Option<guacamole::story_save::Session>> =
        const { std::cell::RefCell::new(None) };
}

/// The save system's requests answered after a step as the TV's system
/// answers them, each write handed back done at once, where [`SAVES`]
/// holds a session.
fn serve_saves(run: &mut Run) {
    SAVES.with_borrow_mut(|saves| {
        let Some(session) = saves.as_mut() else {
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
        guacamole::story_save::serve(&mut run.vm, &mut host, session, LEVEL_208)
            .unwrap_or_else(|h| panic!("{h}"));
        if session.take_write().is_some() {
            session.written(&mut run.world.save, Ok(()));
        }
    });
}

/// What a fight did ([`fight_to`]).
#[derive(Debug, Default)]
struct Fought {
    /// Each watched placement's behaviour as it changed: step, name, state.
    log: Vec<(u32, String, String)>,
    /// Each cutscene and its first step.
    scenes: Vec<(u32, String)>,
    /// The hero's health at the fight's start and his lowest in it.
    health: (f32, f32),
    /// Steps the stick was his (cutscenes not counted).
    played: u32,
    /// Whether `done` held before the cap.
    ended: bool,
    /// Where he stood every quarter second: what the Mac's driver follows.
    trail: Vec<Vec3>,
}

/// A fight as a kid fights it (giants_level_205's, with no top-up): the
/// nearest of `foes` awake within 40 m and 12 m of his height chased over
/// the flood's cells and hit, stepping back out after 4 s pressed into
/// one; with none awake near, on to `goal`. Cutscenes wait out with the
/// stick let go. `watch` and the foes logged as their behaviours change;
/// over once `done` holds or after `cap` steps.
fn fight_to(
    run: &mut Run,
    stops: &mut Vec<String>,
    foes: &[&str],
    watch: &[&str],
    goal: Vec3,
    cap: u32,
    done: &dyn Fn(&Run) -> bool,
) -> Fought {
    let mut fought = Fought::default();
    let hp = run.health().unwrap_or(0.0);
    fought.health = (hp, hp);
    let mut last: HashMap<String, String> = HashMap::new();
    let (mut pressed, start) = (0u32, run.steps);
    let (mut route, mut routed, mut next): (Vec<Vec3>, u32, usize) = (Vec::new(), 0, 0);
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    loop {
        for n in foes.iter().chain(watch) {
            let b = behaviour(run, n);
            if last.get(*n) != Some(&b) {
                fought.log.push((run.steps, (*n).to_owned(), b.clone()));
                last.insert((*n).to_owned(), b);
            }
        }
        if let Some(hp) = run.health() {
            fought.health.1 = fought.health.1.min(hp);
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
        if let Some(cs) = cutscene_name(run) {
            if fought.scenes.last().is_none_or(|(_, n)| *n != cs) {
                fought.scenes.push((run.steps, cs));
            }
            still(run, stops, [false; 4]);
            continue;
        }
        if guacamole::anchors::scene_holds(&run.vm) {
            still(run, stops, [false; 4]);
            continue;
        }
        fought.played += 1;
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
        // A foe spinning within 5 m stepped away from, as a kid gets out of
        // a spinning Cyclops' way and hits it once it stops (openspec
        // AS.2150), where [`DODGE_SPINS`] asks.
        let spinning = DODGE_SPINS.get().then(|| {
            foes.iter()
                .filter(|n| behaviour(run, n) == "spin attack")
                .filter_map(|n| run.world.actor(run.placed(n).0).filter(|a| !a.removed))
                .map(|a| a.position)
                .filter(|p| (p.y - me.y).abs() < 4.0 && flat(*p, me) < 5.0)
                .min_by(|a, b| flat(*a, me).total_cmp(&flat(*b, me)))
        });
        if let Some(Some(spin)) = spinning {
            // The open heading most away from it: of the eight, one with no
            // wall at knee height in the next 1.5 m and ground under it.
            let away = Vec3::new(me.x - spin.x, 0.0, me.z - spin.z).normalize_or_zero();
            let world = &run.bench.world;
            // On his own level: a sidestep, never up or down a slope out of
            // the fight.
            let open = |d: Vec3| {
                ground::ray(world, me + Vec3::Y * 0.8, d, 1.5, &[HERO_BODY]).is_none()
                    && ground::ray(
                        world,
                        me + d * 1.5 + Vec3::Y * 0.7,
                        Vec3::NEG_Y,
                        4.7,
                        &[HERO_BODY],
                    )
                    .is_some_and(|h| (h.point.y - me.y).abs() < 0.4)
            };
            let way = (0..8)
                .map(|k| {
                    let a = (k as f32 * 45.0).to_radians();
                    Vec3::new(a.sin(), 0.0, a.cos())
                })
                .filter(|d| open(*d))
                .max_by(|a, b| a.dot(away).total_cmp(&b.dot(away)))
                .unwrap_or(away);
            let to = me + way * 5.0;
            run.bench.view = (to.x - me.x).atan2(to.z - me.z).to_degrees();
            run.bench.hold_view = true;
            step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
            continue;
        }
        let target = near.unwrap_or(goal);
        let far = flat(target, me);
        if near.is_none() && far < 1.0 {
            still(run, stops, [false; 4]);
            continue;
        }
        let stale = route.last().is_none_or(|e: &Vec3| e.distance(target) > 3.0);
        if routed + 90 <= run.steps || stale {
            route = way_to(run, me, target);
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

/// The reveal's five Ice Chompies (`Setup_001_Enemies`).
const CHOMPIES: [&str; 5] = [
    "Enemy_Chompy_Ice(2)",
    "Enemy_Chompy_Ice(3)",
    "Enemy_Chompy_Ice(20)",
    "Enemy_Chompy_Ice(21)",
    "Enemy_Chompy_Ice(40)",
];

/// Setup_002's controller, its trigger and its six (`Setup_002_Enemies`).
const SETUP_002_CONTROLLER: &str = "Setup_002_Controller";
const SETUP_002_TRIGGER: &str = "Setup_002_Trigger(1)";
const SETUP_002_FOES: [&str; 6] = [
    "Enemy_Cyclops_Near(20)",
    "Enemy_Cyclops_Near(21)",
    "Enemy_Cyclops_Near(22)",
    "Enemy_Cyclops_Near(23)",
    "Enemy_Cyclops_Near(24)",
    "Enemy_Biclops_Heavy_S2(1)",
];

/// What else Setup_002's fight touches: Noodles' scene at the first gate
/// and the spike gate by its spinners.
const SETUP_002_WATCH: [&str; 3] = [
    SETUP_002_CONTROLLER,
    "IGC_Noodles_FirstGate",
    "Spike_Gate_Metal_Template(1)",
];

fn removed(run: &Run, name: &str) -> bool {
    behaviour(run, name) == "removed"
}

/// The step `name` was first in one of `states`, from `log`.
fn first_in(log: &[(u32, String, String)], name: &str, states: &[&str]) -> Option<u32> {
    log.iter()
        .find(|(_, n, b)| n == name && states.contains(&b.as_str()))
        .map(|e| e.0)
}

/// openspec AS.345: level 208's first fights on their own scripts. The
/// intro played out and the exit opened as AS.344's test opens it, the
/// reveal's five Ice Chompies, walked, notice him, chase him and breathe
/// ice on him as he stands among them, and are beaten. Then, put by
/// Setup_002's trigger on the frozen river (the way down from the yard
/// is AS.346's), its controller sets its two spinning Cyclopes on him;
/// with both beaten Noodles' first-gate scene plays, then the heavy
/// Biclops comes and the three adds walk in, and with all six beaten the
/// controller takes its set off and the spike gate by the spinners
/// lowers. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_first_fights_by_their_own_triggers() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_208(&mut stops);
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    assert!(intro_off(&run), "the intro played out");
    println!("handed over at step {} at {}", run.steps, run.hero().pivot);
    let out = walk_out(&mut run, &mut stops, 6000);
    println!("{out:?}, at {}", run.hero().pivot);
    assert!(out.reached.is_some(), "at Setup_002's place");
    // Stood among them: they come for him and hurt him.
    let (hp0, start) = (run.health().unwrap(), run.steps);
    let mut stood: Vec<(u32, String, String)> = Vec::new();
    let mut last: HashMap<&str, String> = HashMap::new();
    let mut nearest = [f32::MAX; 5];
    for _ in 0..600 {
        for (k, n) in CHOMPIES.iter().enumerate() {
            let b = behaviour(&run, n);
            if last.get(n) != Some(&b) {
                stood.push((run.steps, (*n).to_owned(), b.clone()));
                last.insert(n, b.clone());
            }
            if b != "removed"
                && let Some(a) = run.world.actor(run.placed(n).0)
            {
                nearest[k] = nearest[k].min(a.position.distance(run.hero().pivot));
            }
        }
        if run.health().unwrap() < hp0 - 10.0 {
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    let hurt = hp0 - run.health().unwrap();
    println!(
        "stood {} steps: {hurt} health lost, nearest {nearest:?}, {stood:?}",
        run.steps - start
    );
    assert!(hurt > 0.0, "the Chompies hurt him");
    // Woken at the hand-over, they hear and call one another as their first
    // start does (openspec AS.3476), so some come for him while he beats
    // the wall and fall to his swings there: counted with those he stands
    // among.
    let fighting = CHOMPIES
        .iter()
        .filter(|n| {
            first_in(&stood, n, &["battle", "attack - freeze"]).is_some()
                || out.fought.iter().any(|f| f.1 == **n)
        })
        .count();
    assert!(fighting >= 3, "they fight him: {:?}, {stood:?}", out.fought);
    let chompies = fight_to(
        &mut run,
        &mut stops,
        &CHOMPIES,
        &[],
        SETUP_002,
        6000,
        &|run: &Run| CHOMPIES.iter().all(|n| removed(run, n)),
    );
    for (step, n, b) in &chompies.log {
        println!("  {step} {n} {b}");
    }
    println!(
        "chompies: ended {} at step {}, health {:?}",
        chompies.ended, run.steps, chompies.health
    );
    assert!(chompies.ended, "the five beaten");
    // The yard's ways down to the river (its ice traps and slide) are
    // openspec AS.346's: put by Setup_002's trigger.
    let trigger = run.at(SETUP_002_TRIGGER);
    run.put(trigger, 270.0);
    // How far short of the river past the spike gate a walk from him
    // ends (the flood's cells).
    let past_gate = |run: &Run| {
        let to = Vec3::new(-30.0, 4.6, -43.8);
        way_to(run, run.hero().pivot, to)
            .last()
            .unwrap()
            .distance(to)
    };
    let before = past_gate(&run);
    // Out of the spinners' way as Setup_003's fight is (openspec AS.2150):
    // with the Titan boulders running every tick (AS.3039) the draws moved
    // and standing in the spins he fell to them.
    DODGE_SPINS.set(true);
    let fought = fight_to(
        &mut run,
        &mut stops,
        &SETUP_002_FOES,
        &SETUP_002_WATCH,
        trigger,
        12000,
        &|run: &Run| removed(run, SETUP_002_CONTROLLER),
    );
    DODGE_SPINS.set(false);
    // What its end opens, once its scene's out.
    let mut tail: Vec<(u32, String, String)> = Vec::new();
    let mut last: HashMap<&str, String> = HashMap::new();
    for _ in 0..1800 {
        for n in SETUP_002_WATCH {
            let b = behaviour(&run, n);
            if last.get(n) != Some(&b) {
                tail.push((run.steps, n.to_owned(), b.clone()));
                last.insert(n, b);
            }
        }
        if cutscene_name(&run).is_none()
            && !guacamole::anchors::scene_holds(&run.vm)
            && removed(&run, "IGC_Noodles_FirstGate")
        {
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    let log: Vec<_> = fought.log.iter().chain(&tail).cloned().collect();
    for (step, n, b) in &log {
        println!("  {step} {n} {b}");
    }
    let gate = run
        .world
        .actor(run.placed("Spike_Gate_Metal_Template(1)").0);
    println!(
        "setup_002: ended {} at step {}, health {:?}, scenes {:?}, played {} steps, gate {:?}",
        fought.ended,
        run.steps,
        fought.health,
        fought.scenes,
        fought.played,
        gate.map(|g| (
            g.removed,
            g.stands_for_actors(),
            g.solid.interacts_with_actors
        ))
    );
    let trail: Vec<String> = chompies
        .trail
        .iter()
        .chain(&fought.trail)
        .map(|p| format!("{:.2},{:.2},{:.2}", p.x, p.y, p.z))
        .collect();
    println!("TRAIL {}", trail.join(";"));
    assert!(fought.ended, "Setup_002's controller off: {log:?}");
    let off = first_in(&log, SETUP_002_CONTROLLER, &["removed"]).unwrap();
    let woke = |n: &str| {
        log.iter()
            .find(|(_, m, b)| m == n && !["asleep", "removed"].contains(&b.as_str()))
            .map(|e| e.0)
    };
    // The spinners first, by its trigger.
    let spinners = ["Enemy_Cyclops_Near(20)", "Enemy_Cyclops_Near(21)"];
    for n in spinners {
        assert!(woke(n).is_some(), "{n} woke: {log:?}");
    }
    let spinners_off = spinners
        .iter()
        .map(|n| first_in(&log, n, &["removed"]).unwrap())
        .max()
        .unwrap();
    // Noodles' scene once both are beaten, then the Biclops, then the adds.
    let noodles = first_in(&log, "IGC_Noodles_FirstGate", &["init"]).unwrap();
    assert!(noodles >= spinners_off, "Noodles after the spinners");
    assert!(
        fought.scenes.iter().any(|(s, _)| *s >= spinners_off),
        "his scene plays: {:?}",
        fought.scenes
    );
    let biclops = first_in(&log, SETUP_002_CONTROLLER, &["biclops - execute"]).unwrap();
    assert!(biclops > noodles);
    assert!(woke("Enemy_Biclops_Heavy_S2(1)").is_some_and(|w| w >= biclops));
    for n in [
        "Enemy_Cyclops_Near(22)",
        "Enemy_Cyclops_Near(23)",
        "Enemy_Cyclops_Near(24)",
    ] {
        assert!(
            woke(n).is_some_and(|w| w >= biclops),
            "{n} after the Biclops"
        );
    }
    for n in SETUP_002_FOES {
        let gone = first_in(&log, n, &["removed"]);
        assert!(gone.is_some_and(|g| g <= off), "{n}: {gone:?}");
    }
    // Its end opens the spike gate by the spinners.
    let lowered = first_in(&log, "Spike_Gate_Metal_Template(1)", &["lower spikes"]);
    assert!(
        lowered.is_some_and(|l| l >= off),
        "the gate lowers: {log:?}"
    );
    let after = past_gate(&run);
    println!("past the gate {before:.2} m off before, {after:.2} after");
    assert!(before > 3.0 && after < 1.0, "{before} m, {after} m");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Each freeze crystal a Chompy made (`Chompy_Ice_Prison`): whether it's
/// off him (taken off, or off his node at alpha 0, drawn as nothing), and
/// its behaviour.
fn freeze_crystals(run: &Run) -> Vec<(bool, Option<String>)> {
    run.world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h) == "Chompy_Ice_Prison")
        .map(|h| {
            let a = run.world.actor(h);
            let off = a.is_none_or(|a| {
                a.removed || (a.attach == guac_script::Value::Null && a.tint & 0xFF == 0)
            });
            let b = run.vm.placement_of(h).and_then(|i| run.vm.behaviour(i));
            (off, b.map(str::to_owned))
        })
        .collect()
}

/// openspec AS.432, AS.2150: the reveal's five Ice Chompies at Setup_002's
/// place, met with the stick let go and no attack until one of them freezes
/// him (its `attack - freeze`, a `Chompy_Ice_Prison` hung on him), then
/// beaten by the stick and the attack: every crystal off him within 1,800
/// steps of the last one beaten. Split from
/// [`level_208s_way_by_the_stick_to_the_second_beam`], whose fight freezes
/// him or not by the session's draws.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_a_chompys_freeze_crystal_comes_off_him() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_208(&mut stops);
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    let out = walk_out(&mut run, &mut stops, 6000);
    assert!(out.reached.is_some(), "at Setup_002's place: {out:?}");
    // Stood among them until one freezes him: a stall (no Chompy awake
    // within 15 m for 600 steps) fails, not the cap.
    let (mut frozen, mut alone) = (None, 0u32);
    for _ in 0..6000 {
        if !freeze_crystals(&run).is_empty() {
            frozen = Some(run.steps);
            break;
        }
        let me = run.hero().pivot;
        let near = CHOMPIES.iter().any(|n| {
            !removed(&run, n) && !run.vm.asleep(run.placement(n)) && run.at(n).distance(me) < 15.0
        });
        alone = if near { 0 } else { alone + 1 };
        assert!(alone < 600, "no Chompy near him at {me}");
        still(&mut run, &mut stops, [false; 4]);
    }
    println!(
        "frozen at step {frozen:?}, health {:?}: {:?}",
        run.health(),
        freeze_crystals(&run)
    );
    assert!(frozen.is_some(), "no Chompy froze him");
    let fought = fight_to(
        &mut run,
        &mut stops,
        &CHOMPIES,
        &[],
        SETUP_002,
        6000,
        &|run: &Run| CHOMPIES.iter().all(|n| removed(run, n)),
    );
    assert!(fought.ended, "the five beaten: {:?}", fought.log);
    let mut off_at = None;
    for _ in 0..1800 {
        if freeze_crystals(&run).iter().all(|(off, _)| *off) {
            off_at = Some(run.steps);
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    let prisons = freeze_crystals(&run);
    println!(
        "the five beaten by step {}; crystals {prisons:?} off at {off_at:?}",
        run.steps
    );
    assert!(off_at.is_some(), "a crystal left on him: {prisons:?}");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The AI's hint in the yard and the blocker it takes off (openspec
/// AS.406).
const AI: &str = "IGC_AI_Intro";
const AI_BLOCKER: &str = "Pandoran_Hint_Template(1)";

/// The first ice block, across the lower terrace's way to the river
/// (openspec AS.406, AS.431).
const ICE_BLOCK: &str = "Melting_Ice_blocks_reflect_1";

/// Whether placement `name`'s actor is off the level.
fn gone_actor(run: &Run, name: &str) -> bool {
    run.world
        .actor(run.placed(name).0)
        .is_none_or(|a| a.removed)
}

/// The lower terrace east of the river, below the yard, by the first ice
/// block's switch (openspec AS.406).
const TERRACE: Vec3 = Vec3::new(3.6, 6.7, -65.0);

/// openspec AS.406, AS.431: level 208 from the intro's hand-over down to the
/// lower terrace and on to Setup_002's trigger by the stick, the attack and
/// the talk button alone: out of the plaza and through the reveal's five
/// Chompies as AS.344's and AS.345's tests go, then to the AI in the yard,
/// which waits on the five gone and a player within 30 ft of it, plays its
/// pan and takes its hint's blocker off the yard's east side; then east and
/// down to the terrace. Before the hint the yard's ground doesn't reach the
/// terrace. On toward the trigger the first ice block holds him on the
/// terrace until its beam puzzle melts it: the talk button at the pivot's
/// switch turns the pivot until the start's beam, through its crystal,
/// reaches the block; then the stick takes him to the trigger. On from there
/// (openspec AS.401, AS.346, AS.701): Setup_002's six beaten by the stick and
/// the attack, its spike gate lowered, the brick wall across the river past
/// it beaten, the push block pushed west along its track to its end and the
/// second pivot turned until its beam lights the block's crystal, whose own
/// beam reaches the second ice block. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_way_by_the_stick_to_the_second_beam() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_208(&mut stops);
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    assert!(intro_off(&run), "the intro played out");
    println!("handed over at step {} at {}", run.steps, run.hero().pivot);
    let out = walk_out(&mut run, &mut stops, 6000);
    assert!(out.reached.is_some(), "at Setup_002's place: {out:?}");
    let chompies = fight_to(
        &mut run,
        &mut stops,
        &CHOMPIES,
        &[],
        SETUP_002,
        6000,
        &|run: &Run| CHOMPIES.iter().all(|n| removed(run, n)),
    );
    println!(
        "chompies beaten {} at step {}, health {:?}",
        chompies.ended, run.steps, chompies.health
    );
    assert!(chompies.ended, "the five beaten");
    // Before the hint, the yard's ground ends short of the terrace.
    let short = |run: &Run| {
        way_to(run, run.hero().pivot, TERRACE)
            .last()
            .unwrap()
            .distance(TERRACE)
    };
    let before = short(&run);
    assert!(!gone_actor(&run, AI_BLOCKER), "the blocker stands");
    // To the AI: its hint takes the blocker off.
    let ai = run.at(AI);
    let hint = fight_to(&mut run, &mut stops, &[], &[AI], ai, 3000, &|run: &Run| {
        gone_actor(run, AI_BLOCKER)
    });
    for (step, n, b) in &hint.log {
        println!("  {step} {n} {b}");
    }
    println!(
        "the AI's hint: blocker off {} at step {}, scenes {:?}, at {}",
        hint.ended,
        run.steps,
        hint.scenes,
        run.hero().pivot
    );
    assert!(hint.ended, "the AI's blocker off: {:?}", hint.log);
    let woke = first_in(&hint.log, AI, &["wait", "go"]);
    assert!(woke.is_some(), "the AI talked: {:?}", hint.log);
    assert!(
        hint.scenes.iter().any(|(s, _)| *s >= woke.unwrap()),
        "its pan: {:?}",
        hint.scenes
    );
    let after = short(&run);
    println!("the terrace {before:.2} m off the yard's ground before the hint, {after:.2} after");
    assert!(before > 5.0 && after < 1.0, "{before} m, {after} m");
    // East and down to the terrace.
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let down = fight_to(
        &mut run,
        &mut stops,
        &[],
        &[],
        TERRACE,
        3000,
        &|run: &Run| flat(run.hero().pivot, TERRACE) < 2.0,
    );
    let trail: Vec<String> = hint
        .trail
        .iter()
        .chain(&down.trail)
        .map(|p| format!("{:.2},{:.2},{:.2}", p.x, p.y, p.z))
        .collect();
    println!("TRAIL {}", trail.join(";"));
    println!(
        "down: on the terrace {} at step {}, at {}, health {:?}",
        down.ended,
        run.steps,
        run.hero().pivot,
        down.health
    );
    assert!(down.ended, "on the terrace: {}", run.hero().pivot);
    assert!(run.hero().pivot.y < 7.5, "below the yard");
    // On west toward Setup_002's trigger: the first ice block, across the
    // terrace's way to the river, holds him.
    let block = run.at(ICE_BLOCK);
    let on = fight_to(&mut run, &mut stops, &[], &[], block, 1800, &|run: &Run| {
        flat(run.hero().pivot, block) < 1.0
    });
    let held = run.hero().pivot;
    println!(
        "on toward the trigger: held at {held} by the ice block {:.2} m off, {:.2} m short of the trigger",
        flat(held, block),
        flat(held, run.at(SETUP_002_TRIGGER))
    );
    assert!(
        !on.ended && held.x > block.x,
        "held east of the block: {held}"
    );
    // Any freeze crystal a Chompy made came off him with the freeze
    // (openspec AS.432): by the terrace, each off his node at alpha 0
    // (drawn as nothing) or gone. Its going waits on its scale falling
    // under 60 percent, which nothing run here lowers. Whether a Chompy
    // freezes him in this fight is the session's draws' (openspec AS.2150:
    // with 208's spike row whole at each wake none did), so a freeze made
    // and taken off is [`level_208s_a_chompys_freeze_crystal_comes_off_him`]'s.
    let prisons = freeze_crystals(&run);
    println!("freeze crystals made {}: {prisons:?}", prisons.len());
    assert!(prisons.iter().all(|(off, _)| *off), "a crystal left on him");
    // The beam puzzle: the talk button at the pivot's switch until the
    // block melts and is gone (openspec AS.431).
    let mut melt = turn_the_beam(&mut run, &mut stops, 6000);
    for (step, n, b) in &melt.log {
        println!("  {step} {n} {b}");
    }
    println!(
        "the beam: {} presses at the switch {:?}, the block powered at {:?}, gone at {:?}, scenes {:?}",
        melt.presses, melt.switch, melt.powered, melt.melted, melt.scenes
    );
    // The block's scene played on his way to it (its pan; nothing powers
    // the start before it ends) and took itself off.
    println!("scenes on the way to the block {:?}", on.scenes);
    assert!(
        removed(&run, "IGC_FirstIceBlock"),
        "its scene played out: {:?}",
        melt.log
    );
    assert!(melt.melted.is_some(), "the block melted: {:?}", melt.log);
    // Both beams drawn as the block melts (openspec AS.700): the start's to
    // the pivot and the pivot's to the block, each with the width its
    // scripts gave it, the template's.
    println!("the beams as the block melts {:?}", melt.beams);
    let block_at = run.at(ICE_BLOCK);
    let pivot_at = run.at(PIVOT);
    // The second set's own two shine already, west past the river (openspec
    // AS.701): its start wakes powered.
    melt.beams
        .retain(|(from, _, _)| flat(*from, pivot_at) < 20.0);
    assert_eq!(melt.beams.len(), 2, "{:?}", melt.beams);
    let to_block = melt
        .beams
        .iter()
        .filter(|(_, end, _)| flat(*end, block_at) < 3.0)
        .count();
    let to_pivot = melt
        .beams
        .iter()
        .filter(|(_, end, _)| flat(*end, pivot_at) < 3.0)
        .count();
    assert_eq!((to_block, to_pivot), (1, 1), "{:?}", melt.beams);
    assert!(
        melt.beams
            .iter()
            .all(|(from, end, w)| from.distance(*end) > 3.0 && w.is_some_and(|w| w > 0.0)),
        "{:?}",
        melt.beams
    );
    assert!((1..=8).contains(&melt.presses), "{} presses", melt.presses);
    // The pivot's crystal hangs on its model's last node, over the pivot,
    // not at it (AS.431: a set of 32 put `last` past the model's list).
    let pivot = run.at(PIVOT);
    let crystal = run
        .world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h) == "Reflect_Crystal")
        .filter_map(|h| run.world.actor(h).filter(|a| !a.removed))
        .map(|a| a.position.distance(pivot))
        .fold(f32::INFINITY, f32::min);
    println!("the pivot's crystal {crystal:.2} m off it");
    assert!((1.0..4.0).contains(&crystal), "{crystal} m off the pivot");
    // On west to Setup_002's trigger.
    let trigger = run.at(SETUP_002_TRIGGER);
    let down = fight_to(
        &mut run,
        &mut stops,
        &[],
        &[SETUP_002_CONTROLLER],
        trigger,
        3000,
        &|run: &Run| flat(run.hero().pivot, trigger) < 2.0,
    );
    let trail: Vec<String> = down
        .trail
        .iter()
        .map(|p| format!("{:.2},{:.2},{:.2}", p.x, p.y, p.z))
        .collect();
    println!("TRAIL-TRIGGER {}", trail.join(";"));
    println!(
        "to the trigger {} at step {}, at {} ({:.2} m off)",
        down.ended,
        run.steps,
        run.hero().pivot,
        flat(run.hero().pivot, trigger)
    );
    assert!(down.ended, "at Setup_002's trigger: {}", run.hero().pivot);
    // Setup_002 on its trigger (openspec AS.401): its six beaten by the
    // stick and the attack, the controller off, the spike gate lowered.
    let hp = run.health();
    let river = fight_to(
        &mut run,
        &mut stops,
        &SETUP_002_FOES,
        &SETUP_002_WATCH,
        trigger,
        12000,
        &|run: &Run| removed(run, SETUP_002_CONTROLLER),
    );
    println!(
        "setup 2 {} at step {}, health {hp:?} -> {:?}, lowest {:?}, gate {}",
        river.ended,
        run.steps,
        run.health(),
        river.health,
        behaviour(&run, GATE)
    );
    assert!(river.ended, "Setup_002 beaten: {:?}", river.log);
    assert_eq!(behaviour(&run, GATE), "lower spikes");
    // West past the gate to the river wall, which holds him until it's
    // beaten (openspec AS.346).
    let past_gate = Vec3::new(-31.0, 4.6, -43.8);
    let gate = fight_to(
        &mut run,
        &mut stops,
        &[],
        &[],
        past_gate,
        3000,
        &|run: &Run| flat(run.hero().pivot, past_gate) < 2.0,
    );
    assert!(gate.ended, "past the gate: {}", run.hero().pivot);
    let wall_at = run.at(RIVER_WALL);
    let past_wall = Vec3::new(-42.6, 3.3, -49.2);
    let wall = fight_to(
        &mut run,
        &mut stops,
        &[RIVER_WALL],
        &[RIVER_WALL],
        past_wall,
        3000,
        &|run: &Run| flat(run.hero().pivot, past_wall) < 2.0,
    );
    for (step, n, b) in &wall.log {
        println!("  {step} {n} {b}");
    }
    println!(
        "past the river wall {} at step {} at {}, bricks laid {}",
        wall.ended,
        run.steps,
        run.hero().pivot,
        wall.log.iter().any(|(_, _, b)| b == "main loop")
    );
    assert!(wall.ended, "past the river wall: {:?}", wall.log);
    assert!(removed(&run, RIVER_WALL), "the wall beaten");
    assert!(run.hero().pivot.x < wall_at.x - 4.0, "{}", run.hero().pivot);
    // The second beam puzzle (openspec AS.701's set 2): the push block
    // pushed west by the stick to its track's end, the pivot's switch, the
    // talk button until the pivot's beam lights the block's crystal.
    let second = second_beam(&mut run, &mut stops);
    println!("the second beam: {second:?}");
    let block_at = second.block.expect("the push block");
    assert!(
        flat(block_at, PUSH_END) < 0.5,
        "pushed to its track's end: {block_at}"
    );
    let relay = second.relay.expect("the crystal's beam");
    let ice = run.at(ICE_BLOCK_2);
    assert!(
        relay.1.x < relay.0.x - 4.0 && flat(relay.1, ice) < 5.0,
        "the crystal's beam west at the second ice block: {relay:?}"
    );
    // Melted (openspec AS.755): the relay's cone, taken from the push
    // block it hangs on, holds the block; it melts and takes itself off.
    // A stall (no change in 600 steps) ends it.
    let (mut last, mut since, mut melted) = (behaviour(&run, ICE_BLOCK_2), 0u32, None);
    for _ in 0..3000 {
        still(&mut run, &mut stops, [false; 4]);
        if removed(&run, ICE_BLOCK_2) {
            melted = Some(run.steps);
            break;
        }
        let b = behaviour(&run, ICE_BLOCK_2);
        if b != last {
            println!("  {} {ICE_BLOCK_2} {b}", run.steps);
            (last, since) = (b, 0);
        } else {
            since += 1;
            assert!(since < 600, "the second ice block stalled at {last}");
        }
    }
    println!("the second ice block melted at step {melted:?}");
    assert!(melted.is_some(), "the second ice block melted");
    // And the way west past where it stood is open to the stick.
    let past_block = Vec3::new(-68.0, 3.4, -58.0);
    let west = fight_to(
        &mut run,
        &mut stops,
        &[],
        &[],
        past_block,
        3000,
        &|run: &Run| flat(run.hero().pivot, past_block) < 2.0,
    );
    println!(
        "past the second ice block {} at {}",
        west.ended,
        run.hero().pivot
    );
    assert!(
        west.ended,
        "past the second ice block: {}",
        run.hero().pivot
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.776 and AS.796: west of the second ice block, set down where
/// the way test leaves him: the stick and the attack through the two brick
/// walls (each laid as he comes, beaten, taken off), then the third push
/// block pushed south by the stick into the third start's beam until it
/// stops, and the third ice block melted and taken off; then the fourth
/// ([`fourth_ice_block`]) and on by the stick to Setup_003's first trigger,
/// which lay inside its box. A stall (no change in 600 steps) ends it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_way_west_of_the_second_ice_block() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let run = west_to_setup_003(&mut stops);
    println!("at Setup_003's first trigger at step {}", run.steps);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// [`level_208s_way_west_of_the_second_ice_block`]'s walk, from where the
/// way test leaves him to Setup_003's first trigger, asserted on the way.
fn west_to_setup_003(stops: &mut Vec<String>) -> Run {
    let mut run = joined_208(stops);
    for k in 0..6000u32 {
        still(&mut run, stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    run.put(Vec3::new(-68.0, 3.4, -58.0), 270.0);
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let mut walls = Vec::new();
    for (wall, past) in [
        ("Wall_Spawner_Template(6)", Vec3::new(-95.0, 5.0, -57.0)),
        ("Wall_Spawner_Template(7)", Vec3::new(-103.0, 5.0, -40.0)),
    ] {
        let f = fight_to(
            &mut run,
            stops,
            &[wall],
            &[wall],
            past,
            3000,
            &|run: &Run| flat(run.hero().pivot, past) < 2.0,
        );
        let laid = f.log.iter().any(|(_, _, b)| b == "main loop");
        println!(
            "{wall}: past {} at step {} at {}, laid {laid}, removed {}",
            f.ended,
            run.steps,
            run.hero().pivot,
            removed(&run, wall)
        );
        walls.push((f.ended, laid, removed(&run, wall)));
    }
    // Unlisted, (6) held him short of (-95, -57) and (7) of the way north
    // past the push block, each an invisible wall.
    assert!(
        walls.iter().all(|w| *w == (true, true, true)),
        "both walls laid, beaten and past: {walls:?}"
    );
    // The third set: north of the push block, the stick south until it
    // stops moving.
    let block = run.at(PUSH_BLOCK_9);
    let north = Vec3::new(block.x, block.y, block.z + 4.5);
    let to = fight_to(&mut run, stops, &[], &[], north, 3000, &|run: &Run| {
        flat(run.hero().pivot, north) < 1.0
    });
    assert!(
        to.ended,
        "north of the third push block: {}",
        run.hero().pivot
    );
    let (mut last, mut moves, mut still_for) = (behaviour(&run, PUSH_BLOCK_9), 0u32, 0u32);
    for _ in 0..1500 {
        let me = run.hero().pivot;
        let b = run.at(PUSH_BLOCK_9);
        run.bench.view = (b.x - me.x).atan2(-10.0).to_degrees();
        run.bench.hold_view = true;
        step(&mut run, stops, Stick::new(0.0, 1.0), [false; 4]);
        let bh = behaviour(&run, PUSH_BLOCK_9);
        if bh != last {
            moves += u32::from(bh == "2. moving");
            (last, still_for) = (bh, 0);
        } else {
            still_for += 1;
        }
        if moves > 0 && still_for > 300 {
            break;
        }
    }
    run.bench.hold_view = false;
    println!(
        "the third push block: {moves} moves to {}",
        run.at(PUSH_BLOCK_9)
    );
    assert!(moves >= 2, "pushed south: {moves}");
    let (mut last, mut since, mut melted) = (behaviour(&run, ICE_BLOCK_3), 0u32, None);
    for _ in 0..3000 {
        still(&mut run, stops, [false; 4]);
        if removed(&run, ICE_BLOCK_3) {
            melted = Some(run.steps);
            break;
        }
        let b = behaviour(&run, ICE_BLOCK_3);
        if b != last {
            println!("  {} {ICE_BLOCK_3} {b}", run.steps);
            (last, since) = (b, 0);
        } else {
            since += 1;
            assert!(since < 600, "the third ice block stalled at {last}");
        }
    }
    println!("the third ice block melted at step {melted:?}");
    assert!(melted.is_some(), "the third ice block melted");
    // The fourth set (openspec AS.776): listed, its block stands across the
    // way to Setup_003's first trigger as an ice block waiting on its beam
    // (unlisted, an invisible wall), and its start beams to the pivot.
    assert_eq!(behaviour(&run, ICE_BLOCK_4), "wait for beam to hit");
    // Its post runs its script, drawn where it stands (unlisted, its box
    // stands undrawn: an invisible wall).
    assert_eq!(behaviour(&run, "Reflect_Post(1)"), "wait forever");
    let (start_4, pivot_3) = (run.at("Reflect_Start(4)"), run.at("Reflect_Pivot_Round(3)"));
    let fourth = beams(&run);
    println!("the fourth set's beams: {fourth:?}");
    assert!(
        fourth
            .iter()
            .any(|(from, end, _)| flat(*from, start_4) < 4.0 && flat(*end, pivot_3) < 1.0),
        "the fourth start's beam to its pivot: {fourth:?}"
    );
    fourth_ice_block(&mut run, stops);
    // The block's box off, the way to Setup_003's first trigger is open.
    let trigger = run.at("Setup_003_Trigger(1)");
    let to = fight_to(&mut run, stops, &[], &[], trigger, 3000, &|run: &Run| {
        flat(run.hero().pivot, trigger) < 2.0
    });
    assert!(
        to.ended,
        "at Setup_003's first trigger: {}",
        run.hero().pivot
    );
    run
}

/// openspec AS.796: the fourth set as a kid works it, with the third block
/// melted and its push block at its track's end: the push block taken back
/// by the stick, north to where it started and east to its track's first
/// waypoint (its own placed spot), then the talk button at the fourth
/// pivot's switch every 2 s, at most eight presses, until the block melts.
/// Start 4 beams to the pivot, the pivot to the push block's crystal, the
/// crystal south to the post and the post to the block.
fn fourth_ice_block(run: &mut Run, stops: &mut Vec<String>) {
    let placed = run.placed(PUSH_BLOCK_9).1;
    let north = push_until_still(run, stops, PUSH_BLOCK_9, Vec3::new(0.0, 0.0, 1.0));
    let east = push_until_still(run, stops, PUSH_BLOCK_9, Vec3::new(1.0, 0.0, 0.0));
    let block = run.at(PUSH_BLOCK_9);
    println!("the third push block back: {north} north, {east} east, to {block}");
    assert!(
        (north, east) == (2, 2) && flat(block, placed) < 0.2,
        "pushed back to its placed spot {placed}: {north} north, {east} east, at {block}"
    );
    let pivot = run.at(PIVOT_3);
    let switch = run
        .world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h).starts_with("Reflect_Switchbase"))
        .filter_map(|h| {
            run.world
                .actor(h)
                .filter(|a| !a.removed)
                .map(|a| a.position)
        })
        .find(|p| flat(*p, pivot) < 10.0)
        .expect("the fourth set's switch");
    let to = fight_to(run, stops, &[], &[], switch, 3000, &|run: &Run| {
        flat(run.hero().pivot, switch) < 2.5
    });
    assert!(to.ended, "at the fourth switch: {}", run.hero().pivot);
    let mut presses = 0;
    while presses < 8 && behaviour(run, ICE_BLOCK_4) == "wait for beam to hit" {
        presses += 1;
        for k in 0..120 {
            still(run, stops, [false, false, false, k == 0]);
        }
    }
    let chain = beams(run);
    println!("the fourth set after {presses} presses: {chain:?}");
    let post = run.at(POST);
    let ice = run.at(ICE_BLOCK_4);
    // Each beam from its carrier to its target (the block's on its face, a
    // box 6.9 by 10.3 m).
    for (what, from, to, reach) in [
        ("the pivot to the push block", pivot, block, 1.0),
        ("the push block to the post", block, post, 1.0),
        ("the post to the block", post, ice, 4.0),
    ] {
        assert!(
            chain
                .iter()
                .any(|(f, e, _)| flat(*f, from) < 3.0 && flat(*e, to) < reach),
            "{what}: {chain:?}"
        );
    }
    let (mut last, mut since, mut melted) = (behaviour(run, ICE_BLOCK_4), 0u32, None);
    for _ in 0..3000 {
        still(run, stops, [false; 4]);
        if removed(run, ICE_BLOCK_4) {
            melted = Some(run.steps);
            break;
        }
        let b = behaviour(run, ICE_BLOCK_4);
        if b != last {
            println!("  {} {ICE_BLOCK_4} {b}", run.steps);
            (last, since) = (b, 0);
        } else {
            since += 1;
            assert!(since < 600, "the fourth ice block stalled at {last}");
        }
    }
    println!("the fourth ice block melted at step {melted:?} after {presses} presses");
    assert!(melted.is_some(), "the fourth ice block melted");
}

/// The stick at a push block from the side opposite `dir`, held along
/// `dir` until it stops moving (300 steps with no change): how many moves
/// it made.
fn push_until_still(run: &mut Run, stops: &mut Vec<String>, name: &str, dir: Vec3) -> u32 {
    let b = run.at(name);
    let behind = Vec3::new(b.x - dir.x * 3.6, b.y, b.z - dir.z * 3.6);
    let to = fight_to(run, stops, &[], &[], behind, 3000, &|run: &Run| {
        flat(run.hero().pivot, behind) < 1.0
    });
    assert!(to.ended, "behind {name} for {dir}: {}", run.hero().pivot);
    let (mut last, mut moves, mut still_for) = (behaviour(run, name), 0u32, 0u32);
    for _ in 0..1500 {
        run.bench.view = dir.x.atan2(dir.z).to_degrees();
        run.bench.hold_view = true;
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        let bh = behaviour(run, name);
        if bh != last {
            moves += u32::from(bh == "2. moving");
            (last, still_for) = (bh, 0);
        } else {
            still_for += 1;
        }
        if still_for > 300 {
            break;
        }
    }
    run.bench.hold_view = false;
    moves
}

/// Ground distance.
fn flat(a: Vec3, b: Vec3) -> f32 {
    Vec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

/// openspec AS.402: Setup_003 on its own triggers, set down on its first
/// trigger (the walked way there is
/// [`level_208s_setup_003_walked_from_the_fourth_ice_block`]'s); then the
/// stick and the attack at its foes until its controller is off, 24,000
/// steps at most.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_setup_003_by_its_own_triggers() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_208(&mut stops);
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    assert_eq!(behaviour(&run, SETUP_003_CONTROLLER), "asleep");
    let trigger = run.at("Setup_003_Trigger(1)");
    run.put(trigger, 300.0);
    let mut held = 0;
    while held < 600 && behaviour(&run, SETUP_003_CONTROLLER).starts_with("bomber - execute")
        || held < 60
    {
        still(&mut run, &mut stops, [false; 4]);
        held += 1;
    }
    println!(
        "on the trigger {held} steps: {}, the reveal {}",
        behaviour(&run, SETUP_003_CONTROLLER),
        behaviour(&run, "Cyclops_Bomber_IGC_Trigger")
    );
    // On the trigger the controller runs the bomber's reveal: past its
    // wait, the reveal playing or played (a break fails here, not at the
    // cap).
    let on = behaviour(&run, SETUP_003_CONTROLLER);
    assert!(
        !["asleep", "bomber - execute trigger"].contains(&on.as_str()),
        "Setup_003 woken by its trigger: {on}"
    );
    assert!(
        ["cutscene out", "done", "removed"]
            .contains(&behaviour(&run, "Cyclops_Bomber_IGC_Trigger").as_str()),
        "the bomber's reveal"
    );
    // Out of the spinners' way while they spin (openspec AS.2150): the
    // fight has no top-up, and standing in their spins he fell to them on
    // one stream of the session's draws and not on another.
    DODGE_SPINS.set(true);
    let fought = fight_to(
        &mut run,
        &mut stops,
        &SETUP_003_FOES,
        &[SETUP_003_CONTROLLER, "Cyclops_Bomber_IGC_Trigger"],
        Vec3::new(-151.8, 8.2, -33.9),
        24000,
        &|run: &Run| removed(run, SETUP_003_CONTROLLER),
    );
    DODGE_SPINS.set(false);
    for (step, n, b) in &fought.log {
        println!("  {step} {n} {b}");
    }
    println!(
        "setup_003: ended {} at step {}, health {:?}, scenes {:?}, at {}",
        fought.ended,
        run.steps,
        fought.health,
        fought.scenes,
        run.hero().pivot
    );
    assert!(fought.ended, "Setup_003's controller off: {:?}", fought.log);
    for n in SETUP_003_FOES {
        assert!(
            first_in(&fought.log, n, &["removed"]).is_some(),
            "{n} beaten"
        );
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.402: Setup_003 fought by a hero walked to it
/// ([`west_to_setup_003`]: through the fourth ice block onto its first
/// trigger), the stick and the attack at its foes in 600-step rounds until
/// its controller is off, his health set back to where it started at each
/// round (the bench neither dodges a spin nor picks up food: without it
/// Eruptor fell to the three armored spinners together). Each foe beaten;
/// each armored one's armour knocked off by his hits before it fell; the
/// spike gate past them lowered by the controller's end. Four rounds with
/// no change end it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_setup_003_walked_from_the_fourth_ice_block() {
    use std::cell::RefCell;
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = west_to_setup_003(&mut stops);
    let full = run.health().expect("his health");
    // Each foe's armour level as its own script holds it: first read, lowest.
    let armour: RefCell<HashMap<&str, (i64, i64)>> = RefCell::new(HashMap::new());
    let done = |run: &Run| {
        for n in SETUP_003_FOES {
            if let Some(a) = armour_of(run, n) {
                let mut m = armour.borrow_mut();
                let e = m.entry(n).or_insert((a, a));
                e.1 = e.1.min(a);
            }
        }
        removed(run, SETUP_003_CONTROLLER)
    };
    let (mut log, mut last, mut scenes) = (Vec::new(), HashMap::new(), Vec::new());
    let (mut lowest, mut ended, mut quiet, mut top_ups) = (full, false, 0, 0u32);
    for _ in 0..40 {
        top_ups += u32::from(top_up(&mut run, full));
        let f = fight_to(
            &mut run,
            &mut stops,
            &SETUP_003_FOES,
            &[SETUP_003_CONTROLLER, GATE_3],
            Vec3::new(-151.8, 8.2, -33.9),
            600,
            &done,
        );
        lowest = lowest.min(f.health.1);
        scenes.extend(f.scenes);
        let mut changed = false;
        for (step, n, b) in f.log {
            if last.get(&n) != Some(&b) {
                last.insert(n.clone(), b.clone());
                log.push((step, n, b));
                changed = true;
            }
        }
        if f.ended {
            ended = true;
            break;
        }
        assert!(
            run.health().is_some_and(|h| h > 0.0),
            "he fell at {}",
            run.steps
        );
        quiet = if changed { 0 } else { quiet + 1 };
        assert!(quiet < 4, "Setup_003 stalled: {log:?}");
    }
    for (step, n, b) in &log {
        println!("  {step} {n} {b}");
    }
    let armour = armour.into_inner();
    println!(
        "setup_003 walked: ended {ended} at step {}, health {full} lowest {lowest}, {top_ups} top-ups, scenes {scenes:?}, armour {armour:?}",
        run.steps
    );
    // The top-up stands in for the dodging and the food the bench doesn't
    // do: how many it took is held, so a harder fight shows.
    assert!(top_ups <= TOP_UPS_003, "{top_ups} top-ups");
    assert!(ended, "Setup_003's controller off: {log:?}");
    for n in SETUP_003_FOES {
        assert!(first_in(&log, n, &["removed"]).is_some(), "{n} beaten");
    }
    // They hurt him as their scripts say (spins, grenades): his health fell.
    assert!(lowest < full, "never hurt: {lowest}");
    // The armored spinners' reveal, and each armored one stripped by his
    // hits before it fell.
    assert!(
        scenes
            .iter()
            .any(|(_, s)| s == "IGC_Armored_Spinner_Reveal"),
        "{scenes:?}"
    );
    let armored: Vec<_> = armour.iter().filter(|(_, (a, _))| *a > 0).collect();
    assert!(!armored.is_empty(), "no armored foe: {armour:?}");
    assert!(
        armored.iter().all(|(_, (_, low))| *low == 0),
        "armour left on: {armour:?}"
    );
    // The gate past them lowered by the controller's end.
    let mut gate = String::new();
    for _ in 0..600 {
        still(&mut run, &mut stops, [false; 4]);
        gate = behaviour(&run, GATE_3);
        if gate.starts_with("spikes in down position") {
            break;
        }
    }
    println!("the gate past Setup_003: {gate}");
    assert!(gate.starts_with("spikes in down position"), "{gate}");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.403, AS.798 and AS.1010: Setup_004 on its own triggers,
/// set down on its first (past Setup_003's gate), by Eruptor, whose lob
/// reaches. The controller wakes into its set-up scene, circling four Ice
/// Chompies round its anchor; the stick down the slope past the `Blocker`,
/// which turns its box off as he comes in front of it, to the second
/// trigger, where the scene goes on; then the stick and the attack at the
/// fifteen of its foes on the yard's floor, in 600-step rounds with his
/// health set back each round, until each is beaten. Its two bomb throwers
/// stand on ledges above the yard no walk reaches: each is beaten with its
/// own bombs ([`beat_the_bombers`]), the controller's set comes off, and
/// the jump pads' activator pans to pads (4) and (5) and turns them on.
/// Four rounds with no change end it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_setup_004_by_its_own_triggers() {
    let (_, stops) = setup_004_to_the_pads(None, TOP_UPS_004);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1010: Setup_004 as [`level_208s_setup_004_by_its_own_triggers`]
/// with Ninjini, whose swords reach nothing on the ledges: the bombers
/// beaten with their own bombs all the same.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_setup_004_with_a_melee_hero() {
    let (_, stops) = setup_004_to_the_pads(Some(NINJINI), TOP_UPS_004_MELEE);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.2196: [`level_208s_setup_004_with_a_melee_hero`] under
/// another stream of the session's draws (seed 1, as another session
/// draws). A death blow knocks `Enemy_Chompy_Ice(8)` up onto a ledge's lip,
/// where its controller stands it by the edge of its round body with the
/// floor 3.45 m under its pivot; its death waits on its ground within
/// 1.7 ft, so with its ground read straight under its pivot it hung there
/// dying for good, never left `Setup_004_Enemies`, and the controller and
/// jump pads (4) and (5) stayed off. Now its ground is where it stands
/// (`ScriptWorld::ground`, ledger `footed-ground`) and the yard ends.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_setup_004_with_a_melee_hero_under_another_stream() {
    let (_, stops) = setup_004_to_the_pads_on(Some(NINJINI), TOP_UPS_004_MELEE, Some(1));
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Ninjini, the magic Giant: swords and a bottle she throws at her feet.
const NINJINI: Character = Character {
    archive: "character/109_djini.bld",
    load_file: "109_Djini",
    toy: 109,
};

/// The run joined at its start as `character` (Eruptor if none).
fn joined_208_as(character: Option<Character>, stops: &mut Vec<String>) -> Run {
    joined_208_on(character, None, stops)
}

/// [`joined_208_as`] with the session's draws seeded `stream`
/// ([`Setup::stream`]; none is the TV's).
fn joined_208_on(
    character: Option<Character>,
    stream: Option<u32>,
    stops: &mut Vec<String>,
) -> Run {
    if character.is_none() && stream.is_none() {
        return joined_208(stops);
    }
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_208,
        Setup {
            character,
            stream,
            ..setup()
        },
    );
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    run
}

/// Setup_004 fought as a kid fights it to the jump pads ([`level_208s_setup_004_by_its_own_triggers`]).
fn setup_004_to_the_pads(character: Option<Character>, most_top_ups: u32) -> (Run, Vec<String>) {
    setup_004_to_the_pads_on(character, most_top_ups, None)
}

/// [`setup_004_to_the_pads`] with the session's draws seeded `stream`.
fn setup_004_to_the_pads_on(
    character: Option<Character>,
    most_top_ups: u32,
    stream: Option<u32>,
) -> (Run, Vec<String>) {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_208_on(character, stream, &mut stops);
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    assert_eq!(behaviour(&run, SETUP_004_CONTROLLER), "asleep");
    // The foes are the level's own group, which the controller's end waits
    // on whole (AS.1020), each one walked.
    let mut group = group_of(&mut run, "Setup_004_Enemies");
    let mut foes = SETUP_004_FOES.map(str::to_owned).to_vec();
    group.sort();
    foes.sort();
    assert_eq!(group, foes, "Setup_004_Enemies");
    for n in SETUP_004_FOES {
        let p = run.files.placed.iter().find(|p| p.name == n).expect(n);
        let script = p.script.as_deref().expect(n);
        assert!(run.vm.config().whitelist.lists(n, script), "{n} listed");
    }
    let first = run.at("Setup_004_Trigger(1)");
    run.put(first, 0.0);
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert_eq!(
        behaviour(&run, SETUP_004_CONTROLLER),
        "circling chompies - set up scene"
    );
    // Down the slope: the blocker's box solid until he's in front of it.
    let blocker = run.placed("Blocker").0;
    let solid = |run: &Run| {
        run.world
            .actor(blocker)
            .unwrap()
            .solid
            .interacts_with_actors
            != 0
    };
    assert!(solid(&run), "the blocker stands before he comes");
    let second = run.at("Setup_004_Trigger(2)");
    let opened = std::cell::Cell::new(None);
    let down = fight_to(
        &mut run,
        &mut stops,
        &[],
        &[],
        second,
        4000,
        &|run: &Run| {
            if opened.get().is_none() && !solid(run) {
                opened.set(Some(run.steps));
            }
            flat(run.hero().pivot, second) < 2.0
        },
    );
    println!(
        "down to the second trigger: {} at step {}, the blocker off at {:?}",
        down.ended,
        run.steps,
        opened.get()
    );
    assert!(down.ended, "held on the way down at {}", run.hero().pivot);
    assert!(opened.get().is_some(), "the blocker never opened");
    let full = run.health().expect("his health");
    let walked: Vec<&str> = SETUP_004_FOES
        .iter()
        .copied()
        .filter(|n| !SETUP_004_LEDGE.contains(n))
        .collect();
    let (mut log, mut last) = (Vec::new(), HashMap::new());
    let (mut lowest, mut quiet, mut top_ups) = (full, 0, 0u32);
    let beaten = |run: &Run| walked.iter().all(|n| removed(run, n));
    for _ in 0..30 {
        top_ups += u32::from(top_up(&mut run, full));
        let f = fight_to(
            &mut run,
            &mut stops,
            &walked,
            &[SETUP_004_CONTROLLER],
            second,
            600,
            &beaten,
        );
        lowest = lowest.min(f.health.1);
        let mut changed = false;
        for (step, n, b) in f.log {
            if last.get(&n) != Some(&b) {
                last.insert(n.clone(), b.clone());
                log.push((step, n, b));
                changed = true;
            }
        }
        if f.ended {
            break;
        }
        assert!(
            run.health().is_some_and(|h| h > 0.0),
            "he fell at {}",
            run.steps
        );
        quiet = if changed { 0 } else { quiet + 1 };
        assert!(quiet < 4, "Setup_004 stalled: {log:?}");
    }
    for (step, n, b) in &log {
        println!("  {step} {n} {b}");
    }
    println!(
        "setup_004's floor: step {}, health {full} lowest {lowest}, {top_ups} top-ups",
        run.steps
    );
    assert!(top_ups <= most_top_ups, "{top_ups} top-ups");
    for n in &walked {
        assert!(first_in(&log, n, &["removed"]).is_some(), "{n} beaten");
    }
    assert!(lowest < full, "never hurt: {lowest}");
    // The ledges: each bomber beaten by a bomb of its own thrown back. The
    // jump pads' activator made both the bombs' targets at its start: the
    // set a thrown bomb flies to, which is why it's listed (a hand-aimed
    // throw beats them without it, so the fight alone can't tell).
    let targets = group_of(&mut run, "Bomb_Targets");
    for n in SETUP_004_LEDGE {
        assert!(
            targets.iter().any(|t| t == n),
            "{n} in Bomb_Targets: {targets:?}"
        );
    }
    let bombers = beat_the_bombers(&mut run, &mut stops, full);
    println!("the bombers: {bombers:?}");
    for (i, n) in SETUP_004_LEDGE.iter().enumerate() {
        assert!(removed(&run, n), "{n} beaten");
        assert!(bombers.hurt[i] > 0, "{n} hurt by no bomb");
    }
    // Its set gone, the controller comes off, and the activator shows the
    // pads with its pan, turns them on and goes.
    let mut scenes = Vec::new();
    for _ in 0..900 {
        if let Some(cs) = cutscene_name(&run)
            && scenes.last() != Some(&cs)
        {
            scenes.push(cs);
        }
        still(&mut run, &mut stops, [false; 4]);
        if removed(&run, PADS_ACTIVATOR) && !scenes.is_empty() {
            break;
        }
    }
    println!(
        "after the bombers: step {}, controller {}, scenes {scenes:?}, pads {} {}",
        run.steps,
        behaviour(&run, SETUP_004_CONTROLLER),
        behaviour(&run, PAD_4),
        behaviour(&run, PAD_5)
    );
    assert!(
        removed(&run, SETUP_004_CONTROLLER),
        "the controller's set off"
    );
    assert!(removed(&run, PADS_ACTIVATOR), "the activator done");
    assert!(!scenes.is_empty(), "the pan to the pads");
    for pad in [PAD_4, PAD_5] {
        assert!(!run.vm.asleep(run.placement(pad)), "{pad} on");
    }
    (run, stops)
}

/// openspec AS.1014: the way on from Setup_004's yard to the big battle's
/// place, by the stick and the attack. Setup_004 fought to its pads as
/// [`level_208s_setup_004_by_its_own_triggers`]; the stick onto pad (4),
/// which lands him on bomber (2)'s ledge, and onto pad (5), which lands him
/// on the upper level; west round the ice bowl to the brick wall across
/// its north end (`Wall_Spawner_Template(4)`), hit until it bursts; onto
/// the plateau past it and off its south edge, 9 m down into the arena, to
/// `Setup_005_Controller`'s place. A stall (300 steps with no move) on a
/// pad fails it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_way_on_from_setup_004s_yard_to_the_big_battle() {
    let (_, stops) = to_the_big_battle();
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The way on of [`level_208s_way_on_from_setup_004s_yard_to_the_big_battle`],
/// asserted as it goes: the run at Setup_005's place.
fn to_the_big_battle() -> (Run, Vec<String>) {
    let (mut run, mut stops) = setup_004_to_the_pads(None, TOP_UPS_004);
    let up = ride(&mut run, &mut stops, PAD_4, LEDGE_2);
    println!("pad (4): landed at {up:?}");
    let up = up.expect("pad (4) carried him");
    assert!(up.y > -7.5, "onto the ledge: {up}");
    let way_4 = way_back(&run, PAD_4, up);
    let upper = ride(&mut run, &mut stops, PAD_5, UPPER);
    println!("pad (5): landed at {upper:?}");
    let upper = upper.expect("pad (5) carried him");
    assert!(upper.y > -5.0, "onto the upper level: {upper}");
    let way_5 = way_back(&run, PAD_5, upper);
    assert!(
        way_4.leaves() || way_4 == Way::Exit(PAD_5.into()) && way_5.leaves(),
        "pad (4)'s landing: {way_4:?}, pad (5)'s: {way_5:?}"
    );
    assert!(way_5.leaves(), "pad (5)'s landing: {way_5:?}");
    let wall = run.at(WALL_4);
    let broke = fight_to(
        &mut run,
        &mut stops,
        &[WALL_4],
        &[WALL_4],
        wall,
        3000,
        &|run: &Run| removed(run, WALL_4),
    );
    println!(
        "the wall: {} at step {}, him at {}",
        broke.ended,
        run.steps,
        run.hero().pivot
    );
    assert!(broke.ended, "the wall stood: {}", run.hero().pivot);
    let place = run.at(SETUP_005_CONTROLLER);
    for goal in [PLATEAU, ARENA_EDGE, place] {
        let to = fight_to(&mut run, &mut stops, &[], &[], goal, 3000, &|run: &Run| {
            flat(run.hero().pivot, goal) < 2.0
        });
        println!(
            "to {goal}: {} at step {}, him at {}",
            to.ended,
            run.steps,
            run.hero().pivot
        );
        assert!(to.ended, "held short of {goal} at {}", run.hero().pivot);
    }
    let me = run.hero().pivot;
    assert!((me.y - place.y).abs() < 1.5, "on the arena's floor: {me}");
    assert!(run.health().is_some_and(|h| h > 0.0), "alive");
    (run, stops)
}

/// openspec AS.404: the big battle on its own triggers, by a walked hero.
/// Down into its arena by the way on
/// ([`level_208s_way_on_from_setup_004s_yard_to_the_big_battle`]), its
/// controller (`Setup_005_Controller`, file `Setup_006_Controller.ai`)
/// sends its waves in along their paths: spinning Cyclopes, heavy
/// Biclopes, Ice Chompies, a pause with food, more of each; the stick and
/// the attack at the nearest standing in 600-step rounds, his health set
/// back each round, until the controller's clean-up takes its set off.
/// Each of the 28 its script names is beaten (by him, or by the kill plane
/// under the pit beside the arena if he knocks it in). Four rounds with no
/// change end it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_big_battle_by_its_own_triggers() {
    let (_, stops) = big_battle_won();
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// [`level_208s_big_battle_by_its_own_triggers`], asserted as it goes: the
/// run on the plateau where pad (15) set him down, the arena's key over him.
fn big_battle_won() -> (Run, Vec<String>) {
    let (mut run, mut stops) = to_the_big_battle();
    let place = run.at(SETUP_005_CONTROLLER);
    let full = run.health().expect("his health");
    for n in SETUP_005_FOES {
        let p = run.files.placed.iter().find(|p| p.name == n).expect(n);
        let script = p.script.as_deref().expect(n);
        assert!(run.vm.config().whitelist.lists(n, script), "{n} listed");
    }
    let (mut log, mut last, mut scenes) = (Vec::new(), HashMap::new(), Vec::new());
    let (mut lowest, mut quiet, mut top_ups) = (full, 0, 0u32);
    let done = |run: &Run| removed(run, SETUP_005_CONTROLLER);
    // Rounds of 150 steps, his health set back once it's under half (as a
    // kid eats the battle's food when low), not on the clock: the clock's
    // 600-step round let a wave fell him inside one once 208's traps drew
    // their facings from the session's dice (as-loud-meets, AS.2466).
    for _ in 0..160 {
        if run.health().is_some_and(|h| h < full * 0.5) {
            top_ups += u32::from(top_up(&mut run, full));
        }
        let f = fight_to(
            &mut run,
            &mut stops,
            &SETUP_005_FOES,
            &[SETUP_005_CONTROLLER],
            place,
            150,
            &done,
        );
        lowest = lowest.min(f.health.1);
        scenes.extend(f.scenes);
        let mut changed = false;
        for (step, n, b) in f.log {
            if last.get(&n) != Some(&b) {
                last.insert(n.clone(), b.clone());
                log.push((step, n, b));
                changed = true;
            }
        }
        if f.ended {
            break;
        }
        assert!(
            run.health().is_some_and(|h| h > 0.0),
            "he fell at {} at {}",
            run.steps,
            run.hero().pivot
        );
        quiet = if changed { 0 } else { quiet + 1 };
        assert!(quiet < 16, "the big battle stalled: {log:?}");
    }
    for (step, n, b) in &log {
        println!("  {step} {n} {b}");
    }
    println!(
        "big battle: step {}, health {full} lowest {lowest}, {top_ups} top-ups, scenes {scenes:?}, controller {}",
        run.steps,
        behaviour(&run, SETUP_005_CONTROLLER)
    );
    assert!(done(&run), "the controller's set off");
    for n in SETUP_005_FOES {
        assert!(removed(&run, n), "{n} beaten");
    }
    assert!(top_ups <= TOP_UPS_005, "{top_ups} top-ups");
    assert!(lowest < full, "never hurt: {lowest}");
    // Its way out: the pan to pad (15), the pad on; the arena's key taken
    // (it floats over him); the pad ridden north onto the plateau.
    let mut pans = Vec::new();
    for _ in 0..900 {
        if let Some(cs) = cutscene_name(&run)
            && pans.last() != Some(&cs)
        {
            pans.push(cs);
        }
        still(&mut run, &mut stops, [false; 4]);
        if !pans.is_empty()
            && cutscene_name(&run).is_none()
            && !run.vm.asleep(run.placement(PAD_15))
        {
            break;
        }
    }
    println!(
        "after the battle: step {}, pans {pans:?}, pad (15) {}",
        run.steps,
        behaviour(&run, PAD_15)
    );
    assert!(!pans.is_empty(), "the pan to the arena's pad");
    let key = run.at("Key Spawner(1)");
    let took = fight_to(&mut run, &mut stops, &[], &[], key, 2000, &key_held);
    println!("the arena's key: {} at step {}", took.ended, run.steps);
    assert!(
        took.ended,
        "the arena's key not taken: {}",
        run.hero().pivot
    );
    let out = ride(&mut run, &mut stops, PAD_15, PLATEAU_NORTH);
    println!("pad (15): landed at {out:?}");
    let out = out.expect("pad (15) carried him");
    assert!(out.y > -2.0, "onto the plateau: {out}");
    let way_15 = way_back(&run, PAD_15, out);
    assert!(way_15.leaves(), "pad (15)'s landing: {way_15:?}");
    (run, stops)
}

/// Whether the hero carries a key (its pickup grabbed by the player: it
/// floats over him until a door takes it, and only then does its spawner
/// come off).
fn key_held(run: &Run) -> bool {
    run.world.clones().into_iter().any(|h| {
        run.world.name(h) == "Key Pickup"
            && run.world.actor(h).is_some_and(|a| !a.removed)
            && run
                .vm
                .placement_of(h)
                .and_then(|i| run.vm.behaviour(i))
                .is_some_and(|b| b == "grabbed by player")
    })
}

/// openspec AS.3042: a pad only a fight wakes, its landing held to the
/// one-way rule (`common::one_way`, AS.3038's flood): back to the pad, or
/// to another running start or pad, whose own landing the caller holds to
/// the rule. Read right after the landing, as he stands there.
fn way_back(run: &Run, pad: &str, landed: Vec3) -> Way {
    let from = run.at(pad);
    let way = one_way::way_from(run, landed, from, pad, &one_way::exits(run));
    println!("WAY {pad}: landed {landed}, {way:?}");
    way
}

/// The arena's jump pad and the plateau north of it (openspec AS.404).
const PAD_15: &str = "PvP_JumpPad_NORMAL(15)";
const PLATEAU_NORTH: Vec3 = Vec3::new(-192.0, 0.0, 95.0);

/// The foes the big battle's controller names (`enemy a` to `enemy ab`,
/// openspec AS.404).
const SETUP_005_FOES: [&str; 28] = [
    "Enemy_Cyclops_Near(7)",
    "Enemy_Cyclops_Near(8)",
    "Enemy_Cyclops_Near(9)",
    "Enemy_Cyclops_Near(10)",
    "Enemy_Cyclops_Near(11)",
    "Enemy_Cyclops_Near(12)",
    "Enemy_Cyclops_Near(13)",
    "Enemy_Cyclops_Near(14)",
    "Enemy_Cyclops_Near(15)",
    "Enemy_Biclops_Heavy_S2(2)",
    "Enemy_Biclops_Heavy_S2(5)",
    "Enemy_Biclops_Heavy_S2(6)",
    "Enemy_Biclops_Heavy_S2(7)",
    "Enemy_Chompy_Ice(10)",
    "Enemy_Chompy_Ice(25)",
    "Enemy_Chompy_Ice(26)",
    "Enemy_Chompy_Ice(27)",
    "Enemy_Chompy_Ice(28)",
    "Enemy_Chompy_Ice(29)",
    "Enemy_Chompy_Ice(30)",
    "Enemy_Chompy_Ice(31)",
    "Enemy_Chompy_Ice(32)",
    "Enemy_Chompy_Ice(33)",
    "Enemy_Chompy_Ice(34)",
    "Enemy_Chompy_Ice(35)",
    "Enemy_Chompy_Ice(36)",
    "Enemy_Chompy_Ice(37)",
    "Enemy_Chompy_Ice(38)",
];

/// The most top-ups the big battle takes (openspec AS.404): as-208-battle
/// measured 9 headless with Eruptor, his lowest 12 of 290, 2026-11-26.
const TOP_UPS_005: u32 = 14;

/// The stick onto `pad` heading for `toward`, as a kid rides one: to a spot
/// 2.5 m short of it on the far side from `toward`, then over it (a pad
/// throws a hero along his own facing, `PR_PvP_jumpPad.ai`'s, unless it
/// holds a forced heading), the stick held at `toward` while he's in the
/// air (it steers him, as the river pad's test does), until he lands.
/// Where he landed; none if no pad threw him or he stalled 300 steps.
fn ride(run: &mut Run, stops: &mut Vec<String>, pad: &str, toward: Vec3) -> Option<Vec3> {
    let at = run.at(pad);
    let back = Vec3::new(at.x - toward.x, 0.0, at.z - toward.z).normalize_or_zero() * 2.5;
    let short = Vec3::new(at.x + back.x, at.y, at.z + back.z);
    let (mut thrown, mut over, mut last, mut since) = (None, false, run.hero().pivot, 0u32);
    for _ in 0..2400 {
        let me = run.hero().pivot;
        if thrown.is_none() && me.y > at.y + 1.0 && !run.hero().footing.supported {
            thrown = Some(run.steps);
        }
        if let Some(t) = thrown
            && run.steps > t + 10
            && run.hero().footing.supported
        {
            return Some(me);
        }
        if thrown.is_none() && cutscene_name(run).is_some() {
            still(run, stops, [false; 4]);
            continue;
        }
        over |= flat(me, short) < 0.6;
        let aim = if thrown.is_some() || over {
            toward
        } else {
            short
        };
        run.bench.view = (aim.x - me.x).atan2(aim.z - me.z).to_degrees();
        run.bench.hold_view = true;
        let push = if flat(me, aim) > 0.5 { 1.0 } else { 0.0 };
        step(run, stops, Stick::new(0.0, push), [false; 4]);
        if run.hero().pivot.distance(last) < 0.01 {
            since += 1;
            if since > 300 {
                return None;
            }
        } else {
            (last, since) = (run.hero().pivot, 0);
        }
    }
    None
}

/// The brick wall on the way on (openspec AS.1014), a spot on the plateau
/// past it, and one on the plateau's south edge over the arena.
const WALL_4: &str = "Wall_Spawner_Template(4)";
/// Where pad (4) and pad (5) are ridden for: bomber (2)'s ledge north-east
/// of pad (4), the upper level north of pad (5).
const LEDGE_2: Vec3 = Vec3::new(-121.0, -6.7, 80.0);
const UPPER: Vec3 = Vec3::new(-119.6, 0.3, 86.0);
const PLATEAU: Vec3 = Vec3::new(-180.0, 0.0, 96.0);
const ARENA_EDGE: Vec3 = Vec3::new(-185.0, -9.2, 80.0);

/// The big battle's controller (openspec AS.404).
const SETUP_005_CONTROLLER: &str = "Setup_005_Controller";

/// What beating the ledge bombers took ([`beat_the_bombers`]).
#[derive(Debug, Default)]
struct Bombers {
    /// Bombs he picked up, and threw.
    taken: u32,
    thrown: u32,
    /// Hurts each bomber took, in [`SETUP_004_LEDGE`]'s order.
    hurt: [u32; 2],
    /// Steps it took.
    steps: u32,
}

/// The ledge bombers beaten as a kid beats them (openspec AS.1010): a
/// bomber's grenade lands as a bomb that waits to be grabbed
/// (`Bomb_Rocket_Template.ai`'s); he walks into the nearest one on his
/// floor, it follows him, he turns toward the nearest bomber standing and
/// taps △ every 20 steps until it's thrown, and the bomb flies to the
/// bombers, which the jump pads' activator made its targets
/// (`Bomb_Targets`). His health set back every 600 steps. Fails on no hurt
/// and no bomb taken in 1,800 steps.
fn beat_the_bombers(run: &mut Run, stops: &mut Vec<String>, full: f32) -> Bombers {
    let mut out = Bombers::default();
    let start = run.steps;
    let stand = Vec3::new(-124.0, -11.7, 70.0);
    let (mut carried, mut held_last, mut hp, mut since) = (0u32, false, [None; 2], 0u32);
    loop {
        if (run.steps - start).is_multiple_of(600) {
            set_health(run, full);
        }
        if SETUP_004_LEDGE.iter().all(|n| removed(run, n)) {
            out.steps = run.steps - start;
            return out;
        }
        let now = SETUP_004_LEDGE.map(|n| foe_hp(run, n));
        since += 1;
        for i in 0..2 {
            if hp[i].is_some() && now[i] != hp[i] {
                out.hurt[i] += 1;
                since = 0;
            }
            hp[i] = now[i];
        }
        assert!(
            since < 1800,
            "the bombers held {since} steps at {}: {out:?}",
            run.hero().pivot
        );
        if cutscene_name(run).is_some() || guacamole::anchors::scene_holds(&run.vm) {
            still(run, stops, [false; 4]);
            continue;
        }
        let me = run.hero().pivot;
        let bombs = chucker_bombs(run);
        let held = bombs.iter().any(|(_, b)| b == "following player");
        if held && !held_last {
            out.taken += 1;
            since = 0;
            carried = 0;
        }
        held_last = held;
        if held {
            carried += 1;
            let at = SETUP_004_LEDGE
                .iter()
                .filter(|n| !removed(run, n))
                .map(|n| run.at(n))
                .min_by(|a, b| flat(*a, me).total_cmp(&flat(*b, me)))
                .unwrap_or(stand);
            run.bench.view = (at.x - me.x).atan2(at.z - me.z).to_degrees();
            run.bench.hold_view = true;
            let tap = carried > 20 && carried.is_multiple_of(20);
            out.thrown += u32::from(tap);
            let push = if carried < 12 { 0.5 } else { 0.0 };
            step(
                run,
                stops,
                Stick::new(0.0, push),
                [false, false, false, tap],
            );
            continue;
        }
        let goal = bombs
            .iter()
            .filter(|(p, b)| {
                b.starts_with("wait") && (p.y - me.y).abs() < 2.5 && flat(*p, me) < 20.0
            })
            .map(|(p, _)| *p)
            .min_by(|a, b| flat(*a, me).total_cmp(&flat(*b, me)))
            .unwrap_or(stand);
        run.bench.view = (goal.x - me.x).atan2(goal.z - me.z).to_degrees();
        run.bench.hold_view = true;
        let push = if flat(goal, me) > 0.6 { 1.0 } else { 0.0 };
        step(run, stops, Stick::new(0.0, push), [false; 4]);
    }
}

/// The bombers' bombs standing: each one's place and behaviour.
fn chucker_bombs(run: &Run) -> Vec<(Vec3, String)> {
    run.world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h) == "Bomb_Chucker_Spawned_Bomb")
        .filter_map(|h| {
            let a = run.world.actor(h).filter(|a| !a.removed)?;
            let b = run
                .vm
                .placement_of(h)
                .and_then(|i| run.vm.behaviour(i))
                .unwrap_or("-")
                .to_owned();
            Some((a.position, b))
        })
        .collect()
}

/// A creature's health as its scripts hold it, while it's run.
fn foe_hp(run: &Run, name: &str) -> Option<f32> {
    let id = run.vm.placement_of(run.placed(name).0)?;
    if run.vm.removed(id) {
        return None;
    }
    let vm = &run.vm;
    let d = vm.local(id, "description").map(|v| vm.value(v))?;
    let c = vm.field(d, "creature info").map(|v| vm.value(v))?;
    match vm.field(c, "hp").map(|v| vm.value(v))? {
        guac_script::Value::Float(f) => Some(f),
        guac_script::Value::Int(i) => Some(i as f32),
        _ => None,
    }
}

/// The jump pads up from Setup_004's yard and their activator (openspec
/// AS.1010, AS.1014).
const PADS_ACTIVATOR: &str = "_JumpPad_Activator(1)";
const PAD_4: &str = "PvP_JumpPad_NORMAL(4)";
const PAD_5: &str = "PvP_JumpPad_NORMAL(5)";

/// openspec AS.1021: the snowman by Setup_004's second trigger bursts as a
/// kid runs into it: set down 5 m west of it, the stick held at it until
/// it's taken off, and its parts (carrot, pipe, arms, hat) off after it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_snowman_bursts_as_he_runs_into_it() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_208(&mut stops);
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    let man = run.at(SNOWMAN);
    assert_ne!(behaviour(&run, SNOWMAN), "-", "listed");
    run.put(Vec3::new(man.x - 5.0, man.y + 1.0, man.z), 90.0);
    let parts = |run: &Run| {
        run.world
            .clones()
            .into_iter()
            .filter(|h| {
                let n = run.world.name(*h);
                (n.starts_with("Snowman_") || n == "TopHat")
                    && run.world.actor(*h).is_some_and(|a| !a.removed)
            })
            .count()
    };
    let (mut burst, mut most) = (None, 0);
    for _ in 0..1200 {
        let me = run.hero().pivot;
        run.bench.view = (man.x - me.x).atan2(man.z - me.z).to_degrees();
        run.bench.hold_view = true;
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
        most = most.max(parts(&run));
        if removed(&run, SNOWMAN) {
            burst = Some(run.steps);
            break;
        }
    }
    run.bench.hold_view = false;
    println!("the snowman burst at step {burst:?}, its parts {most}");
    assert!(
        burst.is_some(),
        "the snowman stood: {}",
        behaviour(&run, SNOWMAN)
    );
    let mut left = parts(&run);
    for _ in 0..1200 {
        still(&mut run, &mut stops, [false; 4]);
        most = most.max(parts(&run));
        left = parts(&run);
        if left == 0 && most > 0 {
            break;
        }
    }
    println!(
        "its parts: {most} at most, {left} left at step {}",
        run.steps
    );
    assert!(most > 0, "no parts flew");
    assert_eq!(left, 0, "parts left");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The snowman beside Setup_004's second trigger (openspec AS.1021).
const SNOWMAN: &str = "Snowman(7)";

/// A creature's armour level as its own script holds it (`armorlevel`, the
/// Cyclopes' local), while it's run.
fn armour_of(run: &Run, name: &str) -> Option<i64> {
    let id = run.vm.placement_of(run.placed(name).0)?;
    if run.vm.removed(id) {
        return None;
    }
    match run.vm.local(id, "armorlevel")? {
        guac_script::Value::Int(a) => Some(a.into()),
        _ => None,
    }
}

/// The names in a level set (a file variable holding placements), as the
/// scripts read it.
fn group_of(run: &mut Run, name: &str) -> Vec<String> {
    let g = run.vm.program().global_named(name).expect(name);
    let v = run.vm.global(g).expect(name);
    let v = run.vm.value(v);
    let members = run.vm.set(v).expect(name).to_vec();
    members
        .into_iter()
        .filter_map(|m| match m {
            guac_script::Value::Entity(h) => Some(run.world.name(h)),
            _ => None,
        })
        .collect()
}

/// His health set back to `full` at a fight round's start (the walked fights'
/// stand-in for a kid's dodging and food, which the bench doesn't do):
/// whether he'd lost any.
fn top_up(run: &mut Run, full: f32) -> bool {
    let lost = run.health().is_some_and(|h| h < full - 0.5);
    set_health(run, full);
    lost
}

/// The most top-ups the walked Setup_003 and Setup_004 fights take
/// (openspec AS.402, AS.403): as-208-reflect-review measured 5 and 4
/// headless with Eruptor, 2026-11-26.
const TOP_UPS_003: u32 = 8;
const TOP_UPS_004: u32 = 7;
/// Ninjini's (openspec AS.1010): as-208-battle measured 2 headless,
/// 2026-11-26.
const TOP_UPS_004_MELEE: u32 = 5;

/// His health set as his scripts hold it.
fn set_health(run: &mut Run, hp: f32) {
    let m = run.minion.expect("joined");
    let vm = &mut run.vm;
    let d = vm.local(m, "description").map(|v| vm.value(v)).unwrap();
    let c = vm.field(d, "creature info").map(|v| vm.value(v)).unwrap();
    assert!(vm.set_field(c, "hp", guac_script::Value::Float(hp)));
}

/// openspec AS.757: over the river's north edge and back. The level mesh's
/// wall there has a 4 m gap (x -30.5, z -31 to -27): the stick north from
/// the river takes him over it, 20 m down, and the level's jump pad at the
/// drop's foot (`PvP_JumpPad_NORMAL(3)`) carries him back up onto the
/// river. Unlisted, he stood on it and stayed down. A stall (no move in 300
/// steps off the pad) ends it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_river_edge_drops_him_and_its_jump_pad_brings_him_back() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_208(&mut stops);
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    run.put(Vec3::new(-31.0, 4.7, -31.0), 0.0);
    let over = Vec3::new(-31.0, 0.0, -20.0);
    let mut fell = None;
    for _ in 0..600 {
        let me = run.hero().pivot;
        run.bench.view = (over.x - me.x).atan2(over.z - me.z).to_degrees();
        run.bench.hold_view = true;
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
        if run.hero().pivot.y < -10.0 && run.hero().footing.supported {
            fell = Some(run.steps);
            break;
        }
    }
    println!("over the edge at step {fell:?}, at {}", run.hero().pivot);
    assert!(
        fell.is_some(),
        "over the gap and down: {}",
        run.hero().pivot
    );
    let pad = run.at(UNDER_RIVER_PAD);
    let (mut back, mut last, mut since) = (None, run.hero().pivot, 0u32);
    for _ in 0..1800 {
        let me = run.hero().pivot;
        if me.y > 3.0 && run.hero().footing.supported {
            back = Some((run.steps, me));
            break;
        }
        let to = if me.y < -10.0 {
            pad
        } else {
            Vec3::new(-28.0, 0.0, -31.0)
        };
        run.bench.view = (to.x - me.x).atan2(to.z - me.z).to_degrees();
        run.bench.hold_view = true;
        let push = if flat(me, pad) < 0.5 && me.y < -10.0 {
            0.0
        } else {
            1.0
        };
        step(&mut run, &mut stops, Stick::new(0.0, push), [false; 4]);
        if run.hero().pivot.distance(last) < 0.01 {
            since += 1;
            assert!(
                since < 300,
                "held at {} by the pad ({}): {}",
                run.hero().pivot,
                behaviour(&run, UNDER_RIVER_PAD),
                run.steps
            );
        } else {
            (last, since) = (run.hero().pivot, 0);
        }
    }
    println!(
        "back up at {back:?}, the pad {}",
        behaviour(&run, UNDER_RIVER_PAD)
    );
    assert!(back.is_some(), "back up on the river: {}", run.hero().pivot);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The jump pad under the river's north edge (openspec AS.757).
const UNDER_RIVER_PAD: &str = "PvP_JumpPad_NORMAL(3)";

/// Setup_003's controller and the foes its script names (openspec AS.402).
const SETUP_003_CONTROLLER: &str = "Setup_003_Controller";
const SETUP_003_FOES: [&str; 9] = [
    "Enemy_BombThrower(3)",
    "Enemy_Cyclops_Near(4)",
    "Enemy_Cyclops_Near(5)",
    "Enemy_Cyclops_Near(16)",
    "Enemy_Cyclops_Near(17)",
    "Enemy_Cyclops_Near(18)",
    "Enemy_Cyclops_Near(19)",
    "Enemy_Cyclops_Near(25)",
    "Enemy_Cyclops_Near(26)",
];

/// The third beam set's push block and ice block (openspec AS.776).
const PUSH_BLOCK_9: &str = "Push_Block_Template(9)";
const ICE_BLOCK_3: &str = "Melting_Ice_blocks_reflect_3";

/// The fourth beam set's ice block, pivot and post (openspec AS.776,
/// AS.796).
const ICE_BLOCK_4: &str = "Melting_Ice_blocks_reflect_4";
const PIVOT_3: &str = "Reflect_Pivot_Round(3)";
const POST: &str = "Reflect_Post(1)";

/// Setup_004's controller and its foes, the level's `Setup_004_Enemies`
/// (openspec AS.403, AS.1020): the fifteen its script names and Ice
/// Chompies (8) and (9); its two bomb throwers walk onto ledges above the
/// yard (AS.1010).
const SETUP_004_CONTROLLER: &str = "Setup_004_Controller";
const SETUP_004_FOES: [&str; 17] = [
    "Enemy_Chompy_Ice(1)",
    "Enemy_Chompy_Ice(11)",
    "Enemy_Chompy_Ice(12)",
    "Enemy_Chompy_Ice(13)",
    "Enemy_Chompy_Ice(14)",
    "Enemy_Chompy_Ice(15)",
    "Enemy_Chompy_Ice(16)",
    "Enemy_Biclops_Heavy_S2(3)",
    "Enemy_Biclops_Heavy_S2(4)",
    "Enemy_BombThrower(1)",
    "Enemy_BombThrower(2)",
    "Enemy_Cyclops_Near(1)",
    "Enemy_Cyclops_Near(2)",
    "Enemy_Cyclops_Near(3)",
    "Enemy_Cyclops_Near(6)",
    "Enemy_Chompy_Ice(8)",
    "Enemy_Chompy_Ice(9)",
];
const SETUP_004_LEDGE: [&str; 2] = ["Enemy_BombThrower(1)", "Enemy_BombThrower(2)"];

/// The spike gate past Setup_003 (openspec AS.402).
const GATE_3: &str = "Spike_Gate_Metal_Template(3)";

/// Setup_002's spike gate by the spinners (openspec AS.401).
const GATE: &str = "Spike_Gate_Metal_Template(1)";

/// The brick wall across the river past Setup_002's gate (openspec AS.346).
const RIVER_WALL: &str = "Wall_Spawner_Template(9)";

/// The second beam puzzle's push block, pivot and ice block (openspec
/// AS.701's set 2).
const PUSH_BLOCK: &str = "Push_Block_Template(1)";
const PIVOT_2: &str = "Reflect_Pivot_Round(2)";
const ICE_BLOCK_2: &str = "Melting_Ice_blocks_reflect_2";

/// Where the push block's track ends: its last waypoint (-49.38, -61.20)
/// as its script snaps the track to its facing.
const PUSH_END: Vec3 = Vec3::new(-49.46, 3.34, -61.17);

/// What the second beam puzzle came to ([`second_beam`]).
#[derive(Debug, Default)]
struct SecondBeam {
    /// Where the push block stood after the pushes.
    block: Option<Vec3>,
    /// Pushes that moved it.
    moves: u32,
    /// Talk presses at the pivot's switch.
    presses: u32,
    /// The pivot's beam's end once it lit the crystal.
    lit: Option<Vec3>,
    /// The crystal's own beam, from and to.
    relay: Option<(Vec3, Vec3)>,
}

/// The second beam puzzle as a kid works it: to the push block's east side,
/// the stick held west until it stops moving (its track's end), then to the
/// pivot's switch and the talk button every 2 s until a beam starts at the
/// block's crystal, at most eight presses.
fn second_beam(run: &mut Run, stops: &mut Vec<String>) -> SecondBeam {
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let mut out = SecondBeam::default();
    let block = run.at(PUSH_BLOCK);
    let behind = Vec3::new(block.x + 3.0, block.y, block.z);
    let to = fight_to(run, stops, &[], &[], behind, 2000, &|run: &Run| {
        flat(run.hero().pivot, behind) < 1.0
    });
    assert!(to.ended, "behind the push block: {}", run.hero().pivot);
    let (mut last, mut still_for) = (behaviour(run, PUSH_BLOCK), 0u32);
    for _ in 0..900 {
        let me = run.hero().pivot;
        let aim = Vec3::new(me.x - 10.0, me.y, run.at(PUSH_BLOCK).z);
        run.bench.view = (aim.x - me.x).atan2(aim.z - me.z).to_degrees();
        run.bench.hold_view = true;
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        let b = behaviour(run, PUSH_BLOCK);
        if b != last {
            out.moves += u32::from(b == "2. moving");
            still_for = 0;
            last = b;
        } else {
            still_for += 1;
        }
        if out.moves > 0 && still_for > 240 {
            break;
        }
    }
    out.block = Some(run.at(PUSH_BLOCK));
    let pivot = run.at(PIVOT_2);
    let switch = run
        .world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h).starts_with("Reflect_Switchbase"))
        .filter_map(|h| {
            run.world
                .actor(h)
                .filter(|a| !a.removed)
                .map(|a| a.position)
        })
        .find(|p| flat(*p, pivot) < 10.0)
        .expect("the second pivot's switch");
    let to = fight_to(run, stops, &[], &[], switch, 3000, &|run: &Run| {
        flat(run.hero().pivot, switch) < 2.5
    });
    assert!(to.ended, "at the second switch: {}", run.hero().pivot);
    let block = out.block.unwrap();
    while out.presses < 8 {
        out.presses += 1;
        for k in 0..120 {
            still(run, stops, [false, false, false, k == 0]);
        }
        let beams = beams(run);
        out.lit = beams
            .iter()
            .map(|(_, end, _)| *end)
            .find(|end| flat(*end, block) < 1.0);
        out.relay = beams
            .iter()
            .find(|(from, _, _)| flat(*from, block) < 3.0)
            .map(|(from, end, _)| (*from, *end));
        if out.lit.is_some() && out.relay.is_some() {
            break;
        }
    }
    out
}

/// The first beam puzzle's pivot (openspec AS.431).
const PIVOT: &str = "Reflect_Pivot_Round(1)";

/// What turning the beam came to ([`turn_the_beam`]).
#[derive(Debug, Default)]
struct Beam {
    /// Watched placements' behaviours as they changed.
    log: Vec<(u32, String, String)>,
    /// Each cutscene and its first step.
    scenes: Vec<(u32, String)>,
    /// Talk presses at the switch.
    presses: u32,
    /// Where the switch stood, once made.
    switch: Option<Vec3>,
    /// The step the block was first powered (melting).
    powered: Option<u32>,
    /// The step the block was off.
    melted: Option<u32>,
    /// Each reflect beam's clone, its end and its width (metres) as its
    /// scripts set them at the step the block was first powered (openspec
    /// AS.700).
    beams: Vec<(Vec3, Vec3, Option<f32>)>,
}

/// Every reflect beam in play whose scripts set it an end: where its clone
/// stands, where its end does and its width in metres (openspec AS.700).
fn beams(run: &Run) -> Vec<(Vec3, Vec3, Option<f32>)> {
    let mut held = guacamole::script_engine::HeroesOnly(run.bench.heroes.clone());
    run.world
        .clones()
        .into_iter()
        .filter(|h| run.world.emitter_of(*h) == Some("Reflect_Beam"))
        .filter_map(|h| {
            let a = run.world.actor(h).filter(|a| !a.removed)?;
            let (end, width) = run.world.beam_end(h, &mut held)?;
            Some((a.position, Vec3::from_array(end), width))
        })
        .collect()
}

/// To the pivot's switch (a clone at its first waypoint) across the
/// flood's cells, then the talk button there every 2 s as a kid turns it,
/// until the beam reaches the ice block; then still while it melts, until
/// it's off or `cap` steps. Cutscenes wait out with the stick let go.
fn turn_the_beam(run: &mut Run, stops: &mut Vec<String>, cap: u32) -> Beam {
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let watch = ["Reflect_Start(1)", PIVOT, ICE_BLOCK, "IGC_FirstIceBlock"];
    let mut beam = Beam::default();
    let mut last: HashMap<&str, String> = HashMap::new();
    let (mut route, mut routed, start, mut at_switch) = (Vec::new(), 0u32, run.steps, None);
    while run.steps < start + cap {
        for n in watch {
            let b = behaviour(run, n);
            if last.get(n) != Some(&b) {
                beam.log.push((run.steps, n.to_owned(), b.clone()));
                last.insert(n, b);
            }
        }
        if gone_actor(run, ICE_BLOCK) {
            beam.melted = Some(run.steps);
            break;
        }
        if beam.powered.is_none() && behaviour(run, ICE_BLOCK) == "melt" {
            beam.powered = Some(run.steps);
            beam.beams = beams(run);
        }
        if let Some(cs) = cutscene_name(run) {
            if beam.scenes.last().is_none_or(|(_, n)| *n != cs) {
                beam.scenes.push((run.steps, cs));
            }
            still(run, stops, [false; 4]);
            continue;
        }
        if guacamole::anchors::scene_holds(&run.vm) || beam.powered.is_some() {
            still(run, stops, [false; 4]);
            continue;
        }
        let switch = run
            .world
            .clones()
            .into_iter()
            .filter(|h| run.world.name(*h).starts_with("Reflect_Switchbase"))
            .find_map(|h| run.world.actor(h).filter(|a| !a.removed))
            .map(|a| a.position);
        beam.switch = beam.switch.or(switch);
        let goal = switch.unwrap_or_else(|| run.at(PIVOT));
        let me = run.hero().pivot;
        if switch.is_some() && flat(me, goal) < 3.0 {
            let since = *at_switch.get_or_insert(run.steps);
            let press = (run.steps - since).is_multiple_of(120);
            beam.presses += u32::from(press);
            still(run, stops, [false, false, false, press]);
            continue;
        }
        if routed + 90 <= run.steps || route.is_empty() {
            route = way_to(run, me, goal);
            routed = run.steps;
        }
        let aim = route
            .iter()
            .find(|c| flat(me, **c) > 1.5)
            .copied()
            .unwrap_or(goal);
        run.bench.view = (aim.x - me.x).atan2(aim.z - me.z).to_degrees();
        run.bench.hold_view = true;
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    beam
}

/// The door before the robot's reveal and the three key spawners
/// (openspec AS.1070).
const DOOR_208: &str = "Door_Template_Skylanders_2(1)";
const KEY_SPAWNERS: [&str; 3] = [
    "Key Spawner(1)",
    "Key Spawner(1)_needs long acti-range",
    "Key Spawner(2)",
];
/// The brick walls on the way to the keys, wall (4) on the way back east
/// from the plateau among them.
const KEY_WALLS: [&str; 4] = [
    "Wall_Spawner_Template(4)",
    "Wall_Spawner_Template(1)",
    "Wall_Spawner_Template(2)",
    "Wall_Spawner_Template(3)",
];
const REVEAL_208: &str = "IGC_AI_RobotReveal";

/// What fetching the keys and opening the door took
/// ([`keys_to_the_door`]).
#[derive(Debug, Default)]
struct Keys {
    /// The step each far key was taken, `Key Spawner(2)`'s then the
    /// long-range one's.
    taken: [Option<u32>; 2],
    /// △ taps at the door, and the step it opened.
    taps: u32,
    opened: Option<u32>,
    /// His health set back (every 600 steps of the walk).
    top_ups: u32,
    /// The cutscenes (the keys' pans) and their first steps.
    scenes: Vec<(u32, String)>,
}

/// The two far keys fetched and all three used at the door, as a kid does it
/// with the arena's key already over him: east off the plateau through wall
/// (4), north through walls (1) and (3) to `Key Spawner(2)`'s key, east to
/// the long-range one by wall (2) (each wall beaten with the attack as he
/// meets it, AS.1014's walk), back west to the door; there △ tapped every
/// 20 steps, one key into its lock a tap, until the three spawners are off.
/// His health set back every 600 steps.
fn keys_to_the_door(run: &mut Run, stops: &mut Vec<String>) -> Keys {
    let mut out = Keys::default();
    let full = run.health().expect("his health");
    assert!(key_held(run), "the arena's key over him");
    let spawners = [KEY_SPAWNERS[2], KEY_SPAWNERS[1]];
    for (i, spawner) in spawners.into_iter().enumerate() {
        let at = run.at(spawner);
        for _ in 0..12 {
            out.top_ups += u32::from(top_up(run, full));
            let f = fight_to(run, stops, &KEY_WALLS, &[], at, 600, &|r: &Run| {
                flat(r.hero().pivot, at) < 1.5
            });
            out.scenes.extend(f.scenes);
            if f.ended {
                out.taken[i] = Some(run.steps);
                break;
            }
        }
        println!(
            "{spawner}: taken at {:?}, him at {}",
            out.taken[i],
            run.hero().pivot
        );
        assert!(
            out.taken[i].is_some(),
            "{spawner}'s key: {}",
            run.hero().pivot
        );
    }
    let held = run
        .world
        .clones()
        .into_iter()
        .filter(|h| {
            run.world.name(*h) == "Key Pickup"
                && run
                    .vm
                    .placement_of(*h)
                    .and_then(|i| run.vm.behaviour(i))
                    .is_some_and(|b| b == "grabbed by player")
        })
        .count();
    assert_eq!(held, 3, "three keys over him");
    // Up against the door: its solid holds a hero Eruptor's size 2.4 m
    // from its middle, and a wider one by however far his body reaches past
    // Eruptor's (openspec AS.1880: Ninjini's 2.08 m capsule stands 3.72 m
    // off it, the door's depth and her radius, as the original walks her,
    // AS.1872).
    let door = run.at(DOOR_208);
    let stand_off = 2.4 + wider_than_eruptor(run);
    for _ in 0..12 {
        out.top_ups += u32::from(top_up(run, full));
        let f = fight_to(run, stops, &[], &[], door, 600, &|r: &Run| {
            flat(r.hero().pivot, door) < 1.5
        });
        out.scenes.extend(f.scenes);
        if flat(run.hero().pivot, door) < stand_off + 0.6 {
            break;
        }
    }
    let by = flat(run.hero().pivot, door);
    println!(
        "at the door: him {} ({by:.2} m), keys {:?}",
        run.hero().pivot,
        run.world
            .clones()
            .into_iter()
            .filter(|h| run.world.name(*h) == "Key Pickup")
            .filter_map(|h| run
                .world
                .actor(h)
                .filter(|a| !a.removed)
                .map(|a| a.position))
            .collect::<Vec<_>>()
    );
    assert!(
        by < stand_off + 0.6,
        "at the door: {} ({by:.2} m, {stand_off:.2} m his stand-off)",
        run.hero().pivot
    );
    // Before each lock in turn, east to west, △ tapped until it takes a
    // key: a Giant's keys float higher over him, out of a lock's reach
    // from a spot along the door the others reach from.
    let mut locks: Vec<Vec3> = run
        .world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h) == "Door_Lock_Intact_Wood")
        .filter_map(|h| {
            run.world
                .actor(h)
                .filter(|a| !a.removed)
                .map(|a| a.position)
        })
        .filter(|p| flat(*p, door) < 8.0)
        .collect();
    locks.sort_by(|a, b| b.x.total_cmp(&a.x));
    assert_eq!(locks.len(), 3, "the door's three locks");
    let front = heading(
        run.world
            .actor(run.placed(DOOR_208).0)
            .map_or(198.0, |a| a.angles.facing),
    );
    for (i, lock) in locks.iter().enumerate() {
        let spot = *lock + front * stand_off;
        let to = fight_to(run, stops, &[], &[], spot, 600, &|r: &Run| {
            flat(r.hero().pivot, spot) < 0.8
        });
        out.scenes.extend(to.scenes);
        // Before the lock, not tapped from wherever the walk stopped (the
        // door's solid and the flood leave him within about 1 m of it).
        let off = flat(run.hero().pivot, spot);
        assert!(
            to.ended || off < 1.5,
            "before lock {i}: {} ({off:.2} m off)",
            run.hero().pivot
        );
        let d = run.placement(DOOR_208);
        let received = |r: &Run| match r.vm.local(d, "keys recieved").map(|v| r.vm.value(v)) {
            Some(guac_script::Value::Int(n)) => n,
            _ => 0,
        };
        for k in 0..900u32 {
            if received(run) > i as i32 || KEY_SPAWNERS.iter().all(|n| removed(run, n)) {
                break;
            }
            if let Some(cs) = cutscene_name(run)
                && out.scenes.last().is_none_or(|(_, n)| *n != cs)
            {
                out.scenes.push((run.steps, cs));
            }
            let tap = k % 20 == 10;
            out.taps += u32::from(tap);
            still(run, stops, [false, false, false, tap]);
        }
    }
    for _ in 0..600 {
        if KEY_SPAWNERS.iter().all(|n| removed(run, n)) {
            out.opened = Some(run.steps);
            break;
        }
        still(run, stops, [false; 4]);
    }
    let d = run.placement(DOOR_208);
    let loc = |n: &str| run.vm.local(d, n).map(|v| run.vm.value(v));
    println!(
        "the keys: {out:?}, the door {} (toggle {:?}, received {:?}, turned {:?}, carrying {:?}), keys {:?}",
        behaviour(run, DOOR_208),
        loc("toggle"),
        loc("keys recieved"),
        loc("keys turned"),
        loc("is carrying object"),
        run.world
            .clones()
            .into_iter()
            .filter(|h| run.world.name(*h) == "Key Pickup")
            .filter_map(|h| run.world.actor(h).filter(|a| !a.removed).map(|a| (
                a.position,
                run.vm
                    .placement_of(h)
                    .and_then(|i| run.vm.behaviour(i))
                    .unwrap_or("-")
                    .to_owned()
            )))
            .collect::<Vec<_>>()
    );
    assert!(
        out.opened.is_some(),
        "the door: {}",
        behaviour(run, DOOR_208)
    );
    out
}

/// Through the open door into the robot's reveal (openspec AS.1015): the
/// stick at it until its scene starts, then still until it's over and the
/// stick his again. The scenes it played.
fn the_reveal(run: &mut Run, stops: &mut Vec<String>) -> Vec<(u32, String)> {
    let at = run.at(REVEAL_208);
    let f = fight_to(run, stops, &[], &[], at, 3000, &|r: &Run| {
        cutscene_name(r).is_some() || removed(r, REVEAL_208)
    });
    assert!(f.ended, "into the reveal: {}", run.hero().pivot);
    let mut scenes = f.scenes;
    for _ in 0..3000 {
        if let Some(cs) = cutscene_name(run)
            && scenes.last().is_none_or(|(_, n)| *n != cs)
        {
            scenes.push((run.steps, cs));
        }
        if removed(run, REVEAL_208)
            && cutscene_name(run).is_none()
            && !guacamole::anchors::scene_holds(&run.vm)
        {
            break;
        }
        still(run, stops, [false; 4]);
    }
    println!(
        "the reveal: {scenes:?}, over at {}, the fifth set's start {}",
        run.steps,
        behaviour(run, "Reflect_Start(5)")
    );
    assert!(removed(run, REVEAL_208), "the reveal over");
    assert!(!scenes.is_empty(), "its scene played");
    assert!(
        !run.vm.asleep(run.placement("Reflect_Start(5)")),
        "the fifth set's start woken"
    );
    scenes
}

/// The plateau as pad (15) leaves him, the shorter way: a fresh 208 as
/// `character`, its intro over, the arena's key taken by setting him down
/// beside its spawner, and him set down on the plateau where pad (15) lands
/// ([`PLATEAU_NORTH`]).
fn on_the_plateau_with_the_arenas_key(character: Option<Character>) -> (Run, Vec<String>) {
    let mut stops = Vec::new();
    let mut run = joined_208_as(character, &mut stops);
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    let spawner = run.at("Key Spawner(1)");
    run.put(spawner + Vec3::new(1.0, 0.5, 0.0), -90.0);
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(key_held(&run), "the arena's key taken");
    run.put(Vec3::new(-192.1, 0.5, 90.1), 0.0);
    for _ in 0..30 {
        still(&mut run, &mut stops, [false; 4]);
    }
    (run, stops)
}

/// openspec AS.1070, AS.1015: from pad (15)'s landing after the big battle
/// ([`big_battle_won`], Eruptor), the two far keys fetched past walls (4),
/// (1), (3) and (2) and the three used at the door, then through it into
/// the robot's reveal, which plays and wakes the fifth set.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_keys_door_and_reveal_from_pad_15s_landing() {
    let (mut run, mut stops) = big_battle_won();
    let from = run.steps;
    // The far keys' walk leaves the arena's ground and its walls and comes
    // back past them to the door (openspec AS.3566).
    run.sleepers = Some(common::sleepers::Sleepers::of(&run));
    let keys = keys_to_the_door(&mut run, &mut stops);
    let reveal = the_reveal(&mut run, &mut stops);
    println!(
        "keys to the reveal's end: {} steps; {keys:?}; reveal {reveal:?}",
        run.steps - from
    );
    for n in KEY_WALLS {
        assert!(removed(&run, n), "{n} beaten");
    }
    assert!(removed(&run, "Pan_Show_Keys_2"), "the keys' pan done");
    assert!(keys.top_ups <= 4, "{} top-ups", keys.top_ups);
    assert!(stops.is_empty(), "{stops:#?}");
    let sleepers = run.sleepers.take().unwrap();
    sleepers.print("208's keys to the reveal");
    let undone = sleepers.undone(&[]);
    assert!(undone.is_empty(), "{undone:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1070, AS.1015: the same with a melee hero (Ninjini), set
/// down where pad (15) lands with the arena's key
/// ([`on_the_plateau_with_the_arenas_key`]).
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_keys_door_and_reveal_with_a_melee_hero() {
    println!("load at start: {}", load());
    let (mut run, mut stops) = on_the_plateau_with_the_arenas_key(Some(NINJINI));
    let keys = keys_to_the_door(&mut run, &mut stops);
    let reveal = the_reveal(&mut run, &mut stops);
    println!("{keys:?}; reveal {reveal:?}; step {}", run.steps);
    assert!(keys.top_ups <= 4, "{} top-ups", keys.top_ups);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Pivot (4)'s and pivot (5)'s switches (openspec AS.348), and where pad
/// (7)'s ride is aimed: north-west onto the ledge above.
const SWITCH_4: Vec3 = Vec3::new(-153.9, 2.8, 140.6);
const SWITCH_5: Vec3 = Vec3::new(-191.3, 18.5, 170.8);
const PAD_7: &str = "PvP_JumpPad_NORMAL(7)";

/// To `switch` over the flood's cells, then the talk button there `presses`
/// times, 120 steps apart. Whether he got there.
fn turn_switch(run: &mut Run, stops: &mut Vec<String>, switch: Vec3, presses: u32) -> bool {
    let to = fight_to(run, stops, &[], &[], switch, 4000, &|r: &Run| {
        flat(r.hero().pivot, switch) < 2.0
    });
    if !to.ended {
        return false;
    }
    for _ in 0..presses {
        for k in 0..120u32 {
            still(run, stops, [false, false, false, k == 0]);
        }
    }
    true
}

/// `steps` with the stick let go, until `done` holds; the step it did.
fn still_until(
    run: &mut Run,
    stops: &mut Vec<String>,
    steps: u32,
    done: &dyn Fn(&Run) -> bool,
) -> Option<u32> {
    for _ in 0..steps {
        if done(run) {
            return Some(run.steps);
        }
        still(run, stops, [false; 4]);
    }
    done(run).then_some(run.steps)
}

/// The full stick straight at `to` until within a metre of it, or `cap`.
fn straight_to(run: &mut Run, stops: &mut Vec<String>, to: Vec3, cap: u32) {
    for _ in 0..cap {
        let me = run.hero().pivot;
        if flat(me, to) < 1.0 {
            break;
        }
        run.bench.view = (to.x - me.x).atan2(to.z - me.z).to_degrees();
        run.bench.hold_view = true;
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    run.bench.hold_view = false;
}

/// The direction `deg` degrees round from north.
fn heading(deg: f32) -> Vec3 {
    Vec3::new(deg.to_radians().sin(), 0.0, deg.to_radians().cos())
}

/// openspec AS.348: the fifth beam set to the level's end by its own
/// triggers, Eruptor from where pad (15) lands
/// ([`on_the_plateau_with_the_arenas_key`]): the keys and the reveal as
/// above, then as `level_208::SET_5` has a kid work it: pivot (4) turned to
/// 341° (ice block 5(2) melts); push block (14) pushed off its spot and the
/// crystal block (8) onto it; pivot (4) on to 206° (the crystal relays into
/// ice block 5, which melts); push block (7) pushed into its drop (ice block
/// 5(3) melts and the special crystal wakes the special start above); pad
/// (7) ridden onto the ledge; pivot (5) turned twice; the closing scene to
/// its level change, the hub. Through the closing its robot stays over the
/// island and cam 07's shot holds it (openspec AS.1211: the war suit's node
/// 0, which the robot rides up to, was never posed).
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_fifth_beam_set_ends_the_level() {
    println!("load at start: {}", load());
    let (mut run, mut stops) = on_the_plateau_with_the_arenas_key(None);
    keys_to_the_door(&mut run, &mut stops);
    the_reveal(&mut run, &mut stops);
    let gone = |n: &'static str| move |r: &Run| gone_actor(r, n);
    // Ice block 5(2), at pivot (4)'s 341°.
    assert!(
        turn_switch(&mut run, &mut stops, SWITCH_4, 7),
        "to switch (4)"
    );
    let melted_52 = still_until(
        &mut run,
        &mut stops,
        900,
        &gone("Melting_Ice_blocks_reflect_5(2)"),
    );
    println!("5(2) gone at {melted_52:?}");
    assert!(melted_52.is_some(), "5(2) melted");
    // The crystal block onto the beam's line, then ice block 5.
    let m14 = push_until_still(
        &mut run,
        &mut stops,
        "Push_Block_Template(14)",
        heading(240.0),
    );
    let m8 = push_until_still(
        &mut run,
        &mut stops,
        "Push_Block_Template(8)",
        heading(150.0),
    );
    println!("pushes: 14 {m14}, 8 {m8}");
    assert!(m14 >= 1 && m8 >= 1, "the blocks moved");
    assert!(
        turn_switch(&mut run, &mut stops, SWITCH_4, 5),
        "back to switch (4)"
    );
    let melted_5 = still_until(
        &mut run,
        &mut stops,
        900,
        &gone("Melting_Ice_blocks_reflect_5"),
    );
    println!("5 gone at {melted_5:?}");
    assert!(melted_5.is_some(), "5 melted through the crystal block");
    // Push block (7) into its drop; out of the beam's line.
    let m7 = push_until_still(
        &mut run,
        &mut stops,
        "Push_Block_Template(7)",
        heading(330.0),
    );
    println!(
        "push 7: {m7} at {:?}",
        run.world
            .actor(run.placed("Push_Block_Template(7)").0)
            .map(|a| a.position)
    );
    assert!(m7 >= 1, "block 7 moved");
    straight_to(&mut run, &mut stops, Vec3::new(-176.0, 2.8, 134.0), 600);
    let melted_53 = still_until(
        &mut run,
        &mut stops,
        900,
        &gone("Melting_Ice_blocks_reflect_5(3)"),
    );
    let special = still_until(&mut run, &mut stops, 900, &|r: &Run| {
        !r.vm.asleep(r.placement("Reflect_Special_Start"))
    });
    println!("5(3) gone at {melted_53:?}, the special start woken at {special:?}");
    assert!(
        melted_53.is_some() && special.is_some(),
        "the special crystal powered"
    );
    // Pad (7) onto the ledge, pivot (5) turned twice.
    let pad = run.at(PAD_7);
    let below = Vec3::new(-164.8, pad.y, 171.0);
    let to = fight_to(&mut run, &mut stops, &[], &[], below, 3000, &|r: &Run| {
        flat(r.hero().pivot, below) < 1.5
    });
    assert!(to.ended, "below pad (7): {}", run.hero().pivot);
    let up = ride(&mut run, &mut stops, PAD_7, pad + heading(330.0) * 30.0);
    println!("pad (7): landed at {up:?}");
    assert!(up.is_some_and(|p| p.y > 15.0), "onto the ledge: {up:?}");
    assert!(
        turn_switch(&mut run, &mut stops, SWITCH_5, 2),
        "to switch (5)"
    );
    let (mut scenes, mut change) = (Vec::new(), None);
    // The closing's robot (openspec AS.1211): its lowest point while the
    // scene plays, and whether cam 07's shot (scene 5) ever holds it.
    let (mut lowest, mut in_cam_07): (Option<(u32, Vec3)>, bool) = (None, false);
    for _ in 0..8000 {
        if let Some(cs) = cutscene_name(&run)
            && scenes.last().is_none_or(|(_, n): &(u32, String)| *n != cs)
        {
            scenes.push((run.steps, cs));
        }
        if let Some(c) = run.world.level_change() {
            change = Some((run.steps, c.name.clone()));
            break;
        }
        if cutscene_name(&run).as_deref() == Some("208_ClosingIGC") {
            let robot = run.at("NPC_AI_Closing");
            if lowest.is_none_or(|(_, p)| robot.y < p.y) {
                lowest = Some((run.steps, robot));
            }
            in_cam_07 |=
                scene_of(&run).is_some_and(|(i, _)| i == 5) && run.world.viewport().shows(robot);
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    println!(
        "the end: scenes {scenes:?}, change {change:?}, the closing {}; its robot lowest {lowest:?}, in cam 07's shot {in_cam_07}",
        behaviour(&run, "IGC_Closing_Controller")
    );
    // The island the scene plays on is at y -80.9 where he stands; the
    // robot rides the war suit's node 0 above it. Unposed, it slid to the
    // suit's pivot, to y -104.4, 23.5 m under him.
    assert!(
        lowest.is_some_and(|(_, p)| p.y > -85.0),
        "the robot under the island: {lowest:?}"
    );
    assert!(in_cam_07, "cam 07's shot holds the robot");
    assert!(removed(&run, "_Temp_Level_End") || behaviour(&run, "_Temp_Level_End") == "done");
    assert!(
        scenes.iter().any(|(_, n)| n == "208_ClosingIGC"),
        "the closing scene"
    );
    assert_eq!(
        change.map(|(_, n)| n).as_deref(),
        Some("level_hub_2_stage_1"),
        "to the hub"
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

const BOMBER_4: &str = "Enemy_BombThrower(4)";
const CRYPT: &str = "Ice_House(1)";

/// A placement's behaviour or "-".
fn state_of(run: &Run, name: &str) -> String {
    run.vm
        .placement_of(run.placed(name).0)
        .and_then(|i| run.vm.behaviour(i))
        .unwrap_or("-")
        .to_owned()
}

/// openspec AS.1190: bomber (4) against a hero stood still at pivot (4)'s
/// switch, as its script asks (`S2_Enemy_Bomb_Chucker.ai`): its placement's
/// notice radius (70 ft) takes him in from its ledge 14.4 m off, it throws
/// at him inside 75 ft, its 60° lob lands where he stood at the throw and
/// a hit is `EnemyStats`' 30 plus up to 7. Stood still he's hit by every
/// throw, a throw every 456-458 steps; 1,400 steps, four throws' worth.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_bomber_hits_a_hero_stood_at_pivot_4s_switch() {
    println!("load at start: {}", load());
    let (mut run, mut stops) = on_the_plateau_with_the_arenas_key(None);
    let full = run.health().unwrap();
    run.put(SWITCH_4, 0.0);
    set_health(&mut run, full);
    let (mut last, mut hits, mut notice) = (full, Vec::new(), None);
    for k in 0..1400u32 {
        still(&mut run, &mut stops, [false; 4]);
        if notice.is_none() {
            let id = run.vm.placement_of(run.placed(BOMBER_4).0);
            notice = id.and_then(|i| run.vm.local(i, "notice player range"));
        }
        let h = run.health().unwrap();
        if h < last {
            hits.push((k, last - h));
        }
        last = h;
    }
    println!("bomber (4): notice {notice:?}, hits (step, by) {hits:?}");
    assert_eq!(notice, Some(guac_script::Value::Int(70)), "its placement's");
    assert!(hits.len() >= 2, "{hits:?}");
    for (_, by) in &hits {
        assert!((30.0..=37.0).contains(by), "{hits:?}");
    }
    for w in hits.windows(2) {
        assert!((440..=475).contains(&(w[1].0 - w[0].0)), "{hits:?}");
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// What [`bomb_to_crypt`] did.
#[derive(Debug, Default)]
struct BombRun {
    opened: Option<u32>,
    taken: u32,
    thrown: u32,
    lost: f32,
}

/// Bomber (4)'s bomb taken to `crypt` and thrown at it, as a kid does it
/// (openspec AS.1190, AS.1100, AS.1212): from pivot (4)'s switch he runs
/// south as the bomber winds up (its lob lands where he stood), its
/// grenade, touching no one, lands as a bomb waiting 4 s to be grabbed
/// (`Bomb_Rocket_Template.ai`); he walks into it, carries it within 5 m of
/// the crypt (set down 4 m south of a far one with it, `carry`) and throws
/// it with △. A stall (nothing taken, thrown or opened in 1,800 steps) ends
/// it; it stops 90 steps after the crypt opens.
fn bomb_to_crypt(run: &mut Run, stops: &mut Vec<String>, crypt: &str, carry: bool) -> BombRun {
    let full = run.health().unwrap();
    run.put(SWITCH_4, 0.0);
    set_health(run, full);
    let at = run.at(crypt);
    let (mut attack, mut beh, mut last) = (None, String::new(), full);
    let (mut carried, mut since, mut out) = (0u32, 0u32, BombRun::default());
    for k in 0..5400u32 {
        if out.opened.is_some_and(|o| k > o + 90) {
            break;
        }
        since += 1;
        assert!(since < 1800, "stalled at step {k}: {out:?}");
        let me = run.hero().pivot;
        let bombs = chucker_bombs(run);
        let held = bombs.iter().any(|(_, s)| s == "following player");
        if held && carried == 0 {
            out.taken += 1;
            since = 0;
            if carry {
                run.put(at + Vec3::new(0.0, 0.5, -4.0), 0.0);
            }
        }
        carried = if held { carried + 1 } else { 0 };
        let waiting = bombs
            .iter()
            .filter(|(p, s)| s.starts_with("wait") && flat(*p, me) < 25.0)
            .map(|(p, _)| *p)
            .min_by(|a, b| flat(*a, me).total_cmp(&flat(*b, me)));
        let (goal, push, tap) = if held {
            let near = flat(at, me) < 5.0;
            let tap = near && carried > 20 && carried.is_multiple_of(20);
            (at, if near { 0.0 } else { 1.0 }, tap)
        } else if let Some(b) = waiting {
            (b, if flat(b, me) > 0.6 { 1.0 } else { 0.0 }, false)
        } else if attack.is_some_and(|t| k >= t + 190 && k < t + 290) {
            (me - Vec3::Z * 10.0, 1.0, false)
        } else if attack.is_some_and(|t| k >= t + 290 && k < t + 440) {
            (me, 0.0, false)
        } else {
            (
                SWITCH_4,
                if flat(SWITCH_4, me) > 0.8 { 1.0 } else { 0.0 },
                false,
            )
        };
        out.thrown += u32::from(tap);
        run.bench.view = (goal.x - me.x).atan2(goal.z - me.z).to_degrees();
        run.bench.hold_view = true;
        step(
            run,
            stops,
            Stick::new(0.0, push),
            [false, false, false, tap],
        );
        let b = state_of(run, BOMBER_4);
        if b != beh && b == "attack with grenade" {
            attack = Some(k);
        }
        beh = b;
        let h = run.health().unwrap();
        out.lost += (last - h).max(0.0);
        last = h;
        if out.opened.is_none() && removed(run, crypt) {
            out.opened = Some(k);
            since = 0;
        }
    }
    run.bench.hold_view = false;
    out
}

/// openspec AS.1190, AS.1100: how a kid deals with bomber (4) and opens the
/// ice crypt by it ([`bomb_to_crypt`]). The crypt is one of the thrown
/// bomb's targets (`Ice_Crypt_Explode.ai`): its blast opens it, the crypt
/// wakes its coins (`Gold_Coins(3)`, by its id 2) and goes, and the same
/// blast takes the bomber, 10.5 m off.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_bombers_own_bomb_opens_the_ice_crypt() {
    println!("load at start: {}", load());
    let (mut run, mut stops) = on_the_plateau_with_the_arenas_key(None);
    let out = bomb_to_crypt(&mut run, &mut stops, CRYPT, false);
    let (coins, _) = run.placed("Gold_Coins(3)");
    let coins_range = run.world.actor(coins).map(|a| a.range);
    println!(
        "the crypt: {out:?}, the bomber removed {}, Gold_Coins(3) range {coins_range:?} {}",
        removed(&run, BOMBER_4),
        behaviour(&run, "Gold_Coins(3)")
    );
    assert!(out.opened.is_some(), "the crypt opened");
    assert!(out.thrown >= 1 && out.taken >= 1);
    assert_eq!(coins_range, Some(300.0), "its coins woken");
    assert!(removed(&run, BOMBER_4), "the blast took the bomber");
    // One of the bomber's throws lands on him on the way (32 every run: a hit
    // is `EnemyStats`' 30 plus up to 7); a second would be 60 or more.
    assert!(out.lost < 40.0, "one bomber hit at most: lost {}", out.lost);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1212: the crypt holding 208's ship part (`Ice_House(2)`,
/// listed as `level_208::CRYPTS`) opens to a thrown bomb and wakes the
/// Dragon Paint (`Legendary_Treasure_Dragon_Paint(1)`, by its id 1) beside
/// it: its activation range 300 ft. Unlisted, the crypt never ran and the
/// paint never woke. The bench starts no story save, which a legendary
/// treasure waits for (`treasure::waits_for_the_save`), so taking it is the
/// TV's. The bomb is bomber (4)'s, carried there ([`bomb_to_crypt`]).
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_ship_part_crypt_opens_to_a_bomb_and_wakes_the_paint() {
    println!("load at start: {}", load());
    let (mut run, mut stops) = on_the_plateau_with_the_arenas_key(None);
    let crypt = "Ice_House(2)";
    let paint = "Legendary_Treasure_Dragon_Paint(1)";
    let out = bomb_to_crypt(&mut run, &mut stops, crypt, true);
    let (ph, _) = run.placed(paint);
    let range = run.world.actor(ph).map(|a| a.range);
    println!(
        "{crypt}: {out:?}; {paint} range {range:?} {}",
        behaviour(&run, paint)
    );
    assert!(out.opened.is_some(), "the crypt opened");
    assert_eq!(range, Some(300.0), "the paint given its range");
    // openspec AS.2407: the crypt's pieces fly and go. Off the listing each
    // stood where the crypt burst.
    for _ in 0..600 {
        step(&mut run, &mut stops, Stick::new(0.0, 0.0), [false; 4]);
    }
    let pieces = [
        "Rock_Piece(1)",
        "Rock_Piece_2(1)",
        "Wood_Plank_Rock_Wall(1)",
        "Wood_Plank_Rock_Wall(2)",
    ];
    // A piece the burst throws off the crypt's cliff falls on with no
    // ground under it (one does on the draws since AS.3039): it counts as
    // gone 30 m under the crypt, what the original does with it being
    // AS.3119's.
    let floor = run.placed(crypt).1.y - 30.0;
    let made: Vec<(String, bool)> = run
        .world
        .clones()
        .into_iter()
        .map(|c| {
            let off = run.world.actor(c).is_some_and(|a| a.position.y < floor);
            (run.world.name(c), run.world.removed(c) || off)
        })
        .filter(|(n, _)| pieces.contains(&n.as_str()))
        .collect();
    println!("the crypt's pieces (name, gone or fallen off): {made:?}");
    assert!(!made.is_empty(), "no piece made");
    assert!(made.iter().all(|(_, gone)| *gone), "{made:?}");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1214: the ship part's ledge (`Ice_House(2)` and the Dragon
/// Paint) is reached by `TeleporterStart(1)`: Eruptor stood on it once the
/// intro is over is carried up onto the ledge by `TeleporterEnd(2)`, within
/// 4 m of its height and 8 m of the paint. Unlisted, no teleporter ran and
/// nothing reached the ledge. A stall (not there in 1,200 steps) ends it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_teleporter_takes_him_up_to_the_ship_parts_ledge() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_208(&mut stops);
    let over = still_until(&mut run, &mut stops, 6000, &intro_off);
    assert!(over.is_some(), "the intro over");
    let start = run.at("TeleporterStart(1)");
    let (end, paint) = (
        run.at("TeleporterEnd(2)"),
        run.at("Legendary_Treasure_Dragon_Paint(1)"),
    );
    run.put(start, 0.0);
    let up = still_until(&mut run, &mut stops, 1200, &|r: &Run| {
        let me = r.hero().pivot;
        flat(me, end) < 6.0 && (me.y - end.y).abs() < 4.0
    });
    let me = run.hero().pivot;
    println!(
        "up at {up:?}: him {me}, {:.1} m from the paint, start {} end {}",
        flat(me, paint),
        behaviour(&run, "TeleporterStart(1)"),
        behaviour(&run, "TeleporterEnd(2)")
    );
    assert!(up.is_some(), "onto the ledge: him {me}");
    assert!(
        flat(me, paint) < 8.0,
        "by the paint: {:.1} m",
        flat(me, paint)
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1100: each of the keys stretch's three ice traps walked into
/// from 4 m south, the stick held 120 steps: as `Ice_Trap.ai` asks, every
/// touch hurts 2 to 5 (`Global(578)`'s 2 plus up to 3) and throws him back,
/// at most once a second (its bump debounce), and he never stands in it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_ice_traps_hurt_and_throw_back() {
    println!("load at start: {}", load());
    let (mut run, mut stops) = on_the_plateau_with_the_arenas_key(None);
    let full = run.health().unwrap();
    for trap in [
        "Ice_Trap_Small(17)",
        "Ice_Trap_Small(18)",
        "Ice_Trap_Large(12)",
    ] {
        let t = run.at(trap);
        run.put(t + Vec3::new(0.0, 0.5, -4.0), 0.0);
        set_health(&mut run, full);
        for _ in 0..30 {
            still(&mut run, &mut stops, [false; 4]);
        }
        let (mut last, mut hurts, mut nearest) = (run.health().unwrap(), Vec::new(), f32::MAX);
        for k in 0..240u32 {
            run.bench.view = 0.0;
            run.bench.hold_view = true;
            let push = if k < 120 { 1.0 } else { 0.0 };
            step(&mut run, &mut stops, Stick::new(0.0, push), [false; 4]);
            nearest = nearest.min(flat(run.hero().pivot, t));
            let hp = run.health().unwrap();
            if hp < last {
                hurts.push((k, last - hp));
            }
            last = hp;
        }
        run.bench.hold_view = false;
        println!("{trap}: hurts (step, by) {hurts:?}, nearest {nearest:.2} m");
        assert!(hurts.len() >= 2, "{trap}: {hurts:?}");
        for (_, by) in &hurts {
            assert!((2.0..=5.0).contains(by), "{trap}: {hurts:?}");
        }
        for w in hurts.windows(2) {
            assert!(w[1].0 - w[0].0 >= 60, "{trap}: {hurts:?}");
        }
        assert!(nearest > 1.5, "{trap}: in it at {nearest}");
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1100, AS.1210: the two pushers (`Velocity_pusher.ai`) see a
/// hero in them and test his facing as their script does, its scratch the
/// difference of their facing and his (-180 against, -90 across). What their
/// write does to his walk is printed, the same walk on the same spot with
/// the pusher moved 60 m off beside it: the mover update, last in the frame,
/// sets his velocity to the one it keeps after the pusher's write (AS.1210
/// waits on the oracle), so the two match today. While his primary attack
/// holds him off the movers (`009_Eruptor.ai`'s `use alt move` 0 until it
/// ends, which `Movement - Update Add/Remove Movers` takes him off for), the
/// write stands: facing its way it carries him on along its facing, against
/// or across it doesn't, and with the pusher moved off nothing does.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_pushers_see_a_hero_facing_their_way() {
    println!("load at start: {}", load());
    let (mut run, mut stops) = on_the_plateau_with_the_arenas_key(None);
    for (pusher, facing) in [("Pusher", 316.0f32), ("Pusher(1)", 299.0)] {
        let p = run.at(pusher);
        let mut walked = Vec::new();
        for placed in [true, false] {
            let at = if placed {
                p
            } else {
                p + Vec3::new(0.0, 0.0, 60.0)
            };
            run.set_at(pusher, at, facing);
            for (f, want) in [
                (facing, 0.0f32),
                (facing + 180.0, -180.0),
                (facing + 90.0, -90.0),
            ] {
                let back = Vec3::new(-f.to_radians().sin(), 0.0, -f.to_radians().cos()) * 1.5;
                run.put(p + back + Vec3::new(0.0, 0.5, 0.0), f);
                for _ in 0..5 {
                    still(&mut run, &mut stops, [false; 4]);
                }
                let a0 = run.hero().pivot;
                for _ in 0..40 {
                    run.bench.view = f;
                    run.bench.hold_view = true;
                    step(&mut run, &mut stops, Stick::new(0.0, 0.5), [false; 4]);
                }
                let scratch = run.vm.local(run.placement(pusher), "math scratch");
                run.bench.hold_view = false;
                walked.push((placed, f, flat(a0, run.hero().pivot)));
                // His way reads 0 whether it saw him or not; against and
                // across it can only read so off him.
                if placed && want != 0.0 {
                    assert_eq!(
                        scratch,
                        Some(guac_script::Value::Float(want)),
                        "{pusher} facing {f}"
                    );
                }
            }
        }
        run.set_at(pusher, p, facing);
        println!("{pusher}: (in place, facing, metres in 40 steps at half stick) {walked:?}");
        // Off the movers for his attack: stood in it, the attack held 10
        // steps, how far along the pusher's facing he goes in 40.
        let mut attacked = Vec::new();
        for (placed, f) in [
            (true, facing),
            (true, facing + 180.0),
            (true, facing + 90.0),
            (false, facing),
        ] {
            let at = if placed {
                p
            } else {
                p + Vec3::new(0.0, 0.0, 60.0)
            };
            run.set_at(pusher, at, facing);
            run.put(p + Vec3::new(0.0, 0.5, 0.0), f);
            for _ in 0..5 {
                still(&mut run, &mut stops, [false; 4]);
            }
            let a0 = run.hero().pivot;
            for k in 0..40 {
                run.bench.view = f;
                run.bench.hold_view = true;
                step(
                    &mut run,
                    &mut stops,
                    Stick::new(0.0, 0.0),
                    [k < 10, false, false, false],
                );
            }
            run.bench.hold_view = false;
            let d = run.hero().pivot - a0;
            let along = d.x * facing.to_radians().sin() + d.z * facing.to_radians().cos();
            attacked.push((placed, f, along, flat(a0, run.hero().pivot)));
        }
        run.set_at(pusher, p, facing);
        println!("{pusher}: attacking (in place, facing, along its facing, metres) {attacked:?}");
        assert!(attacked[0].2 > 1.0, "{pusher} carries him: {attacked:?}");
        for a in &attacked[1..] {
            assert!(a.3 < 0.05, "{pusher}: {attacked:?}");
        }
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1820: 208's intro plays an axe wind-up (`AxeThrowWindUp`, a
/// one-shot) on its Heavy Biclops, scene objects, and waits on with nothing
/// played on them: each holds the wind-up's last frame
/// `hands::SCENE_HOLD_STEPS` steps at most (stand-in `scene-hold`), the
/// count the run notes each step going past it, and back at his idle after
/// (2.0's pose); held to the scene's next step it stood frozen 5.3 s.
#[test]
#[ignore = "reads the Giants dump"]
fn its_intros_heavy_biclops_hold_a_wind_up_only_a_moment() {
    println!("load at start: {}", load());
    let (mut run, _) = run_on_level(Mode::Play, LEVEL_208, setup());
    let mut most: HashMap<String, u32> = HashMap::new();
    for k in 0..2200u32 {
        run.bench.pads[0] = Pad {
            stick: Stick::new(0.0, 0.0),
            actions: [false; 4],
            connected: true,
        };
        if k == 2 {
            run.join().unwrap_or_else(|h| panic!("{h}"));
        }
        let stops = run.step_play().unwrap();
        assert!(stops.is_empty(), "{stops:?}");
        for (a, (_, n)) in &run.world.scene_held {
            let name = run.world.name(*a);
            if name.starts_with("Enemy_Biclops_Heavy") {
                let m = most.entry(name).or_default();
                *m = (*m).max(*n);
            }
        }
    }
    println!("held steps by name {most:?}");
    assert_eq!(most.len(), 2, "both wind-ups noted: {most:?}");
    assert!(
        most.values()
            .all(|n| *n > guacamole::hands::SCENE_HOLD_STEPS),
        "counted past the bound: {most:?}"
    );
    println!("load at end: {}", load());
}

/// The level's own placements running `script`, placed awake (activity
/// state 4) with a range a hero can wake them by, by name.
fn placed_running(run: &Run, script: &str) -> Vec<String> {
    let mut names: Vec<String> = run
        .files
        .placed
        .iter()
        .filter(|p| p.obj.unit == LEVEL)
        .filter(|p| p.activity_state == 4 && p.range > 0.0)
        .filter(|p| p.script.as_deref().is_some_and(|s| s.ends_with(script)))
        .map(|p| p.name.clone())
        .collect();
    names.sort();
    names
}

/// Whether a stick held 40 steps on one of eight headings moves him a metre
/// from where he stands: ground he can walk on from.
fn walks_from(run: &mut Run, stops: &mut Vec<String>) -> bool {
    let at = run.hero().pivot;
    for k in 0..8 {
        run.put(at, 0.0);
        for _ in 0..5 {
            still(run, stops, [false; 4]);
        }
        for _ in 0..40 {
            run.bench.view = k as f32 * 45.0;
            run.bench.hold_view = true;
            step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        }
        run.bench.hold_view = false;
        let moved = flat(at, run.hero().pivot);
        if moved > 1.0 && run.hero().footing.supported {
            run.put(at, 0.0);
            return true;
        }
    }
    run.put(at, 0.0);
    false
}

/// openspec AS.2466: every ice trap and jump pad 208 places awake, by its
/// script and not by name, met by a hero once the intro has handed the
/// level over (it parks them for its scene and gives each its range back
/// at its end). A trap walked into from 4 m off (2.5 m where only that has
/// floor), from the first of eight sides he stands on its own floor at: as
/// `Ice_Trap.ai` asks, its bump (its debounce timer set anew) hurts him 2
/// to 5 and knocks him back from it (one trap, `Ice_Trap_Small(8)` on a
/// lip over Setup_004's yard, has no such side, as-loud-meets); held into
/// `Ice_Trap_Large(1)`, he's hit again no sooner than its wait of a second
/// allows (as-loud-meets-review). A pad walked
/// over along its own facing, the stick held on as a kid rides one: he goes
/// up off it and lands supported on ground he can walk on from, away from
/// it where its angle is under 80 degrees. Unlisted, a trap was a box that
/// held him unhurt and a pad left him standing on it. Where each pad sends
/// him is printed for the box's note.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_every_ice_trap_hurts_and_every_jump_pad_throws() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_208(&mut stops);
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    assert!(intro_off(&run), "the intro over");
    let full = run.health().unwrap();
    let traps = placed_running(&run, "/Ice_Trap.ai");
    assert!(traps.len() >= 20, "{traps:?}");
    let mut unreachable = Vec::new();
    for trap in &traps {
        let t = run.at(trap);
        let (mut met, mut stood) = (Vec::new(), false);
        for side in 0..16 {
            // Eight sides from 4 m off, then from 2.5 m (a trap on a ledge's
            // lip has floor only close by).
            let f = (side % 8) as f32 * 45.0;
            let off = if side < 8 { 4.0 } else { 2.5 };
            let back = Vec3::new(-f.to_radians().sin(), 0.0, -f.to_radians().cos()) * off;
            run.put(t + back + Vec3::new(0.0, 0.5, 0.0), f);
            set_health(&mut run, full);
            for _ in 0..30 {
                still(&mut run, &mut stops, [false; 4]);
            }
            // A side off a ledge drops him away: not a side he meets it from.
            if flat(run.hero().pivot, t) > 5.0
                || !run.hero().footing.supported
                || (run.hero().pivot.y - t.y).abs() > 2.0
            {
                println!(
                    "{trap} side {side}: set down off it at {}",
                    run.hero().pivot
                );
                continue;
            }
            stood = true;
            let (mut last, mut hurt, mut nearest) = (run.health().unwrap(), None, f32::MAX);
            let mut after = 0.0f32;
            // The trap's own bump: its debounce timer set anew as it hurts.
            let id = run.placement(trap);
            let mut bump = run.vm.local(id, "bump debounce timer");
            for k in 0..160u32 {
                run.bench.view = f;
                run.bench.hold_view = true;
                let push = if hurt.is_none() { 1.0 } else { 0.0 };
                step(&mut run, &mut stops, Stick::new(0.0, push), [false; 4]);
                let d = flat(run.hero().pivot, t);
                nearest = nearest.min(d);
                let hp = run.health().unwrap();
                let bumped = run.vm.local(id, "bump debounce timer");
                if hurt.is_none() && bumped != bump && hp < last {
                    hurt = Some((k, last - hp, d));
                }
                if let Some((h, _, _)) = hurt
                    && k <= h + 30
                {
                    after = after.max(d);
                }
                (last, bump) = (hp, bumped);
            }
            run.bench.hold_view = false;
            if hurt.is_none() {
                println!(
                    "{trap} side {side}: unhurt, nearest {nearest:.2}, ends {}",
                    run.hero().pivot
                );
            }
            if let Some((k, by, at)) = hurt {
                met.push((side, k, by, at, after, nearest));
                // A wall at his back holds him: the next side shows the throw.
                if after > at + 0.3 {
                    break;
                }
            }
        }
        println!("{trap} at {t}: (side, step, hurt by, from, back to, nearest) {met:?}");
        if !stood {
            // No floor beside it at its own height on any side: printed, and
            // counted below, never passed over silently.
            unreachable.push(trap.clone());
            continue;
        }
        assert!(!met.is_empty(), "{trap} never hurt him");
        for (_, _, by, _, _, _) in &met {
            assert!((2.0..=5.0).contains(by), "{trap}: hurt by {by}");
        }
        assert!(
            met.iter().any(|m| m.4 > m.3 + 0.3),
            "{trap} knocked him back: {met:?}"
        );
    }
    println!("traps with no floor beside them at their height: {unreachable:?}");
    assert!(unreachable.len() <= 1, "{unreachable:?}");
    // The wait between hits (`time between bumps`, 1 s): a kid who holds
    // the stick into `Ice_Trap_Large(1)` from its south side for 4 s is hit
    // again and again, never twice inside 55 steps (as-loud-meets-review:
    // 4 hits 60-61 steps apart). Without the wait he was hit at every touch.
    let wait = "Ice_Trap_Large(1)";
    let (t, id) = (run.at(wait), run.placement(wait));
    run.put(t + Vec3::new(0.0, 0.5, -4.0), 0.0);
    set_health(&mut run, full);
    for _ in 0..30 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let (mut hits, mut bump, mut last) = (
        Vec::new(),
        run.vm.local(id, "bump debounce timer"),
        run.health().unwrap(),
    );
    for k in 0..240u32 {
        run.bench.view = 0.0;
        run.bench.hold_view = true;
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
        let (b, hp) = (
            run.vm.local(id, "bump debounce timer"),
            run.health().unwrap(),
        );
        if b != bump && hp < last {
            hits.push(k);
        }
        (bump, last) = (b, hp);
    }
    run.bench.hold_view = false;
    println!("{wait} held into 240 steps: hit at {hits:?}");
    assert!(
        hits.len() >= 3,
        "{wait} hit again while held into: {hits:?}"
    );
    assert!(
        hits.windows(2).all(|w| w[1] - w[0] >= 55),
        "{wait} hit twice inside its wait: {hits:?}"
    );
    let pads = placed_running(&run, "/PR_PvP_jumpPad.ai");
    for name in [
        "PvP_JumpPad_NORMAL(1)",
        "PvP_JumpPad_NORMAL(2)_dont tilt",
        "PvP_JumpPad_NORMAL(6)",
        "PvP_JumpPad_NORMAL(16)",
    ] {
        assert!(pads.iter().any(|p| p == name), "{name} in {pads:?}");
    }
    for pad in &pads {
        let (h, _) = run.placed(pad);
        let (at, f) = {
            let a = run.world.actor(h).unwrap();
            (a.position, a.angles.facing)
        };
        let fwd = Vec3::new(f.to_radians().sin(), 0.0, f.to_radians().cos());
        run.put(at - fwd * 2.5 + Vec3::new(0.0, 0.5, 0.0), f);
        set_health(&mut run, full);
        for _ in 0..10 {
            still(&mut run, &mut stops, [false; 4]);
        }
        let (mut thrown, mut top, mut landed) = (None, f32::MIN, None);
        for _ in 0..900u32 {
            let me = run.hero().pivot;
            top = top.max(me.y);
            if thrown.is_none() && me.y > at.y + 1.0 && !run.hero().footing.supported {
                thrown = Some(run.steps);
            }
            if let Some(t) = thrown
                && run.steps > t + 10
                && run.hero().footing.supported
            {
                landed = Some(me);
                break;
            }
            run.bench.view = f;
            run.bench.hold_view = true;
            // Onto it and on along its facing while it throws him, as a kid
            // rides one (`ride`): let go, the throw's run is lost in the air.
            let push = 1.0;
            step(&mut run, &mut stops, Stick::new(0.0, push), [false; 4]);
        }
        run.bench.hold_view = false;
        let walks = landed.is_some() && walks_from(&mut run, &mut stops);
        // What its script made of its id (or its own pitch and velocity).
        let id = run.placement(pad);
        let angle = run.vm.local(id, "jump_angle").and_then(|v| v.as_f32());
        let speed = run.vm.local(id, "jump_magnitude").and_then(|v| v.as_f32());
        println!(
            "{pad} at {at} facing {f:.0}, angle {angle:?} speed {speed:?}: thrown {thrown:?}, top {:.1} m over it, landed {landed:?} ({:.1} m off, {:.1} m up), walks on {walks}",
            top - at.y,
            landed.map_or(0.0, |l| flat(l, at)),
            landed.map_or(0.0, |l| l.y - at.y)
        );
        assert!(thrown.is_some(), "{pad} threw him");
        assert!(top > at.y + 3.0, "{pad} up: {}", top - at.y);
        let l = landed.unwrap_or_else(|| panic!("{pad}: never landed"));
        // A pad under 80 degrees throws him on along his facing; a steeper
        // one mostly up, back down by it unless he steers.
        if angle.unwrap_or(90.0) < 80.0 {
            assert!(flat(l, at) > 3.0, "{pad} off it: {l}");
        }
        assert!(walks, "{pad}: lands where he can walk on, {l}");
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Stealth Elf, the figure chotchki swapped in on the ship part's ledge
/// (openspec AS.3035, capture `2026-12-13T21-55-16.732Z-pad`).
const STEALTH_ELF: Character = Character {
    archive: "character/026_stealthelf.bld",
    load_file: "026_StealthElf",
    toy: 26,
};

/// The ship part's ledge's way down (openspec AS.3035): the brick wall
/// across the step at its south-west side, and a place on the ground below
/// the step (the bomber yard, y 8.4).
const LEDGE_WALL: &str = "Wall_Spawner_Template(8)";
const BELOW_THE_LEDGE: Vec3 = Vec3::new(-136.8, 8.3, -40.0);

/// What [`off_the_ledge`] saw: the step he was carried onto the ledge, the
/// step the wall laid its bricks and the step it was beaten, the step he
/// stood on the ground below, and how far a full stick moved him there on
/// each of eight headings.
#[derive(Debug, Default)]
struct OffTheLedge {
    up: Option<u32>,
    laid: Option<u32>,
    beaten: Option<u32>,
    down: Option<u32>,
    free: Vec<f32>,
    /// As the wall laid: its bricks standing, whether its box stands, and
    /// its hit points (openspec AS.3112).
    at_laid: Option<(usize, bool, Option<i32>)>,
}

/// The ledge wall's hit points as its script holds them.
fn wall_hp(run: &Run) -> Option<i32> {
    let id = run.placement(LEDGE_WALL);
    run.vm
        .local(id, "hit points")
        .and_then(|v| run.vm.value(v).as_i32())
}

/// The ledge wall's bricks standing and whether its box blocks: in the
/// seam, and solid to a hero (the flag its body's kind follows,
/// `props::actor_body`; a beaten wall's body stays in the seam with it off).
fn wall_whole(run: &Run) -> (usize, bool) {
    let (h, at) = run.placed(LEDGE_WALL);
    let blocks = run.bench.body(h).is_some()
        && run.world.actor(h).is_some_and(|a| {
            a.active
                && !a.removed
                && (a.solid.interacts_with_actors != 0 || a.solid.acts_as_actor_surface != 0)
        });
    (bricks(run, at).0, blocks)
}

/// openspec AS.3035: 208 joined as `character` (Eruptor if none), the intro
/// skipped, walked onto `TeleporterStart(1)` from 8 m east (or, with
/// `put_on`, set down on it, as AS.1214's test: on the bench a small figure
/// slides on the pad's rim 2.9 m out, AS.3036) and carried to
/// `TeleporterEnd(2)` on the ship part's ledge; with `spare`, that figure
/// swapped in where he stands; then the stick at the ledge's wall with the
/// attack every third of a second while it stands within 8 m, and on past
/// it down the step to the ground below. Each wait ends at its own bound.
fn off_the_ledge(
    character: Option<Character>,
    spare: Option<Character>,
    put_on: bool,
) -> OffTheLedge {
    let (mut run, mut stops, mut seen) = up_to_the_ledge(character, spare, put_on);
    let wall = run.at(LEDGE_WALL);
    let gone = [
        "wait a few seconds before shutting down",
        "reset",
        "removed",
    ];
    let (from, mut best, mut since) = (run.steps, f32::MAX, 0u32);
    while run.steps < from + 3600 && since < 600 {
        let w = behaviour(&run, LEDGE_WALL);
        if seen.laid.is_none() && w == "main loop" {
            seen.laid = Some(run.steps);
            let (n, boxed) = wall_whole(&run);
            seen.at_laid = Some((n, boxed, wall_hp(&run)));
        }
        if seen.beaten.is_none() && gone.contains(&w.as_str()) {
            seen.beaten = Some(run.steps);
        }
        let me = run.hero().pivot;
        if run.hero().footing.supported && me.y < 9.0 && flat(me, BELOW_THE_LEDGE) < 4.5 {
            seen.down = Some(run.steps);
            break;
        }
        // The stall bound: no nearer to the ground below in 600 steps.
        let d = flat(me, BELOW_THE_LEDGE) + (me.y - BELOW_THE_LEDGE.y).abs();
        if d < best - 0.05 {
            (best, since) = (d, 0);
        } else {
            since += 1;
        }
        let to = if me.y > 10.5 && seen.beaten.is_none() && flat(me, wall) > 1.5 {
            wall
        } else {
            BELOW_THE_LEDGE
        };
        run.bench.view = (to.x - me.x).atan2(to.z - me.z).to_degrees();
        run.bench.hold_view = true;
        let swing = w == "main loop" && flat(me, wall) < 8.0 && run.steps.is_multiple_of(20);
        step(
            &mut run,
            &mut stops,
            Stick::new(0.0, 1.0),
            [swing, false, false, false],
        );
    }
    println!(
        "wall laid {:?} beaten {:?}, down {:?}: him {}",
        seen.laid,
        seen.beaten,
        seen.down,
        run.hero().pivot
    );
    if seen.down.is_some() {
        let home = run.hero().pivot;
        for k in 0..8u8 {
            run.put(home, 0.0);
            for _ in 0..10 {
                still(&mut run, &mut stops, [false; 4]);
            }
            let at = run.hero().pivot;
            for _ in 0..120 {
                run.bench.view = f32::from(k) * 45.0;
                run.bench.hold_view = true;
                step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
            }
            seen.free.push(flat(at, run.hero().pivot));
        }
        run.bench.hold_view = false;
        println!("free on the ground, metres a heading: {:.1?}", seen.free);
    }
    assert!(stops.is_empty(), "{stops:#?}");
    seen
}

/// [`off_the_ledge`]'s first half: 208 joined as `character`, the intro
/// over, carried up to the ship part's ledge (and `spare` swapped in there).
fn up_to_the_ledge(
    character: Option<Character>,
    spare: Option<Character>,
    put_on: bool,
) -> (Run, Vec<String>, OffTheLedge) {
    let mut stops = Vec::new();
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_208,
        Setup {
            character,
            spare,
            ..setup()
        },
    );
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let mut seen = OffTheLedge::default();
    assert!(
        still_until(&mut run, &mut stops, 6000, &intro_off).is_some(),
        "the intro over"
    );
    let (start, end) = (run.at("TeleporterStart(1)"), run.at("TeleporterEnd(2)"));
    if put_on {
        run.put(start, 0.0);
    } else {
        run.put(start + Vec3::new(8.0, 0.5, 0.0), 270.0);
    }
    let on_ledge = |r: &Run| {
        let me = r.hero().pivot;
        flat(me, end) < 6.0 && (me.y - end.y).abs() < 4.0
    };
    for _ in 0..1500 {
        if on_ledge(&run) {
            seen.up = Some(run.steps);
            break;
        }
        let me = run.hero().pivot;
        if flat(me, start) > 1.0 {
            run.bench.view = (start.x - me.x).atan2(start.z - me.z).to_degrees();
            run.bench.hold_view = true;
            step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
        } else {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    run.bench.hold_view = false;
    let Some(up) = seen.up else {
        panic!("not carried up: him {}", run.hero().pivot)
    };
    println!("carried up at step {up}: him {}", run.hero().pivot);
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    if spare.is_some() {
        run.swap_to().unwrap_or_else(|h| panic!("{h}"));
        for _ in 0..60 {
            still(&mut run, &mut stops, [false; 4]);
        }
        println!("swapped in at {}", run.hero().pivot);
    }
    (run, stops, seen)
}

/// [`off_the_ledge`]'s claims: the wall laid and beaten, him on the ground
/// below the step within 200 steps of its beating, and the stick moving him at least 3 m there on three
/// headings or more.
fn assert_off_the_ledge(seen: &OffTheLedge) {
    assert!(seen.laid.is_some(), "the ledge's wall laid: {seen:?}");
    assert!(seen.beaten.is_some(), "the ledge's wall beaten: {seen:?}");
    assert!(seen.down.is_some(), "down on the ground below: {seen:?}");
    // Through the gap as it's beaten: its box off then (57-81 steps on),
    // not once the wall takes itself off 6 s later (413 steps, the box
    // left on).
    assert!(
        seen.down.unwrap() < seen.beaten.unwrap() + 200,
        "through as it's beaten: {seen:?}"
    );
    let free = seen.free.iter().filter(|m| **m >= 3.0).count();
    assert!(free >= 3, "free to walk on the ground: {seen:?}");
}

/// openspec AS.3112: the ledge wall struck in one run, beaten (`half`
/// false) or hit until its hit points drop and left standing (`half`), then
/// his defeat (his health set to 0) and Restart chapter: a new run of the
/// level with the session's words carried (the wall's script keeps no saved
/// flag, so the part alone lays it). The new run's wall must lay as the
/// first run's did, its bricks and its box both standing at its full hit
/// points, and he must get down past it as [`assert_off_the_ledge`] asks.
fn ledge_wall_after_a_restart(half: bool) {
    println!("load at start: {}", load());
    SAVES.set(Some(guacamole::story_save::Session::new(Some(
        "01HOSTPROFILE".into(),
    ))));
    let (mut run, mut stops, _) = up_to_the_ledge(None, None, true);
    let wall = run.at(LEDGE_WALL);
    let gone = [
        "wait a few seconds before shutting down",
        "reset",
        "removed",
    ];
    let (mut laid, mut struck) = (None, None);
    let start = run.steps;
    while run.steps < start + 3000 {
        let w = behaviour(&run, LEDGE_WALL);
        if laid.is_none() && w == "main loop" {
            let (n, boxed) = wall_whole(&run);
            laid = Some((n, boxed, wall_hp(&run)));
        }
        let hp = wall_hp(&run);
        let full = laid.and_then(|l| l.2);
        if half && w == "main loop" && hp.is_some() && full.is_some() && hp < full {
            struck = Some((run.steps, w.clone(), hp, wall_whole(&run)));
            break;
        }
        if !half && gone.contains(&w.as_str()) {
            struck = Some((run.steps, w.clone(), hp, wall_whole(&run)));
            break;
        }
        let me = run.hero().pivot;
        run.bench.view = (wall.x - me.x).atan2(wall.z - me.z).to_degrees();
        run.bench.hold_view = true;
        let push = if flat(me, wall) > 1.5 { 1.0 } else { 0.0 };
        let swing = w == "main loop" && run.steps.is_multiple_of(20);
        step(
            &mut run,
            &mut stops,
            Stick::new(0.0, push),
            [swing, false, false, false],
        );
    }
    run.bench.hold_view = false;
    println!("first run: laid {laid:?}, struck {struck:?}");
    if !half {
        // Beaten: its box off within the 200 steps he walks through in.
        for _ in 0..200 {
            if !wall_whole(&run).1 {
                break;
            }
            still(&mut run, &mut stops, [false; 4]);
        }
        assert!(
            !wall_whole(&run).1,
            "a beaten wall's box off: {:?}",
            wall_whole(&run)
        );
    }
    let laid = laid.expect("the ledge's wall laid in the first run");
    let struck = struck.expect("the wall struck as asked");
    if half {
        assert!(
            struck.2.is_some_and(|hp| hp > 0),
            "still standing: {struck:?}"
        );
    }
    // His defeat where he stands.
    set_health(&mut run, 0.0);
    for _ in 0..240 {
        still(&mut run, &mut stops, [false; 4]);
    }
    println!(
        "defeated: health {:?}, the wall {} hp {:?} {:?}",
        run.health(),
        behaviour(&run, LEDGE_WALL),
        wall_hp(&run),
        wall_whole(&run)
    );
    assert!(stops.is_empty(), "{stops:#?}");
    drop(run);
    // Restart chapter: the level again, the session's words carried.
    let seen = off_the_ledge(None, None, true);
    let carried = SAVES.with_borrow(|s| s.as_ref().map(|s| s.report.start.clone()));
    println!("restarted ({carried:?}): {seen:?}");
    let again = seen.at_laid.expect("the wall laid again");
    assert_eq!(again, laid, "laid whole again, as the first run laid it");
    assert!(again.1, "its box stands with its bricks: {again:?}");
    assert_off_the_ledge(&seen);
    println!("load at end: {}", load());
}

/// [`ledge_wall_after_a_restart`] with the wall beaten in the first run.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_ledge_wall_beaten_is_whole_after_a_restart() {
    ledge_wall_after_a_restart(false);
}

/// [`ledge_wall_after_a_restart`] with the wall hit and left standing.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_ledge_wall_half_beaten_is_whole_after_a_restart() {
    ledge_wall_after_a_restart(true);
}

/// openspec AS.3035: a small figure (Eruptor, set down on the start) rides
/// up to the ship part's ledge and gets back down by its brick wall and the
/// step past it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_ship_part_ledge_down_as_a_small_figure() {
    println!("load at start: {}", load());
    assert_off_the_ledge(&off_the_ledge(None, None, true));
    println!("load at end: {}", load());
}

/// openspec AS.3035: a Giant (Ninjini, as chotchki played) rides up to the
/// ship part's ledge and gets back down the same way.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_ship_part_ledge_down_as_a_giant() {
    println!("load at start: {}", load());
    assert_off_the_ledge(&off_the_ledge(Some(NINJINI), None, false));
    println!("load at end: {}", load());
}

/// openspec AS.3035: Ninjini rides up and Stealth Elf is swapped in on the
/// ledge where he stands (a figure that never rode the pad); she gets down
/// the same way.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_ship_part_ledge_down_as_a_figure_swapped_in_there() {
    println!("load at start: {}", load());
    assert_off_the_ledge(&off_the_ledge(Some(NINJINI), Some(STEALTH_ELF), false));
    println!("load at end: {}", load());
}

/// Where chotchki stood over the statue's yard (capture `2026-12-13T21-52-38`).
const HIS_TERRACE: Vec3 = Vec3::new(-96.2, 5.2, -36.4);
/// The Titan boulder in the terrace balustrade's one gap down to the yard.
const GAP_BOULDER: &str = "Titan_CarriableObject_Boulder_v1_(3)";
/// The yard below the gap, by pad (1).
const BELOW_THE_GAP: Vec3 = Vec3::new(-93.6, -2.85, -27.5);
const STATUE: &str = "A_Titan_Pushable_Statue_Template(1)";
const YARD_CHEST: &str = "Chest(1)";
const PAD_1: &str = "PvP_JumpPad_NORMAL(1)";
const CHEST_AT_THE_APEX: &str =
    "chest bouncing at apex waiting for player to open me or go out of range";
const CHEST_PAYING: &str = "shoot treasure at player";

/// What [`to_the_yard_chest`] saw, each script's behaviours as they changed.
#[derive(Debug, Default)]
struct YardChest {
    boulder: Vec<(u32, String)>,
    /// Where he first stood in the yard below the gap.
    down: Option<Vec3>,
    statue: Vec<(u32, String)>,
    /// The statue's bottom piece once it had fallen.
    fallen: Option<Vec3>,
    /// Where he stood by the chest.
    by_chest: Option<Vec3>,
    chest: Vec<(u32, String)>,
    /// Where pad (1), steered home, set him down.
    back: Option<Vec3>,
    /// Never down: whether he left the terrace south past brick wall (7).
    left: bool,
    stops: Vec<String>,
}

fn logged(run: &Run, name: &str, log: &mut Vec<(u32, String)>) -> String {
    let b = behaviour(run, name);
    if log.last().map(|(_, l)| l) != Some(&b) {
        log.push((run.steps, b.clone()));
    }
    b
}

/// The full stick at `to` until within a metre of it, `cap` steps, or 4 s
/// without getting nearer: whether he got there.
fn walked_to(run: &mut Run, stops: &mut Vec<String>, to: Vec3, cap: u32) -> bool {
    let (mut best, mut since) = (f32::MAX, 0);
    for _ in 0..cap {
        let me = run.hero().pivot;
        let d = flat(me, to);
        if d < 1.0 {
            run.bench.hold_view = false;
            return true;
        }
        if d < best - 0.05 {
            (best, since) = (d, 0);
        } else {
            since += 1;
            if since > 240 {
                break;
            }
        }
        run.bench.view = (to.x - me.x).atan2(to.z - me.z).to_degrees();
        run.bench.hold_view = true;
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    run.bench.hold_view = false;
    false
}

/// openspec AS.3039: from where chotchki stood, `character` as a kid plays
/// the yard's chest: at the gap's boulder △ tapped for its prompt, then
/// mashed through the lift and the throw; through the gap and down; at the
/// statue's front △ tapped and mashed through its push; at the chest △
/// mashed till it pays; pad (1) ridden steered home.
fn to_the_yard_chest(character: Option<Character>) -> YardChest {
    let mut seen = YardChest::default();
    let mut stops = Vec::new();
    let mut run = joined_208_as(character, &mut stops);
    assert!(
        still_until(&mut run, &mut stops, 6000, &intro_off).is_some(),
        "the intro over"
    );
    run.put(HIS_TERRACE + Vec3::new(0.0, 0.5, 0.0), 45.0);
    for _ in 0..30 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let boulder = run.at(GAP_BOULDER);
    // To the boulder, △ tapped once a second, then mashed.
    for k in 0..1800u32 {
        let me = run.hero().pivot;
        run.bench.view = (boulder.x - me.x).atan2(boulder.z - me.z).to_degrees();
        run.bench.hold_view = true;
        let push = if flat(me, boulder) > 3.0 { 1.0 } else { 0.0 };
        let b = logged(&run, GAP_BOULDER, &mut seen.boulder);
        let press = if b == "wait for button press" {
            k % 30 == 0
        } else {
            k % 8 < 4
        };
        step(
            &mut run,
            &mut stops,
            Stick::new(0.0, push),
            [false, false, false, press],
        );
        if ["removed", "allow vfx time to finish"].contains(&b.as_str()) {
            break;
        }
    }
    run.bench.hold_view = false;
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
        logged(&run, GAP_BOULDER, &mut seen.boulder);
    }
    walked_to(&mut run, &mut stops, BELOW_THE_GAP, 600);
    let low = |r: &Run| r.hero().pivot.y < 0.0 && r.hero().footing.supported;
    if still_until(&mut run, &mut stops, 120, &low).is_some() {
        seen.down = Some(run.hero().pivot);
    }
    // To the statue's front (its yaw 170: 6.7 m out along it).
    let statue = run.at(STATUE);
    let front = statue + Vec3::new(1.2, 0.0, -6.6);
    walked_to(&mut run, &mut stops, front, 900);
    for k in 0..2400u32 {
        let b = logged(&run, STATUE, &mut seen.statue);
        if b == "relase" {
            break;
        }
        let press = if b == "wait for prompt" {
            k % 30 == 0
        } else {
            k % 8 < 4
        };
        if cutscene_name(&run).is_none() && b == "wait for prompt" && k > 600 {
            break;
        }
        step(
            &mut run,
            &mut stops,
            Stick::new(0.0, 0.0),
            [false, false, false, press],
        );
    }
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
        logged(&run, STATUE, &mut seen.statue);
    }
    seen.fallen = run
        .world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h) == "Statue_Art")
        .find_map(|h| {
            run.world
                .actor(h)
                .filter(|a| !a.removed)
                .map(|a| a.position)
        });
    // To the chest, then △ mashed till it pays.
    let chest = run.at(YARD_CHEST);
    let to_chest = walked_to(
        &mut run,
        &mut stops,
        chest + Vec3::new(0.0, 0.0, -4.5),
        1500,
    );
    if to_chest {
        seen.by_chest = Some(run.hero().pivot);
        for k in 0..900u32 {
            let b = logged(&run, YARD_CHEST, &mut seen.chest);
            if b == CHEST_PAYING {
                break;
            }
            let mash = b == CHEST_AT_THE_APEX && k % 8 < 2;
            step(
                &mut run,
                &mut stops,
                Stick::new(0.0, 0.0),
                [false, false, false, mash],
            );
        }
        for _ in 0..120 {
            still(&mut run, &mut stops, [false; 4]);
            logged(&run, YARD_CHEST, &mut seen.chest);
        }
    }
    // Back by pad (1), steered home over the balustrade once thrown.
    let north_of_pad = run.at(PAD_1) + Vec3::new(0.0, 0.0, 4.0);
    let near_pad = move |r: &Run| flat(r.hero().pivot, north_of_pad) < 1.5;
    if fight_to(
        &mut run,
        &mut stops,
        &[],
        &[],
        north_of_pad,
        2400,
        &near_pad,
    )
    .ended
    {
        seen.back = ride(&mut run, &mut stops, PAD_1, HIS_TERRACE);
    }
    if seen.down.is_none() {
        // Held on the terrace: whether he leaves it the way it's entered,
        // south through brick wall (7)'s place (beaten here, as kids beat it
        // on the way in, [`west_to_setup_003`]).
        let wall = "Wall_Spawner_Template(7)";
        let south = Vec3::new(-95.0, 5.0, -57.0);
        let past = move |r: &Run| flat(r.hero().pivot, south) < 2.0;
        seen.left = fight_to(&mut run, &mut stops, &[wall], &[wall], south, 6000, &past).ended;
    }
    seen.stops = stops;
    seen
}

/// openspec AS.3039: Ninjini, as chotchki played, from where he stood: she
/// lifts and throws the gap's boulder, drops to the yard, pushes the statue
/// over, opens the chest and rides pad (1) back up onto the terrace.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_yard_chest_as_a_giant() {
    println!("load at start: {}", load());
    SAVES.set(Some(guacamole::story_save::Session::new(Some(
        "01HOSTPROFILE".into(),
    ))));
    let seen = to_the_yard_chest(Some(NINJINI));
    println!("{seen:?}");
    assert!(seen.stops.is_empty(), "{:?}", seen.stops);
    let had = |log: &[(u32, String)], b: &str| log.iter().any(|(_, l)| l == b);
    assert!(
        had(&seen.boulder, "carrying") && had(&seen.boulder, "object thrown"),
        "the boulder lifted and thrown: {:?}",
        seen.boulder
    );
    assert!(
        seen.down.is_some_and(|d| d.y < 0.0),
        "down through the gap: {:?}",
        seen.down
    );
    assert!(
        had(&seen.statue, "fall") && had(&seen.statue, "relase"),
        "the statue pushed over: {:?}",
        seen.statue
    );
    // Fallen, its bottom piece holds where the clip left it, 3 m nearer
    // the chest and 3.6 m down, not back on its feet.
    let statue_at = Vec3::new(-96.8, -2.9, -15.8);
    assert!(
        seen.fallen
            .is_some_and(|f| f.y < statue_at.y - 2.0 && f.z > statue_at.z + 2.0),
        "{:?}",
        seen.fallen
    );
    assert!(seen.by_chest.is_some(), "he got to the chest");
    assert!(
        had(&seen.chest, CHEST_PAYING),
        "the chest opened: {:?}",
        seen.chest
    );
    assert!(
        seen.back
            .is_some_and(|b| flat(b, HIS_TERRACE) < 5.0 && (b.y - HIS_TERRACE.y).abs() < 1.0),
        "pad (1) back onto the terrace: {:?}",
        seen.back
    );
    println!("load at end: {}", load());
}

/// openspec AS.3039: Eruptor, a small figure, from where chotchki stood:
/// the gap's boulder gives him no prompt and stays put, so he can't get
/// down to the yard; he leaves the terrace south through brick wall (7).
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_yard_chest_as_a_small_figure() {
    println!("load at start: {}", load());
    SAVES.set(Some(guacamole::story_save::Session::new(Some(
        "01HOSTPROFILE".into(),
    ))));
    let seen = to_the_yard_chest(None);
    println!("{seen:?}");
    assert!(seen.stops.is_empty(), "{:?}", seen.stops);
    assert!(
        seen.boulder
            .iter()
            .all(|(_, b)| b == "wait for button press"),
        "{:?}",
        seen.boulder
    );
    assert_eq!(seen.down, None, "held on the terrace");
    assert!(
        seen.statue
            .iter()
            .all(|(_, b)| b == "wait for prompt" || b == "asleep"),
        "{:?}",
        seen.statue
    );
    assert!(
        seen.chest.iter().all(|(_, b)| b != CHEST_PAYING),
        "{:?}",
        seen.chest
    );
    assert!(seen.left, "he leaves the terrace south past wall (7)");
    println!("load at end: {}", load());
}

/// openspec AS.3040: the AI's follower (`NPC_AI`) is drawn by the TV's rule
/// while its scene talks through it, and still after the scene sets it on
/// to follow: out of the plaza and through the reveal's five Chompies as
/// [`level_208s_way_by_the_stick_to_the_second_beam`] goes, then to the AI.
/// Unlisted it ran no script, so the TV gave it no draw record.
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_ai_is_drawn_while_it_talks() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_208(&mut stops);
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    let out = walk_out(&mut run, &mut stops, 6000);
    assert!(out.reached.is_some(), "at Setup_002's place: {out:?}");
    let chompies = fight_to(
        &mut run,
        &mut stops,
        &CHOMPIES,
        &[],
        SETUP_002,
        6000,
        &|run: &Run| CHOMPIES.iter().all(|n| removed(run, n)),
    );
    assert!(chompies.ended, "the five beaten");
    let models: Vec<String> = skinned_models_of(LEVEL_208)
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    let npc = run.placed("NPC_AI").0;
    let drawn = |run: &Run| {
        let inert = run.vm.inert();
        guacamole::creature_models::wanted(
            &run.world,
            |h| run.vm.placement_of(h).is_some() && !inert.contains(&h),
            |p| models.iter().any(|m| m == p),
        )
        .iter()
        .any(|(h, path)| *h == npc && models.contains(path))
    };
    let ai = run.at(AI);
    let talking = fight_to(&mut run, &mut stops, &[], &[AI], ai, 3000, &|run: &Run| {
        cutscene_name(run).is_some() && drawn(run)
    });
    println!(
        "drawn in its scene {} at step {}, scenes {:?}",
        talking.ended, run.steps, talking.scenes
    );
    assert!(talking.ended, "drawn while it talks: {:?}", talking.log);
    let after = fight_to(&mut run, &mut stops, &[], &[AI], ai, 3000, &|run: &Run| {
        gone_actor(run, AI_BLOCKER) && cutscene_name(run).is_none()
    });
    assert!(after.ended, "the scene over: {:?}", after.log);
    assert!(drawn(&run), "drawn after its scene");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}
