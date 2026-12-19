//! Level 205 (openspec AS.282, AS.283, AS.286), headless with guacamole's host on the TV's
//! listing for the level: Eruptor joined at its start, its intro played to
//! its end or skipped as a player skips it, then the stick his. Ignored by
//! default; they read `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_level_205 -- --ignored --nocapture`
//!
//! No recording of 205 exists: every step is the level's own scripts.

use std::collections::HashMap;

use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::Mode;
use guacamole::script_engine::Pad;

mod common;
#[path = "drive_lists/level_205.rs"]
mod drive_lists;

use common::*;

const LEVEL_205: &str = "level_205_piratecards";

/// Where the intro sets the first player down: its cast's places' third
/// waypoint (`205_Intro_Player_Pos_WP`).
const HAND_OVER: Vec3 = Vec3::new(146.82, 14.60, 251.97);

/// The TV's run: its interface, props and sounds, and what hangs on a
/// skinned model posed by its clips as the TV poses what it draws
/// (openspec AS.371: the galleon on the chain pull's chain).
fn setup() -> Setup {
    Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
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
    note_card(run);
    note_beds(run);
    EVERY.with_borrow_mut(|look| {
        if let Some(look) = look.as_mut() {
            look(run);
        }
    });
}

/// A probe's look at the run after a step ([`LOOK`]).
type Look = Box<dyn FnMut(&Run)>;

thread_local! {
    /// A test's look at the run after every step ([`step`]), if one's set.
    static EVERY: std::cell::RefCell<Option<Look>> = std::cell::RefCell::new(None);
    /// A probe's look at the run after each step of [`fangs_games_backed`]'s
    /// loop (openspec AS.1323's reads), if one's set.
    static LOOK: std::cell::RefCell<Option<Look>> = std::cell::RefCell::new(None);
    /// The music and ambience plays (`mu_*`, `am_*`) this test's run has
    /// started, each as it was first seen: the step, its name and the sound
    /// clock it started on ([`note_beds`]).
    static BEDS: std::cell::RefCell<Vec<(u32, String, u64)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Each music or ambience play started since the last step onto [`BEDS`].
fn note_beds(run: &Run) {
    BEDS.with_borrow_mut(|beds| {
        for p in run.world.plays() {
            let Some(name) = p
                .name
                .as_deref()
                .filter(|n| n.starts_with("mu_") || n.starts_with("am_"))
            else {
                continue;
            };
            if !beds.iter().any(|(_, n, at)| n == name && *at == p.started) {
                beds.push((run.steps, name.to_owned(), p.started));
            }
        }
    });
}

/// An enemy intro's card as it stood: its first and last step, its
/// string's object by name and the scene it stood in.
type Card = (u32, u32, Option<String>, Option<String>);

thread_local! {
    /// The cards this test's run has put up, in order ([`note_card`]).
    static CARDS: std::cell::RefCell<Vec<Card>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The enemy card up this step, if any, onto [`CARDS`]: a step with the
/// same card up as the last extends it.
fn note_card(run: &Run) {
    let up = guacamole::announcements::enemy_card(&run.vm, &run.world);
    let Some(string) = up.and_then(|c| match c.string {
        guac_script::Value::Object(o) => run.vm.program().name_of(o).map(str::to_owned),
        _ => None,
    }) else {
        return;
    };
    CARDS.with_borrow_mut(|cards| match cards.last_mut() {
        Some(c) if c.2.as_deref() == Some(&string) && c.1 + 1 == run.steps => c.1 = run.steps,
        _ => cards.push((run.steps, run.steps, Some(string), cutscene_name(run))),
    });
}

fn still(run: &mut Run, stops: &mut Vec<String>, actions: [bool; 4]) {
    step(run, stops, Stick::new(0.0, 0.0), actions);
}

/// The run joined at its start, its intro held until the join lets it go.
fn joined_205(stops: &mut Vec<String>) -> Run {
    joined_205_with(stops, setup())
}

/// [`joined_205`] on `setup`.
fn joined_205_with(stops: &mut Vec<String>, setup: Setup) -> Run {
    let (mut run, _) = run_on_level(Mode::Play, LEVEL_205, setup);
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    run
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

/// openspec AS.282: 205's intro played to its end: its eleven scenes in
/// order, the landing pod, Flynn, Cali and the mechanic among their actors,
/// him hung on the pod in its first scenes, then set down where it hands
/// him over, its own Flynn, Cali and mechanic taken off. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_intro_plays_to_its_end_and_hands_him_over() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_205(&mut stops);
    let (mut scenes, mut cast, mut hung) = (Vec::new(), Vec::new(), 0);
    let mut ended = None;
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        hung += u32::from(run.hero().hung);
        if let Some((i, n)) = scene_of(&run)
            && scenes.last() != Some(&i)
        {
            assert_eq!(n, 11, "its eleven scenes");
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
    assert_eq!(scenes, (0..11).collect::<Vec<_>>());
    assert!(ended.is_some(), "it ends");
    for who in ["205_Landing_Pod", "Flynn_NPC", "Cali_NPC", "Mechanic_Clone"] {
        assert!(cast.iter().any(|a| a == who), "{who} in its scenes");
    }
    assert!(hung > 300, "{hung}");
    assert!(!run.hero().hung);
    assert!(
        at.distance(HAND_OVER) < 1.5,
        "where it hands him over: {at}"
    );
    for who in ["Flynn_NPC", "Cali_NPC", "Mechanic_Clone"] {
        let theirs: Vec<_> = run
            .world
            .clones()
            .into_iter()
            .filter(|h| run.world.name(*h) == who)
            .collect();
        assert!(!theirs.is_empty(), "{who} cloned by the intro");
        assert!(
            theirs
                .iter()
                .all(|h| run.world.actor(*h).is_none_or(|a| a.removed)),
            "{who} off"
        );
    }
    walks_on(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.282: 205's start read off its intro's hand-over, the intro
/// held for the hero and skipped by △: him set down there to the
/// centimetre, the HUD back, walking on the stick. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_intro_skipped_hands_him_over_and_he_walks() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_205(&mut stops);
    let start = run.hero().pivot;
    println!("his start {start}");
    assert!(
        start.distance(HAND_OVER) < 0.5,
        "where it hands him over: {start}"
    );
    let mut played = false;
    for k in 0..3000u32 {
        still(
            &mut run,
            &mut stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
        played |= cutscene_name(&run).as_deref() == Some("205 intro igc");
        if k > 200 && played && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    assert!(played, "its intro ran");
    let at = run.hero().pivot;
    assert!(at.distance(HAND_OVER) < 0.1, "set down at its place: {at}");
    walks_on(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AV.15: a stay's walked actors hold while its clones pile up.
/// Three minutes by the start (a minute is a lap at a full stick turning,
/// a stand swinging and a lap the other way, 1,200 steps each), the
/// actors a step walks counted each minute: what a remove took off leaves
/// the step's walks. On the base every clone made stayed walked (700 a
/// minute here) and the step slowed with them, 6.1 to 10.3 ms over 30
/// minutes. `GUAC_STAY_MINUTES` runs it longer.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_long_stay_walks_no_clone_it_took_off() {
    println!("load at start: {}", load());
    let minutes: u32 = std::env::var("GUAC_STAY_MINUTES")
        .ok()
        .and_then(|m| m.parse().ok())
        .unwrap_or(3);
    let mut stops = Vec::new();
    let mut run = joined_205(&mut stops);
    let mut view = 0.0f32;
    let mut counts = Vec::new();
    for minute in 0..minutes {
        let began = std::time::Instant::now();
        for k in 0..3600u32 {
            let (stick, actions) = match k / 1200 {
                0 => {
                    view += 1.0;
                    (
                        Stick::new(0.0, 1.0),
                        [k % 20 == 0, false, false, k % 20 == 10],
                    )
                }
                1 => (
                    Stick::new(0.0, 0.0),
                    [k % 15 == 0, k % 40 == 0, false, k % 20 == 10],
                ),
                _ => {
                    view -= 1.5;
                    (
                        Stick::new(0.0, 1.0),
                        [false, k % 30 == 0, false, k % 20 == 10],
                    )
                }
            };
            run.bench.view = view;
            run.bench.hold_view = true;
            step(&mut run, &mut stops, stick, actions);
        }
        let (walked, all) = run.world.actor_counts();
        let clones = run.world.clones().len();
        println!(
            "minute {minute}: walked {walked}, actors {all}, clones made {clones}, \
             step {:.2} ms",
            began.elapsed().as_secs_f64() * 1e3 / 3600.0
        );
        counts.push((walked, clones));
    }
    // What the stay made and took off, by template: the clones a kid sees
    // come and go.
    let mut made: HashMap<String, (usize, usize)> = HashMap::new();
    for c in run.world.clones() {
        let name = run.world.name(c);
        let e = made.entry(name).or_default();
        e.0 += 1;
        e.1 += usize::from(run.world.removed(c));
    }
    let mut made: Vec<(String, (usize, usize))> = made.into_iter().collect();
    made.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(&b.0)));
    println!(
        "made (taken off) by template: {:?}",
        &made[..made.len().min(12)]
    );
    let (first, last) = (counts[0], counts[counts.len() - 1]);
    assert!(
        last.1 >= first.1 + 300 * (minutes as usize - 1),
        "the stay makes and takes off clones as it did: {counts:?}"
    );
    assert!(
        last.0 <= first.0 + 40,
        "what a remove took off leaves the walks: {counts:?}"
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The stick held along `way` (the view turned to the first cell 1.5 m off past
/// the nearest of the next six); while a cutscene holds him the stick is let go
/// and the steps run uncounted, each cutscene's name and first step pushed
/// on `scenes`. Whether he came within 0.7 m of its last cell (across the
/// ground) before `cap` steps.
fn walk(
    run: &mut Run,
    stops: &mut Vec<String>,
    scenes: &mut Vec<(u32, String)>,
    way: &[Vec3],
    cap: u32,
) -> bool {
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let (mut next, mut walked, mut held) = (0, 0, 0);
    while walked < cap && held < 3000 {
        if let Some(cs) = cutscene_name(run) {
            if scenes.last().is_none_or(|(_, n)| *n != cs) {
                scenes.push((run.steps, cs));
            }
            held += 1;
            still(run, stops, [false; 4]);
            continue;
        }
        if guacamole::anchors::scene_holds(&run.vm) {
            held += 1;
            still(run, stops, [false; 4]);
            continue;
        }
        let at = run.hero().pivot;
        if flat(at, *way.last().unwrap()) < 0.7 {
            return true;
        }
        next = (next..(next + 6).min(way.len()))
            .min_by(|a, b| flat(at, way[*a]).total_cmp(&flat(at, way[*b])))
            .unwrap();
        let aim = way[next..]
            .iter()
            .find(|c| flat(at, **c) > 1.5)
            .unwrap_or(way.last().unwrap());
        run.bench.view = (aim.x - at.x).atan2(aim.z - at.z).to_degrees();
        run.bench.hold_view = true;
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        walked += 1;
    }
    false
}

/// An actor's facing now, degrees.
fn facing(run: &Run, name: &str) -> f32 {
    run.world.actor(run.placed(name).0).unwrap().angles.facing
}

/// openspec AS.283: off 205's island on its own scripts. Handed over (the
/// intro skipped by △), he walks off the Giant Pirate Head's stage over
/// the crane's boat, lying east, to the far pier; at the pier's south end
/// the hint pans to the wheel; on the crane's deck △ turns it, the crane
/// and its mast swinging to facing 180, the boat now lying from the pier's
/// end to the yard; and he walks over it to Setup_001's controller. Before
/// the turn no walk reaches the yard. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_way_off_its_island_turns_the_crane() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_205(&mut stops);
    let scenes = over_the_crane(&mut run, &mut stops);
    // The yard's own Cyclops' intro may start as he comes in (openspec
    // AS.284): nothing else on the way.
    assert!(
        scenes[1..].iter().all(|(_, n)| n == CYCLOPS_INTRO),
        "no other cutscene on the way: {scenes:?}"
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The yard's first enemy intro, the Cyclops Near's, as its controller
/// names the scene.
const CYCLOPS_INTRO: &str = "ICG_Cyclops_Near";

/// AS.283's way from the hand-over to Setup_001's controller, asserted as
/// it goes; each cutscene on the way and its first step.
fn over_the_crane(run: &mut Run, stops: &mut Vec<String>) -> Vec<(u32, String)> {
    for k in 0..400u32 {
        still(run, stops, [false, false, false, k > 120 && k % 20 == 10]);
    }
    for _ in 0..120 {
        still(run, stops, [false; 4]);
    }
    let start = run.hero().pivot;
    assert!(start.distance(HAND_OVER) < 0.5, "handed over: {start}");
    let (_, controller) = run.placed("Setup_001_Controller");
    let (_, yard_first) = way_to(run, start, controller);
    println!("before the turn the yard is {yard_first:.1} m off any walk");
    assert!(yard_first > 10.0, "{yard_first}");
    assert_eq!(facing(run, "Crane(1)"), 90.0, "the boat lies east");

    // Over the boat, past the crane's deck and down the pier to its south
    // end, where the hint (its own place, within its 20 ft range) pans to the
    // wheel: the pier stops short of the yard.
    let mut scenes = Vec::new();
    let (_, hint) = run.placed("Hint_Pan_Show_Wheel");
    let (way, off) = way_to(run, start, hint);
    println!(
        "to the pier's end {hint}: {} cells, {off:.1} m off",
        way.len()
    );
    if std::env::var_os("P_WAY").is_some() {
        for c in &way {
            println!("  cell {c}");
        }
    }
    assert!(off < 3.0, "{off}");
    assert!(
        way.iter().any(|c| c.x < 118.0 && c.x > 107.0),
        "over the boat"
    );
    let reached = walk(run, stops, &mut scenes, &way, 3000);
    for _ in 0..240 {
        if cutscene_name(run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
        still(run, stops, [false; 4]);
    }
    println!(
        "at the pier's end {reached} at {}: scenes {scenes:?}",
        run.hero().pivot
    );
    assert!(reached, "at the pier's end: {}", run.hero().pivot);
    // The hint's own pan and nothing else: any cutscene alone would let
    // another placement's stand in for it.
    assert!(
        scenes.len() == 1 && scenes[0].1.contains("Pan"),
        "the hint panned to the wheel: {scenes:?}"
    );

    // Up to the wheel and △ until the crane turns.
    let (_, crank) = run.placed("SpinCrank");
    let (way, off) = way_to(run, run.hero().pivot, crank);
    println!("to the wheel {crank}: {} cells, {off:.1} m off", way.len());
    assert!(off < 3.0, "{off}");
    assert!(
        walk(run, stops, &mut scenes, &way, 3000),
        "at the wheel: {}",
        run.hero().pivot
    );
    let mut presses = 0;
    for k in 0..600u32 {
        let press = facing(run, "Crane(1)") == 90.0 && k % 20 == 10;
        presses += u32::from(press);
        still(run, stops, [false, false, false, press]);
        if facing(run, "Crane(1)") == 180.0 {
            break;
        }
    }
    println!(
        "turned to {} after {presses} presses, step {}",
        facing(run, "Crane(1)"),
        run.steps
    );
    assert_eq!(facing(run, "Crane(1)"), 180.0, "the boat lies south");
    assert_eq!(facing(run, "Crane_Head"), 180.0, "its mast with it");
    let hint_off = run
        .world
        .actor(run.placed("Hint_Pan_Show_Wheel").0)
        .unwrap()
        .removed;
    assert!(hint_off, "the hint off once he's by the wheel");
    for _ in 0..60 {
        still(run, stops, [false; 4]);
    }

    // Over the boat to the yard.
    let (way, off) = way_to(run, run.hero().pivot, controller);
    println!(
        "to Setup_001's controller {controller}: {} cells, {off:.1} m off",
        way.len()
    );
    assert!(
        walk(run, stops, &mut scenes, &way, 4000),
        "in the yard: {}",
        run.hero().pivot
    );
    println!("scenes on the way {scenes:?}");
    let at = run.hero().pivot;
    println!(
        "at {at}: {:.2} m from the controller, {:.2} m across the ground",
        at.distance(controller),
        Vec3::new(at.x - controller.x, 0.0, at.z - controller.z).length()
    );
    assert!(at.distance(controller) < 3.5, "{at}");
    scenes
}

/// Setup_001's five, as its set names them (`Setup_001_Enemies`).
const YARD_FOES: [&str; 5] = [
    "Enemy_Cyclops_Near(70)",
    "Enemy_Cyclops_Near(20)",
    "Enemy_Cyclops_Near(21)",
    "Enemy_Elf_Lobber(1)",
    "Enemy_Elf_Lobber(2)",
];

/// A placement's behaviour now: `removed` once taken off, `asleep`, `-`
/// with no script.
fn behaviour(run: &Run, name: &str) -> String {
    let h = run.placed(name).0;
    match run.vm.placement_of(h) {
        None => "-".to_owned(),
        Some(id) if run.vm.removed(id) => "removed".to_owned(),
        Some(id) if run.vm.asleep(id) => "asleep".to_owned(),
        Some(id) => run.vm.behaviour(id).unwrap_or("?").to_ascii_lowercase(),
    }
}

/// What a setup's fight did ([`fight`]).
#[derive(Debug, Default)]
struct Fought {
    /// Each watched placement's behaviour as it changed: step, name, state.
    log: Vec<(u32, String, String)>,
    /// Each cutscene and its first step.
    scenes: Vec<(u32, String)>,
    /// Each top-up's step and the health it found.
    topups: Vec<(u32, f32)>,
    /// The hero's lowest health.
    lowest: Option<f32>,
    /// Whether its controller took itself off.
    ended: bool,
    /// Where he stood every quarter second from the fight's start: what the
    /// Mac's driver follows where its own chase is held.
    trail: Vec<Vec3>,
}

impl Fought {
    /// The step `name` was taken off, if it was.
    fn removed(&self, name: &str) -> Option<u32> {
        self.log
            .iter()
            .find(|(_, n, b)| n == name && b == "removed")
            .map(|e| e.0)
    }
}

/// The health a fight tops him up under: past 201's 60, since Setup_002's
/// heavy elf hits for about 60 a blow (59 and 63 headless on the idle
/// rule, openspec AS.613, then 61 from 61 to 0 in one step at 14,345, no
/// lobber's arrow landed), so a hero topped up only under 60 dies to its
/// next blow; a blow and a volley in one step take 81.
const TOP_UP: f32 = 120.0;

/// A setup fought as a kid fights it, until its controller takes itself
/// off or `cap` steps pass: the nearest of `foes` awake within 40 m and
/// 12 m of his height chased over the flood's cells ([`way_to`]) and hit,
/// stepping back out after 4 s pressed into one; with none awake near, on
/// to `goal` (the trigger a controller waits on before it counts its
/// enemies). Cutscenes wait out with the stick let go. A hero under
/// [`TOP_UP`] health is topped up to 200, counted.
fn fight(
    run: &mut Run,
    stops: &mut Vec<String>,
    controller: &str,
    foes: &[&str],
    goal: Vec3,
    cap: u32,
) -> Fought {
    fight_to(run, stops, controller, foes, goal, cap, &|run: &Run| {
        behaviour(run, controller) == "removed"
    })
}

thread_local! {
    /// Whether [`fight_to`] holds a route stale as it was made for a quarter
    /// second rather than making it again every step (openspec AS.1940).
    /// Off by default: the walks laid on the old rule are path-sensitive
    /// past it (with it on from the galleon, Tree Rex ends Setup_003 73
    /// steps sooner elsewhere and Eruptor, put back on there, can't fire the
    /// push cannon), so it's on only where a Giant walks on past Setup_003
    /// ([`on_to_setup_004`] with `giant`), until AS.1950 lays them again.
    static HOLD_STALE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [`fight`], over once `done` holds rather than once the controller goes
/// (`controller` still logged).
fn fight_to(
    run: &mut Run,
    stops: &mut Vec<String>,
    controller: &str,
    foes: &[&str],
    goal: Vec3,
    cap: u32,
    done: &dyn Fn(&Run) -> bool,
) -> Fought {
    let mut fought = Fought::default();
    let mut last: HashMap<String, String> = HashMap::new();
    let (mut pressed, start) = (0u32, run.steps);
    let (mut route, mut routed, mut next): (Vec<Vec3>, u32, usize) = (Vec::new(), 0, 0);
    // Whether the route was stale as it was made (openspec AS.1940).
    let mut short = false;
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    // A Giant presses in and swings from his body's extra reach farther
    // (openspec AS.1879): pivot to pivot, Tree Rex's capsule never comes
    // within a small hero's 2.5 m of 205's heavy Biclops, and the fight
    // stood 12,000 steps while it threw its axes.
    let wider = wider_than_eruptor(run);
    loop {
        for n in foes.iter().chain(&[controller]) {
            let b = behaviour(run, n);
            if last.get(*n) != Some(&b) {
                fought.log.push((run.steps, (*n).to_owned(), b.clone()));
                last.insert((*n).to_owned(), b);
            }
        }
        if let Some(hp) = run.health() {
            fought.lowest = Some(fought.lowest.map_or(hp, |l| l.min(hp)));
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
        if let (Some(hp), Some(m)) = (run.health(), run.minion)
            && hp < TOP_UP
        {
            guacamole::scripts::set_health(&mut run.vm, m, 200);
            fought.topups.push((run.steps, hp));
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
        let target = near.unwrap_or(goal);
        let far = flat(target, me);
        if near.is_none() && far < 1.0 + wider {
            still(run, stops, [false; 4]);
            continue;
        }
        // Over the flood's cells to it, the route made again each 1.5 s or
        // as its end falls 3 m off what it chases; under [`HOLD_STALE`], for
        // a hero wider than Eruptor, one that was that far off as it was
        // made at most each quarter second (openspec AS.1940):
        // where no cell lies within 3 m of it (a Giant's body fits none by
        // 205's first heavy Biclops, 4.4 m short) it was made again every
        // step from where he stood, its cells anchored at him, and its way
        // turned east and west on alternate steps: Tree Rex stood 12,000
        // steps at a full stick, moving 0.1 m each way.
        let stale = route.last().is_none_or(|e: &Vec3| e.distance(target) > 3.0);
        if routed + 90 <= run.steps || stale && (!short || routed + 15 <= run.steps) {
            route = way_to(run, me, target).0;
            short = HOLD_STALE.get()
                && wider > 0.0
                && route.last().is_none_or(|e: &Vec3| e.distance(target) > 3.0);
            (routed, next) = (run.steps, 0);
        }
        let aim = if far <= 4.0 + wider || route.is_empty() {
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
        pressed = if near.is_some() && far <= 2.5 + wider {
            pressed + 1
        } else {
            0
        };
        let to = if pressed > 240 {
            // Pressed into him 4 s: stepped back out half a second.
            if pressed > 270 {
                pressed = 0;
            }
            Vec3::new(me.x * 2.0 - aim.x, me.y, me.z * 2.0 - aim.z)
        } else {
            aim
        };
        run.bench.view = (to.x - me.x).atan2(to.z - me.z).to_degrees();
        run.bench.hold_view = true;
        let push = if far > 2.5 + wider || pressed > 240 {
            1.0
        } else {
            0.35
        };
        let swing = near.is_some() && far <= 5.0 + wider && run.steps.is_multiple_of(20);
        step(
            run,
            stops,
            Stick::new(0.0, push),
            [swing, false, false, false],
        );
    }
}

/// openspec AS.284: Setup_001, the first yard past the crane, on its own
/// triggers. Walked over the crane (AS.283's way), the hero comes on its
/// controller's trigger: the yard's gate goes up, the first Cyclops Near
/// steps out of the house by the water and its intro plays with the
/// Cyclops' card, once, for its 3.5 s; then he fights its five until the
/// controller, once he's crossed its far trigger, counts them gone and
/// takes itself off, the gate gone with the first Cyclops. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_first_yard_fights_by_its_own_triggers() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_205(&mut stops);
    let gate = run.placed("Setup_001_Enemy_Gate_Actor").0;
    let gate_at = |run: &Run| run.world.actor(gate).map(|a| (a.range, a.removed));
    let gate_before = gate_at(&run);
    let mut scenes = over_the_crane(&mut run, &mut stops);
    let gate_in = gate_at(&run);
    let (_, goal) = run.placed("Setup_001_Trigger(2)");
    let fought = fight(
        &mut run,
        &mut stops,
        "Setup_001_Controller",
        &YARD_FOES,
        goal,
        8000,
    );
    scenes.extend(fought.scenes.iter().cloned());
    let cards = CARDS.with_borrow(Clone::clone);
    for (step, n, b) in &fought.log {
        println!("  {step} {n} {b}");
    }
    println!("scenes {scenes:?}");
    println!("cards {cards:?}");
    println!(
        "the gate {gate_before:?} before, {gate_in:?} in the yard, {:?} after; top-ups {:?}, lowest health {:?}",
        gate_at(&run),
        fought.topups,
        fought.lowest
    );
    println!("over at step {}, ended {}", run.steps, fought.ended);
    let trail: Vec<String> = fought
        .trail
        .iter()
        .map(|p| format!("{:.2},{:.2},{:.2}", p.x, p.y, p.z))
        .collect();
    println!("TRAIL {}", trail.join(";"));
    assert!(fought.ended, "the fight never ended: {:?}", fought.log);
    // Its intro played the Cyclops' card in its own scene, once.
    assert!(
        scenes.iter().any(|(_, n)| n == CYCLOPS_INTRO),
        "the Cyclops' intro: {scenes:?}"
    );
    assert_eq!(cards.len(), 1, "{cards:?}");
    let (from, to, string, scene) = &cards[0];
    assert_eq!(string.as_deref(), Some("S2_Enemy_CyclopsNear_Name"));
    assert_eq!(scene.as_deref(), Some(CYCLOPS_INTRO));
    let secs = (to - from) as f32 / 60.0;
    assert!((secs - 3.5).abs() < 0.2, "the card stood {secs} s");
    // Each of the five went, the controller after.
    let controller_off = fought.removed("Setup_001_Controller").unwrap();
    for n in YARD_FOES {
        let off = fought.removed(n);
        assert!(off.is_some_and(|o| o <= controller_off), "{n}: {off:?}");
    }
    // The gate up as he came in, gone at the end.
    assert_eq!(gate_before, Some((0.0, false)), "the gate down before");
    assert_eq!(gate_in, Some((250.0, false)), "the gate up");
    assert!(gate_at(&run).is_some_and(|g| g.1), "the gate gone");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The later setups (openspec AS.284), each its controller, the trigger a
/// test puts the hero at, the behaviour it waits in for the way past it
/// (AS.285's and AS.286's) and the enemies its sets name.
const LATER_SETUPS: [(&str, &str, &str, &[&str]); 4] = [
    (
        "Setup_002_Controller",
        "Setup_002_Trigger(1)",
        // For the key from the card house.
        "wait",
        &[
            "Enemy_Chompy(1)",
            "Enemy_Chompy(2)",
            "Enemy_Chompy(3)",
            "Enemy_Chompy(4)",
            "Enemy_Chompy(5)",
            "Enemy_Chompy(6)",
            "Enemy_Chompy(7)",
            "Enemy_Chompy(8)",
            "Enemy_Chompy(9)",
            "Enemy_Chompy(10)",
            "Enemy_Chompy(11)",
            "Enemy_Chompy(12)",
            "Enemy_Chompy(13)",
            "Enemy_Chompy(14)",
            "Enemy_Chompy(15)",
            "Enemy_Chompy(16)",
            "Enemy_Elf_Heavy_S2(1)",
            "Enemy_Elf_Lobber(3)",
            "Enemy_Elf_Lobber(4)",
        ],
    ),
    (
        "Setup_003_Controller",
        "Setup_003_Trigger(1)",
        "check if key gate is open",
        &[
            "Enemy_Elf_Heavy_S2(2)",
            "Enemy_Elf_Heavy_S2(3)",
            "Enemy_Elf_Heavy_S2(4)",
            "Enemy_Cyclops_Near(1)",
            "Enemy_Cyclops_Near(2)",
            "Enemy_Cyclops_Near(3)",
            "Enemy_Cyclops_Near(4)",
            "Enemy_Cyclops_Near(5)",
            "Enemy_Cyclops_Near(6)",
            "Enemy_Cyclops_Near(7)",
            "Enemy_Cyclops_Near(8)",
            "Enemy_Cyclops_Near(9)",
            "Enemy_Elf_Lobber(5)",
            "Enemy_Elf_Lobber(6)",
            "Enemy_Elf_Lobber(7)",
        ],
    ),
    (
        "Setup_004_Controller",
        "Setup_004_Trigger(1)",
        "check if pushblock is in place",
        &[
            "Enemy_Biclops_Heavy_S2(1)",
            "Enemy_Biclops_Heavy_S2(2)",
            "Enemy_Biclops_Heavy_S2(3)",
            "Enemy_Cyclops_Near(13)",
            "Enemy_Cyclops_Near(14)",
            "Enemy_Cyclops_Near(15)",
            "Enemy_Cyclops_Near(16)",
            "Enemy_Cyclops_Near(17)",
            "Enemy_Cyclops_Near(18)",
            "Enemy_Cyclops_Near(19)",
            "Enemy_Cyclops_Near(22)",
            "Enemy_Elf_Heavy_S2(5)",
            "Enemy_Elf_Lobber(8)",
            "Enemy_Elf_Lobber(9)",
            "Enemy_Elf_Lobber(15)",
            "Enemy_Elf_Lobber(16)",
        ],
    ),
    (
        "Setup_005_Controller",
        "Setup_005_Trigger(1)",
        // For the card pirate's scene by its door.
        "check if pan done equals 1",
        &[
            "Enemy_Biclops_Heavy_S2(6)",
            "Enemy_Biclops_Heavy_S2(7)",
            "Enemy_Cyclops_Near(10)",
            "Enemy_Cyclops_Near(11)",
            "Enemy_Cyclops_Near(12)",
            "Enemy_Cyclops_Near(23)",
            "Enemy_Cyclops_Near(24)",
            "Enemy_Cyclops_Near(25)",
            "Enemy_Cyclops_Near(26)",
            "Enemy_Elf_Heavy_S2(6)",
            "Enemy_Elf_Heavy_S2(7)",
            "Enemy_Elf_Lobber(11)",
            "Enemy_Elf_Lobber(12)",
            "Enemy_Elf_Lobber(13)",
            "Enemy_Elf_Lobber(14)",
            "Enemy_Elf_Lobber(17)",
            "Enemy_Elf_Lobber(18)",
            "Enemy_Chompy(17)",
            "Enemy_Chompy(18)",
            "Enemy_Chompy(19)",
            "Enemy_Chompy(20)",
            "Enemy_Chompy(21)",
            "Enemy_Chompy(22)",
            "Enemy_Chompy(23)",
            "Enemy_Chompy(24)",
            "Enemy_Chompy(25)",
        ],
    ),
];

/// Handed over (the intro skipped by △) and settled.
fn handed_over(run: &mut Run, stops: &mut Vec<String>) {
    for k in 0..400u32 {
        still(run, stops, [false, false, false, k > 120 && k % 20 == 10]);
    }
    for _ in 0..120 {
        still(run, stops, [false; 4]);
    }
}

/// openspec AS.284's later setups, each from a fresh run, the hero put at
/// its trigger (a test-only placement: the ways between the yards are
/// AS.285's) and fighting what wakes for 6,000 steps: each controller
/// wakes by its own trigger and comes to the behaviour it waits in for
/// what the level's way past it does (Setup_002 the card house's key,
/// Setup_003 its key gate, Setup_004 its push block, Setup_005 a card
/// pirate's scene); Setup_004's Biclops' intro puts up its card for its
/// 2.5 s (Setup_005's trigger lies within 160 ft of Setup_004's controller,
/// so its intro plays there too) and its first five fall. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_later_setups_wake_at_their_triggers() {
    println!("load at start: {}", load());
    for (controller, trigger, waits, foes) in LATER_SETUPS {
        CARDS.with_borrow_mut(Vec::clear);
        let mut stops = Vec::new();
        let mut run = joined_205(&mut stops);
        handed_over(&mut run, &mut stops);
        let asleep = behaviour(&run, controller);
        let (_, at) = run.placed(trigger);
        run.put(at, 0.0);
        let fought = fight(&mut run, &mut stops, controller, foes, at, 6000);
        let cards = CARDS.with_borrow(Clone::clone);
        let states: Vec<&str> = fought
            .log
            .iter()
            .filter(|e| e.1 == controller)
            .map(|e| e.2.as_str())
            .collect();
        let gone: Vec<&str> = foes
            .iter()
            .copied()
            .filter(|n| fought.removed(n).is_some())
            .collect();
        println!("== {controller} from {trigger} {at}: {states:?}");
        println!(
            "  gone {gone:?} of {}; scenes {:?}; cards {cards:?}; top-ups {:?}, lowest {:?}; hero at {}",
            foes.len(),
            fought.scenes,
            fought.topups,
            fought.lowest,
            run.hero().pivot
        );
        assert_eq!(asleep, "asleep", "{controller} asleep till he's there");
        assert_eq!(states.last().copied(), Some(waits), "{controller}");
        assert!(!fought.ended);
        if controller == "Setup_004_Controller" || controller == "Setup_005_Controller" {
            assert_eq!(cards.len(), 1, "{cards:?}");
            let (from, to, string, scene) = &cards[0];
            assert_eq!(string.as_deref(), Some("S2_Enemy_Biclops_Name"));
            assert_eq!(scene.as_deref(), Some("IGC_Cyclops_Heavy"));
            let secs = (to - from) as f32 / 60.0;
            assert!((secs - 2.5).abs() < 0.2, "the card stood {secs} s");
        } else {
            assert!(cards.is_empty(), "{cards:?}");
        }
        if controller == "Setup_004_Controller" {
            for n in [
                "Enemy_Biclops_Heavy_S2(1)",
                "Enemy_Biclops_Heavy_S2(2)",
                "Enemy_Biclops_Heavy_S2(3)",
                "Enemy_Elf_Lobber(8)",
                "Enemy_Elf_Lobber(9)",
            ] {
                assert!(gone.contains(&n), "{n}: {gone:?}");
            }
        }
        assert!(stops.is_empty(), "{stops:#?}");
    }
    println!("load at end: {}", load());
}

/// Whether `h`'s placement runs: on, not taken off, awake and not inert.
fn awake(run: &Run, h: guac_script::Handle) -> bool {
    run.vm
        .placement_of(h)
        .is_some_and(|id| !run.vm.removed(id) && !run.vm.asleep(id))
        && !run.vm.inert().contains(&h)
        && run.world.actor(h).is_some_and(|a| a.active && !a.removed)
}

/// The live clones within `r` m of `at`, by name.
fn clones_near(run: &Run, at: Vec3, r: f32) -> Vec<String> {
    run.world
        .clones()
        .into_iter()
        .filter(|h| {
            run.world
                .actor(*h)
                .is_some_and(|a| a.active && !a.removed && a.position.distance(at) < r)
        })
        .map(|h| run.world.name(h))
        .collect()
}

/// The metal door lock's broken pieces (`Door_lock_PT*_Metal`) spawned so
/// far, live or already fallen and taken off.
fn metal_lock_pieces(run: &Run) -> std::collections::HashSet<guac_script::Handle> {
    run.world
        .clones()
        .into_iter()
        .filter(|h| {
            let name = run.world.name(*h);
            name.starts_with("Door_lock_PT") && name.ends_with("_Metal")
        })
        .collect()
}

/// Within `r` of `at`, how many of the metal door lock's clones still show
/// (`Door_Lock_Intact_Metal`, live and not see-through); and how many of its
/// broken pieces were spawned since `before`, live or already fallen and
/// taken off, within 25 m (openspec AS.1121). Thrown, a piece lands up to
/// 20 m off and is taken off soon after, so counted by its place alone the
/// check passed on where an earlier lock's pieces had fallen (the
/// as-pt04-world review: by the step the key door reads done its own
/// pieces are all taken off, and the walk 23 steps sooner through its
/// first yard threw them past 8 m and failed it, the lock as shattered).
fn metal_lock_near(
    run: &Run,
    at: Vec3,
    r: f32,
    before: &std::collections::HashSet<guac_script::Handle>,
) -> (usize, usize) {
    let showing = run
        .world
        .clones()
        .into_iter()
        .filter(|h| {
            run.world.name(*h) == "Door_Lock_Intact_Metal"
                && run.world.actor(*h).is_some_and(|a| {
                    !a.removed && a.position.distance(at) < r && guacamole::props::actor_shows(a)
                })
        })
        .count();
    let pieces = metal_lock_pieces(run)
        .into_iter()
        .filter(|h| !before.contains(h))
        .filter(|h| {
            run.world
                .actor(*h)
                .is_some_and(|a| a.position.distance(at) < 25.0)
        })
        .count();
    (showing, pieces)
}

/// The talk prompt the level's dialogue hangs over a person a hero is near
/// (the exclamation the talk button's prompt goes with).
const TALK_PROMPT: &str = "Dialog_ExPoint_NoScript";

/// The talk button (△) pressed every 20 steps until a cutscene starts, then
/// the steps run until it ends and lets the hero go: the cutscene's name
/// and the steps it began and ended at.
fn talk(run: &mut Run, stops: &mut Vec<String>, cap: u32) -> Option<(String, u32, u32)> {
    let mut began = None;
    for k in 0..cap {
        let press = began.is_none() && k % 20 == 10;
        still(run, stops, [false, false, false, press]);
        let cs = cutscene_name(run);
        match (&began, cs) {
            (None, Some(n)) => began = Some((n, run.steps)),
            (Some((n, b)), None) if !guacamole::anchors::scene_holds(&run.vm) => {
                return Some((n.clone(), *b, run.steps));
            }
            _ => {}
        }
    }
    None
}

/// The stick held away from `from` (the view turned that way) after a
/// talk: him handed back, the HUD up and walking on.
fn walks_off(run: &mut Run, stops: &mut Vec<String>, from: Vec3) {
    let at = run.hero().pivot;
    run.bench.view = (at.x - from.x).atan2(at.z - from.z).to_degrees();
    run.bench.hold_view = true;
    walks_on(run, stops);
}

/// openspec AS.286: the mechanic by 205's start once its intro hands the
/// hero over (asleep through it): Bowers stands at his place, drawn awake on his own model,
/// his hat on; walked to him, the talk prompt hangs by him, and nothing
/// starts until △, which starts his talk (a pan with its lines), played to
/// its end and the hero handed back to walk on, Bowers still there.
/// Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_mechanic_stands_by_the_start_and_talks() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_205(&mut stops);
    // The intro holds him asleep (its own mechanic talks in his stead) and
    // lets him go at its end, here its skip.
    let (bowers, placed) = run.placed("Bowers");
    let mut held = 0;
    for k in 0..400u32 {
        still(
            &mut run,
            &mut stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
        if cutscene_name(&run).as_deref() == Some("205 intro igc") {
            assert!(
                !awake(&run, bowers),
                "asleep through the intro, step {}",
                run.steps
            );
            held += 1;
        }
    }
    assert!(held > 60, "the intro ran: {held}");
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let start = run.hero().pivot;
    assert!(start.distance(HAND_OVER) < 0.5, "handed over: {start}");
    let at = run.world.actor(bowers).unwrap().position;
    let behaviour = |run: &Run| {
        run.vm
            .placement_of(bowers)
            .and_then(|id| run.vm.behaviour(id))
            .map(str::to_owned)
    };
    let far = clones_near(&run, at, 4.0);
    println!(
        "Bowers at {at} (placed {placed}), {:?}, by him {far:?}",
        behaviour(&run)
    );
    assert!(awake(&run, bowers), "Bowers runs");
    assert!(at.distance(placed) < 0.05, "at his place: {at}");
    assert!(
        run.world.people().contains(&bowers),
        "one of the TV's people"
    );
    let skinned: Vec<String> = skinned_models_of(LEVEL_205)
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    let model = run
        .files
        .placed
        .iter()
        .find(|p| p.obj.unit == LEVEL && p.name == "Bowers")
        .and_then(|p| p.model.clone())
        .expect("his model");
    assert!(skinned.contains(&model), "drawn on his {model}");
    assert!(far.iter().any(|c| c == "Pirate_Hat_Showman"), "his hat on");
    assert!(
        clones_drawn(&run, &skinned, "Pirate_Hat_Showman"),
        "his hat drawn"
    );
    assert!(!far.iter().any(|c| c == TALK_PROMPT), "no prompt from afar");

    // Walked to him, 1.5 m short.
    let (way, off) = way_to(&run, start, at);
    println!("to Bowers: {} cells, {off:.1} m off", way.len());
    assert!(off < 1.5, "{off}");
    let mut scenes = Vec::new();
    assert!(
        walk(
            &mut run,
            &mut stops,
            &mut scenes,
            &way[..way.len() - 1],
            2000
        ),
        "by him: {}",
        run.hero().pivot
    );
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let me = run.hero().pivot;
    let near = clones_near(&run, at, 4.0);
    println!(
        "by him at {me}, {:.2} m; scenes {scenes:?}; by him {near:?}",
        me.distance(at)
    );
    assert!(
        scenes.is_empty() && cutscene_name(&run).is_none(),
        "{scenes:?}"
    );
    assert!(
        near.iter().any(|c| c == TALK_PROMPT),
        "the talk prompt: {near:?}"
    );

    // △: his talk, to its end.
    let talked = talk(&mut run, &mut stops, 4000);
    println!("his talk {talked:?}, {:?}", behaviour(&run));
    let (name, began, ended) = talked.expect("his talk plays and ends");
    assert!(name.contains("Simple Pan"), "{name}");
    assert!(ended - began > 60, "{began} to {ended}");
    assert!(awake(&run, bowers), "Bowers still there");
    walks_off(&mut run, &mut stops, at);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// What one of 205's people or scenes past the first yard does with a hero
/// put beside it (openspec AS.286), as far as today's level goes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Met {
    /// △ starts its talk, a cutscene that plays to its end.
    Talks,
    /// A hero coming near (or touching the placement named) starts its
    /// scene, which plays to its end.
    Scene(Option<&'static str>),
    /// Awake on its model, the talk prompt by it, its talk waiting on a
    /// fight the hero put there hasn't fought (openspec AS.284); no scene
    /// of its own, though a setup's enemy intro may play as he's put by it
    /// ([`FIGHTS_INTROS`]).
    Waits,
    /// Awake on its model, turning to him; no talk.
    Turns,
    /// Runs to its end and lets the camera go.
    Pops,
    /// Awake, waiting for an approach that a hero beside it doesn't make:
    /// nothing plays.
    Quiet,
    /// Asleep: woken by a script past what runs today.
    Asleep,
}

/// The setups' enemy intros that play as a hero is put within their reach
/// (openspec AS.284): Setup_004's Biclops' intro, within 160 ft of its
/// controller, as Cali in town stands (86 ft off), where a kid's walk has
/// played it on the way.
const FIGHTS_INTROS: [&str; 1] = ["IGC_Cyclops_Heavy"];

/// 205's people and scenes past the first yard, by placement, and what each
/// does with a hero put beside it.
const PAST_THE_YARD: [(&str, Met); 26] = [
    ("T-Bone", Met::Talks),
    ("CardGame_Template(1)_Bandit", Met::Talks),
    ("Blobbers", Met::Scene(Some("SignalFace_CraneMabu_Intro"))),
    ("Card_Pirate_05_Cine", Met::Scene(None)),
    ("Hint_Pan_Show_Island", Met::Scene(None)),
    ("Hint_Pan_Show_Wheel(1)", Met::Scene(None)),
    ("Cali", Met::Waits),
    ("Cali_Town", Met::Waits),
    ("Slave_1_hammer(5)", Met::Turns),
    ("Slave_Carry(5)", Met::Turns),
    ("Switch_To_Cam(6.1)", Met::Pops),
    ("Switch_To_Cam(6)", Met::Pops),
    ("SwitchToCam7", Met::Pops),
    ("CardGame_Template(4)_Dreadbeard", Met::Scene(None)),
    ("CardPirate_Bandit_Cine", Met::Talks),
    ("Card_Pirate_04_Gate_Woof", Met::Asleep),
    ("CardGame_Template(2)", Met::Asleep),
    ("CardGame_Chance", Met::Asleep),
    ("205_Encounter_At_Galleon_IGC", Met::Asleep),
    ("CardPirate_Boathouse_Cine", Met::Asleep),
    ("CardPirate_Boathouse_Cine_B", Met::Asleep),
    ("CardPirate_Casino_Cine", Met::Asleep),
    ("CardPirate_Casino_Cine_B", Met::Asleep),
    ("Hint_Pan_Show_Turntable", Met::Asleep),
    ("Switch_To_Cam(6.3)", Met::Asleep),
    ("SpecialPan", Met::Quiet),
];

/// openspec AS.286: each of 205's people and scenes past the first yard,
/// on 205's listing, with the hero put beside it (a test-only placement:
/// no walk reaches past the first yard yet), each in a run of its own after
/// the intro's skip: its scene or talk played to its end and the hero
/// handed back, or awake on its model with the prompt by it, or turning to
/// him, or asleep where a script past today's wakes it. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_people_and_scenes_past_the_yard_as_far_as_put() {
    println!("load at start: {}", load());
    let skinned: Vec<String> = skinned_models_of(LEVEL_205)
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    let lists = guacamole::level_205::PEOPLE
        .iter()
        .chain(&guacamole::level_205::SCENES)
        .count();
    assert_eq!(lists, PAST_THE_YARD.len() + 1, "all listed, Bowers aside");
    for (name, met) in PAST_THE_YARD {
        assert!(
            guacamole::level_205::listed(LEVEL_205).any(|n| n == name),
            "{name} listed"
        );
        let mut stops = Vec::new();
        let mut run = joined_205(&mut stops);
        for k in 0..400u32 {
            still(
                &mut run,
                &mut stops,
                [false, false, false, k > 120 && k % 20 == 10],
            );
        }
        let (h, placed) = run.placed(name);
        let model = run
            .files
            .placed
            .iter()
            .find(|p| p.obj.unit == LEVEL && p.name == name)
            .and_then(|p| p.model.clone());
        let mut scenes: Vec<String> = Vec::new();
        let mut watch = |run: &mut Run, stops: &mut Vec<String>, n: u32| {
            for _ in 0..n {
                still(run, stops, [false; 4]);
                if let Some(cs) = cutscene_name(run)
                    && scenes.last() != Some(&cs)
                {
                    scenes.push(cs);
                }
            }
        };
        if let Met::Scene(Some(first)) = met {
            let (_, at) = run.placed(first);
            run.put(at, 0.0);
            watch(&mut run, &mut stops, 200);
        }
        run.put(placed + Vec3::new(1.5, 0.5, 1.5), 0.0);
        watch(&mut run, &mut stops, 300);
        let ended = |run: &mut Run, stops: &mut Vec<String>| {
            for _ in 0..4000 {
                if cutscene_name(run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
                    return true;
                }
                still(run, stops, [false; 4]);
            }
            false
        };
        let behaviour = run
            .vm
            .placement_of(h)
            .and_then(|id| run.vm.behaviour(id))
            .map(str::to_owned);
        let near = clones_near(&run, placed, 5.0);
        println!("{name}: {met:?}: {behaviour:?}, scenes {scenes:?}, by it {near:?}");
        let drawn = |run: &Run| {
            let model = model.as_ref().expect("a model");
            assert!(run.world.people().contains(&h), "{name} one of the people");
            assert!(skinned.contains(model), "{name} drawn on its {model}");
        };
        match met {
            Met::Talks => {
                assert!(awake(&run, h), "{name} awake");
                if !name.ends_with("_Cine") {
                    drawn(&run);
                }
                assert!(near.iter().any(|c| c == TALK_PROMPT), "{name}: {near:?}");
                let t = talk(&mut run, &mut stops, 4000);
                println!("  its talk {t:?}");
                let (_, began, end) = t.unwrap_or_else(|| panic!("{name} talks to its end"));
                assert!(end - began > 60, "{name}: {began} to {end}");
            }
            Met::Scene(_) => {
                if guacamole::level_205::PEOPLE.contains(&name) {
                    assert!(awake(&run, h), "{name} awake");
                    drawn(&run);
                }
                assert!(!scenes.is_empty(), "{name}'s scene");
                assert!(ended(&mut run, &mut stops), "{name}'s scene ends");
            }
            Met::Waits => {
                assert!(awake(&run, h), "{name} awake");
                drawn(&run);
                assert!(near.iter().any(|c| c == TALK_PROMPT), "{name}: {near:?}");
                assert!(
                    scenes.iter().all(|s| FIGHTS_INTROS.contains(&s.as_str())),
                    "{name}: {scenes:?}"
                );
            }
            Met::Turns => {
                assert!(awake(&run, h), "{name} awake");
                drawn(&run);
                assert_eq!(behaviour.as_deref(), Some("turn to player"), "{name}");
            }
            Met::Pops => {
                assert!(awake(&run, h), "{name} awake");
                assert!(
                    matches!(behaviour.as_deref(), Some("end" | "done")),
                    "{name}: {behaviour:?}"
                );
            }
            Met::Quiet => {
                assert!(awake(&run, h), "{name} awake");
                assert!(scenes.is_empty(), "{name}: {scenes:?}");
            }
            Met::Asleep => {
                assert!(!awake(&run, h), "{name} asleep");
                assert!(scenes.is_empty(), "{name}: {scenes:?}");
            }
        }
        for _ in 0..120 {
            still(&mut run, &mut stops, [false; 4]);
        }
        assert!(
            !guacamole::anchors::scene_holds(&run.vm) && cutscene_name(&run).is_none(),
            "{name}: nothing holds him"
        );
        assert!(
            !guacamole::scripts::player_hud_hidden(&run.vm),
            "{name}: the HUD back"
        );
        assert!(stops.is_empty(), "{name}: {stops:#?}");
    }
    println!("load at end: {}", load());
}

/// A host profile's id for the save system's session.
const HOST: &str = "01LEVEL205HOST";
const HUB_1: &str = "level_hub_2_stage_1";

fn global(run: &Run, name: &str) -> Option<guac_script::Value> {
    let g = run.vm.program().global_named(name)?;
    run.vm.global_peek(g).map(|v| run.vm.value(v))
}

/// One step with `pad`, then the save system's requests answered as the
/// TV's system answers them for `level`, each write handed back done at
/// once and kept.
fn saved(
    run: &mut Run,
    session: &mut guacamole::story_save::Session,
    level: &str,
    stops: &mut Vec<String>,
    rows: &mut Vec<guac_server::saves::SaveValues>,
    actions: [bool; 4],
) {
    step(run, stops, Stick::new(0.0, 0.0), actions);
    {
        let mut spawn = guacamole::scripts::headless_spawner(1 << 50);
        let mut engine = guacamole::script_engine::NoEngine;
        let mut host = guacamole::scripts::WorldHost {
            world: &mut run.world,
            engine: &mut engine,
            generator: &mut run.generator,
            spawn: &mut spawn,
        };
        guacamole::story_save::serve(&mut run.vm, &mut host, session, level)
            .unwrap_or_else(|h| panic!("{h}"));
    }
    if let Some((_, _, values)) = session.take_write() {
        rows.push(values);
        session.written(&mut run.world.save, Ok(()));
    }
}

/// A stored save past level 201: the first three adventures of the save's
/// list (213, 214 and 201) done, off a fresh run's own definitions.
fn save_past_201() -> (String, guac_server::saves::SaveValues) {
    use guacamole::story_save::{File, Layout};
    let (mut run, _) = run_on_level(Mode::Play, LEVEL_205, setup());
    for _ in 0..2 {
        run.step_play().unwrap();
    }
    let layout = Layout::read(&run.vm).expect("the save's layout");
    let slot = guacamole::story_save::words_of(&run.vm, File::Slot).unwrap();
    let header = guacamole::story_save::words_of(&run.vm, File::Header).unwrap();
    let mut params = layout.decode(File::Slot, &slot);
    params.extend(layout.decode(File::Header, &header));
    for flag in params.get_mut("level flags").unwrap().iter_mut().take(3) {
        *flag |= 1;
    }
    assert_eq!(
        &layout.adventures[..4],
        [
            "Level_213_Tutorial",
            "Level_214_Tutorial_2",
            "Level_201_Rescue_the_Hermit",
            "Level_205_Pirate_Cards"
        ]
    );
    (
        layout.id(),
        guac_server::saves::SaveValues {
            params,
            adventures: layout.adventures.clone(),
        },
    )
}

/// openspec AS.287: level 205's end, from its last fight's end through its
/// outro and completion screen to the hub. The way there isn't run yet, so
/// the run stands in for it: the hero put by Dreadbeard (whose scene's
/// intro plays on his approach), his part of the ship collected first
/// where the level places it (in the boathouse, AS.285's), and
/// `level_205::finale_stand_in` each step making true what Dreadbeard's
/// scene waits on that the TV doesn't run: Setup_005's first waves and its
/// 17 foes beaten (AS.284), and his card game won (AS.315). From there
/// it's the level's own: his last lines, the outro (its scenes, Dreadbeard
/// taken off), the completion screen with 205's objectives and finds, its
/// continue, the level end's movie, the change to the hub's first stage,
/// the words carried with 205 just done; at the hub on them, four
/// adventures done, a first visit, 205's part hung on the ship, the start's
/// save holding 205 done, and Flynn's offer the level after 205. Nothing
/// stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_end_plays_from_its_last_fight_to_the_hub() {
    use guacamole::level_205::{self, DREADBEARD, FINALE_SCENE};
    use guacamole::level_end::{COMPLETION, Status, seq};
    use guacamole::scripts::MovieEnd;
    use guacamole::ship_parts::{self, Equipped};
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let (layout, past_201) = save_past_201();
    let mut session = guacamole::story_save::Session::new(Some(HOST.into()));
    session.stored = Some((layout.clone(), past_201));
    let (mut run, _) = run_on_level(Mode::Play, LEVEL_205, setup());
    run.world.plays_movies = true;
    run.world.sequence.shows_completion = true;
    let (mut stops, mut rows) = (Vec::new(), Vec::new());
    for _ in 0..2 {
        saved(
            &mut run,
            &mut session,
            LEVEL_205,
            &mut stops,
            &mut rows,
            [false; 4],
        );
    }
    assert_eq!(session.report.start.as_deref(), Some("stored"));
    run.join().unwrap_or_else(|h| panic!("{h}"));
    // Its intro skipped as a player skips it, then settled.
    for k in 0..300u32 {
        let skip = k > 20 && k % 20 == 10;
        saved(
            &mut run,
            &mut session,
            LEVEL_205,
            &mut stops,
            &mut rows,
            [false, false, false, skip],
        );
    }
    // The ship part: 205's legendary treasure, in the boathouse.
    let treasures: Vec<(guac_script::Handle, Vec3, String)> = run
        .files
        .placed
        .iter()
        .filter(|p| p.obj.unit == LEVEL && p.activity_state == 4)
        .filter(|p| {
            p.script
                .as_deref()
                .is_some_and(|s| s.ends_with("/Loot_Specials.ai"))
        })
        .map(|p| {
            (
                run.handles[&p.obj],
                Vec3::from_array(p.position),
                p.name.clone(),
            )
        })
        .collect();
    let [(treasure, at, name)] = &treasures[..] else {
        panic!("205's treasures: {treasures:?}");
    };
    println!("205's treasure {name} at {at}");
    assert_eq!(name, level_205::TREASURE);
    run.put(*at + Vec3::new(2.0, 1.0, 0.0), 0.0);
    run.world.wake(*treasure);
    let from = run.steps;
    while !run.world.removed(*treasure) {
        assert!(run.steps < from + 1500, "205's treasure stayed");
        saved(
            &mut run,
            &mut session,
            LEVEL_205,
            &mut stops,
            &mut rows,
            [false; 4],
        );
    }
    let part = ship_parts::report(&run.vm, &run.world);
    println!(
        "collected {} steps on: {:?}",
        run.steps - from,
        part.stand_in
    );
    let [(part_id, Equipped::Collected)] = part.stand_in[..] else {
        panic!("205's part: {:?}", part.stand_in);
    };
    // By Dreadbeard, where his scene's intro plays on his approach.
    let (_, by) = run.placed(level_205::BY_DREADBEARD);
    run.put(by, 180.0);
    let scene_state = |run: &Run| {
        let (h, _) = run.placed(FINALE_SCENE);
        run.vm
            .placement_of(h)
            .and_then(|id| run.vm.local(id, level_205::SCENE_STATE))
            .and_then(|v| run.vm.value(v).as_f32())
    };
    let mut scenes: Vec<(u32, String)> = Vec::new();
    // openspec AS.2062 (point 25 of chotchki's 2026-12-04 playtest): the
    // palette slots played on the pirate while his outro runs.
    let mut outro_slots = std::collections::BTreeSet::new();
    let pirate = run.placed(DREADBEARD).0;
    let mut made = level_205::FinaleStep::default();
    let mut asked = Vec::new();
    let mut foes_off_at = None;
    let from = run.steps;
    while run.world.sequence.completion.is_none() {
        assert!(
            run.steps < from + 9000,
            "no completion screen by step {}: the scene at {:?}, {scenes:?}",
            run.steps,
            scene_state(&run)
        );
        saved(
            &mut run,
            &mut session,
            LEVEL_205,
            &mut stops,
            &mut rows,
            [false; 4],
        );
        if let Some(p) = guacamole::prompt::up(&run.vm, &run.world) {
            let id = match p.question {
                guac_script::Value::Object(o) => run.vm.program().name_of(o).map(str::to_owned),
                _ => None,
            };
            assert!(
                run.with_host(|vm, host| guacamole::prompt::answer(vm, host, &p, true))
                    .unwrap_or_else(|h| panic!("the answer: {h}"))
            );
            asked.push(id);
        }
        let step = level_205::finale_stand_in(&mut run.vm, &mut run.world, LEVEL);
        made.fight |= step.fight;
        made.game |= step.game;
        if step.foes > 0 {
            made.foes = step.foes;
            foes_off_at.get_or_insert(run.steps);
        }
        if let Some(cs) = cutscene_name(&run)
            && scenes.last().is_none_or(|(_, n)| *n != cs)
        {
            scenes.push((run.steps, cs));
        }
        if scenes
            .last()
            .is_some_and(|(_, n)| n == "Dreadbeard Pirate Outro")
        {
            outro_slots.extend(run.world.clips_on(pirate).iter().map(|c| c.slot));
        }
    }
    let screen_at = run.steps;
    // His outro's two clips, talk (16) then idle (0), and never his angry
    // one (12): the scene has no other (AS.2062).
    println!("the pirate's slots in his outro: {outro_slots:?}");
    assert!(outro_slots.contains(&16), "his talk clip: {outro_slots:?}");
    assert!(!outro_slots.contains(&12), "no angry clip: {outro_slots:?}");
    println!(
        "the stand-ins {made:?}, the foes off at {foes_off_at:?}; asked {asked:?}; scenes {scenes:?}; the completion screen at {screen_at}"
    );
    assert!(made.fight && made.game, "{made:?}");
    assert_eq!(made.foes, 17, "Setup_005's foes");
    assert_eq!(asked, [Some("Generic_Skystones_WantToPlay?".to_owned())]);
    let names: Vec<&str> = scenes.iter().map(|(_, n)| n.as_str()).collect();
    for scene in [
        "Dreadbeard Pirate Intro",
        "Dreadbeard Pirate Part 2",
        "Dreadbeard Pirate Part 3",
        "IGC - Intro - CardGame",
        "Dreadbeard Pirate Outro",
        "205 outro igc",
    ] {
        assert!(names.contains(&scene), "{scene}: {names:?}");
    }
    assert!(
        !names.iter().any(|n| n.contains("Quit")),
        "no quit: {names:?}"
    );
    assert!(
        run.world.removed(run.placed(DREADBEARD).0),
        "Dreadbeard off"
    );
    // The outro played to its end, the hero where it leaves him.
    let outro_at = scenes.iter().find(|(_, n)| n == "205 outro igc").unwrap().0;
    println!(
        "the outro {} steps; him at {}",
        screen_at - outro_at,
        run.hero().pivot
    );
    assert!(screen_at - outro_at > 1800, "the outro cut short");
    assert_eq!(seq(&run.vm), Some(COMPLETION));
    let c = run.world.sequence.completion.clone().unwrap();
    let r = c.results.clone().expect("the objectives screen's results");
    println!("{r:#?}");
    assert_eq!(r.level.as_deref(), Some("Cutthroat Carnival"));
    assert_eq!(r.tabs.len(), 3);
    assert!(r.tabs.iter().all(Option::is_some), "{:?}", r.tabs);
    assert!(r.objectives.iter().all(|o| o.description.is_some()));
    let in_tab = |t: i32| r.objectives.iter().filter(|o| o.category == t).count();
    assert_eq!((in_tab(0), in_tab(1), in_tab(2)), (1, 4, 7));
    assert_eq!(
        r.objectives
            .iter()
            .find(|o| o.category == 0)
            .map(|o| o.status),
        Some(Status::NewlyDone),
        "the story goal"
    );
    // The finds, each its count of what 205 places: the legendary treasure
    // taken, its two hat boxes, four chests and one story tablet (with the
    // soul gem, the winged sapphire and the wheel) untouched.
    assert_eq!(
        r.objectives
            .iter()
            .filter(|o| o.category == 2)
            .map(|o| (o.count, o.total))
            .collect::<Vec<_>>(),
        [
            (0.0, 1.0),
            (1.0, 1.0),
            (0.0, 2.0),
            (0.0, 4.0),
            (0.0, 1.0),
            (0.0, 1.0),
            (0.0, 1.0)
        ]
    );
    assert_eq!(r.stars, [true, false, false], "only the level clear star");
    run.world
        .sequence
        .completion
        .as_mut()
        .unwrap()
        .continue_asked = true;
    let continued_at = run.steps;
    while run.world.level_end_movie().is_none() {
        assert!(run.steps < continued_at + 30, "no movie by {}", run.steps);
        saved(
            &mut run,
            &mut session,
            LEVEL_205,
            &mut stops,
            &mut rows,
            [false; 4],
        );
    }
    let movie = run.world.level_end_movie().cloned().unwrap();
    println!("the movie {movie:?}");
    assert_eq!(movie.name, "fmv04");
    run.world.movie_playing();
    for _ in 0..30 {
        saved(
            &mut run,
            &mut session,
            LEVEL_205,
            &mut stops,
            &mut rows,
            [false; 4],
        );
    }
    run.world.movie_over(MovieEnd::Skipped);
    let over_at = run.steps;
    while run.world.level_change().is_none() {
        assert!(run.steps < over_at + 30, "no level change by {}", run.steps);
        saved(
            &mut run,
            &mut session,
            LEVEL_205,
            &mut stops,
            &mut rows,
            [false; 4],
        );
    }
    let change = run.world.level_change().cloned().unwrap();
    println!("the change at {}: {change:?}", run.steps);
    assert_eq!(change.name, HUB_1);
    assert_eq!(
        session.live.as_ref().map(|l| l.just_done.as_slice()),
        Some(&[3][..]),
        "205 just done"
    );
    assert!(stops.is_empty(), "{stops:#?}");
    let steps_205 = run.steps;
    drop(run);

    // The hub on the words carried.
    let hub_setup = Setup {
        streams: true,
        ..setup()
    };
    let (mut hub, _) = run_on_level(Mode::Play, HUB_1, hub_setup);
    let definition = guacamole::story_save::definition(&hub.vm, &hub.world).expect("a definition");
    hub.vm.native_first(definition);
    let id = hub.world.run();
    let mut start_rows = Vec::new();
    {
        let session = &mut session;
        hub.step_play_with(&mut |vm, at, host| {
            if at == definition {
                assert!(
                    guacamole::story_save::title(vm, host, session, id)?,
                    "the save read"
                );
            }
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(session.report.start.as_deref(), Some("carried"));
    assert_eq!(
        global(&hub, "Levels_Completed"),
        Some(guac_script::Value::Int(4))
    );
    assert_eq!(
        global(&hub, "First_Time_Here"),
        Some(guac_script::Value::Int(1))
    );
    let mut hub_stops = Vec::new();
    for _ in 0..2 {
        saved(
            &mut hub,
            &mut session,
            HUB_1,
            &mut hub_stops,
            &mut start_rows,
            [false; 4],
        );
    }
    hub.join().unwrap_or_else(|h| panic!("{h}"));
    let utilities = hub.placed("_Utilities_Controller").0;
    let from = hub.steps;
    while hub
        .vm
        .placement_of(utilities)
        .and_then(|p| hub.vm.behaviour(p))
        != Some("main")
    {
        assert!(hub.steps < from + 600, "the parts never hung");
        saved(
            &mut hub,
            &mut session,
            HUB_1,
            &mut hub_stops,
            &mut start_rows,
            [false; 4],
        );
    }
    for _ in 0..10 {
        saved(
            &mut hub,
            &mut session,
            HUB_1,
            &mut hub_stops,
            &mut start_rows,
            [false; 4],
        );
    }
    let ship = ship_parts::report(&hub.vm, &hub.world);
    println!("the ship at the hub: {ship:?}");
    assert!(ship.equipped.contains(&part_id), "{ship:?}");
    let hung = format!("ShipPart_{part_id:03}");
    assert!(ship.hung.contains(&hung), "{hung}: {ship:?}");
    let saved_row = start_rows.last().expect("the hub's start saved");
    for done in [
        "Level_213_Tutorial",
        "Level_214_Tutorial_2",
        "Level_201_Rescue_the_Hermit",
        "Level_205_Pirate_Cards",
    ] {
        assert!(
            guacamole::story_save::done(saved_row, done),
            "{done} done in the save"
        );
    }
    // Its first visit's intro to its end, then its way on as after 201:
    // Cali's question no, Flynn's yes, which asks the level after 205.
    let intro = hub.placement("CS_Intro_Controller");
    while !hub.vm.removed(intro) {
        assert!(hub.steps < 6000, "the hub's intro never ended");
        saved(
            &mut hub,
            &mut session,
            HUB_1,
            &mut hub_stops,
            &mut start_rows,
            [false; 4],
        );
    }
    let cali = hub_talk(&mut hub, &mut hub_stops, Vec3::from_array(BY_CALI), false);
    println!("Cali: {cali:?}");
    assert!(hub.world.level_change().is_none());
    let flynn = hub_talk(&mut hub, &mut hub_stops, Vec3::from_array(BY_FLYNN), true);
    let change = hub.world.level_change().cloned();
    println!("Flynn: {flynn:?}; the level change {change:?}");
    assert_eq!(cali, [Some("03_Cali_WantToTry?".to_owned())]);
    assert_eq!(flynn, [Some("208_Flynn_YES/NO_string".to_owned())]);
    let change = change.expect("Flynn's yes changes level");
    assert_eq!(change.name, NEXT_LEVEL);
    assert!(hub_stops.is_empty(), "{hub_stops:#?}");
    println!(
        "205 {steps_205} steps, the hub {} steps; {:.1} s; load at end: {}",
        hub.steps,
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// Flynn at the helm and Cali on the main deck of the hub's first stage,
/// where a player talks to each (`giants_hub`'s).
const BY_FLYNN: [f32; 3] = [0.10, -4.64, 47.5];
const BY_CALI: [f32; 3] = [-10.30, -12.61, 16.91];
/// The adventure after 205 in the disc's order, by its archive.
const NEXT_LEVEL: &str = "level_208_ice";

/// The hero set down at `at`, then the talk button pressed every 20 steps
/// until a cutscene starts, and the steps run until it ends or the run
/// changes level, each question answered `yes` as the TV's modal answers
/// it, 90 steps on (`giants_hub`'s `talk`): the questions asked.
fn hub_talk(run: &mut Run, stops: &mut Vec<String>, at: Vec3, yes: bool) -> Vec<Option<String>> {
    run.put(at, 0.0);
    let mut asked = Vec::new();
    let (mut began, mut read) = (false, 0);
    for k in 0..3600u32 {
        still(run, stops, [false, false, false, !began && k % 20 == 0]);
        let cs = cutscene_name(run);
        began |= cs.is_some();
        if let Some(p) = guacamole::prompt::up(&run.vm, &run.world) {
            read += 1;
            if read < 90 {
                continue;
            }
            read = 0;
            asked.push(match p.question {
                guac_script::Value::Object(o) => run.vm.program().name_of(o).map(str::to_owned),
                _ => None,
            });
            assert!(
                run.with_host(|vm, host| guacamole::prompt::answer(vm, host, &p, yes))
                    .unwrap_or_else(|h| panic!("the answer: {h}"))
            );
        }
        if (began && cs.is_none()) || run.world.level_change().is_some() {
            break;
        }
    }
    still(run, stops, [false; 4]);
    asked
}

/// Where the hero has stood every quarter second over AS.325's stretch, for
/// the Mac's driver to follow, and where each of its legs ended (the
/// trail's length then, the leg's name).
#[derive(Default)]
struct Trail(Vec<Vec3>, Vec<(usize, &'static str)>);

impl Trail {
    fn note(&mut self, run: &Run) {
        if run.steps.is_multiple_of(15) {
            self.0.push(run.hero().pivot);
        }
    }

    fn mark(&mut self, run: &Run, leg: &'static str) {
        self.0.push(run.hero().pivot);
        self.1.push((self.0.len(), leg));
    }
}

/// Cutscenes waited out, a prompt's question answered yes as the TV's modal
/// answers it, and Fangs' game stood in won (`level_205::card_house_stand_in`)
/// before the step, but in a run that plays card games, whose quit must stay
/// a quit (the as-cards-game review: the stand-in turned a played quit into
/// a win and opened the gate): whether the step was the scene's.
fn scene_step(
    run: &mut Run,
    stops: &mut Vec<String>,
    scenes: &mut Vec<(u32, String)>,
    stood_in: &mut u32,
) -> bool {
    if let Some(p) = guacamole::prompt::up(&run.vm, &run.world) {
        assert!(
            run.with_host(|vm, host| guacamole::prompt::answer(vm, host, &p, true))
                .unwrap_or_else(|h| panic!("the answer: {h}"))
        );
    }
    if !run.world.card_streams.plays_games()
        && guacamole::level_205::card_house_stand_in(&mut run.vm, &mut run.world, LEVEL)
    {
        *stood_in += 1;
    }
    if let Some(cs) = cutscene_name(run) {
        if scenes.last().is_none_or(|(_, n)| *n != cs) {
            scenes.push((run.steps, cs));
        }
        still(run, stops, [false; 4]);
        return true;
    }
    if guacamole::anchors::scene_holds(&run.vm) {
        still(run, stops, [false; 4]);
        return true;
    }
    false
}

/// The stick held toward each of `points` (x, z) in turn until he's within
/// 0.7 m of it across the ground, cutscenes waited out: whether he came to
/// the last within `cap` steps a point.
fn go_by(
    run: &mut Run,
    stops: &mut Vec<String>,
    scenes: &mut Vec<(u32, String)>,
    trail: &mut Trail,
    points: &[(f32, f32)],
    cap: u32,
) -> bool {
    let mut stood_in = 0;
    for &(x, z) in points {
        let mut there = false;
        for _ in 0..cap {
            trail.note(run);
            if scene_step(run, stops, scenes, &mut stood_in) {
                continue;
            }
            let me = run.hero().pivot;
            let (dx, dz) = (x - me.x, z - me.z);
            if dx.hypot(dz) < 0.7 {
                there = true;
                break;
            }
            run.bench.view = dx.atan2(dz).to_degrees();
            run.bench.hold_view = true;
            step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        }
        if !there {
            println!("!! short of ({x}, {z}) at {}", run.hero().pivot);
            return false;
        }
    }
    true
}

/// Over the flood's cells ([`way_to`]) to within 0.7 m of the cell nearest
/// `to`, which must lie within `near` m of it.
fn walk_to(
    run: &mut Run,
    stops: &mut Vec<String>,
    scenes: &mut Vec<(u32, String)>,
    trail: &mut Trail,
    to: Vec3,
    near: f32,
) {
    walk_until(run, stops, scenes, trail, to, near, &|_| false);
}

/// [`walk_to`], over early once `stop` holds (a room's door taking him out).
fn walk_until(
    run: &mut Run,
    stops: &mut Vec<String>,
    scenes: &mut Vec<(u32, String)>,
    trail: &mut Trail,
    to: Vec3,
    near: f32,
    stop: &dyn Fn(&Run) -> bool,
) {
    walk_until_tapping(run, stops, scenes, trail, to, near, stop, false);
}

/// [`walk_until`], △ tapped every 20 steps on the way when `tap` holds: a
/// thing that answers △ once he's in its reach (the galleon's cannon) says
/// when he's there, not a cell picked for the walk (openspec AS.2214).
#[allow(clippy::too_many_arguments)]
fn walk_until_tapping(
    run: &mut Run,
    stops: &mut Vec<String>,
    scenes: &mut Vec<(u32, String)>,
    trail: &mut Trail,
    to: Vec3,
    near: f32,
    stop: &dyn Fn(&Run) -> bool,
    tap: bool,
) {
    let (way, off) = way_to(run, run.hero().pivot, to);
    // A Giant's nearest cell lies his body's extra reach farther off a
    // solid (openspec AS.1879).
    assert!(
        off < near + wider_than_eruptor(run),
        "{to} is {off:.1} m off any walk from {}",
        run.hero().pivot
    );
    // The stick on the first cell 1.5 m off past the nearest of the next
    // six, as [`walk`] aims.
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    // There within 0.7 m of the way's last cell, and a Giant his body's
    // extra reach farther (openspec AS.1879): the cells nearest a solid
    // (the galleon's cannon) are a small hero's, and the original's proxy
    // holds Tree Rex's 2.08 m capsule 1.22 m farther off it than Eruptor's
    // sphere (AS.1872's oracle read).
    let there = 0.7 + wider_than_eruptor(run);
    let (mut next, mut stood_in) = (0, 0);
    for k in 0..8000u32 {
        trail.note(run);
        if scene_step(run, stops, scenes, &mut stood_in) {
            continue;
        }
        let at = run.hero().pivot;
        if flat(at, *way.last().unwrap()) < there || stop(run) {
            return;
        }
        next = (next..(next + 6).min(way.len()))
            .min_by(|a, b| flat(at, way[*a]).total_cmp(&flat(at, way[*b])))
            .unwrap();
        let aim = way[next..]
            .iter()
            .find(|c| flat(at, **c) > 1.5)
            .unwrap_or(way.last().unwrap());
        run.bench.view = (aim.x - at.x).atan2(aim.z - at.z).to_degrees();
        run.bench.hold_view = true;
        step(
            run,
            stops,
            Stick::new(0.0, 1.0),
            [false, false, false, tap && k % 20 == 10],
        );
    }
    panic!(
        "toward {to}: at {}, in {:?} (held {}), scenes {scenes:?}",
        run.hero().pivot,
        cutscene_name(run),
        guacamole::anchors::scene_holds(&run.vm)
    );
}

/// △ tapped every 20 steps until `done` holds or `cap` steps pass: whether
/// it held.
fn tap_until(
    run: &mut Run,
    stops: &mut Vec<String>,
    cap: u32,
    done: &dyn Fn(&Run) -> bool,
) -> bool {
    for k in 0..cap {
        if done(run) {
            return true;
        }
        still(run, stops, [false, false, false, k % 20 == 10]);
    }
    done(run)
}

/// A push block shoved along `heading` (degrees, the stick's) as a kid
/// pushes it, the stick held at a point 3 m past it, until `done` holds:
/// how many moves it made.
fn shove(
    run: &mut Run,
    stops: &mut Vec<String>,
    trail: &mut Trail,
    block: &str,
    heading: f32,
    done: &dyn Fn(&Run) -> bool,
) -> u32 {
    let h = run.placed(block).0;
    let along = Vec3::new(heading.to_radians().sin(), 0.0, heading.to_radians().cos());
    let (mut moves, mut was) = (0, false);
    for _ in 0..1500 {
        trail.note(run);
        if done(run) {
            break;
        }
        let aim = run.world.actor(h).unwrap().position + along * 3.0;
        let me = run.hero().pivot;
        run.bench.view = (aim.x - me.x).atan2(aim.z - me.z).to_degrees();
        run.bench.hold_view = true;
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        let now = behaviour(run, block).starts_with("2.");
        moves += u32::from(now && !was);
        was = now;
    }
    for _ in 0..30 {
        still(run, stops, [false; 4]);
    }
    moves
}

/// Blobbers' crane's wheel, from the ground west of the crane up the north
/// steps onto its deck, and back.
const UP_TO_THE_WHEEL: [(f32, f32); 6] = [
    (50.0, 139.0),
    (56.0, 139.0),
    (60.0, 138.5),
    (60.0, 136.0),
    (57.0, 133.0),
    (54.5, 131.6),
];
const DOWN_FROM_THE_WHEEL: [(f32, f32); 6] = [
    (57.0, 133.0),
    (60.0, 136.0),
    (60.0, 138.5),
    (56.0, 139.0),
    (50.0, 139.0),
    (47.0, 133.0),
];

/// Every enemy Setup_002's sets name, and its heavy elf.
const SETUP_002_FOES: [&str; 15] = [
    "Enemy_Chompy(1)",
    "Enemy_Chompy(2)",
    "Enemy_Chompy(3)",
    "Enemy_Chompy(4)",
    "Enemy_Chompy(5)",
    "Enemy_Chompy(6)",
    "Enemy_Chompy(7)",
    "Enemy_Chompy(8)",
    "Enemy_Chompy(9)",
    "Enemy_Chompy(10)",
    "Enemy_Chompy(11)",
    "Enemy_Chompy(12)",
    "Enemy_Elf_Heavy_S2(1)",
    "Enemy_Elf_Lobber(3)",
    "Enemy_Elf_Lobber(4)",
];

/// The armored Chompy and the market's three, whom its intro sets on him.
const MARKET_FOES: [&str; 4] = [
    "Enemy_Chompy(13)",
    "Enemy_Chompy(14)",
    "Enemy_Chompy(15)",
    "Enemy_Chompy(16)",
];

/// The crane's facing now, 0-360.
fn crane(run: &Run) -> f32 {
    facing(run, "Crane(2)").rem_euclid(360.0)
}

/// Whether the hero carries a key (its pickup grabbed by the player).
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

/// Level 205 from its start to the card house's door, as
/// [`level_205s_way_on_from_the_first_yard_ends_setup_002`] walks it: over
/// the crane, the first yard fought, the key ledge, the market, the crane's
/// blocks and Setup_002's yard to where the pirate with the key ran in.
/// The run, its stops, the scenes seen, the trail and the top-ups.
fn to_the_card_house() -> AtTheCardHouse {
    to_the_card_house_with(setup())
}

/// [`to_the_card_house`] on `setup` (openspec AS.1320: a spare linked to
/// swap in at the house).
fn to_the_card_house_with(setup: Setup) -> AtTheCardHouse {
    let mut stops = Vec::new();
    let mut run = joined_205_with(&mut stops, setup);
    let mut scenes = over_the_crane(&mut run, &mut stops);
    let (_, goal) = run.placed("Setup_001_Trigger(2)");
    let yard = fight(
        &mut run,
        &mut stops,
        "Setup_001_Controller",
        &YARD_FOES,
        goal,
        8000,
    );
    assert!(yard.ended, "the first yard: {:?}", yard.log);
    scenes.extend(yard.scenes.iter().cloned());
    println!("the first yard over at step {}", run.steps);
    let mut trail = Trail::default();
    let mut topups = yard.topups.clone();
    trail.mark(&run, "yard-end");

    // The jump pad, laid once the five are gone, throws him up onto the
    // key ledge.
    let pad = run.placed("PvP_JumpPad_SUPER(8)").0;
    let pad_range = |run: &Run| run.world.actor(pad).map(|a| a.range);
    assert_eq!(pad_range(&run), Some(0.0), "no pad before");
    walk_to(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(88.7, 17.8, 170.0),
        1.5,
    );
    // Its pan to the pad, then it goes.
    let pan_from = run.steps;
    let mut stood_in = 0;
    for _ in 0..600 {
        if behaviour(&run, "SpecialJumpPadActivator_For_JumpPad08") == "removed" {
            break;
        }
        if !scene_step(&mut run, &mut stops, &mut scenes, &mut stood_in) {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    println!("the pad's activator done {} steps on", run.steps - pan_from);
    assert_eq!(
        behaviour(&run, "SpecialJumpPadActivator_For_JumpPad08"),
        "removed",
        "the pad's activator done"
    );
    assert_eq!(pad_range(&run), Some(230.0), "the pad laid");
    trail.mark(&run, "pad");
    let below = run.hero().pivot.y;
    run.bench.view = 180.0;
    run.bench.hold_view = true;
    for _ in 0..240 {
        trail.note(&run);
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    let ledge = run.hero().pivot;
    println!("thrown from {below:.2} up to {ledge} at step {}", run.steps);
    assert!(ledge.y > below + 3.0, "up on the ledge: {ledge}");
    trail.mark(&run, "ledge");
    assert!(key_held(&run), "the first key taken");

    // Off the ledge to the door west of the yard: △ turns the key and it
    // opens.
    run.bench.view = 0.0;
    for _ in 0..90 {
        trail.note(&run);
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    walk_to(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(71.2, 17.85, 173.5),
        1.5,
    );
    trail.mark(&run, "door");
    assert!(
        tap_until(&mut run, &mut stops, 900, &|r| behaviour(
            r,
            "Door_Template(3)"
        ) == "done"),
        "the key door open: {}",
        behaviour(&run, "Door_Template(3)")
    );
    assert!(!key_held(&run), "the key in its lock");
    println!("the key door open at step {}", run.steps);

    trail.mark(&run, "door-open");
    // The market: the armored Chompy's intro, then its Chompies fought on
    // the way to the crane.
    walk_to(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(64.2, 20.6, 158.7),
        1.5,
    );
    let west_of_crane = Vec3::new(47.2, 21.12, 133.06);
    trail.mark(&run, "market");
    let market = fight_to(
        &mut run,
        &mut stops,
        "IGC_Armored_Chompy",
        &MARKET_FOES,
        west_of_crane,
        9000,
        &|r: &Run| {
            let me = r.hero().pivot;
            MARKET_FOES
                .iter()
                .all(|n| matches!(behaviour(r, n).as_str(), "removed" | "asleep"))
                && Vec3::new(me.x - west_of_crane.x, 0.0, me.z - west_of_crane.z).length() < 1.5
        },
    );
    scenes.extend(market.scenes.iter().cloned());
    topups.extend(market.topups.iter().copied());
    trail.0.extend(market.trail.iter().copied());
    assert!(market.ended, "the market: {:?}", market.log);
    assert!(
        scenes.iter().any(|(_, n)| n == "205_IGC_Armored_Chompy"),
        "the armored Chompy's intro: {scenes:?}"
    );
    println!("by the crane at step {}", run.steps);

    trail.mark(&run, "crane-west");
    // Blobbers' crane: south, the block aboard, west, the block off into
    // the channel, south again, the far block into the channel there.
    assert_eq!(crane(&run), 270.0, "the boat lies west");
    let turn = |run: &mut Run,
                stops: &mut Vec<String>,
                scenes: &mut Vec<(u32, String)>,
                trail: &mut Trail,
                to: f32| {
        assert!(
            go_by(run, stops, scenes, trail, &UP_TO_THE_WHEEL, 900),
            "at the wheel"
        );
        trail.mark(
            run,
            if to == 180.0 {
                "wheel-south"
            } else {
                "wheel-west"
            },
        );
        assert!(
            tap_until(run, stops, 900, &|r| crane(r) == to
                && behaviour(r, "Crane(2)").starts_with("turned")),
            "the crane turned to {to}: {}",
            crane(run)
        );
        assert_eq!(
            facing(run, "Crane_Head(1)").rem_euclid(360.0),
            to,
            "its mast with it"
        );
        assert!(
            go_by(run, stops, scenes, trail, &DOWN_FROM_THE_WHEEL, 900),
            "down from the wheel"
        );
        trail.mark(run, "down");
    };
    turn(&mut run, &mut stops, &mut scenes, &mut trail, 180.0);
    assert!(go_by(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        &[(49.7, 117.0)],
        900
    ));
    trail.mark(&run, "block-1");
    let aboard = shove(
        &mut run,
        &mut stops,
        &mut trail,
        "Push_Block_Template(1)",
        180.0,
        &|r| {
            r.at("Push_Block_Template(1)").z < 108.5
                && behaviour(r, "Push_Block_Template(1)").starts_with("1.")
        },
    );
    trail.mark(&run, "pushed-1");
    let on_boat = run.at("Push_Block_Template(1)");
    println!("the block aboard at {on_boat} in {aboard} moves");
    assert!(on_boat.z < 108.5, "aboard: {on_boat}");
    assert!(go_by(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        &[(47.0, 125.0), (47.0, 133.0)],
        900
    ));
    turn(&mut run, &mut stops, &mut scenes, &mut trail, 270.0);
    assert_eq!(
        behaviour(&run, "Push_Block_Template(1)"),
        "asleep",
        "carried off"
    );
    // The crate that draws the block riding the boat went west with it.
    let crate_z = run.at("FAke_Block(2)").z;
    assert!(
        crate_z > 125.0,
        "the riding crate carried west: z {crate_z}"
    );
    assert!(
        behaviour(&run, "Push_Block_Template(2)").starts_with("1."),
        "at the boat's west end: {}",
        behaviour(&run, "Push_Block_Template(2)")
    );
    assert!(go_by(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        &[(40.0, 131.0), (31.5, 130.7)],
        900
    ));
    trail.mark(&run, "block-2");
    let off_west = shove(
        &mut run,
        &mut stops,
        &mut trail,
        "Push_Block_Template(2)",
        270.0,
        &|r| r.at("Push_Block_Template(2)").y < 18.5,
    );
    trail.mark(&run, "pushed-2");
    let west = run.at("Push_Block_Template(2)");
    println!("the block in the west channel at {west} in {off_west} moves");
    assert!(west.y < 18.5, "in the channel: {west}");
    assert!(go_by(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        &[(24.0, 130.7), (31.0, 130.7), (40.0, 131.0), (47.0, 133.0)],
        900
    ));
    turn(&mut run, &mut stops, &mut scenes, &mut trail, 180.0);
    assert!(go_by(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        &[(49.7, 116.0), (49.7, 111.0), (49.7, 102.5)],
        900
    ));
    trail.mark(&run, "block-7");
    let into = shove(
        &mut run,
        &mut stops,
        &mut trail,
        "Push_Block_Template(7)",
        180.0,
        &|r| behaviour(r, "Push_Block_Template(7)") == "special - push block inactive",
    );
    trail.mark(&run, "pushed-7");
    let south = run.at("Push_Block_Template(7)");
    println!(
        "the far block in the channel at {south} in {into} moves, step {}",
        run.steps
    );
    assert_eq!(
        behaviour(&run, "Push_Block_Template(7)"),
        "special - push block inactive"
    );

    // Setup_002's yard: its first Chompies fought as they come, the pirate
    // with the key off into the card house, its door swung open for him.
    let door = Vec3::new(39.5, 26.3, 53.5);
    let part_1 = &SETUP_002_FOES[..6];
    let yard_2 = fight_to(
        &mut run,
        &mut stops,
        "Setup_002_Controller",
        part_1,
        door,
        9000,
        &|r: &Run| {
            let me = r.hero().pivot;
            behaviour(r, "Fake_Card_Pirate_1") == "removed"
                && Vec3::new(me.x - door.x, 0.0, me.z - door.z).length() < 1.5
        },
    );
    scenes.extend(yard_2.scenes.iter().cloned());
    topups.extend(yard_2.topups.iter().copied());
    trail.0.extend(yard_2.trail.iter().copied());
    assert!(yard_2.ended, "to the card house: {:?}", yard_2.log);
    let woke = yard_2
        .log
        .iter()
        .find(|e| e.1 == "Setup_002_Controller" && e.2 == "wait")
        .map(|e| e.0);
    println!(
        "Setup_002 waiting from step {woke:?}; at the card house at step {}",
        run.steps
    );
    assert!(woke.is_some(), "Setup_002 woke: {:?}", yard_2.log);
    AtTheCardHouse {
        run,
        stops,
        scenes,
        trail,
        topups,
    }
}

/// [`to_the_card_house`]'s run where it ends.
struct AtTheCardHouse {
    run: Run,
    stops: Vec<String>,
    scenes: Vec<(u32, String)>,
    trail: Trail,
    topups: Vec<(u32, f32)>,
}

/// openspec AS.325: level 205 from its first yard to Setup_002's end, each
/// thing on the way worked by its own trigger. Over the crane (AS.283) and
/// through Setup_001 (AS.305); the five gone, the jump pad below the key
/// ledge throws him up onto it and he takes the first key; off the ledge
/// the key opens the door west of the yard; in the market the armored
/// Chompy's intro plays and its Chompies are fought; at Blobbers' crane the
/// wheel turns the boat south, the block by it is pushed aboard, the boat
/// turned west carries it and it's pushed off the far end into the
/// channel, and turned south again the boat bridges the gap and the block
/// past it is pushed into the channel there; in Setup_002's yard the
/// pirate with the key runs into the card house, its door opening for him;
/// in the house Fangs' intro plays, his game is stood in won (the TV has
/// no card game, AS.329), his outro plays and the gate before the key
/// lowers, and the key taken, the gate by the door; carried back to the
/// yard the key sets Setup_002's fight off, which ends with its
/// controller. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_way_on_from_the_first_yard_ends_setup_002() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let AtTheCardHouse {
        mut run,
        mut stops,
        mut scenes,
        mut trail,
        mut topups,
    } = to_the_card_house();

    trail.mark(&run, "card-house");
    // Into the card house: Fangs' intro, his game (stood in won), his
    // outro, the gate before the key down.
    let mut stood_in = 0;
    for _ in 0..600 {
        trail.note(&run);
        if run.hero().pivot.y < -300.0 {
            break;
        }
        run.bench.view = (38.7f32 - run.hero().pivot.x)
            .atan2(51.2 - run.hero().pivot.z)
            .to_degrees();
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    assert!(
        run.hero().pivot.y < -300.0,
        "in the card house: {}",
        run.hero().pivot
    );
    let by_fangs = Vec3::new(377.0, -304.4, 288.3);
    let mut lowered = false;
    for k in 0..6000u32 {
        trail.note(&run);
        if behaviour(&run, "Spike_Gate_Wooden_Template(2)").starts_with("spikes in down") {
            lowered = true;
            break;
        }
        if scene_step(&mut run, &mut stops, &mut scenes, &mut stood_in) {
            continue;
        }
        let me = run.hero().pivot;
        let (dx, dz) = (by_fangs.x - me.x, by_fangs.z - me.z);
        if dx.hypot(dz) < 1.0 {
            still(&mut run, &mut stops, [false, false, false, k % 20 == 10]);
        } else {
            run.bench.view = dx.atan2(dz).to_degrees();
            step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
        }
    }
    println!(
        "the key's gate down {lowered} at step {}, stood in {stood_in}",
        run.steps
    );
    assert!(
        lowered,
        "the gate before the key: {}",
        behaviour(&run, "Spike_Gate_Wooden_Template(2)")
    );
    assert_eq!(stood_in, 1, "his game stood in once");
    // The card game's streams link beside 205 (openspec AS.364), and the
    // TV's quit the stand-in turned asked none of them (AS.364's review).
    // The level's two hats link beside them (openspec AS.2104).
    assert_eq!(
        run.world
            .card_streams
            .units
            .iter()
            .filter(|(a, _)| !guacamole::hats::is_hat(a))
            .count(),
        guacamole::card_game::STREAMS.len() + guacamole::card_game::stones().len()
    );
    assert!(
        run.world.card_streams.joined.is_empty(),
        "{:?}",
        run.world.card_streams.joined
    );
    assert_eq!(behaviour(&run, "Gate_Killer"), "removed");
    for scene in ["Casino Pirate Intro", "Casino Pirate Outro"] {
        assert!(
            scenes.iter().any(|(_, n)| n == scene),
            "{scene}: {scenes:?}"
        );
    }
    // The key, then out past the gate by the door.
    walk_to(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(357.5, -304.3, 286.2),
        1.5,
    );
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(key_held(&run), "the card house's key taken");
    // The second gate killer goes with the key taken, and the door's gate
    // with it; it isn't listed: the walk is the same to the step
    // with it listed or not.
    assert_eq!(
        behaviour(&run, "Gate_Killer(1)"),
        "removed",
        "the door's gate let go"
    );
    walk_until(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(405.0, -304.4, 278.8),
        1.5,
        &|r| r.hero().pivot.y > 0.0,
    );
    for _ in 0..900 {
        trail.note(&run);
        if run.hero().pivot.y > 0.0 {
            break;
        }
        let me = run.hero().pivot;
        run.bench.view = (407.2 - me.x).atan2(278.76 - me.z).to_degrees();
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(
        run.hero().pivot.y > 0.0,
        "out of the card house: {}",
        run.hero().pivot
    );
    assert!(key_held(&run), "the key carried out");
    println!(
        "out with the key at {} at step {}",
        run.hero().pivot,
        run.steps
    );

    // Back in the yard with the key: Setup_002's fight to its end.
    let (_, far) = run.placed("Setup_002_Trigger(1)");
    let fight_2 = fight(
        &mut run,
        &mut stops,
        "Setup_002_Controller",
        &SETUP_002_FOES,
        far,
        12000,
    );
    scenes.extend(fight_2.scenes.iter().cloned());
    topups.extend(fight_2.topups.iter().copied());
    trail.0.extend(fight_2.trail.iter().copied());
    for (step, n, b) in &fight_2.log {
        println!("  {step} {n} {b}");
    }
    println!("scenes {scenes:?}");
    println!(
        "over at step {}, ended {}; top-ups {topups:?}, lowest health {:?}; {:.1} s",
        run.steps,
        fight_2.ended,
        fight_2.lowest,
        started.elapsed().as_secs_f64()
    );
    let t: Vec<String> = trail
        .0
        .iter()
        .map(|p| format!("{:.2},{:.2},{:.2}", p.x, p.y, p.z))
        .collect();
    println!("TRAIL {}", t.join(";"));
    let m: Vec<String> = trail.1.iter().map(|(i, n)| format!("{i}:{n}")).collect();
    println!("MARKS {}", m.join(";"));
    println!("the card house's key still carried: {}", key_held(&run));
    assert!(
        fight_2.ended,
        "Setup_002's fight never ended: {:?}",
        fight_2.log
    );
    for n in [
        "Enemy_Elf_Lobber(3)",
        "Enemy_Elf_Lobber(4)",
        "Enemy_Elf_Heavy_S2(1)",
    ] {
        assert_eq!(behaviour(&run, n), "removed", "{n}");
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The beds [`BEDS`] holds started at or after `from`, by name.
fn beds_from(from: u32) -> Vec<(u32, String)> {
    BEDS.with_borrow(|beds| {
        beds.iter()
            .filter(|(at, _, _)| *at >= from)
            .map(|(at, n, _)| (*at, n.clone()))
            .collect()
    })
}

/// The dynamic sound controller's flag `name` (the combat watchers' `in
/// combat`), as an int.
fn sound_flag(run: &Run, name: &str) -> Option<i32> {
    let id = run.placement("dynamic_sound_controller_205");
    match run.vm.value(run.vm.local(id, name)?) {
        guac_script::Value::Int(i) => Some(i),
        _ => None,
    }
}

/// openspec AS.289: level 205's own sound scripts play its music, as a kid
/// meets it. At the start the intro scene's track with the night's
/// ambience, the gameplay intro once the intro hands him over, the ship's
/// wind on the boat. At the first yard the first combat watcher wakes
/// before its fight and marks the controller in combat, its scripts'
/// transition to combat keeping the music as it is; the five beaten, it
/// takes itself off on the thin explore bed, out of combat. Then into the
/// house by the yard (`Interior_Controller_2`) at its door: the inside bed
/// and the house's ambience. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_music_follows_its_start_its_first_fight_and_an_interior() {
    println!("load at start: {}", load());
    BEDS.with_borrow_mut(Vec::clear);
    let mut stops = Vec::new();
    let mut run = joined_205(&mut stops);
    over_the_crane(&mut run, &mut stops);
    let to_yard = beds_from(0);
    println!("to the yard {to_yard:?}");
    let first =
        |beds: &[(u32, String)], name: &str| beds.iter().find(|(_, n)| n == name).map(|b| b.0);
    // The intro's track and the night's ambience from the start, the
    // gameplay intro once the intro is skipped (by step 140), the ship's
    // wind on the boat.
    assert!(first(&to_yard, "mu_205_intro_igc").is_some_and(|s| s <= 10));
    assert!(first(&to_yard, "am_night_exterior").is_some_and(|s| s <= 10));
    let gameplay = first(&to_yard, "mu_205_v2_intro_gameplay");
    assert!(
        gameplay.is_some_and(|s| (100..400).contains(&s)),
        "{gameplay:?}"
    );
    assert!(first(&to_yard, "am_windy_night_on_ship").is_some());

    let watcher = "combat_watcher_1 (town entrance)";
    let in_combat_before = sound_flag(&run, "in combat");
    let watching_before = behaviour(&run, watcher);
    let at_yard = run.steps;
    let (_, goal) = run.placed("Setup_001_Trigger(2)");
    let fought = fight(
        &mut run,
        &mut stops,
        "Setup_001_Controller",
        &YARD_FOES,
        goal,
        8000,
    );
    let first_awake = fought
        .log
        .iter()
        .find(|(_, n, b)| n.starts_with("Enemy_") && b != "asleep")
        .map(|e| e.0);
    let last_off = YARD_FOES.iter().filter_map(|n| fought.removed(n)).max();
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let in_yard = beds_from(at_yard);
    println!(
        "watcher {watching_before} and in combat {in_combat_before:?} at the yard; first awake {first_awake:?}, last off {last_off:?}; beds {in_yard:?}; after, watcher {} and in combat {:?}",
        behaviour(&run, watcher),
        sound_flag(&run, "in combat")
    );
    assert!(fought.ended, "the fight never ended");
    // Woken as he came to the yard, before its fight.
    assert_eq!(watching_before, "watching");
    assert_eq!(in_combat_before, Some(1));
    // The music unchanged through the fight, the thin explore bed as the
    // last foe goes and the watcher with it.
    let last_off = last_off.expect("all five off");
    let explore = first(&in_yard, "mu_205_v2_explore_thin");
    assert!(
        explore.is_some_and(|s| s >= last_off && s <= last_off + 5),
        "{explore:?} against {last_off}"
    );
    assert!(
        in_yard
            .iter()
            .all(|(s, n)| !n.starts_with("mu_") || *s >= last_off),
        "{in_yard:?}"
    );
    assert_eq!(behaviour(&run, watcher), "removed");
    assert_eq!(sound_flag(&run, "in combat"), Some(0));

    // Into the house by the yard at its door.
    let (door, facing) =
        guacamole::interiors::door(&run.world, LEVEL, "Interior_Controller_2").expect("its door");
    run.put(door, facing);
    let at_door = run.steps;
    for k in 0..600u32 {
        let s = if k < 120 {
            let d = (facing - run.bench.view).to_radians();
            Stick::new(-d.sin(), d.cos())
        } else {
            Stick::new(0.0, 0.0)
        };
        step(&mut run, &mut stops, s, [false; 4]);
    }
    let inside = beds_from(at_door);
    println!("inside at {}: {inside:?}", run.hero().pivot);
    assert!(run.hero().pivot.y < -250.0, "in its room");
    assert!(first(&inside, "mu_205_v2_inside").is_some(), "{inside:?}");
    assert!(first(&inside, "am_house_interior").is_some(), "{inside:?}");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Where AS.325's walk ends ([`on_to_setup_002s_end`]): Setup_002's
/// controller gone, the card house's key carried.
struct AtSetup002sEnd {
    run: Run,
    stops: Vec<String>,
    scenes: Vec<(u32, String)>,
    trail: Trail,
    topups: Vec<(u32, f32)>,
}

/// AS.325's walk to Setup_002's controller gone, step for step as
/// `level_205s_way_on_from_the_first_yard_ends_setup_002` walks it (a copy:
/// that test is left as it stands), for the stretch on from there to carry
/// on from: the same run, its state the one that walk leaves.
/// On `setup` (openspec AS.371: [`setup`]'s with a spare linked).
fn on_to_setup_002s_end_with(setup: Setup) -> AtSetup002sEnd {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_205_with(&mut stops, setup);
    let mut scenes = over_the_crane(&mut run, &mut stops);
    let (_, goal) = run.placed("Setup_001_Trigger(2)");
    let yard = fight(
        &mut run,
        &mut stops,
        "Setup_001_Controller",
        &YARD_FOES,
        goal,
        8000,
    );
    assert!(yard.ended, "the first yard: {:?}", yard.log);
    scenes.extend(yard.scenes.iter().cloned());
    println!("the first yard over at step {}", run.steps);
    let mut trail = Trail::default();
    let mut topups = yard.topups.clone();
    trail.mark(&run, "yard-end");

    // The jump pad, laid once the five are gone, throws him up onto the
    // key ledge.
    let pad = run.placed("PvP_JumpPad_SUPER(8)").0;
    let pad_range = |run: &Run| run.world.actor(pad).map(|a| a.range);
    assert_eq!(pad_range(&run), Some(0.0), "no pad before");
    walk_to(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(88.7, 17.8, 170.0),
        1.5,
    );
    // Its pan to the pad, then it goes.
    let pan_from = run.steps;
    let mut stood_in = 0;
    for _ in 0..600 {
        if behaviour(&run, "SpecialJumpPadActivator_For_JumpPad08") == "removed" {
            break;
        }
        if !scene_step(&mut run, &mut stops, &mut scenes, &mut stood_in) {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    println!("the pad's activator done {} steps on", run.steps - pan_from);
    assert_eq!(
        behaviour(&run, "SpecialJumpPadActivator_For_JumpPad08"),
        "removed",
        "the pad's activator done"
    );
    assert_eq!(pad_range(&run), Some(230.0), "the pad laid");
    trail.mark(&run, "pad");
    let below = run.hero().pivot.y;
    run.bench.view = 180.0;
    run.bench.hold_view = true;
    for _ in 0..240 {
        trail.note(&run);
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    let ledge = run.hero().pivot;
    println!("thrown from {below:.2} up to {ledge} at step {}", run.steps);
    assert!(ledge.y > below + 3.0, "up on the ledge: {ledge}");
    trail.mark(&run, "ledge");
    let key_held = |run: &Run| {
        run.world.clones().into_iter().any(|h| {
            run.world.name(h) == "Key Pickup"
                && run.world.actor(h).is_some_and(|a| !a.removed)
                && run
                    .vm
                    .placement_of(h)
                    .and_then(|i| run.vm.behaviour(i))
                    .is_some_and(|b| b == "grabbed by player")
        })
    };
    assert!(key_held(&run), "the first key taken");

    // Off the ledge to the door west of the yard: △ turns the key and it
    // opens.
    let pieces_before = metal_lock_pieces(&run);
    run.bench.view = 0.0;
    for _ in 0..90 {
        trail.note(&run);
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    walk_to(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(71.2, 17.85, 173.5),
        1.5,
    );
    trail.mark(&run, "door");
    assert!(
        tap_until(&mut run, &mut stops, 900, &|r| behaviour(
            r,
            "Door_Template(3)"
        ) == "done"),
        "the key door open: {}",
        behaviour(&run, "Door_Template(3)")
    );
    assert!(!key_held(&run), "the key in its lock");
    println!("the key door open at step {}", run.steps);
    // openspec AS.1121: its metal lock shatters as it opens, its pieces
    // thrown, rather than hanging on in the air by the open door.
    let door = run.at("Door_Template(3)");
    let mut shattered = None;
    for k in 0..240u32 {
        let (showing, pieces) = metal_lock_near(&run, door, 8.0, &pieces_before);
        if showing == 0 && pieces > 0 {
            shattered = Some(k);
            break;
        }
        step(&mut run, &mut stops, Stick::new(0.0, 0.0), [false; 4]);
    }
    println!(
        "its metal lock shattered {shattered:?} steps after it opened: {:?}",
        metal_lock_near(&run, door, 8.0, &pieces_before)
    );
    assert!(
        shattered.is_some(),
        "the metal lock gone and its pieces out: {:?}",
        metal_lock_near(&run, door, 8.0, &pieces_before)
    );

    trail.mark(&run, "door-open");
    // The market: the armored Chompy's intro, then its Chompies fought on
    // the way to the crane.
    walk_to(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(64.2, 20.6, 158.7),
        1.5,
    );
    let west_of_crane = Vec3::new(47.2, 21.12, 133.06);
    trail.mark(&run, "market");
    let market = fight_to(
        &mut run,
        &mut stops,
        "IGC_Armored_Chompy",
        &MARKET_FOES,
        west_of_crane,
        9000,
        &|r: &Run| {
            let me = r.hero().pivot;
            MARKET_FOES
                .iter()
                .all(|n| matches!(behaviour(r, n).as_str(), "removed" | "asleep"))
                && Vec3::new(me.x - west_of_crane.x, 0.0, me.z - west_of_crane.z).length() < 1.5
        },
    );
    scenes.extend(market.scenes.iter().cloned());
    topups.extend(market.topups.iter().copied());
    trail.0.extend(market.trail.iter().copied());
    assert!(market.ended, "the market: {:?}", market.log);
    assert!(
        scenes.iter().any(|(_, n)| n == "205_IGC_Armored_Chompy"),
        "the armored Chompy's intro: {scenes:?}"
    );
    println!("by the crane at step {}", run.steps);

    trail.mark(&run, "crane-west");
    // Blobbers' crane: south, the block aboard, west, the block off into
    // the channel, south again, the far block into the channel there.
    assert_eq!(crane(&run), 270.0, "the boat lies west");
    let turn = |run: &mut Run,
                stops: &mut Vec<String>,
                scenes: &mut Vec<(u32, String)>,
                trail: &mut Trail,
                to: f32| {
        assert!(
            go_by(run, stops, scenes, trail, &UP_TO_THE_WHEEL, 900),
            "at the wheel"
        );
        trail.mark(
            run,
            if to == 180.0 {
                "wheel-south"
            } else {
                "wheel-west"
            },
        );
        assert!(
            tap_until(run, stops, 900, &|r| crane(r) == to
                && behaviour(r, "Crane(2)").starts_with("turned")),
            "the crane turned to {to}: {}",
            crane(run)
        );
        assert_eq!(
            facing(run, "Crane_Head(1)").rem_euclid(360.0),
            to,
            "its mast with it"
        );
        assert!(
            go_by(run, stops, scenes, trail, &DOWN_FROM_THE_WHEEL, 900),
            "down from the wheel"
        );
        trail.mark(run, "down");
    };
    turn(&mut run, &mut stops, &mut scenes, &mut trail, 180.0);
    assert!(go_by(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        &[(49.7, 117.0)],
        900
    ));
    trail.mark(&run, "block-1");
    let aboard = shove(
        &mut run,
        &mut stops,
        &mut trail,
        "Push_Block_Template(1)",
        180.0,
        &|r| {
            r.at("Push_Block_Template(1)").z < 108.5
                && behaviour(r, "Push_Block_Template(1)").starts_with("1.")
        },
    );
    trail.mark(&run, "pushed-1");
    let on_boat = run.at("Push_Block_Template(1)");
    println!("the block aboard at {on_boat} in {aboard} moves");
    assert!(on_boat.z < 108.5, "aboard: {on_boat}");
    assert!(go_by(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        &[(47.0, 125.0), (47.0, 133.0)],
        900
    ));
    turn(&mut run, &mut stops, &mut scenes, &mut trail, 270.0);
    assert_eq!(
        behaviour(&run, "Push_Block_Template(1)"),
        "asleep",
        "carried off"
    );
    // The crate that draws the block riding the boat went west with it.
    let crate_z = run.at("FAke_Block(2)").z;
    assert!(
        crate_z > 125.0,
        "the riding crate carried west: z {crate_z}"
    );
    assert!(
        behaviour(&run, "Push_Block_Template(2)").starts_with("1."),
        "at the boat's west end: {}",
        behaviour(&run, "Push_Block_Template(2)")
    );
    assert!(go_by(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        &[(40.0, 131.0), (31.5, 130.7)],
        900
    ));
    trail.mark(&run, "block-2");
    let off_west = shove(
        &mut run,
        &mut stops,
        &mut trail,
        "Push_Block_Template(2)",
        270.0,
        &|r| r.at("Push_Block_Template(2)").y < 18.5,
    );
    trail.mark(&run, "pushed-2");
    let west = run.at("Push_Block_Template(2)");
    println!("the block in the west channel at {west} in {off_west} moves");
    assert!(west.y < 18.5, "in the channel: {west}");
    assert!(go_by(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        &[(24.0, 130.7), (31.0, 130.7), (40.0, 131.0), (47.0, 133.0)],
        900
    ));
    turn(&mut run, &mut stops, &mut scenes, &mut trail, 180.0);
    assert!(go_by(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        &[(49.7, 116.0), (49.7, 111.0), (49.7, 102.5)],
        900
    ));
    trail.mark(&run, "block-7");
    let into = shove(
        &mut run,
        &mut stops,
        &mut trail,
        "Push_Block_Template(7)",
        180.0,
        &|r| behaviour(r, "Push_Block_Template(7)") == "special - push block inactive",
    );
    trail.mark(&run, "pushed-7");
    let south = run.at("Push_Block_Template(7)");
    println!(
        "the far block in the channel at {south} in {into} moves, step {}",
        run.steps
    );
    assert_eq!(
        behaviour(&run, "Push_Block_Template(7)"),
        "special - push block inactive"
    );

    // Setup_002's yard: its first Chompies fought as they come, the pirate
    // with the key off into the card house, its door swung open for him.
    let door = Vec3::new(39.5, 26.3, 53.5);
    let part_1 = &SETUP_002_FOES[..6];
    let yard_2 = fight_to(
        &mut run,
        &mut stops,
        "Setup_002_Controller",
        part_1,
        door,
        9000,
        &|r: &Run| {
            let me = r.hero().pivot;
            behaviour(r, "Fake_Card_Pirate_1") == "removed"
                && Vec3::new(me.x - door.x, 0.0, me.z - door.z).length() < 1.5
        },
    );
    scenes.extend(yard_2.scenes.iter().cloned());
    topups.extend(yard_2.topups.iter().copied());
    trail.0.extend(yard_2.trail.iter().copied());
    assert!(yard_2.ended, "to the card house: {:?}", yard_2.log);
    let woke = yard_2
        .log
        .iter()
        .find(|e| e.1 == "Setup_002_Controller" && e.2 == "wait")
        .map(|e| e.0);
    println!(
        "Setup_002 waiting from step {woke:?}; at the card house at step {}",
        run.steps
    );
    assert!(woke.is_some(), "Setup_002 woke: {:?}", yard_2.log);

    trail.mark(&run, "card-house");
    // Into the card house: Fangs' intro, his game (stood in won), his
    // outro, the gate before the key down.
    let mut stood_in = 0;
    for _ in 0..600 {
        trail.note(&run);
        if run.hero().pivot.y < -300.0 {
            break;
        }
        run.bench.view = (38.7f32 - run.hero().pivot.x)
            .atan2(51.2 - run.hero().pivot.z)
            .to_degrees();
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    assert!(
        run.hero().pivot.y < -300.0,
        "in the card house: {}",
        run.hero().pivot
    );
    let by_fangs = Vec3::new(377.0, -304.4, 288.3);
    let mut lowered = false;
    for k in 0..6000u32 {
        trail.note(&run);
        if behaviour(&run, "Spike_Gate_Wooden_Template(2)").starts_with("spikes in down") {
            lowered = true;
            break;
        }
        if scene_step(&mut run, &mut stops, &mut scenes, &mut stood_in) {
            continue;
        }
        let me = run.hero().pivot;
        let (dx, dz) = (by_fangs.x - me.x, by_fangs.z - me.z);
        if dx.hypot(dz) < 1.0 {
            still(&mut run, &mut stops, [false, false, false, k % 20 == 10]);
        } else {
            run.bench.view = dx.atan2(dz).to_degrees();
            step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
        }
    }
    println!(
        "the key's gate down {lowered} at step {}, stood in {stood_in}",
        run.steps
    );
    assert!(
        lowered,
        "the gate before the key: {}",
        behaviour(&run, "Spike_Gate_Wooden_Template(2)")
    );
    assert_eq!(stood_in, 1, "his game stood in once");
    // The card game's streams link beside 205 (openspec AS.364), and the
    // TV's quit the stand-in turned asked none of them (AS.364's review).
    // The level's two hats link beside them (openspec AS.2104).
    assert_eq!(
        run.world
            .card_streams
            .units
            .iter()
            .filter(|(a, _)| !guacamole::hats::is_hat(a))
            .count(),
        guacamole::card_game::STREAMS.len() + guacamole::card_game::stones().len()
    );
    assert!(
        run.world.card_streams.joined.is_empty(),
        "{:?}",
        run.world.card_streams.joined
    );
    assert_eq!(behaviour(&run, "Gate_Killer"), "removed");
    for scene in ["Casino Pirate Intro", "Casino Pirate Outro"] {
        assert!(
            scenes.iter().any(|(_, n)| n == scene),
            "{scene}: {scenes:?}"
        );
    }
    // The key, then out past the gate by the door.
    walk_to(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(357.5, -304.3, 286.2),
        1.5,
    );
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(key_held(&run), "the card house's key taken");
    // The second gate killer goes with the key taken, and the door's gate
    // with it; it isn't listed: the walk is the same to the step
    // with it listed or not.
    assert_eq!(
        behaviour(&run, "Gate_Killer(1)"),
        "removed",
        "the door's gate let go"
    );
    walk_until(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(405.0, -304.4, 278.8),
        1.5,
        &|r| r.hero().pivot.y > 0.0,
    );
    for _ in 0..900 {
        trail.note(&run);
        if run.hero().pivot.y > 0.0 {
            break;
        }
        let me = run.hero().pivot;
        run.bench.view = (407.2 - me.x).atan2(278.76 - me.z).to_degrees();
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(
        run.hero().pivot.y > 0.0,
        "out of the card house: {}",
        run.hero().pivot
    );
    assert!(key_held(&run), "the key carried out");
    println!(
        "out with the key at {} at step {}",
        run.hero().pivot,
        run.steps
    );

    // Back in the yard with the key: Setup_002's fight to its end.
    let (_, far) = run.placed("Setup_002_Trigger(1)");
    let fight_2 = fight(
        &mut run,
        &mut stops,
        "Setup_002_Controller",
        &SETUP_002_FOES,
        far,
        12000,
    );
    scenes.extend(fight_2.scenes.iter().cloned());
    topups.extend(fight_2.topups.iter().copied());
    trail.0.extend(fight_2.trail.iter().copied());
    for (step, n, b) in &fight_2.log {
        println!("  {step} {n} {b}");
    }
    println!("scenes {scenes:?}");
    println!(
        "over at step {}, ended {}; top-ups {topups:?}, lowest health {:?}; {:.1} s",
        run.steps,
        fight_2.ended,
        fight_2.lowest,
        started.elapsed().as_secs_f64()
    );
    assert!(
        fight_2.ended,
        "Setup_002's fight never ended: {:?}",
        fight_2.log
    );
    assert!(key_held(&run), "the card house's key carried on");
    AtSetup002sEnd {
        run,
        stops,
        scenes,
        trail,
        topups,
    }
}

/// Setup_003's foes, by its own letters: its heavy elves a to c, its
/// Cyclopes d to i, its lobbers j to l, whose end Cali waits on, then m to
/// o, which wait on the gate's blowing up.
const SETUP_003_FOES: [&str; 15] = [
    "Enemy_Elf_Heavy_S2(2)",
    "Enemy_Elf_Heavy_S2(3)",
    "Enemy_Elf_Heavy_S2(4)",
    "Enemy_Cyclops_Near(1)",
    "Enemy_Cyclops_Near(2)",
    "Enemy_Cyclops_Near(3)",
    "Enemy_Cyclops_Near(4)",
    "Enemy_Cyclops_Near(5)",
    "Enemy_Cyclops_Near(6)",
    "Enemy_Elf_Lobber(5)",
    "Enemy_Elf_Lobber(6)",
    "Enemy_Elf_Lobber(7)",
    "Enemy_Cyclops_Near(7)",
    "Enemy_Cyclops_Near(8)",
    "Enemy_Cyclops_Near(9)",
];

/// Where a hero turns the card house's key in the key gate west of the
/// crane (`Door_Template(6)`), on its east side.
const BY_THE_KEY_GATE: Vec3 = Vec3::new(4.5, 21.1, 133.0);

/// A placement's local `name` as an int (a float's whole part), if it has one.
fn local_int(run: &Run, name: &str, var: &str) -> Option<i32> {
    let id = run.vm.placement_of(run.placed(name).0)?;
    match run.vm.value(run.vm.local(id, var)?) {
        guac_script::Value::Int(i) => Some(i),
        guac_script::Value::Float(f) => Some(f as i32),
        _ => None,
    }
}

/// openspec AS.326: level 205 on from Setup_002's end, each thing on the
/// way worked by its own trigger. Carried on from AS.325's walk (the key in
/// hand, Setup_002's controller gone): the key gate lies past a channel the
/// crane's boat bridges only turned west, so he walks back up to its wheel
/// and turns it west, over the boat and the block in the west channel to
/// the gate, where △ turns the key and it opens; past it, in Setup_003's
/// combat area (its signal face, `CloseDoor`), the gate closes behind him,
/// the controller's foes come out of the house by the galleon and he fights
/// its twelve; with them off Cali's scene at the galleon plays to its end
/// and hands her back at her place, where she waits on the galleon pulled
/// in to the dock, which only a Giant's chain pull does (AS.371), and the
/// controller on the gate's blowing up after it. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_way_on_from_setup_002s_end_to_cali_at_the_galleon() {
    let AtCali {
        at:
            AtSetup002sEnd {
                mut run,
                mut stops,
                scenes,
                trail,
                topups,
            },
        lowest,
        started,
    } = on_to_cali_at_the_galleon(setup());
    walks_on(&mut run, &mut stops);
    println!(
        "over at step {}; top-ups {topups:?}, lowest health {lowest:?}; scenes {scenes:?}; {:.1} s",
        run.steps,
        started.elapsed().as_secs_f64()
    );
    let t: Vec<String> = trail
        .0
        .iter()
        .map(|p| format!("{:.2},{:.2},{:.2}", p.x, p.y, p.z))
        .collect();
    println!("TRAIL {}", t.join(";"));
    let m: Vec<String> = trail.1.iter().map(|(i, n)| format!("{i}:{n}")).collect();
    println!("MARKS {}", m.join(";"));
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Where [`on_to_cali_at_the_galleon`] leaves him, and how the walk went.
struct AtCali {
    at: AtSetup002sEnd,
    /// The hero's lowest health in Setup_003's fight.
    lowest: Option<f32>,
    started: std::time::Instant,
}

/// AS.326's walk on from Setup_002's end on `setup`, as
/// [`level_205s_way_on_from_setup_002s_end_to_cali_at_the_galleon`]
/// asserts it, to Cali handed back at her place after her scene at the
/// galleon, waiting on the galleon pulled in.
fn on_to_cali_at_the_galleon(setup: Setup) -> AtCali {
    let started = std::time::Instant::now();
    let AtSetup002sEnd {
        mut run,
        mut stops,
        mut scenes,
        mut trail,
        mut topups,
    } = on_to_setup_002s_end_with(setup);
    println!(
        "Setup_002's end at step {}, {:.1} s",
        run.steps,
        started.elapsed().as_secs_f64()
    );
    let key_held = |run: &Run| {
        run.world.clones().into_iter().any(|h| {
            run.world.name(h) == "Key Pickup"
                && run.world.actor(h).is_some_and(|a| !a.removed)
                && run
                    .vm
                    .placement_of(h)
                    .and_then(|i| run.vm.behaviour(i))
                    .is_some_and(|b| b == "grabbed by player")
        })
    };
    trail.mark(&run, "setup-002-end");

    // The boat lies south: no walk reaches the gate over the channel west
    // of the crane until it's turned west again.
    assert_eq!(crane(&run), 180.0, "the boat lies south");
    let (_, off) = way_to(&run, run.hero().pivot, BY_THE_KEY_GATE);
    println!("the key gate {off:.1} m off any walk with the boat south");
    assert!(off > 10.0, "the gate reached over the channel: {off}");
    walk_to(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(47.0, 21.1, 133.0),
        1.5,
    );
    trail.mark(&run, "crane-west");
    assert!(
        go_by(
            &mut run,
            &mut stops,
            &mut scenes,
            &mut trail,
            &UP_TO_THE_WHEEL,
            900
        ),
        "at the wheel"
    );
    trail.mark(&run, "wheel-west");
    assert!(
        tap_until(&mut run, &mut stops, 900, &|r| crane(r) == 270.0
            && behaviour(r, "Crane(2)").starts_with("turned")),
        "the crane turned west: {}",
        crane(&run)
    );
    assert!(
        go_by(
            &mut run,
            &mut stops,
            &mut scenes,
            &mut trail,
            &DOWN_FROM_THE_WHEEL,
            900
        ),
        "down from the wheel"
    );
    trail.mark(&run, "down");
    println!("the boat west at step {}", run.steps);
    assert!(key_held(&run), "the key carried on");

    // Over the boat and the block in the west channel to the gate, which
    // reaches for the key: △ turns it and the gate opens.
    walk_to(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        BY_THE_KEY_GATE,
        1.5,
    );
    trail.mark(&run, "key-gate");
    assert!(
        tap_until(&mut run, &mut stops, 900, &|r| behaviour(
            r,
            "Door_Template(6)"
        ) == "done"),
        "the key gate open: {}",
        behaviour(&run, "Door_Template(6)")
    );
    assert!(!key_held(&run), "the key in its lock");
    println!("the key gate open at step {}", run.steps);
    trail.mark(&run, "key-gate-open");

    // Setup_003: in its combat area the gate closes behind him and its foes
    // come out of the house by the galleon; its twelve fought.
    let (_, s3) = run.placed("Setup_003_Trigger(1)");
    let twelve = &SETUP_003_FOES[..12];
    let fight_3 = fight_to(
        &mut run,
        &mut stops,
        "Setup_003_Controller",
        &SETUP_003_FOES,
        s3,
        12000,
        &|r: &Run| twelve.iter().all(|n| behaviour(r, n) == "removed"),
    );
    scenes.extend(fight_3.scenes.iter().cloned());
    topups.extend(fight_3.topups.iter().copied());
    trail.0.extend(fight_3.trail.iter().copied());
    for (step, n, b) in &fight_3.log {
        println!("  {step} {n} {b}");
    }
    assert!(fight_3.ended, "Setup_003's twelve: {:?}", fight_3.log);
    let came_out = fight_3
        .log
        .iter()
        .find(|e| e.1 == "Setup_003_Controller" && e.2.contains("exit the house part 1"))
        .map(|e| e.0);
    println!(
        "Setup_003's foes out of the house from step {came_out:?}; its twelve off at step {}",
        run.steps
    );
    assert!(
        came_out.is_some(),
        "its foes out of the house: {:?}",
        fight_3.log
    );
    assert_eq!(
        local_int(&run, "Door_Template(6)", "reclose"),
        Some(1),
        "the gate closed behind him"
    );

    // Cali's scene at the galleon, to its end; she's handed back at her
    // place, waiting on the galleon pulled in.
    let mut stood_in = 0;
    let (mut began, mut ended) = (None, None);
    for _ in 0..6000 {
        trail.note(&run);
        let playing = cutscene_name(&run).is_some_and(|n| n == "205 encounter at galleon");
        if playing && began.is_none() {
            began = Some(run.steps);
        }
        if began.is_some() && !playing && cutscene_name(&run).is_none() {
            ended = Some(run.steps);
            break;
        }
        if !scene_step(&mut run, &mut stops, &mut scenes, &mut stood_in) {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    println!("Cali's scene at the galleon from step {began:?} to {ended:?}");
    assert!(began.is_some(), "Cali's scene: {scenes:?}");
    assert!(ended.is_some(), "Cali's scene held: {:?}", scene_of(&run));
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert_eq!(
        behaviour(&run, "205_Encounter_At_Galleon_IGC"),
        "removed",
        "her scene over"
    );
    assert_ne!(behaviour(&run, "Cali"), "removed", "Cali handed back");
    let cali = run.at("Cali");
    println!(
        "Cali at {cali}, her state {:?}",
        local_int(&run, "Cali", "speakerinit")
    );
    assert_eq!(
        local_int(&run, "Cali", "speakerinit"),
        Some(4),
        "Cali waiting on the galleon pulled in"
    );
    assert_eq!(
        behaviour(&run, "Setup_003_Controller"),
        "check if gate has been blown up"
    );
    trail.mark(&run, "cali");
    AtCali {
        at: AtSetup002sEnd {
            run,
            stops,
            scenes,
            trail,
            topups,
        },
        lowest: fight_3.lowest,
        started,
    }
}

/// Where a hero takes the chain pull's chain: the peg's first waypoint,
/// where its talk point stands.
const BY_THE_PEG: Vec3 = Vec3::new(-44.67, 25.37, 132.59);

/// From Cali's place after her scene at the galleon to the peg's talk point
/// ([`BY_THE_PEG`]), down the dock (x, z).
const TO_THE_PEG: [(f32, f32); 2] = [(-40.0, 140.0), (BY_THE_PEG.x, BY_THE_PEG.z)];

/// How near the peg Cali waits on the galleon, feet across the ground.
const DOCKED_FT: f32 = 145.0;

/// The galleon's distance from the chain pull's peg across the ground, feet.
fn galleon_off(run: &Run) -> f32 {
    let (g, p) = (run.at("Titan_Chain_Boat"), run.at("TitanChainPeg(1)"));
    (g.x - p.x).hypot(g.z - p.z) / 0.3048
}

/// A field of the peg's `chain data`, if it holds one.
fn chain_data(run: &Run, field: &str) -> Option<guac_script::Value> {
    let id = run.vm.placement_of(run.placed("TitanChainPeg(1)").0)?;
    let data = run.vm.value(run.vm.local(id, "chain data")?);
    run.vm.field(data, field).map(|f| run.vm.value(f))
}

/// The level's hints up now, by their strings.
fn hints_up(run: &Run) -> Vec<guac_script::Value> {
    guacamole::announcements::hints(&run.vm, &run.world)
        .into_iter()
        .map(|l| l.string)
        .collect()
}

/// openspec AS.371: the Giant's chain pull at the galleon, on from AS.370's
/// walk (Cali handed back at her place, waiting on the galleon pulled in),
/// Tree Rex linked beside Eruptor as the TV links every walker. Walked up to
/// the peg's talk point, Eruptor gets the level's need-a-Giant hint, and △
/// and the mash there pull nothing: the chain isn't his, the galleon stays
/// out on the chain. Tree Rex swapped in where he stands takes the chain at
/// △, the mash's prompt goes up and the mash counts to the pull, whose own
/// camera and the chain's pull clip bring the galleon in to the dock on the
/// chain's node, held there; Cali goes on past her state 4. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_galleon_is_pulled_in_by_a_giant_at_its_chain() {
    let AtCali {
        at: AtSetup002sEnd { stops, .. },
        started,
        ..
    } = on_to_the_galleon_in(Setup {
        spare: Some(TREE_REX),
        ..setup()
    });
    println!("{:.1} s", started.elapsed().as_secs_f64());
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// AS.371's walk on from AS.370's ([`on_to_cali_at_the_galleon`]) on
/// `setup` (Tree Rex its spare), as
/// [`level_205s_galleon_is_pulled_in_by_a_giant_at_its_chain`] asserts it:
/// Eruptor refused at the peg, Tree Rex swapped in pulls the galleon in, it
/// held at the dock and Cali on past her state 4. Tree Rex is left in.
fn on_to_the_galleon_in(setup: Setup) -> AtCali {
    let AtCali {
        at:
            AtSetup002sEnd {
                mut run,
                mut stops,
                mut scenes,
                mut trail,
                topups,
            },
        lowest,
        started,
    } = on_to_cali_at_the_galleon(setup);
    println!(
        "Cali waiting at step {}, {:.1} s; the galleon {:.1} ft off the peg at {}",
        run.steps,
        started.elapsed().as_secs_f64(),
        galleon_off(&run),
        run.at("Titan_Chain_Boat")
    );
    assert!(galleon_off(&run) > DOCKED_FT, "the galleon in already");
    assert_ne!(behaviour(&run, "TitanChainPeg(1)"), "asleep", "the peg on");
    println!("from {} to the peg", run.hero().pivot);
    if !go_by(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        &TO_THE_PEG,
        900,
    ) {
        // Held (openspec AS.613: with the idle Chompies running he comes
        // up from Setup_003 on the far side of a wall from the straight
        // line): on round over the flood's cells.
        let at = run.hero().pivot;
        let by: Vec<String> = run
            .world
            .actors()
            .filter(|(_, a)| !a.removed && a.position.distance(at) < 3.0)
            .map(|(h, a)| format!("{} at {}", run.world.name(h), a.position))
            .collect();
        println!("held at {at} short of the peg, within 3 m {by:?}: round by the flood");
        walk_to(
            &mut run,
            &mut stops,
            &mut scenes,
            &mut trail,
            BY_THE_PEG,
            1.5,
        );
    }
    for _ in 0..30 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let toggle = |run: &Run| local_int(run, "TitanChainPeg(1)", "announce toggle");
    let hint = hints_up(&run);
    println!(
        "by the peg at step {}: hints {hint:?}, announced {:?}",
        run.steps,
        toggle(&run)
    );
    assert_eq!(toggle(&run), Some(1), "the need-a-Giant hint announced");
    let need_a_giant = *hint
        .iter()
        .find(|s| matches!(s, guac_script::Value::Object(o) if o.unit == 5))
        .expect("the level's need-a-Giant hint up");

    // Eruptor isn't a Giant: △ and the mash pull nothing.
    let off = galleon_off(&run);
    for k in 0..900u32 {
        still(&mut run, &mut stops, [false, false, false, k % 4 == 2]);
        assert_ne!(toggle(&run), Some(2), "the chain taken by Eruptor");
    }
    println!(
        "Eruptor at the peg 900 steps: hints {:?}, shake {:?}, the galleon {:.1} ft",
        hints_up(&run),
        chain_data(&run, "current shake val"),
        galleon_off(&run)
    );
    assert!(
        hints_up(&run).contains(&need_a_giant),
        "the hint gone for Eruptor"
    );
    assert_eq!(
        chain_data(&run, "current shake val"),
        Some(guac_script::Value::Int(0))
    );
    assert!(chain_data(&run, "animator camera") == Some(guac_script::Value::Null));
    assert!((galleon_off(&run) - off).abs() < 1.0, "the galleon moved");

    // Tree Rex swapped in where he stands: △ takes the chain, the mash
    // pulls.
    run.swap_to().unwrap_or_else(|h| panic!("the swap: {h}"));
    println!("Tree Rex in at step {}", run.steps);
    assert_eq!(run.toy, TREE_REX.toy);
    let (mut took, mut mash_up, mut camera, mut docked, mut on) = (None, None, None, None, None);
    let mut most_shake = 0.0f32;
    // openspec AS.1150: from the chain taken to the pull's own camera (the
    // lock and the mash), the close-up's two dummies apart and the scripts'
    // eye within sight of him, never straight up or down (205's all-sky
    // frame was the look from one dummy onto the other, both left where
    // `Global(38)`'s stood).
    let (mut closest_dummies, mut farthest_eye, mut views) = (f32::MAX, 0.0f32, 0u32);
    for k in 0..4000u32 {
        trail.note(&run);
        if toggle(&run) == Some(2) && took.is_none() {
            took = Some(run.steps);
        }
        let dummy = |field: &str| match chain_data(&run, field) {
            Some(guac_script::Value::Entity(h)) => run.world.actor(h).map(|a| a.position),
            _ => None,
        };
        if took.is_some()
            && camera.is_none()
            && run.world.viewport().scripted()
            && let (Some(from), Some(to)) = (
                dummy("close up camera look from"),
                dummy("close up camera look to"),
            )
        {
            let v = run.world.viewport();
            let eye_off = v.eye.distance(run.hero().pivot);
            closest_dummies = closest_dummies.min(from.distance(to));
            farthest_eye = farthest_eye.max(eye_off);
            views += 1;
            if views == 1 || views % 200 == 0 {
                println!(
                    "step {}: the close-up's look from {from} to {to} ({:.2} m apart), eye {} forward {} {eye_off:.1} m off him",
                    run.steps,
                    from.distance(to),
                    v.eye,
                    v.forward()
                );
            }
            assert_eq!(
                guacamole::viewport::degenerate(
                    v.eye,
                    v.forward(),
                    v.eye + v.forward(),
                    &run.world.onto_itself(),
                ),
                None,
                "the scripts' view looks at nothing at step {}: eye {} forward {}",
                run.steps,
                v.eye,
                v.forward()
            );
            assert!(
                v.forward().y.abs() < 1.0f32.to_radians().cos(),
                "the scripts' view straight up or down at step {}: eye {} forward {}",
                run.steps,
                v.eye,
                v.forward()
            );
        }
        if mash_up.is_none()
            && !guacamole::announcements::gesture_prompts(&run.vm, &run.world).is_empty()
        {
            mash_up = Some(run.steps);
        }
        if let Some(guac_script::Value::Float(f)) = chain_data(&run, "current shake val") {
            most_shake = most_shake.max(f);
        }
        if camera.is_none()
            && chain_data(&run, "animator camera").is_some_and(|v| v != guac_script::Value::Null)
        {
            camera = Some(run.steps);
        }
        if docked.is_none() && galleon_off(&run) < DOCKED_FT {
            docked = Some(run.steps);
        }
        if on.is_none() && local_int(&run, "Cali", "speakerinit").is_some_and(|s| s > 4) {
            on = Some(run.steps);
        }
        if on.is_some() && docked.is_some_and(|d| run.steps > d + 600) {
            break;
        }
        // △ until he's taken the chain, then the mash as a kid mashes it.
        let press = match took {
            None => k % 20 == 10,
            Some(_) => camera.is_none() && k % 4 == 2,
        };
        still(&mut run, &mut stops, [false, false, false, press]);
    }
    println!(
        "took the chain {took:?}, the mash up {mash_up:?} (shake to {most_shake}), the pull's camera {camera:?}, the galleon in {docked:?}, Cali on {on:?} (state {:?}); the galleon {:.1} ft off at {}; hints {:?}",
        local_int(&run, "Cali", "speakerinit"),
        galleon_off(&run),
        run.at("Titan_Chain_Boat"),
        hints_up(&run)
    );
    println!(
        "the scripts' view in the lock and the mash: {views} steps, the close-up's dummies at least {closest_dummies:.2} m apart, the eye at most {farthest_eye:.1} m off him"
    );
    assert!(
        views > 0,
        "no scripts' view with the close-up's dummies in the lock and the mash"
    );
    assert!(
        closest_dummies > 1.0,
        "the close-up looks from a point onto itself: {closest_dummies:.2} m"
    );
    assert!(
        farthest_eye < 30.0,
        "the close-up's eye {farthest_eye:.1} m off him"
    );
    assert!(took.is_some(), "Tree Rex never took the chain");
    assert!(mash_up.is_some(), "no mash prompt");
    assert!(most_shake >= 300.0, "the mash short: {most_shake}");
    assert!(camera.is_some(), "the pull's own camera");
    assert!(
        docked.is_some(),
        "the galleon out: {:.1} ft",
        galleon_off(&run)
    );
    assert!(on.is_some(), "Cali held at her state 4");
    // In for good: the chain holds its pull's end.
    assert!(galleon_off(&run) < DOCKED_FT, "the galleon back out");
    assert!(!hints_up(&run).contains(&need_a_giant), "the hint up still");
    AtCali {
        at: AtSetup002sEnd {
            run,
            stops,
            scenes,
            trail,
            topups,
        },
        lowest,
        started,
    }
}

/// Every placement of the gate south of Setup_003's yard the cannon blows
/// (openspec AS.372): its blocker, its controller, the gate, its padlock
/// and the padlock's four chains (`level_205::GALLEON`).
const THE_GATE: [&str; 8] = [
    "Breakable_Metal_Wall(12)",
    "ChainedGate_Controller(1)",
    "Breakable_Metal_Wall(3)",
    "Padlock_Target_03",
    "Chain_01",
    "Chain_02",
    "Chain_03",
    "Chain_04",
];

/// Setup_003's last three (its Cyclopes m to o) and the markers in its yard
/// its controller sets them at.
const SETUP_003_LAST: [(&str, &str); 3] = [
    ("Enemy_Cyclops_Near(7)", "Setup_003_Marker_M"),
    ("Enemy_Cyclops_Near(8)", "Setup_003_Marker_N"),
    ("Enemy_Cyclops_Near(9)", "Setup_003_Marker_O"),
];

/// The cannon on the galleon's deck: the clone of the cannon's top its push
/// block (`Push_Block_Template(6)`) made, by the block.
fn galleon_cannon(run: &Run) -> Option<guac_script::Handle> {
    let block = run.at("Push_Block_Template(6)");
    run.world.clones().into_iter().find(|h| {
        run.world.name(*h) == "Push_Canon_Art_Top"
            && run
                .world
                .actor(*h)
                .is_some_and(|a| !a.removed && a.position.distance(block) < 8.0)
    })
}

/// A clone's local `name` as an int (a float's whole part), if it has one.
fn clone_int(run: &Run, h: guac_script::Handle, var: &str) -> Option<i32> {
    let id = run.vm.placement_of(h)?;
    match run.vm.value(run.vm.local(id, var)?) {
        guac_script::Value::Int(i) => Some(i),
        guac_script::Value::Float(f) => Some(f as i32),
        _ => None,
    }
}

/// openspec AS.372: level 205 on from the galleon pulled in (AS.371's walk,
/// Tree Rex left in, as a kid who just pulled has him on: the deck's
/// trigger and the cannon take any hero) to Setup_003's end, each thing by
/// its own trigger. Up onto the deck to Cali's trigger there, her pan to
/// the gate plays; △ by the cannon fires it, Cali reads the fire and sets
/// her `pan done`; its ball flies over the bluff into the gate's blocker,
/// which goes, and the gate's controller blows the gate into its pieces and
/// breaks its padlock and chains; Setup_003's last three walk through to
/// their markers in its yard, and beaten, its controller goes. Nothing
/// stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_galleon_fires_its_cannon_and_setup_003_ends() {
    let AtCali {
        at: AtSetup002sEnd { stops, scenes, .. },
        lowest,
        started,
    } = on_to_setup_003s_end(Setup {
        spare: Some(TREE_REX),
        ..setup()
    });
    println!(
        "scenes {scenes:?}; lowest health {lowest:?}; {:.1} s",
        started.elapsed().as_secs_f64()
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.2214: [`level_205s_galleon_fires_its_cannon_and_setup_003_ends`]
/// under another stream of the session's draws (the bench's test-only
/// option, 4): Tree Rex boards where the planner's nearest cell to the
/// cannon lies on its far side; walked to that cell he stalled 5 m off it
/// (AS.2272's waypoint), walked at it with △ tapped the cannon fires.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_galleon_fires_its_cannon_under_another_stream() {
    let AtCali {
        at: AtSetup002sEnd { stops, .. },
        started,
        ..
    } = on_to_setup_003s_end(Setup {
        spare: Some(TREE_REX),
        stream: Some(4),
        ..setup()
    });
    println!("{:.1} s", started.elapsed().as_secs_f64());
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// AS.372's walk on from AS.371's ([`on_to_the_galleon_in`]) on `setup`
/// (Tree Rex its spare), as
/// [`level_205s_galleon_fires_its_cannon_and_setup_003_ends`] asserts it,
/// to Setup_003's controller gone; `lowest` is his lowest health in the
/// last three's fight.
fn on_to_setup_003s_end(setup: Setup) -> AtCali {
    let AtCali {
        at:
            AtSetup002sEnd {
                mut run,
                mut stops,
                mut scenes,
                mut trail,
                mut topups,
            },
        started,
        ..
    } = on_to_the_galleon_in(setup);
    println!(
        "the galleon in at step {}, {:.1} s; Tree Rex at {}",
        run.steps,
        started.elapsed().as_secs_f64(),
        run.hero().pivot
    );
    trail.mark(&run, "galleon-in");
    assert_eq!(run.toy, TREE_REX.toy, "Tree Rex still in");
    assert_eq!(local_int(&run, "Cali", "speakerinit"), Some(5));
    assert_eq!(
        behaviour(&run, "Setup_003_Controller"),
        "check if gate has been blown up"
    );
    assert!(
        run.world
            .actor(run.placed("SpecialDockCollision").0)
            .is_some_and(|a| a.removed),
        "the dock's collision on"
    );
    for name in THE_GATE {
        assert_ne!(behaviour(&run, name), "removed", "{name} gone already");
    }
    let cannon = galleon_cannon(&run).expect("the galleon's cannon");
    assert_eq!(
        run.vm
            .placement_of(cannon)
            .and_then(|i| run.vm.behaviour(i)),
        Some("waiting to shoot")
    );

    // Up onto the deck to Cali's trigger: her pan to the gate.
    let deck = run.at("CaliTrigger02");
    walk_to(&mut run, &mut stops, &mut scenes, &mut trail, deck, 1.5);
    trail.mark(&run, "deck");
    let aboard = run.hero().pivot;
    println!("on the deck at step {} at {aboard}", run.steps);
    assert!(aboard.y > 30.0, "on the deck, over the dock: {aboard}");
    let mut stood_in = 0;
    for _ in 0..1500 {
        if local_int(&run, "Cali", "speakerinit") == Some(6) {
            break;
        }
        if !scene_step(&mut run, &mut stops, &mut scenes, &mut stood_in) {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    println!(
        "Cali at {:?} at step {}; scenes {scenes:?}",
        local_int(&run, "Cali", "speakerinit"),
        run.steps
    );
    assert_eq!(
        local_int(&run, "Cali", "speakerinit"),
        Some(6),
        "Cali waiting on the cannon"
    );

    // △ by the cannon fires it: walked at with △ tapped until it does, as
    // a kid would (openspec AS.2214: boarding 0.8 m west the planner's
    // nearest cell lay on its far side, 25 cells round, and the walk to it
    // stalled 5.2 m off the cannon, nearer than the 6.2 m it fires from on
    // the base's way; he wasn't held).
    let at = run.world.actor(cannon).unwrap().position;
    let fired_yet = |r: &Run| local_int(r, "Cali", "pan done") == Some(1);
    walk_until_tapping(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        at,
        4.0,
        &fired_yet,
        true,
    );
    trail.mark(&run, "cannon");
    println!(
        "by the cannon at step {} at {}, {:.2} m off it",
        run.steps,
        run.hero().pivot,
        run.hero().pivot.distance(at)
    );
    assert!(
        tap_until(&mut run, &mut stops, 900, &|r| local_int(
            r, "Cali", "pan done"
        ) == Some(1)),
        "the cannon fired: {:?}",
        clone_int(&run, cannon, "fired cannon")
    );
    let fired = run.steps;
    println!("the cannon fired at step {fired}");

    // Its ball into the gate's blocker; the gate blown, its padlock and
    // chains broken.
    let mut gone: Vec<(u32, &str)> = Vec::new();
    let (mut broke, mut pieces) = (None, 0usize);
    for _ in 0..900 {
        still(&mut run, &mut stops, [false; 4]);
        if broke.is_none() && behaviour(&run, "Breakable_Metal_Wall(3)") == "breaking effect" {
            broke = Some(run.steps);
            pieces = clones_near(&run, run.at("Breakable_Metal_Wall(3)"), 12.0)
                .iter()
                .filter(|n| n.starts_with("Metal Wall Piece"))
                .count();
        }
        for name in THE_GATE {
            if behaviour(&run, name) == "removed" && !gone.iter().any(|(_, n)| *n == name) {
                gone.push((run.steps, name));
            }
        }
        if gone.len() == THE_GATE.len() {
            break;
        }
    }
    println!("the gate from step {fired}: gone {gone:?}, burst at {broke:?} with {pieces} pieces");
    assert_eq!(gone.len(), THE_GATE.len(), "the gate stands: {gone:?}");
    assert_eq!(gone[0].1, "Breakable_Metal_Wall(12)", "the blocker first");
    assert!(broke.is_some() && pieces > 0, "the gate's pieces: {pieces}");
    // openspec AS.1122: its pieces fly and go, not left standing in the
    // gate's shape where it stood.
    let gate = run.at("Breakable_Metal_Wall(3)");
    let standing = |run: &Run| {
        clones_near(run, gate, 12.0)
            .iter()
            .filter(|n| n.starts_with("Metal Wall Piece") || n.starts_with("Padlock_Part"))
            .count()
    };
    let mut cleared = None;
    for _ in 0..900 {
        if standing(&run) == 0 {
            cleared = Some(run.steps);
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    println!("the gate's pieces gone by step {cleared:?}");
    assert!(
        cleared.is_some(),
        "the gate's pieces still stand: {}",
        standing(&run)
    );
    assert_ne!(
        behaviour(&run, "Setup_003_Controller"),
        "check if gate has been blown up"
    );
    trail.mark(&run, "gate-blown");

    // Setup_003's last three through the gate to their markers.
    let off = |run: &Run| -> Vec<f32> {
        SETUP_003_LAST
            .iter()
            .map(|(foe, marker)| {
                let (f, m) = (run.at(foe), run.at(marker));
                (f.x - m.x).hypot(f.z - m.z)
            })
            .collect()
    };
    for _ in 0..1500 {
        if off(&run).iter().all(|d| *d < 2.5) {
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    println!(
        "the last three at step {} {:?} m off their markers",
        run.steps,
        off(&run)
    );
    assert!(
        off(&run).iter().all(|d| *d < 2.5),
        "the last three short of their markers: {:?}",
        off(&run)
    );

    // Beaten, the controller goes.
    let (_, goal) = run.placed("Setup_003_Marker_N");
    let last: Vec<&str> = SETUP_003_LAST.iter().map(|(f, _)| *f).collect();
    let fought = fight(
        &mut run,
        &mut stops,
        "Setup_003_Controller",
        &last,
        goal,
        6000,
    );
    scenes.extend(fought.scenes.iter().cloned());
    topups.extend(fought.topups.iter().copied());
    trail.0.extend(fought.trail.iter().copied());
    for (step, n, b) in &fought.log {
        println!("  {step} {n} {b}");
    }
    assert!(
        fought.ended,
        "Setup_003's last three: {:?}; him at {}, them at {:?}, his last trail {:?}",
        fought.log,
        run.hero().pivot,
        last.iter().map(|f| run.at(f)).collect::<Vec<_>>(),
        fought
            .trail
            .iter()
            .rev()
            .step_by(20)
            .take(12)
            .collect::<Vec<_>>()
    );
    assert_eq!(behaviour(&run, "Setup_003_Controller"), "removed");
    println!("Setup_003's end at step {}", run.steps);
    trail.mark(&run, "setup-003-end");
    AtCali {
        at: AtSetup002sEnd {
            run,
            stops,
            scenes,
            trail,
            topups,
        },
        lowest: fought.lowest,
        started,
    }
}

/// Every enemy Setup_004's sets name: its three Biclopes, the right
/// door's and the town's Cyclopes, the left door's, its heavy elf and its
/// four lobbers.
const SETUP_004_FOES: [&str; 16] = [
    "Enemy_Biclops_Heavy_S2(1)",
    "Enemy_Biclops_Heavy_S2(2)",
    "Enemy_Biclops_Heavy_S2(3)",
    "Enemy_Cyclops_Near(13)",
    "Enemy_Cyclops_Near(14)",
    "Enemy_Cyclops_Near(15)",
    "Enemy_Cyclops_Near(16)",
    "Enemy_Cyclops_Near(17)",
    "Enemy_Cyclops_Near(18)",
    "Enemy_Cyclops_Near(19)",
    "Enemy_Cyclops_Near(22)",
    "Enemy_Elf_Heavy_S2(5)",
    "Enemy_Elf_Lobber(8)",
    "Enemy_Elf_Lobber(9)",
    "Enemy_Elf_Lobber(15)",
    "Enemy_Elf_Lobber(16)",
];

/// The east block (shoved off its ledge, Setup_004's bridge onto the south
/// street); the way up to it off the lower town (the ramp's foot and top,
/// the east street's end by the block); how high the lobbers' ledge over
/// the south street stands at least (it's at 41.7, the street at 38.3).
const EAST_BLOCK: &str = "Push_Block_Template(3)";
const RAMP_FOOT: Vec3 = Vec3::new(-11.8, 33.1, -12.5);
const RAMP_TOP: Vec3 = Vec3::new(-1.8, 35.8, -4.6);
const BRIDGE_END: Vec3 = Vec3::new(2.8, 36.5, -24.0);
/// From the ramp's top round by the right door's square onto the east
/// street (openspec AS.1420): the flood's way from the top runs between
/// the houses there, where the lane's walk pressed into a wall for good,
/// free on all eight headings. These are the points that check walked. The
/// one heading AS.1420 changes on the walk here is door 8's second leaf's
/// (`Interior_Door_Fake` at `Interior_Door(8)`: 180, across its doorway as
/// the door's script puts it, where the zero vector's 0 stood it 3.7 m
/// behind); on this route Setup_004 ends at the same step with the rule on
/// or off, its lobbers beaten either way (the as-205-doors review,
/// `walk004-on.log`, `walk004-off.log`).
const ROUND_TO_THE_EAST_STREET: [(f32, f32); 7] = [
    (-1.8, 4.0),
    (4.6, 10.4),
    (13.8, 10.4),
    (20.3, 4.2),
    (20.3, -3.0),
    (13.6, -8.9),
    (4.5, -8.9),
];
const LEDGE_Y: f32 = 40.5;

/// The gate's pirate, the jailed pirate's cell's scene and the push
/// cannon the gate's pirate wakes.
const GATE_PIRATE: &str = "Card_Pirate_04_Gate_Woof";
const JAIL_SCENE: &str = "CardPirate_Bandit_Cine";
const PUSH_CANNON: &str = "Push_Block_Template(9)";
/// The turntable's lever and the turntable it tells to turn.
const LEVER: &str = "Switch_Controller_template(1)";
const TURNTABLE: &str = "Switch_Straight_Art_Template(1)";
/// The wall in the lever's way and the jailed pirate's cell's wall.
const LEVER_WALL: &str = "Breakable_Metal_Wall(1)";
const CELL_WALL: &str = "Breakable_Metal_Wall(5)";

/// Within 1.6 m of `to` across the ground over the flood's cells
/// ([`walk_until`]), `to` within `near` m of a cell.
fn walk_near(
    run: &mut Run,
    stops: &mut Vec<String>,
    scenes: &mut Vec<(u32, String)>,
    trail: &mut Trail,
    to: Vec3,
    near: f32,
) {
    // A Giant his body's extra reach farther (openspec AS.1879).
    let close = 1.6 + wider_than_eruptor(run);
    walk_until(run, stops, scenes, trail, to, near, &|r: &Run| {
        let p = r.hero().pivot;
        (p.x - to.x).hypot(p.z - to.z) < close
    });
}

/// The push cannon's top nearest the hero (the clone its block made).
fn cannon_top(run: &Run) -> Option<guac_script::Handle> {
    let me = run.hero().pivot;
    let at = |h: &guac_script::Handle| run.world.actor(*h).map(|a| a.position.distance(me));
    run.world
        .clones()
        .into_iter()
        .filter(|h| {
            run.world.name(*h) == "Push_Canon_Art_Top"
                && run.world.actor(*h).is_some_and(|a| !a.removed)
        })
        .min_by(|a, b| at(a).unwrap().total_cmp(&at(b).unwrap()))
}

/// Up to the push cannon's top, △ until `wall` goes: the step it went.
///
/// He stands behind the cannon, on its far side from the wall, its
/// half-width and a metre off its middle (a Giant his body's extra reach
/// farther, out of its ball's line, openspec AS.1879), and goes there again
/// whenever the cannon has moved (openspec AS.2150). It fires across its
/// track, so there he faces it across the track. The block's script takes a
/// hero touching one of its faces and facing along its track for a push,
/// and a walk at the top's middle, as this was, ended against whichever face
/// the walker's way came at: with 205's spike rows whole at each wake it
/// came along the track from the east, the cannon went a leg west, and he
/// stood 8 m off it pressing.
fn fire_at(
    run: &mut Run,
    stops: &mut Vec<String>,
    scenes: &mut Vec<(u32, String)>,
    trail: &mut Trail,
    wall: &str,
) -> u32 {
    let top = cannon_top(run).expect("the push cannon's top");
    // The cannon's block is 15 ft across.
    let off = 15.0 * 0.3048 / 2.0 + 1.0 + wider_than_eruptor(run);
    let mut approaches = 0;
    loop {
        // Any move it's making ended first.
        for _ in 0..600 {
            if !behaviour(run, PUSH_CANNON).starts_with("2.") {
                break;
            }
            still(run, stops, [false; 4]);
        }
        let c = run.at(PUSH_CANNON);
        let w = run.at(wall);
        let back = Vec3::new(c.x - w.x, 0.0, c.z - w.z).normalize_or_zero();
        let side = c + back * off;
        walk_near(run, stops, scenes, trail, side, 2.0);
        for _ in 0..30 {
            still(run, stops, [false; 4]);
        }
        approaches += 1;
        let moved =
            run.at(PUSH_CANNON).distance(c) > 0.05 || behaviour(run, PUSH_CANNON).starts_with("2.");
        println!(
            "by the cannon, approach {approaches} to {side}: he at {}, the cannon {} (moved {moved})",
            run.hero().pivot,
            run.at(PUSH_CANNON)
        );
        if !moved {
            break;
        }
        assert!(
            approaches < 4,
            "the cannon moved under {approaches} approaches, at {}",
            run.at(PUSH_CANNON)
        );
    }
    let fired = tap_until(run, stops, 900, &|r: &Run| behaviour(r, wall) == "removed");
    assert!(
        fired,
        "{wall} stands: the cannon {:?} at {}, he at {}",
        run.vm.placement_of(top).and_then(|i| run.vm.behaviour(i)),
        run.at(PUSH_CANNON),
        run.hero().pivot
    );
    run.steps
}

/// openspec AS.1940: Tree Rex on his own capsule (AS.1872) from the
/// galleon's chain, no swap, through Setup_003's end, the push cannon (its
/// push spots his body's extra reach farther off), the lever, the jailed
/// pirate, the gate's pirate's gate and Setup_004's first fights: the
/// Biclops' intro plays and its three foes fall. On the base `fight_to`
/// made its route again every step where the flood's nearest cell lay
/// over 3 m from the first heavy Biclops (4.4 m for his body), its way
/// turning east and west on alternate steps, and he stood 12,000 steps at
/// full stick 19 m off it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_tree_rex_on_his_own_capsule_through_setup_004s_first_fights() {
    let AtCali {
        at: AtSetup002sEnd { run, stops, .. },
        lowest,
        started,
    } = on_to_setup_004(
        Setup {
            spare: Some(TREE_REX),
            ..setup()
        },
        true,
    );
    println!(
        "Setup_004's first fights at step {}; lowest health {lowest:?}; {:.1} s",
        run.steps,
        started.elapsed().as_secs_f64()
    );
    assert_eq!(run.toy, TREE_REX.toy, "Tree Rex throughout");
    assert!(
        (reach_of(run.hero().solid()) - 2.0836).abs() < 1e-3,
        "on his own capsule: {:?}",
        run.hero().solid()
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.327: level 205 on from Setup_003's end (AS.372's walk,
/// Tree Rex swapped off there for Eruptor, AS.1940: it says nothing of a
/// Giant past Setup_003, which
/// [`level_205s_tree_rex_on_his_own_capsule_through_setup_004s_first_fights`]
/// carries on to Setup_004's first fights) to Setup_004's end, each thing
/// by its own trigger.
/// Past the blown gate the gate's pirate laughs at him and wakes the push
/// cannon; pushed west and fired, it breaks the wall before the
/// turntable's lever; pulled, the lever turns the turntable, and the cannon
/// pushed east over it and fired breaks the jailed pirate's cell. His
/// card game (stood in won, `level_205::jail_stand_in`) has his cell's
/// scene tell the gate's pirate, who opens his gate and walks the hero
/// through. Setup_004 wakes there: its Biclops' intro, its first fights,
/// then the town's push-block bridge (the block off the east ledge, up onto
/// the upper town, its block pushed off the north ledge, woken below as the
/// town's block and pushed west into place) and its last fights to its
/// controller's end. Nothing stops.
///
/// openspec AS.1348 (chotchki's points 8 and 16 of 2026-11-29), read on
/// every step of the same walk ([`People`]): the gate's pirate, arrived at
/// his gate (`speakerinit` 1), stands on his idle (palette slot 0, his
/// turn's `with anim` of `animationinfo.ambient`) facing the hero, his run
/// gone; the town's Cali, walked to her place by her script
/// (`speakerinit` 5.1, `with anim` `animationinfo.walk`), plays her walk
/// (slot 1) while she moves and her talk (slot 9, what her script starts)
/// once there. On the base both failed: he ran on at the gate, she slid.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_way_on_from_setup_003s_end_ends_setup_004() {
    let people = People::watch();
    let AtCali {
        at:
            AtSetup002sEnd {
                stops,
                scenes,
                topups,
                ..
            },
        lowest,
        started,
    } = on_to_setup_004s_end(Setup {
        spare: Some(TREE_REX),
        ..setup()
    });
    println!(
        "scenes {scenes:?}; top-ups {topups:?}; lowest health {lowest:?}; {:.1} s",
        started.elapsed().as_secs_f64()
    );
    assert!(stops.is_empty(), "{stops:#?}");
    people.check(&run_waypoints());
    println!("load at end: {}", load());
}

/// The two waypoints [`People::check`] measures against: the gate's
/// pirate's (`Pirate_3_Waypoint`) and the town Cali's place
/// (`Mechanic_Town_Waypoint(1)`), as the level's file places them.
fn run_waypoints() -> [Vec3; 2] {
    [Vec3::new(-20.3, 31.8, 40.5), Vec3::new(-31.9, 32.8, -20.2)]
}

/// One step's read of a person: the step, `speakerinit`, where, facing,
/// the heading to the hero and the palette slots playing on it.
#[derive(Debug, Clone)]
struct PersonStep {
    step: u32,
    state: Option<f32>,
    at: Vec3,
    facing: f32,
    to_hero: f32,
    slots: Vec<u32>,
}

/// The gate's pirate's and the town Cali's every step on a walk (openspec
/// AS.1348), recorded by [`EVERY`].
struct People(std::rc::Rc<std::cell::RefCell<[Vec<PersonStep>; 2]>>);

impl People {
    fn watch() -> Self {
        let rows = std::rc::Rc::new(std::cell::RefCell::new([Vec::new(), Vec::new()]));
        let into = rows.clone();
        EVERY.with_borrow_mut(|look| {
            *look = Some(Box::new(move |run: &Run| {
                let hero = run.hero().pivot;
                for (i, name) in [GATE_PIRATE, "Cali_Town"].into_iter().enumerate() {
                    let (h, _) = run.placed(name);
                    let Some(a) = run.world.actor(h) else {
                        continue;
                    };
                    let state = run
                        .vm
                        .placement_of(h)
                        .and_then(|id| run.vm.local(id, "speakerinit"))
                        .and_then(|v| run.vm.value(v).as_f32());
                    let p = a.position;
                    into.borrow_mut()[i].push(PersonStep {
                        step: run.steps,
                        state,
                        at: p,
                        facing: a.angles.facing,
                        to_hero: (hero.x - p.x).atan2(hero.z - p.z).to_degrees(),
                        slots: run.world.clips_on(h).iter().map(|c| c.slot).collect(),
                    });
                }
            }));
        });
        People(rows)
    }

    /// The pirate on his idle, facing the hero as he stood when the pirate
    /// arrived, 30-300 steps after, his run gone, within 1.5 m of his
    /// waypoint; Cali on her walk
    /// on 85 % of the steps she moves while her script walks her, at least
    /// 60 of them, and on her talk at her place, within 0.5 m of it.
    fn check(&self, [gate, place]: &[Vec3; 2]) {
        EVERY.with_borrow_mut(|look| *look = None);
        let rows = self.0.borrow();
        let flat = |a: Vec3, b: Vec3| (a.x - b.x).hypot(a.z - b.z);
        let mut wrong = Vec::new();
        let pirate = &rows[0];
        // His intro's walk (`speakerinit` 1.6) ends at 1 again.
        let arrived = pirate
            .windows(2)
            .position(|w| w[0].state.is_some_and(|s| s > 1.0) && w[1].state == Some(1.0))
            .map(|i| i + 1)
            .expect("the gate's pirate arrives (speakerinit 1.6 to 1)");
        let after: Vec<&PersonStep> = pirate[arrived + 30..]
            .iter()
            .take(270)
            .take_while(|r| r.state == Some(1.0))
            .collect();
        assert!(
            after.len() >= 60,
            "the pirate's wait at his gate: {}",
            after.len()
        );
        // His script turns him to the hero once, as he arrives.
        let hero_then = pirate[arrived].to_hero;
        if let Some(r) = after.iter().find(|r| {
            let off = (r.facing - hero_then + 540.0).rem_euclid(360.0) - 180.0;
            r.slots != [0] || off.abs() >= 20.0 || flat(r.at, *gate) >= 1.5
        }) {
            wrong.push(format!(
                "the gate's pirate at step {} (arrived {}): slots {:?}, facing {:.1} to the hero's {hero_then:.1} then, {:.2} m off his waypoint",
                r.step,
                pirate[arrived].step,
                r.slots,
                r.facing,
                flat(r.at, *gate)
            ));
        }
        let cali = &rows[1];
        let walked: Vec<(&PersonStep, &PersonStep)> = cali
            .windows(2)
            .map(|w| (&w[0], &w[1]))
            .filter(|(a, b)| {
                b.state.is_some_and(|s| (s - 5.1).abs() < 0.01) && flat(a.at, b.at) > 0.01
            })
            .collect();
        let on_walk = walked.iter().filter(|(_, b)| b.slots == [1]).count();
        println!(
            "the town's Cali walked {} steps, {on_walk} on her walk; the pirate arrived at step {}",
            walked.len(),
            pirate[arrived].step
        );
        if walked.len() < 60 || on_walk * 100 < walked.len() * 85 {
            wrong.push(format!(
                "the town's Cali: {on_walk} of {} moving steps on her walk (slot 1), first {:?}",
                walked.len(),
                walked.first().map(|(_, b)| (b.step, b.slots.clone()))
            ));
        }
        if let Some(last) = walked.last().map(|(_, b)| b.step) {
            let there: Vec<&PersonStep> = cali
                .iter()
                .filter(|r| r.step > last + 10)
                .take(60)
                .collect();
            assert!(!there.is_empty(), "the town's Cali after her walk");
            if let Some(r) = there
                .iter()
                .find(|r| r.slots != [9] || flat(r.at, *place) >= 0.5)
            {
                wrong.push(format!(
                    "the town's Cali at step {} after her walk: slots {:?}, {:.2} m off her place",
                    r.step,
                    r.slots,
                    flat(r.at, *place)
                ));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}

/// AS.327's walk on from AS.372's ([`on_to_setup_003s_end`]) on `setup`
/// to Setup_004's controller gone; `lowest` is his lowest health in
/// Setup_004's fights. With `giant`, Tree Rex kept on past Setup_003's end
/// and the walk over once Setup_004's first fights are won.
fn on_to_setup_004s_end(setup: Setup) -> AtCali {
    on_to_setup_004(setup, false)
}

/// [`on_to_setup_004s_end`], or with `giant` as far as Setup_004's first
/// fights on Tree Rex.
fn on_to_setup_004(setup: Setup, giant: bool) -> AtCali {
    let AtCali {
        at:
            AtSetup002sEnd {
                mut run,
                mut stops,
                mut scenes,
                mut trail,
                mut topups,
            },
        started,
        ..
    } = on_to_setup_003s_end(setup);
    println!(
        "Setup_003's end at step {}, {:.1} s",
        run.steps,
        started.elapsed().as_secs_f64()
    );
    assert!(!scenes.iter().any(|(_, n)| n == "Gate Pirate Intro"));
    assert_eq!(behaviour(&run, "Setup_004_Controller"), "asleep");
    // With `giant` Tree Rex stays on his own capsule (AS.1872) through the
    // push cannon, the lever, the jailed pirate, the gate's pirate's gate
    // and Setup_004's first fights, where the walk ends
    // ([`level_205s_tree_rex_on_his_own_capsule_through_setup_004s_first_fights`]).
    // Without it Eruptor is put back on in his place, as a kid swaps his
    // figure after the Giant's pull (openspec AS.1940, AS.1950): past the
    // left door's fights the town's ramp leg holds Tree Rex and Eruptor
    // alike from where those fights leave him (AS.1950), so the walks on to
    // 205's end are Eruptor's from here and say nothing of a Giant.
    if giant {
        assert_eq!(run.toy, TREE_REX.toy, "Tree Rex still in");
        HOLD_STALE.set(true);
    } else {
        run.swap_back()
            .unwrap_or_else(|h| panic!("the swap back: {h}"));
        assert_eq!(run.toy, 9, "Eruptor back on");
    }

    // Past the blown gate the gate's pirate's intro: he walks to his gate
    // and wakes the push cannon.
    let pirate = run.at(GATE_PIRATE);
    let by = Vec3::new(pirate.x + 4.0, pirate.y, pirate.z + 10.0);
    walk_near(&mut run, &mut stops, &mut scenes, &mut trail, by, 4.0);
    let mut stood_in = 0;
    for _ in 0..1500 {
        if behaviour(&run, PUSH_CANNON).starts_with("1.")
            && local_int(&run, GATE_PIRATE, "speakerinit") == Some(1)
        {
            break;
        }
        if !scene_step(&mut run, &mut stops, &mut scenes, &mut stood_in) {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    assert!(
        scenes.iter().any(|(_, n)| n == "Gate Pirate Intro"),
        "the gate's pirate's intro: {scenes:?}"
    );
    assert!(
        behaviour(&run, PUSH_CANNON).starts_with("1."),
        "the cannon asleep: {}",
        behaviour(&run, PUSH_CANNON)
    );
    println!(
        "the gate's pirate's intro over at step {}, he at {}",
        run.steps,
        run.at(GATE_PIRATE)
    );
    trail.mark(&run, "gate-pirate");

    // The cannon west and fired: the wall before the lever. Each push spot
    // 2.5 m off the cannon's middle, a Giant his body's extra reach farther
    // (openspec AS.1879): Tree Rex's capsule can't stand 2.5 m off its
    // 15 ft block, and the flood's nearest cell to it lay in the block.
    let spot = 2.5 + wider_than_eruptor(&run);
    let b = run.at(PUSH_CANNON);
    walk_near(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(b.x + spot, b.y, b.z),
        2.0,
    );
    let moves = shove(
        &mut run,
        &mut stops,
        &mut trail,
        PUSH_CANNON,
        -90.0,
        &|r: &Run| r.at(PUSH_CANNON).x < -34.0,
    );
    println!("the cannon west in {moves} to {}", run.at(PUSH_CANNON));
    assert!(
        run.at(PUSH_CANNON).x < -34.0,
        "the cannon short: {}",
        run.at(PUSH_CANNON)
    );
    let broke = fire_at(&mut run, &mut stops, &mut scenes, &mut trail, LEVER_WALL);
    println!("the lever's wall gone at step {broke}");
    trail.mark(&run, "lever-wall");

    // Pushed east before the lever, the cannon stops short of the
    // turntable, unturned in the track's way.
    let b = run.at(PUSH_CANNON);
    walk_near(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(b.x - spot, b.y, b.z),
        2.0,
    );
    let moves = shove(
        &mut run,
        &mut stops,
        &mut trail,
        PUSH_CANNON,
        90.0,
        &|r: &Run| r.at(PUSH_CANNON).x > -20.0,
    );
    let short = run.at(PUSH_CANNON);
    println!("the cannon east before the lever in {moves} to {short}");
    assert!(
        short.x < -22.0,
        "the cannon over the turntable unturned: {short}"
    );

    // The lever turns the turntable 90°.
    let turned_from = facing(&run, TURNTABLE);
    let lever = run.at(LEVER);
    walk_near(&mut run, &mut stops, &mut scenes, &mut trail, lever, 3.0);
    assert!(
        tap_until(&mut run, &mut stops, 600, &|r: &Run| behaviour(r, LEVER)
            == "finallydone"),
        "the lever: {}",
        behaviour(&run, LEVER)
    );
    for _ in 0..600 {
        if !scene_step(&mut run, &mut stops, &mut scenes, &mut stood_in) {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    let turned = (facing(&run, TURNTABLE) - turned_from).rem_euclid(360.0);
    println!(
        "the lever pulled, the turntable {} turned {turned:.1} at step {}",
        behaviour(&run, TURNTABLE),
        run.steps
    );
    assert!((turned - 90.0).abs() < 2.0, "the turntable turned {turned}");
    trail.mark(&run, "lever");

    // The cannon east over the turntable and fired: the cell's wall.
    let b = run.at(PUSH_CANNON);
    walk_near(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        Vec3::new(b.x - spot, b.y, b.z),
        2.0,
    );
    let moves = shove(
        &mut run,
        &mut stops,
        &mut trail,
        PUSH_CANNON,
        90.0,
        &|r: &Run| r.at(PUSH_CANNON).x > -7.5,
    );
    println!("the cannon east in {moves} to {}", run.at(PUSH_CANNON));
    assert!(
        run.at(PUSH_CANNON).x > -7.5,
        "the cannon short of the cell: {}",
        run.at(PUSH_CANNON)
    );
    let broke = fire_at(&mut run, &mut stops, &mut scenes, &mut trail, CELL_WALL);
    println!("the cell's wall gone at step {broke}");
    trail.mark(&run, "cell-wall");

    // The jailed pirate's breakout and his card game, stood in won; his
    // cell's scene tells the gate's pirate.
    let mut jail = 0;
    for _ in 0..3000 {
        if local_int(&run, JAIL_SCENE, "speakerinit") == Some(7) {
            break;
        }
        if guacamole::level_205::jail_stand_in(&mut run.vm, &mut run.world, LEVEL) {
            jail += 1;
        }
        if !scene_step(&mut run, &mut stops, &mut scenes, &mut stood_in) {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    println!(
        "the cell's scene on {:?} at step {}",
        local_int(&run, JAIL_SCENE, "speakerinit"),
        run.steps
    );
    assert!(
        scenes.iter().any(|(_, n)| n == "Cage Pirate Intro"),
        "{scenes:?}"
    );
    // The scene before the count: with the stand-in off it holds short of
    // 7 (at 4), so the walk, not only the count, rests on the stand-in. It
    // stands in only a quit, so once means the TV's yes was told a quit.
    assert_eq!(
        local_int(&run, JAIL_SCENE, "speakerinit"),
        Some(7),
        "the cell's scene waits on the jailed pirate's game"
    );
    assert_eq!(jail, 1, "the jailed pirate's game stood in once");

    // The gate's pirate's outro: his gate opened, the hero walked through.
    let checker = run.at("GatePirate_CollisionChecker");
    walk_until(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        checker,
        2.0,
        &|r: &Run| local_int(r, GATE_PIRATE, "speakerinit").is_some_and(|s| s >= 2),
    );
    for _ in 0..3000 {
        if local_int(&run, GATE_PIRATE, "speakerinit") == Some(5) && cutscene_name(&run).is_none() {
            break;
        }
        if !scene_step(&mut run, &mut stops, &mut scenes, &mut stood_in) {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    let through = run.hero().pivot;
    println!("through the gate at step {} at {through}", run.steps);
    assert!(
        scenes.iter().any(|(_, n)| n == "Gate Pirate Outro"),
        "{scenes:?}"
    );
    assert!(
        through.z < run.at("Door_Template(1)").z,
        "short of the gate: {through}"
    );
    trail.mark(&run, "gate");

    // Setup_004: its Biclops' intro and its first fights, to its wait on
    // the town's block.
    let goal = run.at("Setup_004_Trigger(1)");
    let first = fight_to(
        &mut run,
        &mut stops,
        "Setup_004_Controller",
        &SETUP_004_FOES,
        goal,
        12000,
        &|r: &Run| behaviour(r, "Setup_004_Controller") == "check if pushblock is in place",
    );
    scenes.extend(first.scenes.iter().cloned());
    topups.extend(first.topups.iter().copied());
    trail.0.extend(first.trail.iter().copied());
    assert!(
        first.ended,
        "Setup_004's first fights: {:?}; him at {}, its foes at {:?}",
        first.log,
        run.hero().pivot,
        SETUP_004_FOES
            .iter()
            .map(|f| (*f, run.at(f)))
            .collect::<Vec<_>>()
    );
    assert!(
        scenes.iter().any(|(_, n)| n == "IGC_Cyclops_Heavy"),
        "the Biclops' intro: {scenes:?}"
    );
    for n in &SETUP_004_FOES[..3] {
        assert!(first.removed(n).is_some(), "{n} unbeaten");
    }
    println!("Setup_004 on the town's block at step {}", run.steps);
    trail.mark(&run, "setup-004-block");
    if giant {
        return AtCali {
            at: AtSetup002sEnd {
                run,
                stops,
                scenes,
                trail,
                topups,
            },
            lowest: first.lowest,
            started,
        };
    }

    // The block off the east ledge: a bridge up onto the upper town.
    for _ in 0..600 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let east = EAST_BLOCK;
    let n3 = run.at(east) + Vec3::new(0.0, 0.0, 3.15);
    walk_near(&mut run, &mut stops, &mut scenes, &mut trail, n3, 1.5);
    let moves = shove(&mut run, &mut stops, &mut trail, east, 180.0, &|r: &Run| {
        r.at(east).y < 34.0
    });
    println!(
        "the east block off its ledge in {moves} to {}",
        run.at(east)
    );
    assert!(run.at(east).y < 34.0, "the east block on its ledge");
    trail.mark(&run, "east-block");

    // Over it up onto the upper town, where Setup_004's town's three
    // Cyclopes take their places: fought there.
    let upper = "Push_Block_Template(12)";
    let s12 = run.at(upper) + Vec3::new(0.0, 0.0, -2.6);
    let cyclopes = &SETUP_004_FOES[3..6];
    // Or as far as the three let him: on some streams of the session's
    // draws (the Titan boulders', AS.3039) they're down before him and
    // stand round the spot, a Cyclops in his way.
    walk_until(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        s12,
        2.0,
        &|r: &Run| {
            let p = r.hero().pivot;
            (p.x - s12.x).hypot(p.z - s12.z) < 1.6 + wider_than_eruptor(r)
                || cyclopes
                    .iter()
                    .any(|n| (p.y - r.at(n).y).abs() < 2.0 && r.at(n).distance(p) < 3.0)
        },
    );
    println!(
        "on the upper town at step {} at {}",
        run.steps,
        run.hero().pivot
    );
    let three = fight_to(
        &mut run,
        &mut stops,
        "Setup_004_Controller",
        cyclopes,
        s12,
        4000,
        &|r: &Run| cyclopes.iter().all(|n| behaviour(r, n) == "removed"),
    );
    topups.extend(three.topups.iter().copied());
    trail.0.extend(three.trail.iter().copied());
    assert!(three.ended, "the town's three: {:?}", three.log);
    println!(
        "the town's three off at step {} at {}",
        run.steps,
        run.hero().pivot
    );

    // The upper block pushed off its north ledge wakes the town's block
    // below.
    walk_near(&mut run, &mut stops, &mut scenes, &mut trail, s12, 2.0);
    let town = "Push_Block_Template(14)";
    assert_eq!(behaviour(&run, town), "asleep");
    let moves = shove(&mut run, &mut stops, &mut trail, upper, 0.0, &|r: &Run| {
        behaviour(r, town) != "asleep"
    });
    println!(
        "the upper block off in {moves}; the town's {}",
        behaviour(&run, town)
    );
    assert!(
        behaviour(&run, town).starts_with("1."),
        "the town's block asleep"
    );
    trail.mark(&run, "upper-block");

    // Down over the town's block, and the block pushed west into place.
    let b14 = run.at(town);
    let e14 = b14 + Vec3::new(2.6, 0.0, 0.0);
    assert!(
        go_by(
            &mut run,
            &mut stops,
            &mut scenes,
            &mut trail,
            &[(b14.x, b14.z), (b14.x + 4.5, b14.z), (e14.x, e14.z)],
            600,
        ),
        "down over the town's block"
    );
    walk_until(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        e14,
        2.0,
        &|r: &Run| {
            let p = r.hero().pivot;
            (p.x - e14.x).hypot(p.z - e14.z) < 0.8
        },
    );
    let checker = run.at("Setup_004_Pushblock_Checker");
    let moves = shove(&mut run, &mut stops, &mut trail, town, -90.0, &|r: &Run| {
        let p = r.at(town);
        (p.x - checker.x).hypot(p.z - checker.z) < 3.0
    });
    println!(
        "the town's block in place in {moves} at {}, step {}",
        run.at(town),
        run.steps
    );
    assert_ne!(
        behaviour(&run, "Setup_004_Controller"),
        "check if pushblock is in place"
    );
    trail.mark(&run, "town-block");

    // The left door's fights, then the two lobbers on the upper town.
    let goal = run.at("Setup_004_Trigger(2)");
    let lobbers = &SETUP_004_FOES[14..];
    let left: Vec<&str> = SETUP_004_FOES[..14].to_vec();
    let rest = fight_to(
        &mut run,
        &mut stops,
        "Setup_004_Controller",
        &left,
        goal,
        9000,
        &|r: &Run| left.iter().all(|n| behaviour(r, n) == "removed"),
    );
    topups.extend(rest.topups.iter().copied());
    trail.0.extend(rest.trail.iter().copied());
    assert!(rest.ended, "the left door's: {:?}", rest.log);
    println!(
        "the left door's off at step {}; the controller {}",
        run.steps,
        behaviour(&run, "Setup_004_Controller")
    );
    // Up to them as a kid walks it (openspec AS.1185): over the lower town
    // to the ramp's foot, up it, south along the east street to its end
    // by the east block (shoved off its ledge into the street's gap, the
    // bridge), over the block onto the south street and up onto their
    // ledge. Each leg over the flood from where the last one ended, each
    // asserted, wherever the left door's fights left him. The left door's
    // fights take him past the block's 220 ft, so it slept; woken as he
    // comes back it must settle in its pit again (its ground read under
    // its own solid), or the bridge is gone.
    let up: Vec<&str> = lobbers
        .iter()
        .copied()
        .filter(|n| behaviour(&run, n) != "removed")
        .collect();
    if let Some(first) = up.first() {
        let from = run.hero().pivot;
        for (leg, to) in [
            ("the ramp's foot", RAMP_FOOT),
            ("the ramp's top", RAMP_TOP),
            ("the east street's end", BRIDGE_END),
        ] {
            if to == BRIDGE_END {
                assert!(
                    go_by(
                        &mut run,
                        &mut stops,
                        &mut scenes,
                        &mut trail,
                        &ROUND_TO_THE_EAST_STREET,
                        600
                    ),
                    "round to the east street"
                );
            }
            walk_to(&mut run, &mut stops, &mut scenes, &mut trail, to, 1.5);
            let at = run.hero().pivot;
            println!("{leg} at {at}, step {}", run.steps);
            assert!(
                (at.x - to.x).hypot(at.z - to.z) < 1.6 && (at.y - to.y).abs() < 1.0,
                "short of {leg} {to} (from {from}): at {at}"
            );
        }
        let block = run.at(EAST_BLOCK);
        assert_eq!(
            behaviour(&run, EAST_BLOCK),
            "special - push block inactive",
            "the bridge at {block}"
        );
        assert!(block.y < 34.0, "the bridge out of its pit: {block}");
        let to = run.at(first);
        // A lobber may stand at its ledge's lip, off the flood's cells: 4 m
        // (openspec AS.1420's walk, the lobber 3.4 m off), its ledge 6.
        walk_until(
            &mut run,
            &mut stops,
            &mut scenes,
            &mut trail,
            to,
            4.0,
            &|r: &Run| {
                let p = r.hero().pivot;
                p.y > LEDGE_Y && (p.x - to.x).hypot(p.z - to.z) < 6.0
            },
        );
        let at = run.hero().pivot;
        println!("up to the lobbers {up:?} at {at}, step {}", run.steps);
        assert!(
            at.y > LEDGE_Y && (at.x - to.x).hypot(at.z - to.z) < 6.0,
            "short of the lobbers' ledge ({first} at {to}): at {at}"
        );
    }
    let up_there = up.first().map_or(run.at(lobbers[0]), |n| run.at(n));
    let last = fight(
        &mut run,
        &mut stops,
        "Setup_004_Controller",
        lobbers,
        up_there,
        9000,
    );
    topups.extend(last.topups.iter().copied());
    trail.0.extend(last.trail.iter().copied());
    for (step, n, b) in &last.log {
        println!("  {step} {n} {b}");
    }
    let stood: Vec<String> = lobbers
        .iter()
        .map(|n| format!("{n} at {}", run.at(n)))
        .collect();
    assert!(
        last.ended,
        "Setup_004's lobbers: {:?} at {}; {stood:?}; his last trail {:?}",
        last.log,
        run.hero().pivot,
        &last.trail[last.trail.len().saturating_sub(8)..]
    );
    assert_eq!(behaviour(&run, "Setup_004_Controller"), "removed");
    println!("Setup_004's end at step {}", run.steps);
    trail.mark(&run, "setup-004-end");
    let lowest = [first.lowest, three.lowest, rest.lowest, last.lowest]
        .into_iter()
        .flatten()
        .reduce(f32::min);
    AtCali {
        at: AtSetup002sEnd {
            run,
            stops,
            scenes,
            trail,
            topups,
        },
        lowest,
        started,
    }
}

/// What Fangs' played games came to ([`fangs_games`]).
struct FangsPlayed {
    /// Each game's end: its start and end steps, the board's last
    /// behaviour, Fangs' and his scene's behaviour then.
    games: Vec<(u32, u32, Option<String>, String, String)>,
    picks: cards::Picks,
    stays: cards::Stays,
    stops: Vec<String>,
    chances: Option<(i32, i32)>,
    running: Vec<String>,
    backs: u32,
    /// [`cards::leftovers`] as his first question comes up (before the yes)
    /// and at the run's end.
    before: std::collections::BTreeMap<String, String>,
    after: std::collections::BTreeMap<String, String>,
    /// How often the TV's stand-in turned his game won: never, in a run
    /// that plays them.
    stood_in: u32,
    /// Every behaviour the board's manager took (openspec AS.367's first
    /// game: the tutorial's), and the stones the save held collected as his
    /// first question came up.
    boards: std::collections::BTreeSet<String>,
    stones_before: Option<Vec<usize>>,
    /// The collection as the board's first behaviour came up, and every
    /// write the story session handed the store, in order, with the step
    /// (`story` runs only: the session served each step as the TV serves it).
    stones_at_board: Option<Vec<usize>>,
    writes: Vec<(u32, guac_server::saves::SaveValues)>,
    /// Each hand the hand select offered, in order, a story run's (it
    /// answers the page as the TV does; openspec AS.555).
    offers: Vec<guacamole::card_game::HandOffer>,
    /// Each tutorial stop the board's manager took (openspec AS.877), in
    /// order: its behaviour, the length in characters of the line its box
    /// showed as the TV reads it (`card_game::tutorial_line`; the words
    /// never printed), the step it came, and the step it went with whether
    /// the player's accept was down on that step.
    lines: Vec<TutorialStop>,
    /// Each name box the board put up over a landing stone (openspec
    /// AS.911), as it came: the step, the board's behaviour, its words'
    /// length in characters as the TV reads them
    /// (`card_game::placed_stone_name`; the words never printed) and whether
    /// they're the placed stone's own `card name` as the interface reads it.
    names: Vec<(u32, Option<String>, usize, bool)>,
    run: Run,
}

/// One tutorial stop as [`FangsPlayed::lines`] keeps it.
#[derive(Debug, Clone)]
struct TutorialStop {
    stop: String,
    line_chars: Option<usize>,
    came: u32,
    went: Option<(u32, bool)>,
}

/// Fangs' behaviours while his loot's reports are up (openspec AS.368).
const LOOT_WAITS: [&str; 3] = [
    "wait for loot to be awarded",
    "wait for 2d sprites to be ready",
    "wait for loot theatrics",
];

/// The stones the run's save holds collected (`collection - cards`, read as
/// the scripts' `Save - Collection Get/Set - Card` reads it), by index.
fn stones_collected(run: &Run) -> Option<Vec<usize>> {
    use guacamole::story_save::{File, Layout};
    let layout = Layout::read(&run.vm)?;
    let words = guacamole::story_save::words_of(&run.vm, File::Slot)?;
    let fields = layout
        .decode(File::Slot, &words)
        .remove("collection - cards")?;
    Some((0..fields.len()).filter(|&i| fields[i] != 0).collect())
}

/// Level 205 walked to the card house ([`to_the_card_house`]), in a run that
/// plays the card game (`CardStreams::play_games`), into the house and to
/// Fangs, his talk pressed and each question answered yes as the TV's modal
/// answers it; each of `plans` a game, a quit by the board's own confirm at
/// the player's first pick, else played by its policy to the board's
/// report, accepted; seeded as the board starts. Over when `over` says so
/// of the run after a game's end, or after `cap` steps.
fn fangs_games(
    plans: &[(Option<cards::Policy>, u32)],
    cap: u32,
    over: &dyn Fn(&Run) -> bool,
) -> FangsPlayed {
    fangs_games_with(plans, cap, over, false)
}

/// [`fangs_games`], with `story` the run's story session started as the
/// TV starts it for the profile that picked the game (openspec AS.367's
/// first game: `story_save::serve`, which names the level's adventure the
/// current one, `Current Adventure Title`); without it the harness names
/// none, so his script reads the card house as the hub and never reaches
/// the tutorial's choice. Served once: what follows is the harness's own.
fn fangs_games_with(
    plans: &[(Option<cards::Policy>, u32)],
    cap: u32,
    over: &dyn Fn(&Run) -> bool,
    story: bool,
) -> FangsPlayed {
    fangs_games_backed(plans, cap, over, story, None, None)
}

/// A test's read of each step ([`STEP_WATCH`]).
type StepWatch = Box<dyn FnMut(&Run)>;

thread_local! {
    /// What a test reads of each step of [`fangs_games_backed`]'s play
    /// (openspec AS.1323: the board's report and the coins' report as the
    /// TV reads them), set for its run and taken after.
    static STEP_WATCH: std::cell::RefCell<Option<StepWatch>> =
        const { std::cell::RefCell::new(None) };
    /// The starter stones collected as the hero comes into the card house
    /// (openspec AS.1385: the TV's `/api/_test/tv/card_starters`), so the card
    /// house pirate's game isn't the tutorial and a win pays coins. Set for a run.
    static STARTERS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [`fangs_games_with`] with the hero given back as `back` gives him
/// (openspec AS.1320; the harness's [`cards::hero_back`] without), and with
/// `spare` linked and swapped in once in the card house.
fn fangs_games_backed(
    plans: &[(Option<cards::Policy>, u32)],
    cap: u32,
    over: &dyn Fn(&Run) -> bool,
    story: bool,
    mut back: Option<&mut cards::TvBack>,
    spare: Option<Character>,
) -> FangsPlayed {
    let AtTheCardHouse {
        mut run,
        mut stops,
        mut scenes,
        ..
    } = match spare {
        None => to_the_card_house(),
        Some(c) => to_the_card_house_with(Setup {
            spare: Some(c),
            ..setup()
        }),
    };
    let mut session =
        story.then(|| guacamole::story_save::Session::new(Some("01FANGSHOST".into())));
    let mut writes = Vec::new();
    // The TV's system, each step: the session's requests answered, a write
    // handed to the store (this stand-in keeps it) and done at once.
    let mut serve = |run: &mut Run, writes: &mut Vec<(u32, guac_server::saves::SaveValues)>| {
        let Some(session) = session.as_mut() else {
            return;
        };
        run.with_host(|vm, host| guacamole::story_save::serve(vm, host, session, LEVEL_205))
            .unwrap_or_else(|h| panic!("the story's session: {h}"));
        if let Some((_, _, values)) = session.take_write() {
            writes.push((run.steps, values));
            session.written(&mut run.world.save, Ok(()));
        }
    };
    serve(&mut run, &mut writes);
    run.world.card_streams.play_games();
    if story {
        run.world.card_streams.answer_hands_on_screen();
    }
    let mut boards = std::collections::BTreeSet::new();
    let (mut stones_before, mut stones_at_board) = (None, None);
    let mut offers: Vec<guacamole::card_game::HandOffer> = Vec::new();
    let mut lines: Vec<TutorialStop> = Vec::new();
    let mut names: Vec<(u32, Option<String>, usize, bool)> = Vec::new();
    let mut name_up = false;
    for _ in 0..600 {
        if run.hero().pivot.y < -300.0 {
            break;
        }
        run.bench.view = (38.7f32 - run.hero().pivot.x)
            .atan2(51.2 - run.hero().pivot.z)
            .to_degrees();
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    assert!(run.hero().pivot.y < -300.0, "in the card house");
    if STARTERS.get() {
        let given = run
            .with_host(guacamole::card_game::give_starter_stones)
            .unwrap_or_else(|h| panic!("the starter stones: {h}"));
        assert!(given, "the starter stones given");
    }
    if spare.is_some() {
        run.swap_to()
            .unwrap_or_else(|h| panic!("the spare swapped in: {h}"));
        let mut freed = Vec::new();
        assert!(cards::free(&mut run, 600, &mut freed), "the spare free");
        stops.extend(freed.iter().map(ToString::to_string));
    }
    // Where his intro's walk ends (the 205 suite's), and beside him for a
    // talk after a game (his first question is his intro scene's).
    let mut by_fangs = Vec3::new(377.0, -304.4, 288.3);
    let (_, fangs_at) = run.placed(guacamole::level_205::CARD_HOUSE_PIRATE);
    let debug = std::env::var_os("AS366_DEBUG").is_some();
    let (mut picks, mut stays) = (cards::Picks::default(), cards::Stays::default());
    let mut player = cards::Player::new(cards::Policy::Naive);
    let mut games: Vec<(u32, u32, Option<String>, String, String)> = Vec::new();
    let (mut was, mut last_board, mut quit_sent) = (None::<String>, None::<String>, false);
    let (mut chances, mut backs, mut ended_at) = (None, 0, None::<u32>);
    let mut dbg = String::new();
    let mut stuck = false;
    let mut before = None;
    let mut stood_in = 0;
    let start = run.steps;
    // The last game's end (or the start): a run with no game over in
    // [`STALL`] steps is a stuck board and ends there.
    let mut last_end = start;
    while run.steps - start < cap && run.steps - last_end < STALL {
        STEP_WATCH.with_borrow_mut(|w| {
            if let Some(w) = w.as_mut() {
                w(&run);
            }
        });
        let on = games.iter().position(|g| g.1 == 0);
        let plan = plans.get(on.unwrap_or(games.len())).copied();
        let board = cards::board(&run);
        // A story run answers the hand select as the TV does: the offer
        // read between steps, Play run on it (openspec AS.555).
        if let Some(o) = guacamole::card_game::hand_offer(&run.vm) {
            offers.push(o);
            let played = run
                .with_host(|vm, host| {
                    guacamole::card_game::play_hand(
                        vm,
                        host,
                        &guacamole::card_game::HandChoice::Recommended,
                    )
                })
                .unwrap_or_else(|h| panic!("the hand select's answer: {h}"));
            assert!(played, "the hand select answered");
        }
        if board.is_some() {
            player.policy = plan.and_then(|p| p.0).unwrap_or(cards::Policy::Naive);
            run.bench.pads[0] = player.pad(&run);
            let accept = run.bench.pads[0].actions[0];
            stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
            let after = cards::board(&run);
            if let Some(open) = lines.last_mut()
                && open.went.is_none()
                && after.as_deref() != Some(open.stop.as_str())
            {
                open.went = Some((run.steps, accept));
            }
        } else if LOOT_WAITS
            .contains(&behaviour(&run, guacamole::level_205::CARD_HOUSE_PIRATE).as_str())
        {
            // His loot's reports wait on a player's accept (openspec AS.368):
            // pressed as a player reads each one.
            let press = run.steps % 20 < 2;
            still(&mut run, &mut stops, [press, false, false, false]);
        } else if cutscene_name(&run).as_deref() == Some("Casino Prompt") {
            // His prompt after a game waits for the talk button.
            let press = plan.is_some() && run.steps.is_multiple_of(20);
            still(&mut run, &mut stops, [false, false, false, press]);
        } else {
            if before.is_none() && guacamole::prompt::up(&run.vm, &run.world).is_some() {
                before = Some(cards::leftovers(&run));
                stones_before = stones_collected(&run);
            }
            if !scene_step(&mut run, &mut stops, &mut scenes, &mut stood_in) {
                let me = run.hero().pivot;
                let (dx, dz) = (by_fangs.x - me.x, by_fangs.z - me.z);
                if dx.hypot(dz) < 1.0 {
                    let press = plan.is_some() && run.steps.is_multiple_of(20);
                    still(&mut run, &mut stops, [false, false, false, press]);
                } else {
                    run.bench.view = dx.atan2(dz).to_degrees();
                    step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
                }
            }
        }
        picks.note(&run);
        stays.note(&run);
        if chances.is_none() {
            chances = cards::chances(&run);
        }
        LOOK.with_borrow_mut(|l| {
            if let Some(look) = l.as_mut() {
                look(&run);
            }
        });
        let given = match back.as_deref_mut() {
            Some(b) => b.step(&mut run),
            None => cards::hero_back(&mut run),
        };
        if given {
            backs += 1;
        }
        serve(&mut run, &mut writes);
        let now = cards::board(&run);
        // openspec AS.911: the landing stone's name box, read as it comes.
        let name = guacamole::card_game::placed_stone_name(&run.vm, &run.world);
        if let Some(n) = &name
            && !name_up
        {
            let placed = guacamole::card_game::manager(&run.vm, &run.world)
                .and_then(|m| run.vm.local(m, "card being placed"))
                .map(|v| run.vm.value(v))
                .and_then(|c| run.vm.field(c, "card name"))
                .and_then(|f| run.world.text_of(run.vm.value(f)));
            names.push((
                run.steps,
                now.clone(),
                n.chars().count(),
                placed.as_deref() == Some(n.as_str()),
            ));
        }
        name_up = name.is_some();
        if let Some(b) = &now {
            boards.insert(b.clone());
            if guacamole::card_game::is_tutorial_stop(b) {
                let chars = guacamole::card_game::tutorial_line(&run.vm, &run.world)
                    .map(|l| l.chars().count());
                match lines.last_mut() {
                    Some(open) if open.went.is_none() && open.stop == *b => {
                        open.line_chars = open.line_chars.or(chars);
                    }
                    _ => lines.push(TutorialStop {
                        stop: b.clone(),
                        line_chars: chars,
                        came: run.steps,
                        went: None,
                    }),
                }
            }
            if stones_at_board.is_none() {
                stones_at_board = stones_collected(&run);
            }
        }
        let fangs = behaviour(&run, guacamole::level_205::CARD_HOUSE_PIRATE);
        let scene = behaviour(&run, "CardPirate_Casino_Cine");
        if debug && ended_at.is_some() && run.steps.is_multiple_of(50) && run.steps < 14_500 {
            println!(
                "AS366 step {} prompt {:?} page {:?} hero {} to {by_fangs} {:.1} m, minion {:?} removed {:?}, cutscene {:?}",
                run.steps,
                guacamole::prompt::up(&run.vm, &run.world).map(|p| p.text),
                guacamole::card_game::page_up(&run.vm).map(|p| p.2),
                run.hero().pivot,
                run.hero().pivot.distance(by_fangs),
                run.minion,
                run.minion.map(|m| run.vm.removed(m)),
                cutscene_name(&run)
            );
        }
        if debug {
            let line = format!("{fangs} / {scene} / {now:?}");
            if line != dbg {
                println!("AS366 step {} {line}", run.steps);
                dbg = line;
            }
        }
        // A game's end: the board gone (a quit, a win) or a loss's replay.
        if let Some(i) = on {
            let replay =
                was.as_deref() == Some(cards::LOST) && now.as_deref() == Some(cards::GAME_START);
            if (was.is_some() && now.is_none()) || replay {
                games[i].1 = run.steps;
                last_end = run.steps;
                games[i].2 = last_board.clone();
                games[i].3 = fangs.clone();
                games[i].4 = scene.clone();
                ended_at = Some(run.steps);
                by_fangs = fangs_at + Vec3::new(1.5, 0.0, 0.0);
            }
        }
        if now.as_deref() == Some(cards::GAME_START)
            && was.as_deref() != now.as_deref()
            && let Some(&(_, seed)) = plans.get(games.len())
        {
            cards::seed(&mut run, seed);
            games.push((run.steps, 0, None, String::new(), String::new()));
            quit_sent = false;
        }
        if games.last().is_some_and(|g| g.1 == 0)
            && plans[games.len() - 1].0.is_none()
            && now.as_deref() == Some(cards::PICK_STONE)
            && !quit_sent
        {
            quit_sent = run
                .with_host(guacamole::card_game::quit)
                .unwrap_or_else(|h| panic!("the quit: {h}"));
        }
        // A quit or a win ends what a run can play: no replay follows.
        let unreplayed = was.is_some() && now.is_none();
        if now.is_some() {
            last_board.clone_from(&now);
        }
        was = now;
        if unreplayed {
            stuck = true;
        }
        if stuck && ended_at.is_some_and(|e| run.steps > e + 120) && over(&run) {
            break;
        }
        if games.len() == plans.len()
            && games.iter().all(|g| g.1 > 0)
            && ended_at.is_some_and(|e| run.steps > e + 120)
            && over(&run)
        {
            break;
        }
    }
    // His and his scene's next behaviours, 120 steps on.
    if let Some(g) = games.last_mut() {
        g.3 = behaviour(&run, guacamole::level_205::CARD_HOUSE_PIRATE);
        g.4 = behaviour(&run, "CardPirate_Casino_Cine");
    }
    let running = cards::streams_running(&run);
    let after = cards::leftovers(&run);
    println!(
        "Fangs' games: {games:?}; chances {chances:?}; rolls: first landed {} of {} ({:.1}%), second {} of {} ({:.1}%); longest unpressed stay {:?}; {} stops; running {running:?}; put back {backs}; steps {}",
        picks.first_landed,
        picks.attempts,
        picks.first(),
        picks.second,
        picks.count(),
        picks.second(),
        stays.longest_unpressed(),
        stops.len(),
        run.steps
    );
    FangsPlayed {
        games,
        picks,
        stays,
        stops,
        chances,
        running,
        backs,
        before: before.unwrap_or_default(),
        after,
        stood_in,
        boards,
        stones_before,
        stones_at_board,
        writes,
        offers,
        lines,
        names,
        run,
    }
}

/// Fangs' first game won in a story run with `who` swapped in at the house,
/// the hero given back in the TV's order ([`cards::TvBack`], his join asked
/// `TV_BACK_DELAY` steps after the give-back), waiting out the pause or
/// not: the give-back, how the join ended and the steps past it the stone
/// report's pause rested the portal; then, joined, whether he walks a full
/// stick 3 units in 150 steps on one of eight headings.
fn tv_back_after_a_won_game(who: Character, waits: bool) -> (cards::TvBack, FangsPlayed, f32) {
    let mut back = cards::TvBack::new(TV_BACK_DELAY, waits);
    let mut p = fangs_games_backed(
        &[(Some(cards::Policy::Strong), FANGS_SEEDS[2])],
        30_000,
        &|_| true,
        true,
        Some(&mut back),
        Some(who),
    );
    // The loot's reports passed (the pirate's accept presses) and his join
    // through: the run on until it ends, a stall of 1200 steps its end.
    let mut stops = Vec::new();
    for _ in 0..1200 {
        if back.ended.is_some() && !guacamole::scripts::portal_suspended(&p.run.vm) {
            break;
        }
        let press = p.run.steps % 20 < 2;
        p.run.bench.pads[0] = Pad {
            actions: [press, false, false, false],
            connected: true,
            ..Pad::default()
        };
        stops.extend(p.run.step_play().unwrap().iter().map(ToString::to_string));
        back.step(&mut p.run);
    }
    p.stops.extend(stops);
    let walked = match back.ended {
        Some(Ok(_)) => {
            let mut stops = Vec::new();
            let freed = cards::free(&mut p.run, 900, &mut stops);
            let far = if freed {
                cards::walk_off(&mut p.run, 150, &mut stops)
                    .into_iter()
                    .fold(0.0f32, f32::max)
            } else {
                0.0
            };
            p.stops.extend(stops.iter().map(ToString::to_string));
            far
        }
        _ => 0.0,
    };
    (back, p, walked)
}

/// Steps from the give-back to his join's request on the TV (chotchki's
/// third game of 2026-11-29: 9-10 at 60 a second, his model read first).
const TV_BACK_DELAY: u32 = 8;

/// openspec AS.1320 (chotchki's playtest of 2026-11-29, capture
/// `2026-11-29T20-29-51.348Z-pad`: after a won game the stone report's
/// screen couldn't be left). Hex given back after a won game in the TV's
/// order: the report's pause comes before his join is asked, so a join
/// that doesn't wait it out requests his file under the rest, his
/// definition never ticks and his entry reads no minion (the TV's "the
/// definition registered no minion template"); the join that waits joins
/// once the report's accepted, and he walks.
#[test]
#[ignore = "reads the Giants dump"]
fn hex_given_back_under_the_stone_reports_pause_joins_once_it_ends() {
    println!("load at start: {}", load());
    let started = std::time::Instant::now();
    let (back, p, walked) = tv_back_after_a_won_game(HEX, true);
    println!(
        "waiting: games {:?}, put back {}, rested at {:?}.., waited {} steps, ended {:?}, walked {walked:.2} m; {:.1} s, load {}",
        p.games,
        p.backs,
        back.rested.iter().take(4).collect::<Vec<_>>(),
        back.waited,
        back.ended,
        started.elapsed().as_secs_f32(),
        load()
    );
    assert!(p.stops.is_empty(), "{:#?}", p.stops);
    assert_eq!(p.backs, 1, "given back once");
    assert!(
        back.rested.first().is_some_and(|s| *s <= TV_BACK_DELAY),
        "the report's pause before his join was asked: {:?}",
        back.rested.first()
    );
    assert!(back.waited > 0, "his join waited");
    assert!(
        matches!(back.ended, Some(Ok(_))),
        "joined: {:?}",
        back.ended
    );
    assert!(walked > 3.0, "he walks: {walked:.2} m");
}

/// openspec AS.1320's reproduction, a probe (`AS1320_PROBE=1`, else it
/// returns at once): [`hex_given_back_under_the_stone_reports_pause_joins_once_it_ends`]
/// with the join as it went before, not waiting: how it ends.
#[test]
#[ignore = "reads the Giants dump"]
fn a_probe_of_hex_given_back_without_the_wait() {
    if std::env::var_os("AS1320_PROBE").is_none() {
        println!("AS1320_PROBE unset: nothing run");
        return;
    }
    let started = std::time::Instant::now();
    let (back, p, walked) = tv_back_after_a_won_game(HEX, false);
    println!(
        "not waiting: games {:?}, put back {}, rested at {:?}.., ended {:?}, walked {walked:.2} m, {} stops; {:.1} s, load {}",
        p.games,
        p.backs,
        back.rested.iter().take(4).collect::<Vec<_>>(),
        back.ended,
        p.stops.len(),
        started.elapsed().as_secs_f32(),
        load()
    );
}

/// The as-pt29-cards review's probe (openspec AS.1327: the lane's TV
/// driver got no second question after a won game), `AS1327_PROBE=1`, else
/// it returns at once. A story run on 205: Fangs' first game won, the hero
/// given back in the TV's order waiting out the loot's pause
/// ([`cards::TvBack`]), then beside Fangs pressing the talk button as a
/// player presses it, the run on until a second game ends or nothing
/// happens for [`STALL`] steps. Prints the games, the join and where the
/// hero stood against Fangs. On the review's run (2026-11-29) no second
/// question came in the 20,000 steps after the win, the hero 1.6 m from
/// him; chotchki's second game that day came after he'd left the house and
/// come back.
#[test]
#[ignore = "reads the Giants dump"]
fn a_probe_of_a_second_game_after_a_won_one() {
    if std::env::var_os("AS1327_PROBE").is_none() {
        println!("AS1327_PROBE unset: nothing run");
        return;
    }
    println!("load at start: {}", load());
    let started = std::time::Instant::now();
    let mut back = cards::TvBack::new(TV_BACK_DELAY, true);
    // The run ends at the second game's end (the board gone a second time).
    let (seen, ends) = (std::cell::Cell::new(false), std::cell::Cell::new(0));
    let over = |r: &Run| {
        let on = cards::board(r).is_some();
        if seen.get() && !on {
            ends.set(ends.get() + 1);
        }
        seen.set(on);
        ends.get() >= 1
    };
    let p = fangs_games_backed(
        &[
            (Some(cards::Policy::Strong), FANGS_SEEDS[2]),
            (Some(cards::Policy::Strong), FANGS_SEEDS[0]),
        ],
        60_000,
        &over,
        true,
        Some(&mut back),
        None,
    );
    let (_, fangs_at) = p.run.placed(guacamole::level_205::CARD_HOUSE_PIRATE);
    println!(
        "rematch: games {:?}, given back {}, his join {:?} after waiting {} steps, hand offers {}, Fangs at {fangs_at}, hero at {}; {:.1} s, load {}",
        p.games,
        p.backs,
        back.ended,
        back.waited,
        p.offers.len(),
        p.run.hero().pivot,
        started.elapsed().as_secs_f32(),
        load()
    );
}

/// Fangs' `open`, which his `wait for player` asks before offering his
/// game as the card house's pirate (his placement id 5), and the step's
/// behaviours of him and the house's scene.
fn fangs_open(run: &Run) -> Option<i32> {
    let h = run.placed(guacamole::level_205::CARD_HOUSE_PIRATE).0;
    let id = run.vm.placement_of(h)?;
    run.vm
        .local(id, "open")
        .and_then(|v| run.vm.value(v).as_i32())
}

/// openspec AS.1327: after a won game Fangs offers no second game in the
/// same visit, as his script has it: his `wait for player`, as the card
/// house's pirate (placement id 5), offers only while his `open` is set,
/// and his offer clears it. A talk pressed beside him for 1,500 steps after
/// the win brings no offer (his `igc`, the question's scene), `open` 0.
/// chotchki's second game on build-1f6a0d3 (20:09:55 in his log) was
/// another pirate's: `CardGame_Template(1)_Bandit` in `play the game` at
/// his capture `2026-11-29T20-10-16.187Z-pad`, Fangs idle.
#[test]
#[ignore = "reads the Giants dump"]
fn fangs_offers_no_second_game_in_the_same_visit() {
    println!("load at start: {}", load());
    let started = std::time::Instant::now();
    let (seen, ended) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let over = |r: &Run| {
        let on = cards::board(r).is_some();
        if seen.get() && !on {
            ended.set(true);
        }
        seen.set(seen.get() || on);
        ended.get()
            && behaviour(r, guacamole::level_205::CARD_HOUSE_PIRATE) == "wait for player"
            && cutscene_name(r).is_none()
    };
    let p = fangs_games_with(
        &[(Some(cards::Policy::Strong), FANGS_SEEDS[2])],
        30_000,
        &over,
        true,
    );
    assert_eq!(p.games.len(), 1, "{:?}", p.games);
    assert_eq!(p.games[0].2.as_deref(), Some(cards::WON), "{:?}", p.games);
    let mut run = p.run;
    let mut stops = p.stops;
    let open = fangs_open(&run);
    println!(
        "after the game: open {open:?}, Fangs {}, scene {}",
        behaviour(&run, guacamole::level_205::CARD_HOUSE_PIRATE),
        behaviour(&run, "CardPirate_Casino_Cine")
    );
    run.put(Vec3::new(377.0, -304.4, 288.3), 0.0);
    let mut offered = None;
    for k in 0..1_500u32 {
        still(&mut run, &mut stops, [false, false, false, k % 20 < 2]);
        if behaviour(&run, guacamole::level_205::CARD_HOUSE_PIRATE) == "igc" {
            offered = Some(k);
            break;
        }
    }
    println!(
        "a talk beside him after the win: offer at {offered:?}, open {:?}; took {:.1} s, load {}",
        fangs_open(&run),
        started.elapsed().as_secs_f64(),
        load()
    );
    assert_eq!(open, Some(0), "his offer cleared his open");
    assert_eq!(
        offered, None,
        "no offer in the same visit, as his script has it"
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// The awake interface sprites' template names, sorted, deduplicated.
fn awake_sprites(run: &Run) -> Vec<String> {
    let Some(k) = run.world.interface() else {
        return Vec::new();
    };
    let mut names: Vec<String> = k
        .instances()
        .into_iter()
        .map(|id| k.model().sprite(id))
        .filter(|s| s.state == guac_interface::sprite::State::Awake)
        .map(|s| s.name.clone())
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The card game's clones by template name, with where each stands.
fn card_clones(run: &Run, part: &str) -> Vec<(guac_script::Handle, Vec3)> {
    let program = run.vm.program_arc();
    run.world
        .clones()
        .into_iter()
        .filter_map(|h| Some((h, run.world.actor(h)?)))
        .filter(|(_, a)| !a.removed)
        .filter(|(_, a)| {
            a.template
                .and_then(|t| program.name_of(t))
                .is_some_and(|n| n.contains(part))
        })
        .map(|(h, a)| (h, a.position))
        .collect()
}

/// openspec AS.1323-AS.1326's reads, a probe (`AS1323_PROBE=1`, else it
/// returns at once): a won game's story run, each step's board behaviour,
/// the interface sprites the scripts hold awake as they change (from the
/// board's end through the loot: the win's banner, the coins' report), and
/// the blade marks' places (clones named `Strength`) each step the board
/// waits on the player's pick and the first 120 after each stone lands. To
/// `AS1323_OUT` (the lane's folder), never the tree.
#[test]
#[ignore = "reads the Giants dump"]
fn a_probe_of_the_boards_win_loot_and_marks() {
    let Some(out) = std::env::var_os("AS1323_OUT") else {
        println!("AS1323_OUT unset: nothing run");
        return;
    };
    use std::io::Write as _;
    let file = std::rc::Rc::new(std::cell::RefCell::new(std::fs::File::create(out).unwrap()));
    let w = file.clone();
    let mut last_sprites: Vec<String> = Vec::new();
    let mut last_board: Option<String> = None;
    LOOK.with_borrow_mut(|l| {
        *l = Some(Box::new(move |run: &Run| {
            let mut f = w.borrow_mut();
            let board = cards::board(run);
            if board != last_board {
                writeln!(f, "step {} board {:?}", run.steps, board).unwrap();
                last_board.clone_from(&board);
            }
            let sprites = awake_sprites(run);
            if sprites != last_sprites {
                let gone: Vec<&String> = last_sprites
                    .iter()
                    .filter(|s| !sprites.contains(s))
                    .collect();
                let came: Vec<&String> = sprites
                    .iter()
                    .filter(|s| !last_sprites.contains(s))
                    .collect();
                writeln!(f, "step {} sprites +{came:?} -{gone:?}", run.steps).unwrap();
                last_sprites = sprites;
            }
            if board.is_some() {
                let marks = card_clones(run, "Strength");
                if !marks.is_empty() {
                    let at: Vec<String> = marks
                        .iter()
                        .map(|(h, p)| format!("{h:x}@{:.3},{:.3},{:.3}", p.x, p.y, p.z))
                        .collect();
                    writeln!(f, "step {} marks {}", run.steps, at.join(" ")).unwrap();
                }
            }
        }));
    });
    let p = fangs_games_with(
        &[(Some(cards::Policy::Strong), FANGS_SEEDS[2])],
        30_000,
        &|_| true,
        true,
    );
    LOOK.with_borrow_mut(|l| *l = None);
    writeln!(file.borrow_mut(), "games {:?}, load {}", p.games, load()).unwrap();
}

/// The roster's heroes, one a toy (its variants left out), off the
/// extract's hero records: each as a [`Character`].
fn roster() -> Vec<Character> {
    let root = env_or_dotenv("GUAC_EXTRACT_DIR").expect("GUAC_EXTRACT_DIR");
    let dir = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path().join("heroes"))
        .find(|p| p.is_dir())
        .expect("an extract with heroes");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|e| {
            e.file_name()
                .to_str()?
                .strip_suffix(".ron")
                .map(str::to_owned)
        })
        .collect();
    names.sort();
    let mut out: Vec<Character> = Vec::new();
    for n in names {
        let Some(toy) = n.get(..3).and_then(|t| t.parse::<u16>().ok()) else {
            continue;
        };
        // The base record sorts first; a variant (`_Alt`, `_Legendary`, ...)
        // of a toy already listed is left out.
        if out.iter().any(|c| c.toy == toy) {
            continue;
        }
        let archive = format!("character/{}.bld", n.to_lowercase());
        out.push(Character {
            archive: Box::leak(archive.into_boxed_str()),
            load_file: Box::leak(n.into_boxed_str()),
            toy,
        });
    }
    out
}

/// openspec AS.1320's table: every hero of the roster given back after a
/// won game in the TV's order, waiting out the stone report's pause: joins
/// or doesn't, and why. `AS1320_ROSTER=all` runs them all (a 205 run to the
/// card house and a game each), a comma list of load files those; unset,
/// Crusher alone (the session's first give-back).
#[test]
#[ignore = "reads the Giants dump"]
fn every_hero_given_back_after_a_won_game_joins() {
    println!("load at start: {}", load());
    let started = std::time::Instant::now();
    let asked = std::env::var("AS1320_ROSTER").unwrap_or_else(|_| "102_Titan_Earth".into());
    let heroes: Vec<Character> = roster()
        .into_iter()
        .filter(|c| asked == "all" || asked.split(',').any(|a| a == c.load_file))
        .collect();
    assert!(!heroes.is_empty(), "none of {asked} in the roster");
    let mut table = Vec::new();
    for who in heroes {
        let one = std::time::Instant::now();
        let ran = std::panic::catch_unwind(|| tv_back_after_a_won_game(who, true));
        let row = match ran {
            Ok((back, p, walked)) => format!(
                "{} | {} | rested at +{:?} | waited {} | {:?} | walked {walked:.2} m | {} stops | {:.0} s",
                who.load_file,
                if matches!(back.ended, Some(Ok(_))) && walked > 3.0 {
                    "joins"
                } else {
                    "DOESN'T"
                },
                back.rested.first(),
                back.waited,
                back.ended,
                p.stops.len(),
                one.elapsed().as_secs_f32()
            ),
            Err(e) => format!(
                "{} | DOESN'T | the run panicked: {:?}",
                who.load_file,
                e.downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| e.downcast_ref::<&str>().copied())
            ),
        };
        println!("AS1320 {row}");
        table.push(row);
    }
    println!(
        "{} heroes in {:.1} s, load {}",
        table.len(),
        started.elapsed().as_secs_f32(),
        load()
    );
    let failed: Vec<&String> = table.iter().filter(|r| r.contains("DOESN'T")).collect();
    assert!(failed.is_empty(), "{failed:#?}");
}

/// A kid's first game (openspec AS.367's note of 2026-11-16, settled
/// 2026-11-19, the as-cards-play lane): on the TV the profile's story
/// session names the level's adventure, so on 205 Fangs' script reads the
/// save's collection and, with no stone collected yet, starts the tutorial;
/// his first win collects the starter stones into the save (the pirate's
/// `play the game`). Dreadbeard's games are never the tutorial: his script
/// asks the collection only when the adventure is 205's. A game played to
/// its own win by the strong policy, as `fangs_strong_play_wins_his_game`.
#[test]
#[ignore = "reads the Giants dump"]
fn fangs_first_game_on_a_fresh_save_is_the_tutorial_and_its_win_collects_stones() {
    println!("load at start: {}", load());
    // The board's strings are the run's by default, as the TV's model holds
    // them (openspec AS.877, AS.913): this test's lines read them, so it
    // fails if the default is ever off.
    let started = std::time::Instant::now();
    let p = fangs_games_with(
        &[(Some(cards::Policy::Strong), FANGS_SEEDS[2])],
        30_000,
        &|_| true,
        true,
    );
    for g in &p.games {
        println!("game {g:?}, {} steps", g.1 - g.0);
    }
    assert!(p.stops.is_empty(), "{:#?}", p.stops);
    assert_eq!(p.stood_in, 0, "a played game is never stood in won");
    let before = p
        .stones_before
        .clone()
        .expect("the save's collection at his question");
    assert!(before.is_empty(), "a fresh save holds no stone: {before:?}");
    let tutorial: Vec<&String> = p
        .boards
        .iter()
        .filter(|b| b.starts_with("wait for tutorial"))
        .collect();
    println!("the tutorial's behaviours: {tutorial:?}");
    assert!(tutorial.len() >= 5, "the tutorial ran: {:?}", p.boards);
    // openspec AS.877: each stop's line read off the disc by the TV's own
    // read, of a phrase's length or more (its words never printed); a stop
    // that waits on the accept passed by it, the two timed ones on their own.
    for s in &p.lines {
        println!(
            "tutorial stop {:?}: line {:?} chars, came at step {}, went {:?} (step, accept down)",
            s.stop, s.line_chars, s.came, s.went
        );
    }
    assert_eq!(p.lines.len(), tutorial.len(), "{:?}", p.lines);
    for s in &p.lines {
        let n = s.line_chars.unwrap_or_else(|| panic!("no line at {s:?}"));
        assert!((8..=400).contains(&n), "a line's length at {s:?}");
        if guacamole::card_game::tutorial_waits_on_accept(&s.stop) {
            assert!(
                matches!(s.went, Some((_, true))),
                "passed by the accept: {s:?}"
            );
        } else {
            // A timed stop went with the accept up (the player presses one
            // 10 steps into a stop, `cards::Player`): by itself, not by A.
            assert!(
                matches!(s.went, Some((_, false))),
                "went on by itself: {s:?}"
            );
        }
    }
    // openspec AS.911: a name box over each stone as it lands, its words the
    // placed stone's own name read off the disc (their length printed, never
    // the words), at the board's placement behaviour.
    for n in &p.names {
        println!(
            "a stone's name box at step {}, board {:?}: {} chars, the placed stone's own {}",
            n.0, n.1, n.2, n.3
        );
    }
    assert!(
        p.names.len() >= 4,
        "a name over each stone placed: {:?}",
        p.names
    );
    for n in &p.names {
        assert!((2..=40).contains(&n.2), "a name's length: {n:?}");
        assert!(n.3, "the placed stone's own name: {n:?}");
        assert_eq!(
            n.1.as_deref(),
            Some("general turn - wait for card placement"),
            "{n:?}"
        );
    }
    let pirate = p.run.placement(guacamole::level_205::CARD_HOUSE_PIRATE);
    assert_eq!(
        p.run.vm.local(pirate, "tutorial?"),
        Some(guac_script::Value::Int(1)),
        "his first game his tutorial"
    );
    let g = p.games.first().expect("a game");
    assert_eq!(g.2.as_deref(), Some(cards::WON), "{g:?}");
    let after = stones_collected(&p.run).expect("the save's collection after");
    println!(
        "stones collected at the board's start {:?}, after the win {after:?}",
        p.stones_at_board
    );
    // What the store was handed: each write's collection, as the row the
    // TV's keeper stores holds it.
    let won_at = g.1;
    for (at, values) in &p.writes {
        let stones: Vec<usize> = values
            .params
            .get("collection - cards")
            .map(|f| (0..f.len()).filter(|&i| f[i] != 0).collect())
            .unwrap_or_default();
        println!("a write at step {at} (the win at {won_at}): stones {stones:?}");
    }
    // Six stones, all by the win: none collected as the board started (the
    // tutorial grants none), and the save the scripts ask right after the
    // win hands the store the same six (the as-cards-play review).
    // The stones the TV's starter route gives (openspec AS.675) are these.
    let starters: Vec<usize> = guacamole::card_game::STARTER_STONES
        .iter()
        .map(|&s| usize::from(s))
        .collect();
    assert_eq!(
        p.stones_at_board.as_deref(),
        Some(&[][..]),
        "none at the board's start"
    );
    assert_eq!(after, starters, "the starter stones");
    let stored = p
        .writes
        .iter()
        .rev()
        .find(|(at, _)| *at > won_at)
        .map(|(_, v)| {
            let f = &v.params["collection - cards"];
            (0..f.len()).filter(|&i| f[i] != 0).collect::<Vec<_>>()
        });
    assert_eq!(
        stored.as_deref(),
        Some(&starters[..]),
        "the store's row after the win"
    );
    println!(
        "took {:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// A yes to Fangs on a fresh save in a build that doesn't play the card
/// game (every build without `played-card-games`): the as-cards-play review. A fresh save's
/// first game against him is the tutorial (the test above), a branch of his
/// script the hub's pirate never takes, so such a build's yes there must
/// still end as the TV's quit: the card game's start answered with nothing
/// shown and logged as not built, his result left a quit, no board, no
/// card stream, the hero walking. No stand-in turns the quit here (the
/// harness's `scene_step` would): the run is the TV's own answer.
#[test]
#[ignore = "reads the Giants dump"]
fn a_yes_to_fangs_on_a_fresh_save_is_still_a_quit_where_the_game_isnt_built() {
    println!("load at start: {}", load());
    let started = std::time::Instant::now();
    let AtTheCardHouse {
        mut run,
        mut stops,
        mut scenes,
        ..
    } = to_the_card_house();
    let mut session = guacamole::story_save::Session::new(Some("01FANGSHOST".into()));
    run.with_host(|vm, host| guacamole::story_save::serve(vm, host, &mut session, LEVEL_205))
        .unwrap_or_else(|h| panic!("the story's start: {h}"));
    assert!(!run.world.card_streams.plays_games());
    for _ in 0..600 {
        if run.hero().pivot.y < -300.0 {
            break;
        }
        run.bench.view = (38.7f32 - run.hero().pivot.x)
            .atan2(51.2 - run.hero().pivot.z)
            .to_degrees();
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    assert!(run.hero().pivot.y < -300.0, "in the card house");
    let by_fangs = Vec3::new(377.0, -304.4, 288.3);
    let pirate = run.placement(guacamole::level_205::CARD_HOUSE_PIRATE);
    let (mut yes_at, mut stones, mut board, mut seen) = (None, None, false, Vec::new());
    let mut quit_seen = false;
    let start = run.steps;
    while run.steps - start < 6000 {
        let b = behaviour(&run, guacamole::level_205::CARD_HOUSE_PIRATE);
        if seen.last() != Some(&b) {
            seen.push(b.clone());
        }
        if let Some(p) = guacamole::prompt::up(&run.vm, &run.world) {
            if yes_at.is_none() {
                stones = stones_collected(&run);
            }
            assert!(
                run.with_host(|vm, host| guacamole::prompt::answer(vm, host, &p, true))
                    .unwrap_or_else(|h| panic!("the answer: {h}"))
            );
            yes_at.get_or_insert(run.steps);
        }
        board |= cards::board(&run).is_some();
        quit_seen |= run.vm.local(pirate, "win val") == Some(guac_script::Value::Int(-2));
        if let Some(cs) = cutscene_name(&run) {
            if scenes.last().is_none_or(|(_, n)| *n != cs) {
                scenes.push((run.steps, cs));
            }
            still(&mut run, &mut stops, [false; 4]);
        } else if yes_at.is_some_and(|y| run.steps > y + 600) {
            break;
        } else {
            let me = run.hero().pivot;
            let (dx, dz) = (by_fangs.x - me.x, by_fangs.z - me.z);
            if dx.hypot(dz) < 1.0 {
                let press = yes_at.is_none() && run.steps.is_multiple_of(20);
                still(&mut run, &mut stops, [false, false, false, press]);
            } else {
                run.bench.view = dx.atan2(dz).to_degrees();
                step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
            }
        }
    }
    println!(
        "his behaviours {seen:?}; scenes {scenes:?}; unbuilt {:?}",
        run.world.unbuilt
    );
    assert!(stops.is_empty(), "{stops:#?}");
    let yes = yes_at.expect("his question answered yes");
    assert_eq!(
        stones.as_deref(),
        Some(&[][..]),
        "a fresh save holds no stone at his question"
    );
    assert_eq!(
        run.vm.local(pirate, "tutorial?"),
        Some(guac_script::Value::Int(1)),
        "a fresh save's game his tutorial"
    );
    assert!(
        run.world.unbuilt.iter().any(|w| w.contains("card game")),
        "the yes logged as not built: {:?}",
        run.world.unbuilt
    );
    assert!(quit_seen, "his result left a quit");
    assert!(!board, "no board in a build that doesn't play the game");
    assert!(cards::streams_running(&run).is_empty(), "no card stream");
    // The hero walks again.
    let from = run.hero().pivot;
    for _ in 0..90 {
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    let moved = run.hero().pivot.distance(from);
    println!(
        "yes at step {yes}; walked {moved:.2} m; took {:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
    assert!(moved > 1.0, "the hero walks again: {moved}");
}

/// The steps a played run may go without a game over before it's called
/// stuck and ends (a game is about 3,900): a broken board fails its test
/// in minutes rather than at the run's cap.
const STALL: u32 = 20_000;

/// The board's own report and the coins' report as the TV reads them,
/// each step of [`fangs_games_backed`]'s play (openspec AS.1323, AS.1324):
/// each at the highest stage it reached. Set until [`STEP_WATCH`] is
/// cleared.
type ReportsSeen = std::rc::Rc<
    std::cell::RefCell<(
        Option<guacamole::card_game::CardReport>,
        Option<guacamole::card_game::CoinCounts>,
    )>,
>;

fn watch_reports() -> ReportsSeen {
    let seen: ReportsSeen = Default::default();
    let into = seen.clone();
    STEP_WATCH.set(Some(Box::new(move |r: &Run| {
        let mut s = into.borrow_mut();
        if let Some(now) = guacamole::card_game::card_report(&r.vm, &r.world)
            && s.0.as_ref().is_none_or(|w| now.stage > w.stage)
        {
            s.0 = Some(now);
        }
        if let Some(c) = guacamole::card_game::loot_up(&r.vm, &r.world).and_then(|l| l.coin_counts)
            && s.1.is_none_or(|w| c.stage > w.stage)
        {
            s.1 = Some(c);
        }
    })));
    seen
}

/// One of Fangs' games on its own run: `plan` from `seed`, over 120 steps
/// after its end (a quit or a win: the board gone; a loss: the replay's
/// start). His card house scene starts his game itself, and after one it
/// takes his talk for its own prompt line, so each game is a run of its own.
fn fangs_game(plan: Option<cards::Policy>, seed: u32, over: &dyn Fn(&Run) -> bool) -> FangsPlayed {
    let p = fangs_games(&[(plan, seed)], 30_000, over);
    for g in &p.games {
        println!("game {g:?}, {} steps", g.1 - g.0);
    }
    assert_eq!(p.games.len(), 1, "{:?}", p.games);
    assert!(p.stops.is_empty(), "{:#?}", p.stops);
    assert_eq!(p.chances, Some((1, 100)), "his call's chances");
    assert_eq!(p.stood_in, 0, "a played game is never stood in won");
    let (longest, stay) = p.stays.longest_unpressed().expect("a stay");
    assert!(stay <= STAY_CAP, "{longest}: {stay} steps");
    p
}

/// The longest any board behaviour but the player's own waits may last
/// (the hub's, `giants_hub::STAY_CAP`).
const STAY_CAP: u32 = 600;

/// openspec AS.366: Fangs' card game in the card house played on the VM,
/// headless (3 by 3, his call's 1 and 100), quit at the player's first pick
/// through the board's own confirm: he goes on to his quit scene and
/// `wait for player`, the board down and the hero put back. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn fangs_game_quit_ends_in_his_wait_for_player() {
    println!("load at start: {}", load());
    let p = fangs_game(None, FANGS_SEEDS[0], &|r| {
        behaviour(r, guacamole::level_205::CARD_HOUSE_PIRATE) == "wait for player"
            && !r.minion.is_some_and(|m| r.vm.removed(m))
    });
    let g = &p.games[0];
    assert_eq!(
        g.2.as_deref(),
        Some(cards::PICK_STONE),
        "quit at the first pick"
    );
    let fangs = behaviour(&p.run, guacamole::level_205::CARD_HOUSE_PIRATE);
    println!(
        "after: Fangs {fangs}, scene {}",
        behaviour(&p.run, "CardPirate_Casino_Cine")
    );
    assert_eq!(fangs, "wait for player");
    // A quit wins nothing: the flag a won game's theatrics end on stays
    // down, so his scene plays no outro and the gate before the key stays
    // up, its killer asleep (the as-cards-game review: a stand-in left on
    // turned this quit into a win and the gate went).
    assert_eq!(
        global(&p.run, "CardTheatricsDone"),
        Some(guac_script::Value::Int(0))
    );
    let (killer, _) = p.run.placed("Gate_Killer");
    let killer = p.run.vm.placement_of(killer).expect("the gate's killer");
    assert!(
        !p.run.vm.removed(killer) && p.run.vm.asleep(killer),
        "the gate's killer woke or went after a quit"
    );
    // What the board's set-up took, given back: the game systems' minigame
    // data and pause menu, the level's atmospheric zone, the portal's locks
    // and minigame mode, the camera's enable; what differs is his and his
    // scene's own and the hero's (put back after the game).
    let diff = cards::differ(&p.before, &p.after);
    for d in &diff {
        println!("before the yes and after the game: {d}");
    }
    let given_back = [
        "Game Systems.",
        "level control data.atmospheric zone",
        "portal control data.disallow joining",
        "portal control data.current mode",
        "camera control data.disabled",
        "System Update Controls.",
    ];
    let kept: Vec<&String> = diff
        .iter()
        .filter(|d| given_back.iter().any(|k| d.starts_with(k)) && !d.contains("timer"))
        .collect();
    assert!(kept.is_empty(), "{kept:#?}");
    assert!(p.running.is_empty(), "{:?}", p.running);
    assert_eq!(p.backs, 1);
    println!("load at end: {}", load());
}

/// openspec AS.366: Fangs' game lost by a naive player: the report's accept
/// is the replay, the board's next game. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn fangs_game_lost_ends_in_the_replay() {
    println!("load at start: {}", load());
    let p = fangs_game(Some(cards::Policy::Weak), FANGS_SEEDS[1], &|_| true);
    let g = &p.games[0];
    assert_eq!(g.2.as_deref(), Some(cards::LOST), "{g:?}");
    assert!(cards::board(&p.run).is_some(), "the replay on");
    assert_eq!(
        behaviour(&p.run, guacamole::level_205::CARD_HOUSE_PIRATE),
        "play the game"
    );
    println!("load at end: {}", load());
}

/// openspec AS.1323 (the as-cards-reads review): a lost game raises the
/// board's own report as a loss, walked to its score line with the
/// opponent's name read; its accept is the replay, quit at the replay's
/// first pick, and the hero, given back, walks off where he stands.
#[test]
#[ignore = "reads the Giants dump"]
fn fangs_game_lost_raises_the_loss_report_then_the_hero_walks() {
    println!("load at start: {}", load());
    let seen = watch_reports();
    let p = fangs_games(
        &[
            (Some(cards::Policy::Weak), FANGS_SEEDS[1]),
            (None, FANGS_SEEDS[0]),
        ],
        30_000,
        &|r| {
            behaviour(r, guacamole::level_205::CARD_HOUSE_PIRATE) == "wait for player"
                && !r.minion.is_some_and(|m| r.vm.removed(m))
        },
    );
    STEP_WATCH.set(None);
    for g in &p.games {
        println!("game {g:?}");
    }
    assert_eq!(p.games.len(), 2, "{:?}", p.games);
    assert_eq!(p.games[0].2.as_deref(), Some(cards::LOST), "{:?}", p.games);
    assert_eq!(
        p.games[1].2.as_deref(),
        Some(cards::PICK_STONE),
        "{:?}",
        p.games
    );
    let (report, _) = seen.take();
    let report = report.expect("the board's own report raised at the loss");
    println!("the board's report: {report:?}");
    assert!(!report.won && report.player < report.enemy, "{report:?}");
    assert!(
        report.stage >= guacamole::card_game::CardReport::SCORE_AT,
        "its stages walked to the score line: {report:?}"
    );
    assert!(report.name.is_some(), "the opponent's name: {report:?}");
    assert!(p.stops.is_empty(), "{:#?}", p.stops);
    let mut run = p.run;
    let mut stops = Vec::new();
    assert!(cards::free(&mut run, 600, &mut stops), "given back");
    let walked = cards::walk_off(&mut run, 8, &mut stops);
    println!("walked {walked:?}; load at end: {}", load());
    assert!(walked.iter().any(|d| *d > 0.5), "{walked:?}");
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.366: Fangs' game won by a strong player: the board's won
/// report accepted, the board down, and he goes on through his loot to his
/// win scene. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn fangs_game_won_ends_in_his_loot() {
    println!("load at start: {}", load());
    let seen = watch_reports();
    let p = fangs_game(Some(cards::Policy::Strong), FANGS_SEEDS[2], &|_| true);
    STEP_WATCH.set(None);
    let g = &p.games[0];
    assert_eq!(g.2.as_deref(), Some(cards::WON), "{g:?}");
    // openspec AS.1323: the board's own report raised at the win and
    // walked to its score line. This seed's game is the tutorial's, which
    // pays no coins: the coins' report (AS.1324) comes only after a game
    // that isn't, as on chotchki's capture `2026-11-29T19-58-05.194Z-pad`.
    let (report, coins) = seen.take();
    let report = report.expect("the board's own report raised at the win");
    println!("the board's report: {report:?}");
    assert!(report.won && report.stage >= guacamole::card_game::CardReport::SCORE_AT);
    println!("the coins' report: {coins:?}");

    // His loot's reports pass on the player's accept (openspec AS.368):
    // 120 steps on he's past them, in his win scene's wait.
    assert_eq!(g.3, "wait for igc", "{g:?}");
    println!("load at end: {}", load());
}

/// openspec AS.368: on a fresh save Fangs' first game is the tutorial; won,
/// his loot's reports pass on the player's accept and his own script takes
/// it from there: `CardTheatricsDone` set by his script, the starter stones
/// in the save, his outro scene played and the gate's killer woken by it,
/// Fangs back at his wait for the player, nothing of ours setting a flag or a win. The tutorial deals
/// its hand with no hand select.
#[test]
#[ignore = "reads the Giants dump"]
fn fangs_win_runs_his_theatrics_to_his_own_end() {
    println!("load at start: {}", load());
    let started = std::time::Instant::now();
    let seen = watch_reports();
    let p = fangs_games_with(
        &[(Some(cards::Policy::Strong), FANGS_SEEDS[2])],
        30_000,
        // Past his outro (his scene's, after his wait for the player): his
        // prompt as the hero comes back to him.
        &|r| cutscene_name(r).as_deref() == Some("Casino Prompt"),
        true,
    );
    STEP_WATCH.set(None);
    let (report, _) = seen.take();
    let report = report.expect("the board's own report raised at the win");
    println!("the board's report: {report:?}");
    assert!(report.won && report.player > report.enemy, "{report:?}");
    assert!(
        report.stage >= guacamole::card_game::CardReport::SCORE_AT,
        "its stages walked to the score line: {report:?}"
    );
    assert!(report.name.is_some(), "the opponent's name: {report:?}");
    for g in &p.games {
        println!("game {g:?}, {} steps", g.1 - g.0);
    }
    for o in &p.offers {
        println!("offered {o:?}");
    }
    assert!(p.stops.is_empty(), "{:#?}", p.stops);
    assert_eq!(p.stood_in, 0, "a played game is never stood in won");
    assert_eq!(p.games.len(), 1, "{:?}", p.games);
    assert_eq!(
        p.games[0].2.as_deref(),
        Some(cards::WON),
        "{:?}",
        p.games[0]
    );
    assert_eq!(p.games[0].3, "wait for player", "{:?}", p.games[0]);
    assert_eq!(
        global(&p.run, "CardTheatricsDone"),
        Some(guac_script::Value::Int(1)),
        "his win's theatrics ended by his own script"
    );
    let (killer, _) = p.run.placed("Gate_Killer");
    let killer = p.run.vm.placement_of(killer).expect("the gate's killer");
    println!(
        "gate killer removed {} asleep {} behaviour {:?}",
        p.run.vm.removed(killer),
        p.run.vm.asleep(killer),
        p.run.vm.behaviour(killer)
    );
    assert!(
        p.run.vm.removed(killer) || !p.run.vm.asleep(killer),
        "the gate's killer woke after the win"
    );
    const STARTERS: [usize; 6] = [0, 12, 15, 29, 46, 53];
    assert_eq!(stones_collected(&p.run).expect("the save"), STARTERS);
    // The tutorial deals its hand with no hand select page: none offered,
    // the board at the step it starts without the TV's answer.
    assert!(p.offers.is_empty(), "{:?}", p.offers);
    println!(
        "took {:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// The steps a run of the rolls' test may take a game, about five
/// times a game's own.
const GAME_STEPS: u32 = 20_000;

/// The gate's short run of [`fangs_rolls_over_a_thousand_seeded_games`]:
/// three games, whose walk to the card house is most of its time.
const SHORT_GAMES: u32 = 3;

/// The count at and over which [`fangs_rolls_over_a_thousand_seeded_games`]
/// holds the first roll's share to 5 points: the hub's twin's (about 1,500
/// draws, the share's spread about 0.4 points).
const FULL_GAMES: u32 = 300;

/// The fewest landings `k` out of `draws` at `chance` each with more than
/// `k` landing no likelier than `tail`: the binomial's upper tail.
fn landings_bound(draws: u32, chance: f64, tail: f64) -> u32 {
    let n = f64::from(draws);
    let (mut term, mut below) = ((1.0 - chance).powf(n), 0.0);
    for k in 0..=draws {
        below += term;
        if 1.0 - below <= tail {
            return k;
        }
        let k = f64::from(k);
        term *= (n - k) / (k + 1.0) * chance / (1.0 - chance);
    }
    draws
}

/// openspec AS.583: the short run's bound by its own arithmetic: 18 draws
/// at 2 in 101 give over 3 landings once in about 2,700 runs, 16 at 1 in
/// 100 over 2 once in about 2,000.
#[test]
fn a_short_runs_landings_bound_is_the_binomials_tail() {
    assert_eq!(landings_bound(18, 2.0 / 101.0, 1e-3), 3);
    assert_eq!(landings_bound(16, 0.01, 1e-3), 2);
    assert_eq!(landings_bound(0, 0.5, 1e-3), 0);
}

/// The seeds of Fangs' three games: the quit's, the loss's, the win's.
const FANGS_SEEDS: [u32; 3] = [1, 2, 4];

/// openspec AS.366: the opponent's rolls over seeded games against Fangs
/// (from seed 1000, a weak player's games, each loss's replay the next, a
/// run walked to the card house again after a win): each roll's share
/// within 5 points of his call's chance for it, 1 and 100
/// ([`cards::Picks`]), no board behaviour but the player's own waits past
/// [`STAY_CAP`], nothing stopped. By default the gate's short run,
/// [`SHORT_GAMES`] games on one walk to the house (seeded, so the same every
/// run); the box's 1,000 only when `AS366_GAMES=1000` asks (about 90
/// minutes a third: run as three processes by `AS366_FROM` and
/// `AS366_GAMES`, their counts summed). A roll is `random 100`, 0 to 100
/// with both ends, landing at or under the chance (guac-script's crate docs,
/// Literals and rolls), so his 1 lands 2 draws in 101 (1.98%) and his 100
/// every draw. Five points about 1.98% holds at [`FULL_GAMES`] games and
/// over (about 5 draws a game); a shorter run's 15 to 20 draws can't carry
/// a share at all (one landing reads 5.6 points), so it holds the count of
/// landings under what its draws give once in a thousand runs at that
/// chance ([`landings_bound`]: 3 of 18), which a roll broken toward always
/// or often landing still fails (openspec AS.583).
#[test]
#[ignore = "reads the Giants dump; 3 games, 1,000 by AS366_GAMES"]
fn fangs_rolls_over_a_thousand_seeded_games() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let from: u32 = std::env::var("AS366_FROM").map_or(0, |v| v.parse().unwrap());
    let games: u32 =
        from + std::env::var("AS366_GAMES").map_or(SHORT_GAMES, |v| v.parse::<u32>().unwrap());
    let mut picks = cards::Picks::default();
    let mut longest: std::collections::BTreeMap<String, u32> = Default::default();
    let (mut played, mut runs, mut won) = (from, 0, 0);
    let mut stops = Vec::new();
    while played < games {
        let plans: Vec<(Option<cards::Policy>, u32)> = (played..games)
            .map(|i| (Some(cards::Policy::Weak), 1000 + i))
            .collect();
        // A board stuck mid-game ends its run and fails on the run with no
        // game over, as the hub's does.
        let cap = GAME_STEPS.saturating_mul(plans.len() as u32);
        let p = fangs_games(&plans, cap, &|_| true);
        runs += 1;
        let done = p.games.iter().filter(|g| g.1 > 0).count() as u32;
        assert!(done > 0, "a run with no game over: {:?}", p.games);
        won += p
            .games
            .iter()
            .filter(|g| g.2.as_deref() == Some(cards::WON))
            .count();
        played += done;
        assert_eq!(p.chances, Some((1, 100)), "his call's chances");
        picks.attempts += p.picks.attempts;
        picks.first_landed += p.picks.first_landed;
        picks.first += p.picks.first;
        picks.second += p.picks.second;
        picks.last += p.picks.last;
        for (b, n) in &p.stays.longest {
            let e = longest.entry(b.clone()).or_default();
            *e = (*e).max(*n);
        }
        stops.extend(p.stops);
        println!(
            "after {} games ({runs} runs, {won} won): first {:.1}% of {}, second {:.1}% of {}; {:.0} s, load {}",
            played - from,
            picks.first(),
            picks.attempts,
            picks.second(),
            picks.count(),
            started.elapsed().as_secs_f64(),
            load()
        );
    }
    println!(
        "seeds {} to {}: first landed {} of {}, second {} of {} (last {}); stays {longest:?}",
        1000 + from,
        999 + games,
        picks.first_landed,
        picks.attempts,
        picks.second,
        picks.count(),
        picks.last
    );
    // A game that never reached the opponent's pick fails here, not on a
    // share of nothing.
    assert!(picks.attempts > 0 && picks.count() > 0, "{picks:?}");
    // His call's first chance, 1, as the VM rolls it: 2 draws in 101.
    let chance = 2.0 / 101.0;
    if games - from >= FULL_GAMES {
        assert!(
            (picks.first() - 100.0 * chance).abs() <= 5.0,
            "first {:.1}% against {:.2}%",
            picks.first(),
            100.0 * chance
        );
    } else {
        let bound = landings_bound(picks.attempts, chance, 1e-3);
        assert!(
            picks.first_landed <= bound,
            "first landed {} of {}, over the {bound} its draws give once in a thousand",
            picks.first_landed,
            picks.attempts
        );
    }
    assert!(
        (picks.second() - 100.0).abs() <= 5.0,
        "second {:.1}%",
        picks.second()
    );
    // The first never played (openspec AS.480).
    println!("played: {:?} of the full lists", picks.played());
    assert_eq!(picks.first, 0, "the first played");
    let worst = longest
        .iter()
        .filter(|(b, _)| !b.starts_with("player turn") && !b.contains("tutorial"))
        .max_by_key(|(_, n)| **n);
    println!("longest unpressed stay over the games: {worst:?}");
    assert!(worst.is_some_and(|(_, n)| *n <= STAY_CAP), "{worst:?}");
    assert!(stops.is_empty(), "{:#?}", &stops[..stops.len().min(10)]);
    println!(
        "{} games in {runs} runs, {:.0} s, load at end: {}",
        played - from,
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// A fresh 205 run past its intro (skipped), the hero handed over.
fn past_the_intro(stops: &mut Vec<String>) -> Run {
    let mut run = joined_205(stops);
    for k in 0..400u32 {
        still(
            &mut run,
            stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
    }
    run
}

/// Where `name`'s placement stands in the level's file.
fn placed_at(run: &Run, name: &str) -> Vec3 {
    let p = run
        .files
        .placed
        .iter()
        .find(|p| p.obj.unit == LEVEL && p.name == name)
        .unwrap_or_else(|| panic!("{name} placed"));
    Vec3::from_array(p.position)
}

/// openspec AS.1335 (chotchki's playtest of build-1f6a0d3, captures
/// `2026-11-29T20-23-44.976Z-pad`, `2026-11-29T20-24-28.914Z-pad`): each of
/// 205's monster doors, woken by a hero near, stands as both its leaves,
/// its STARTUP's other half (`Interior_Door_Fake`) spawned facing back
/// across the doorway. Unlisted, one leaf stood alone, half open.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_enemy_doors_stand_as_both_leaves() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = past_the_intro(&mut stops);
    // The far yard's two, then Setup_004's from the town and from its
    // east street.
    for (at, doors) in [
        (
            Vec3::new(-25.0, 42.3, -88.0),
            &["Interior_Door(9)", "Interior_Door(10)"][..],
        ),
        (Vec3::new(-33.5, 33.1, -28.3), &["Interior_Door(6)"][..]),
        (Vec3::new(15.0, 36.5, -2.0), &["Interior_Door(8)"][..]),
    ] {
        run.put(at, 0.0);
        for _ in 0..30 {
            still(&mut run, &mut stops, [false; 4]);
        }
        for door in doors {
            let (h, placed) = run.placed(door);
            assert!(awake(&run, h), "{door} awake");
            let leaves = clones_near(&run, placed, 5.0);
            println!("{door}: {leaves:?}");
            assert!(
                leaves.iter().any(|c| c == "Interior_Door_Fake"),
                "{door}'s other leaf: {leaves:?}"
            );
            // openspec AS.1420 (point 21): the other leaf stands across the
            // doorway, 12 ft along its door's facing (8 ft for the scaled
            // door, id 2), turned back; read at 0 every leaf went south and
            // stood in the far yard's walls.
            let d = run.world.actor(h).unwrap();
            let feet = if d.id == 2 { 8.0 } else { 12.0 };
            let want = d.position
                + guacamole::script_engine::direction(d.angles.facing, 0.0) * (feet * 0.3048);
            let fake = run
                .world
                .clones()
                .into_iter()
                .filter(|c| run.world.name(*c) == "Interior_Door_Fake")
                .filter_map(|c| run.world.actor(c).filter(|a| a.active && !a.removed))
                .min_by(|a, b| {
                    a.position
                        .distance(placed)
                        .total_cmp(&b.position.distance(placed))
                })
                .unwrap();
            let off = fake.position.distance(want);
            let turn = (fake.angles.facing - d.angles.facing - 180.0).rem_euclid(360.0);
            println!(
                "{door} facing {:.0}: its leaf at {} facing {:.0}, {off:.2} m off {want}",
                d.angles.facing, fake.position, fake.angles.facing
            );
            assert!(off < 0.05, "{door}'s other leaf {off:.2} m off its doorway");
            assert!(
                turn.min(360.0 - turn) < 0.5,
                "{door}'s other leaf turned {turn}"
            );
        }
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1336 (captures `2026-11-29T20-20-51.742Z-pad`,
/// `2026-11-29T20-21-45.925Z-pad`, `2026-11-29T20-22-16.309Z-pad`): into
/// the shop under the town through its door's controller, the shopkeeper
/// and his counter awake; a hero on the room's button pans to the spike
/// gate before the key door's house and takes it off. Unlisted, the room stood empty and the spikes stayed.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_shop_button_takes_the_spike_gate_off() {
    const SPIKES: &str = "Spike_Gate_Wooden_Template(1)";
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = past_the_intro(&mut stops);
    // In through the shop's door: its controller warps him into the room.
    run.put(run.at("Interior_Controller_5"), 0.0);
    let mut inside = None;
    for k in 0..600u32 {
        still(&mut run, &mut stops, [false; 4]);
        if run.hero().pivot.y < -250.0 {
            inside = Some(k);
            break;
        }
    }
    println!("in the shop at {inside:?}, {}", run.hero().pivot);
    assert!(inside.is_some(), "into the shop");
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    for name in ["Auric(Template)(1)", "Aurics_Counter", "SpecialButton"] {
        let (h, _) = run.placed(name);
        assert!(awake(&run, h), "{name} awake");
    }
    assert_eq!(
        behaviour(&run, SPIKES),
        "asleep",
        "the spikes before he presses"
    );
    // The breakables crowding the button (a trunk, crates, a pinata)
    // taken off, as a kid's attacks take them (an eruption from on top of
    // the pinata broke none of them in this test's first runs), then onto
    // the button.
    let button = run.at("SpecialButton");
    let crowd: Vec<_> = run
        .files
        .placed
        .iter()
        .filter(|p| {
            p.obj.unit == LEVEL
                && p.script.is_none()
                && p.physics.is_some()
                && Vec3::from_array(p.position).distance(button) < 2.6
        })
        .map(|p| (p.name.clone(), p.obj))
        .collect();
    println!("by the button: {crowd:?}");
    for (_, obj) in &crowd {
        run.world.take_off(*obj);
    }
    for _ in 0..10 {
        still(&mut run, &mut stops, [false; 4]);
    }
    run.put(button + Vec3::new(-0.4, 0.1, -0.4), 0.0);
    let mut off = None;
    let mut panned = false;
    for k in 0..1500u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k % 100 == 0 {
            println!(
                "  {k}: him at {}, {:.2} m off the button, {}",
                run.hero().pivot,
                run.hero().pivot.distance(button),
                behaviour(&run, "SpecialButton")
            );
        }
        panned |= behaviour(&run, "SpecialButton") == "cutscene door";
        if behaviour(&run, SPIKES) == "removed" {
            off = Some(run.steps);
            break;
        }
    }
    println!("the spikes off at {off:?}, panned {panned}");
    assert!(panned, "the button's pan");
    assert!(off.is_some(), "the spike gate off");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1337 (captures `2026-11-29T20-16-19.353Z-pad`,
/// `2026-11-29T20-16-48.489Z-pad`): in the undead area the puzzle's four
/// blocks start sunk under their placed height and a button raises its
/// block; the jump pad below the hill throws a hero steering south up
/// onto the ledge; the teleporter at the top sends him down to its end by
/// the town. Unlisted, the blocks stood raised, the pad threw nothing and
/// the step held him on the floor.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_undead_area_runs_its_puzzle_pad_and_teleporter() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = past_the_intro(&mut stops);
    run.put(Vec3::new(56.0, 37.1, -20.0), 0.0);
    for _ in 0..100 {
        still(&mut run, &mut stops, [false; 4]);
    }
    for b in ["Block01(1)", "Block01(2)", "Block01(3)", "Block01(4)"] {
        let (placed, now) = (placed_at(&run, b), run.at(b));
        println!("{b}: placed {placed}, now {now}");
        assert!(now.y < placed.y - 3.0, "{b} sunk: {now}");
    }
    // Onto the first button: its block comes up to its placed height.
    run.put(run.at("ButtonSpawner(1)") + Vec3::new(0.0, 0.1, 0.0), 0.0);
    let block = placed_at(&run, "Block01(1)");
    let mut up = None;
    for _ in 0..300 {
        still(&mut run, &mut stops, [false; 4]);
        if (run.at("Block01(1)").y - block.y).abs() < 0.05 {
            up = Some(run.steps);
            break;
        }
    }
    println!("Block01(1) up at {up:?}");
    assert!(up.is_some(), "the button raises its block");
    assert!(run.at("Block01(2)").y < placed_at(&run, "Block01(2)").y - 3.0);
    // The pad below the hill, the stick held south.
    let pad = run.at("PvP_JumpPad_SUPER(6)");
    run.put(pad + Vec3::new(0.0, 0.1, 2.4), 0.0);
    let mut top = f32::MIN;
    for _ in 0..200 {
        step(&mut run, &mut stops, Stick::new(0.0, -1.0), [false; 4]);
        top = top.max(run.hero().pivot.y);
    }
    let landed = run.hero().pivot;
    println!("off the pad: top {top:.2}, landed {landed}");
    assert!(top > pad.y + 5.0, "thrown: {top}");
    assert!(
        landed.y > pad.y + 2.0 && landed.z < pad.z - 5.0,
        "on the ledge: {landed}"
    );
    // The teleporter at the top.
    let end = run.at("TeleporterEnd(1)");
    run.put(run.at("TeleporterStart(1)") + Vec3::new(0.0, 0.1, 0.0), 0.0);
    let mut sent = None;
    for _ in 0..400 {
        still(&mut run, &mut stops, [false; 4]);
        if run.hero().pivot.distance(end) < 1.5 {
            sent = Some(run.steps);
            break;
        }
    }
    println!("sent to its end at {sent:?}: {}", run.hero().pivot);
    assert!(sent.is_some(), "sent down to {end}");
    // Its end stands by the undead area's own elemental wall, on the
    // town's floor: he walks from it to where the story's walk stands to
    // shove the town's east block (openspec AS.3111, `giants_one_way`'s
    // `WALKED`).
    let by = run.at(EAST_BLOCK) + Vec3::new(0.0, 0.0, 3.15);
    let (mut scenes, mut trail) = (Vec::new(), Trail::default());
    walk_near(&mut run, &mut stops, &mut scenes, &mut trail, by, 4.0);
    let at = run.hero().pivot;
    let off = (at.x - by.x).hypot(at.z - by.z);
    println!(
        "from its end to the east block at step {}: {at}, {off:.1} m off",
        run.steps
    );
    assert!(
        off < 3.0,
        "walked from the teleporter's end into the town: {at}"
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The corner arrows (`Elemental_Icon_Hint` id 101) live within `r` m of
/// `at`: each one's facing.
fn corner_arrows(run: &Run, at: Vec3, r: f32) -> Vec<f32> {
    run.world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h) == "Elemental_Icon_Hint")
        .filter_map(|h| run.world.actor(h))
        .filter(|a| a.active && !a.removed && a.id == 101 && a.position.distance(at) < r)
        .map(|a| a.angles.facing)
        .collect()
}

/// `block` shoved along `heading` (degrees) as a kid pushes it, the stick
/// held at a point 3 m past it, until `done` holds or `cap` steps pass.
fn shove_until(
    run: &mut Run,
    stops: &mut Vec<String>,
    block: &str,
    heading: f32,
    cap: u32,
    done: &dyn Fn(Vec3) -> bool,
) -> Vec3 {
    let h = run.placed(block).0;
    let along = Vec3::new(heading.to_radians().sin(), 0.0, heading.to_radians().cos());
    for _ in 0..cap {
        let at = run.world.actor(h).unwrap().position;
        if done(at) {
            break;
        }
        let aim = at + along * 3.0;
        let me = run.hero().pivot;
        run.bench.view = (aim.x - me.x).atan2(aim.z - me.z).to_degrees();
        run.bench.hold_view = true;
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    for _ in 0..60 {
        still(run, stops, [false; 4]);
    }
    run.world.actor(h).unwrap().position
}

/// openspec AS.2082 (chotchki's playtest of build-e91c79c, captures
/// `2026-12-05T03-54-52.536Z-pad`, "pushing into the barrels didn't break
/// them", and `2026-12-05T03-55-35.474Z-pad`): the rail cannon by the gate
/// (`Push_Block_Template(9)`) pushed west on the stick to its track's end
/// smashes the barrels in its way as it runs onto them (its move's aim, a
/// 7 ft strip 21 ft ahead along its leg, hurts each for 1000): (18) and
/// (21); his Stealth Elf's attacks then break (17), (20) and (22). The aim
/// wrote its facing onto its own remembered point, which our host refused,
/// so it aimed along the cannon's own facing, east, behind it: it smashed
/// nothing and left (17), (18) and (21) inside its solid, where no hit
/// reached them.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_rail_cannon_pushed_onto_its_barrels_smashes_them() {
    println!("load at start: {}", load());
    let elf = Character {
        archive: "character/026_stealthelf.bld",
        load_file: "026_StealthElf",
        toy: 26,
    };
    let mut stops = Vec::new();
    let mut run = joined_205_with(
        &mut stops,
        Setup {
            character: Some(elf),
            ..setup()
        },
    );
    for k in 0..400u32 {
        still(
            &mut run,
            &mut stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
    }
    let barrels = [
        "barrel_clown_intact(17)",
        "barrel_clown_intact(18)",
        "barrel_clown_intact(20)",
        "barrel_clown_intact(21)",
        "barrel_clown_intact(22)",
    ];
    // By the cannon's east side, out of the barrels' way: it wakes there.
    let start = run.at(PUSH_CANNON);
    run.put(start + Vec3::new(3.2, 0.2, 0.0), 270.0);
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(
        behaviour(&run, PUSH_CANNON).starts_with("1."),
        "the cannon waits for a push: {}",
        behaviour(&run, PUSH_CANNON)
    );
    let end = shove_until(&mut run, &mut stops, PUSH_CANNON, 270.0, 6000, &|at| {
        at.x < -45.0
    });
    let smashed: Vec<bool> = barrels.iter().map(|b| taken(&run, b)).collect();
    println!("the cannon pushed to {end}; smashed {smashed:?}");
    assert!(end.x < -45.0, "pushed to its track's end: {end}");
    assert_eq!(
        smashed,
        [false, true, false, true, false],
        "the two in its way smashed by its push"
    );
    // The rest by his attacks.
    for b in barrels {
        if taken(&run, b) {
            continue;
        }
        let at = run.at(b);
        let broke = head_for(&mut run, &mut stops, at, 900, true, &|r| taken(r, b));
        println!("{b} at {at}: broken {}", taken(&run, b));
        assert!(broke && taken(&run, b), "{b} broken by his attacks");
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.2070 (chotchki's playtests: `2026-11-29T20-18-14.539Z-pad`,
/// "the wrong push icon shows up", and `2026-12-05T04-02-45.045Z-pad`, "left
/// plus down instead of right plus down"): the undead area's push block
/// pushed west to its corner, where its track turns north (+z), shows its
/// corner arrow at 270, pointing back east and on north, the two ways it
/// can go from there; then it goes on north. Its waypoints' facings read
/// as written (-90 for west), the script's corner cases fell to their
/// fallback, the block's own facing, 180: an arrow pointing west and north.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_undead_push_block_shows_its_corner_arrow_the_ways_it_goes() {
    const BLOCK: &str = "Push_Block_Template(11)";
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = past_the_intro(&mut stops);
    let h = run.placed(BLOCK).0;
    let start = run.world.actor(h).unwrap().position;
    // It wakes at its west leg's start, (61.88, -40.46); from its east side
    // west to the corner at (52.56, -40.31).
    run.put(start + Vec3::new(2.6, 0.2, 0.0), 270.0);
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(
        corner_arrows(&run, start, 6.0).is_empty(),
        "no corner arrow on its leg"
    );
    let at = shove_until(&mut run, &mut stops, BLOCK, 270.0, 4000, &|at| at.x < 52.8);
    let arrows = corner_arrows(&run, at, 6.0);
    println!("at its corner {at}: corner arrows facing {arrows:?}");
    assert!(at.x < 52.8, "pushed to its corner: {at}");
    assert_eq!(arrows.len(), 1, "its one corner arrow");
    assert!(
        (arrows[0] - 270.0).abs() < 0.5,
        "the corner arrow at 270 (back east, on north): {}",
        arrows[0]
    );
    // On north from the corner, the way the arrow says.
    run.put(at + Vec3::new(0.0, 0.2, -2.6), 0.0);
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let on = shove_until(&mut run, &mut stops, BLOCK, 0.0, 3000, &|b| b.z > -36.5);
    println!("pushed on north to {on}");
    assert!(on.z > -36.5, "on north: {on}");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Whether `name`'s placement has been taken off (a breakable broken).
fn taken(run: &Run, name: &str) -> bool {
    let p = run
        .files
        .placed
        .iter()
        .find(|p| p.obj.unit == LEVEL && p.name == name)
        .unwrap_or_else(|| panic!("{name} placed"));
    run.world.taken_off(p.obj)
}

/// The stick toward `to` for up to `cap` steps, attack 1 tapped as he goes
/// if `attack`, until he stands within 0.6 m of it across the ground or
/// `done` holds: whether he got there.
fn head_for(
    run: &mut Run,
    stops: &mut Vec<String>,
    to: Vec3,
    cap: u32,
    attack: bool,
    done: &dyn Fn(&Run) -> bool,
) -> bool {
    for k in 0..cap {
        let me = run.hero().pivot;
        if (to.x - me.x).hypot(to.z - me.z) < 0.6 || done(run) {
            return true;
        }
        run.bench.view = (to.x - me.x).atan2(to.z - me.z).to_degrees();
        run.bench.hold_view = true;
        step(
            run,
            stops,
            Stick::new(0.0, 1.0),
            [attack && k % 14 < 7, false, false, false],
        );
    }
    false
}

/// openspec AS.2071 (chotchki's playtests: `2026-11-29T20-21-45.925Z-pad`,
/// "not sure if that post should directly in front of the door", and his
/// still `2026-12-05T04-10-34.429Z-pad`, "all barrels broken its still
/// there"), played in his order on his Giant (Eye Brawl): the barrels and
/// trunk before the key door's house broken by his attacks leave the spike
/// post (`Spike_Gate_Wooden_Template(1)`, five spikes across the doorway on
/// its first wake) standing, since only the shop's button takes it off (the
/// game's own: a secret's lock); into the shop
/// through its door on the stick, the button's crowd broken by his attacks
/// and onto the button, the post goes and the house's controller gets its
/// range back (it takes him in from then). After his barrels he goes out
/// of the post's range and back three times, and each wake builds its row
/// of five again (openspec AS.2081: kept over a sleep, its STARTUP's own
/// narrowed width built a row a spike shorter at each wake, down to the one
/// post in his capture).
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_post_before_the_key_door_stays_till_the_shops_button_in_his_order() {
    const POST: &str = "Spike_Gate_Wooden_Template(1)";
    println!("load at start: {}", load());
    let eye_brawl = Character {
        archive: "character/114_mummy.bld",
        load_file: "114_Mummy",
        toy: 114,
    };
    let mut stops = Vec::new();
    let mut run = joined_205_with(
        &mut stops,
        Setup {
            character: Some(eye_brawl),
            ..setup()
        },
    );
    for k in 0..400u32 {
        still(
            &mut run,
            &mut stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
    }
    let post = run.at(POST);
    let spikes = |run: &Run| {
        run.world
            .clones()
            .into_iter()
            .filter(|h| run.world.name(*h) == "Gate_Spikes_Spike")
            .filter_map(|h| run.world.actor(h))
            .filter(|a| a.active && !a.removed && a.position.distance(post) < 6.0)
            .count()
    };
    // His barrels and trunk by the house, each broken by his attacks.
    let his = [
        "barrel_clown_intact(83)",
        "barrel_clown_intact(19)",
        "barrel_clown_intact(82)",
        "barrel_clown_intact(11)",
        "mabu_trunk(8)",
    ];
    run.put(Vec3::new(-14.22, 33.2, -29.45), 147.4);
    for b in his {
        let at = run.at(b);
        let broke = head_for(&mut run, &mut stops, at, 900, true, &|r| taken(r, b));
        println!("{b} at {at}: broken {}", taken(&run, b));
        assert!(broke && taken(&run, b), "{b} broken by his attacks");
    }
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let standing = spikes(&run);
    println!(
        "after his barrels: the post {}, {standing} spikes",
        behaviour(&run, POST)
    );
    assert_eq!(behaviour(&run, POST), "wait to be opened", "the post stays");
    assert_eq!(standing, 5, "its five spikes across the doorway");
    // Away out of the post's range and back three times, as his play took
    // him round the level past it: it sleeps and wakes, and builds its row
    // again each time.
    for far in [
        Vec3::new(56.0, 37.1, -20.0),
        Vec3::new(-40.2, 30.9, 72.56),
        Vec3::new(56.0, 37.1, -20.0),
    ] {
        run.put(far, 0.0);
        for _ in 0..200 {
            still(&mut run, &mut stops, [false; 4]);
        }
        assert_eq!(behaviour(&run, POST), "asleep", "out of the post's range");
        run.put(post + Vec3::new(6.0, 0.3, 3.0), 225.0);
        for _ in 0..200 {
            still(&mut run, &mut stops, [false; 4]);
        }
        println!("back by the post: {} spikes", spikes(&run));
        // openspec AS.2081: whole at each wake; it went 4, 4, 4 before.
        assert_eq!(spikes(&run), 5, "the row whole after a wake");
    }
    // Into the shop through its door, round the bench before it.
    let door = run.at("Interior_Door(5)");
    run.put(
        run.at("Interior_Controller_5") + Vec3::new(4.0, 0.2, 0.0),
        270.0,
    );
    let inside = |r: &Run| r.hero().pivot.y < -250.0;
    head_for(
        &mut run,
        &mut stops,
        Vec3::new(-49.8, 33.0, -31.6),
        600,
        false,
        &inside,
    );
    head_for(&mut run, &mut stops, door, 600, false, &inside);
    assert!(inside(&run), "into the shop: {}", run.hero().pivot);
    for _ in 0..90 {
        still(&mut run, &mut stops, [false; 4]);
    }
    // To the button through its crowd, attacking as he goes, then onto it.
    let button = run.at("SpecialButton");
    let crowd = ["mabu_trunk(23)", "mabu_trunk(26)", "pinata(5)"];
    let off = head_for(&mut run, &mut stops, button, 3000, true, &|r| {
        behaviour(r, POST) == "removed"
    }) && {
        let mut k = 0;
        while behaviour(&run, POST) != "removed" && k < 1500 {
            still(&mut run, &mut stops, [false; 4]);
            k += 1;
        }
        behaviour(&run, POST) == "removed"
    };
    println!(
        "the post {} at {}; the crowd broken {:?}; Interior_Controller_6's range {:?}",
        behaviour(&run, POST),
        run.steps,
        crowd.map(|c| taken(&run, c)),
        run.world
            .actor(run.placed("Interior_Controller_6").0)
            .map(|a| a.range)
    );
    assert!(off, "the button takes the post off");
    assert_eq!(spikes(&run), 0, "no spike left in the doorway");
    assert!(
        run.world
            .actor(run.placed("Interior_Controller_6").0)
            .is_some_and(|a| a.range > 0.0),
        "the house's controller given its range"
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.2072 (chotchki's playtest of build-e91c79c, capture
/// `2026-12-05T04-05-13.069Z-pad`, "the giant passes through the blades and
/// there is no damage"): at his place in the undead area's first bone
/// blade's sweep (`Spinner(8)`, `205_Spinner.ai`), standing, his Giant (Eye
/// Brawl) and a small hero (Eruptor) are each hurt as the blade passes. Its
/// touch took the blade's capsule upright at its arm's offset, not laid
/// along the arm as its own angles lay it, and hurt neither.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_bone_blade_hurts_a_giant_and_a_small_hero_in_its_sweep() {
    println!("load at start: {}", load());
    let eye_brawl = Character {
        archive: "character/114_mummy.bld",
        load_file: "114_Mummy",
        toy: 114,
    };
    for who in [Some(eye_brawl), None] {
        let mut stops = Vec::new();
        let mut run = joined_205_with(
            &mut stops,
            Setup {
                character: who,
                ..setup()
            },
        );
        for k in 0..400u32 {
            still(
                &mut run,
                &mut stops,
                [false, false, false, k > 120 && k % 20 == 10],
            );
        }
        let his = Vec3::new(70.49, 39.8, -83.31);
        run.put(his, 180.0);
        let full = run.health().unwrap();
        let mut hits = Vec::new();
        let mut last = full;
        // Two of the blade's turns (about 295 steps each), put back on his
        // place whenever a hit knocks him off it.
        for _ in 0..650u32 {
            still(&mut run, &mut stops, [false; 4]);
            let hp = run.health().unwrap();
            if hp < last {
                hits.push((run.steps, last - hp));
            }
            last = hp;
            if run.hero().pivot.distance(his) > 1.0 {
                run.put(his, 180.0);
            }
        }
        println!(
            "toy {}: from {full}, hits {hits:?}, at {}",
            run.toy,
            run.hero().pivot
        );
        assert!(
            hits.len() >= 2,
            "toy {}: the blade hurt him: {hits:?}",
            run.toy
        );
        assert!(stops.is_empty(), "{stops:#?}");
    }
    println!("load at end: {}", load());
}

/// openspec AS.1340 (chotchki's playtest of build-1f6a0d3, captures
/// `2026-11-29T20-13-45.246Z-pad`, `2026-11-29T20-14-35.668Z-pad`): Setup_004's
/// two ledge Biclopes, alerted from below their ledge, teleport down by a
/// hero standing at his capture's place and their thrown axes hurt him: a
/// hit is a health drop on the step a thrower's `axehitstate` turns 2 (its
/// axe on a target). The throw leaves from the axe's node 0 (`J_attach_Axe`)
/// posed at the throw clip's 47 %, which the posed rigs give; at the pivot
/// (no rigs) it leaves under the floor and never lands.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_ledge_biclopes_axes_hurt_a_standing_hero() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = past_the_intro(&mut stops);
    let throwers = ["Enemy_Biclops_Heavy_S2(2)", "Enemy_Biclops_Heavy_S2(3)"];
    run.put(Vec3::new(-10.2, 38.6, -37.0), 0.0);
    for _ in 0..300 {
        still(&mut run, &mut stops, [false; 4]);
    }
    run.put(Vec3::new(14.04, 36.5, 4.93), 148.0);
    let mut hits = Vec::new();
    let mut last = run.health();
    let mut states: Vec<Option<i32>> = throwers
        .iter()
        .map(|t| local_int(&run, t, "axehitstate"))
        .collect();
    let mut quiet = 0u32;
    for _ in 0..1200 {
        still(&mut run, &mut stops, [false; 4]);
        let now: Vec<Option<i32>> = throwers
            .iter()
            .map(|t| local_int(&run, t, "axehitstate"))
            .collect();
        let health = run.health();
        if health < last {
            let hero = run.hero().pivot;
            for (i, t) in throwers.iter().enumerate() {
                if now[i] == Some(2) && states[i] != Some(2) {
                    let off = run.at(t).distance(hero);
                    println!(
                        "step {}: {t}'s axe, {last:?} -> {health:?}, {off:.1} m",
                        run.steps
                    );
                    hits.push((run.steps, off));
                }
            }
        }
        // Stalled: neither has thrown for 600 steps.
        quiet = if now == states { quiet + 1 } else { 0 };
        assert!(quiet < 600, "no throw for 600 steps at {}", run.steps);
        states = now;
        last = health;
        if hits.len() >= 2 {
            break;
        }
    }
    assert!(hits.len() >= 2, "thrown hits: {hits:?}");
    assert!(
        hits.iter().all(|(_, off)| *off > 6.0),
        "from a throw's reach: {hits:?}"
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1341 (chotchki's playtest of build-1f6a0d3, capture
/// `2026-11-29T20-12-15.704Z-pad`): the bone mounds by the rail track, in
/// his order. Thumpback breaks the Giant's gate (`Breakable_Metal_Wall(2)`)
/// first, then stands at his capture's place facing as he faced: his slam
/// (attack 2) breaks the three mounds, their range-0 twins stay off from
/// the load, and the stick south walks him through the gap past the gate's
/// line. His first attack alone from there breaks only the middle one.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_bone_mounds_break_and_open_the_way_in_his_order() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let whale = Character {
        archive: "character/107_whale.bld",
        load_file: "107_Whale",
        toy: 107,
    };
    let mut run = joined_205_with(
        &mut stops,
        Setup {
            character: Some(whale),
            ..setup()
        },
    );
    for k in 0..400u32 {
        still(
            &mut run,
            &mut stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
    }
    let gone = |run: &Run, n: &str| {
        let p = run
            .files
            .placed
            .iter()
            .find(|p| p.obj.unit == LEVEL && p.name == n)
            .unwrap_or_else(|| panic!("{n} placed"));
        run.world.taken_off(p.obj)
    };
    run.put(Vec3::new(-55.8, 30.9, 57.0), 0.0);
    for k in 0..300u32 {
        still(&mut run, &mut stops, [k % 10 < 6, false, false, false]);
    }
    assert!(gone(&run, "Breakable_Metal_Wall(2)"), "the gate first");
    let mounds = [
        "Bones_Mound2_intact(11)",
        "Bones_Mound1_intact(13)",
        "Bones_Mound1_intact(16)",
    ];
    let twins = [
        "Bones_Mound2_intact(14)",
        "Bones_Mound1_intact(25)",
        "Bones_Mound1_intact(26)",
    ];
    let his = Vec3::new(-54.68, 30.88, 65.2);
    run.put(his, 190.1);
    let mut broken = None;
    for k in 0..600u32 {
        still(&mut run, &mut stops, [false, k % 40 < 30, false, false]);
        if mounds.iter().all(|m| gone(&run, m)) {
            broken = Some(run.steps);
            break;
        }
    }
    println!("the mounds broken at {broken:?}");
    assert!(broken.is_some(), "{:?}", mounds.map(|m| gone(&run, m)));
    assert!(twins.iter().all(|t| gone(&run, t)), "the twins stay off");
    run.put(his, 190.1);
    for _ in 0..300 {
        step(&mut run, &mut stops, Stick::new(0.0, -1.0), [false; 4]);
    }
    let through = run.hero().pivot;
    println!("walked to {through}");
    assert!(through.z < 55.0, "past the gate's line (z 59.6): {through}");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1342: one of each of 205's listed breakable kinds (the clown
/// barrels' setup stays off, AS.1350), broken by an
/// eruption beside it, throws its own debris within 10 steps of the break:
/// the archetype setups (`level_205::BREAKABLE_SETUPS`) give each kind its
/// debris set. Unlisted, each broke with none.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_breakables_throw_their_own_debris() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = past_the_intro(&mut stops);
    let kinds = [
        ("barrel_mabu(10)", "barrel_mabu_debris"),
        ("Bones_Mound1_intact(1)", "Bones_Mound_debris"),
        ("CottonCandy_Cart_intact(1)", "CottonCandy_debris"),
        ("mabu_trunk(27)", "mabu_trunk_debris"),
        ("pinata(10)", "mabu_pinata"),
    ];
    let gone = |run: &Run, n: &str| {
        let p = run
            .files
            .placed
            .iter()
            .find(|p| p.obj.unit == LEVEL && p.name == n)
            .unwrap_or_else(|| panic!("{n} placed"));
        run.world.taken_off(p.obj)
    };
    for (target, debris) in kinds {
        let at = placed_at(&run, target);
        let before: std::collections::HashSet<_> = run.world.clones().into_iter().collect();
        run.put(at + Vec3::new(0.0, 0.3, 2.0), 180.0);
        let mut broke = None;
        for k in 0..600u32 {
            still(&mut run, &mut stops, [false, k % 40 < 30, false, false]);
            if gone(&run, target) {
                broke = Some(run.steps);
                break;
            }
        }
        let broke = broke.unwrap_or_else(|| panic!("{target} never broke"));
        for _ in 0..10 {
            still(&mut run, &mut stops, [false; 4]);
        }
        let made: Vec<String> = run
            .world
            .clones()
            .into_iter()
            .filter(|c| !before.contains(c))
            .map(|c| run.world.name(c))
            .filter(|n| n.starts_with(debris))
            .collect();
        println!("{target} broke at {broke}: {made:?}");
        assert!(!made.is_empty(), "{target}: no {debris}");
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1385 (chotchki's capture `2026-11-29T19-58-05.194Z-pad`: the
/// coins report after a game): the card house pirate's game won past the
/// tutorial (the
/// starter stones given in the card house, as the TV's starter route gives
/// them) raises his coins report, and the TV's read of its counts is what
/// his script handed the report: his `starting coins` and his loot's `loot
/// value`, read on the step the report came. The hero given back in the
/// TV's order ([`cards::TvBack`]), `starting coins` is the gold his figure
/// held before the game (openspec AS.1520: the give-back's take-off once
/// cleared the player's `loaded data` his pirate reads it through the tick
/// after the restore, and the start read 0); the gain is 0, his reward
/// tiers holding nothing (no script on the disc as linked fills `tier
/// rewards`).
#[test]
#[ignore = "reads the Giants dump"]
fn a_won_game_past_the_tutorial_raises_the_coins_report_with_his_counts() {
    println!("load at start: {}", load());
    STARTERS.set(true);
    type Seen = std::rc::Rc<std::cell::RefCell<Vec<String>>>;
    let seen: Seen = Default::default();
    let first: std::rc::Rc<
        std::cell::RefCell<Option<(guacamole::card_game::CoinCounts, i32, i32)>>,
    > = Default::default();
    // His figure's gold as the board came up.
    let gold: std::rc::Rc<std::cell::Cell<Option<i32>>> = Default::default();
    // The board's last behaviour before the coins came: the harness's game
    // record keeps the planned game alone (a loss's replay ends it), so the
    // win is read off the board here (seed 2 loses three boards first).
    let last_board: std::rc::Rc<std::cell::RefCell<Option<String>>> = Default::default();
    let (into, at, held, board) = (
        seen.clone(),
        first.clone(),
        gold.clone(),
        last_board.clone(),
    );
    STEP_WATCH.set(Some(Box::new(move |r: &Run| {
        if held.get().is_none() && cards::board(r).is_some() {
            held.set(r.figure_values().map(|v| v.gold as i32));
        }
        if let Some(b) = cards::board(r)
            && at.borrow().is_none()
        {
            *board.borrow_mut() = Some(b);
        }
        let Some(c) = guacamole::card_game::loot_up(&r.vm, &r.world).and_then(|l| l.coin_counts)
        else {
            return;
        };
        let pid = r.placement(guacamole::level_205::CARD_HOUSE_PIRATE);
        let loc = |n: &str| r.vm.local(pid, n).map(|v| r.vm.value(v));
        let int =
            |v: Option<guac_script::Value>| v.and_then(|v| v.as_f32()).map_or(0, |f| f as i32);
        let start = int(loc("starting coins"));
        let gain = int(loc("loot earned")
            .and_then(|e| r.vm.field(e, "loot value"))
            .map(|v| r.vm.value(v)));
        let mut a = at.borrow_mut();
        if a.is_none() {
            let player = loc("player");
            let stale = match player {
                Some(guac_script::Value::Entity(e)) => {
                    r.vm.placement_of(e)
                        .map(|id| (r.vm.removed(id), Some(id) == r.minion))
                }
                _ => None,
            };
            into.borrow_mut().push(format!(
                "step {}: counts {c:?}; his starting coins {start}, loot value {gain}; \
                 his loot earned {:?}; his player (removed, the hero joined now) {stale:?}",
                r.steps,
                loc("loot earned")
            ));
            *a = Some((c, start, gain));
        }
    })));
    let mut back = cards::TvBack::new(TV_BACK_DELAY, true);
    let p = fangs_games_backed(
        &[(Some(cards::Policy::Strong), FANGS_SEEDS[2])],
        30_000,
        &|r| behaviour(r, guacamole::level_205::CARD_HOUSE_PIRATE) == "wait for igc",
        true,
        Some(&mut back),
        None,
    );
    STEP_WATCH.set(None);
    STARTERS.set(false);
    println!(
        "his gold as the board came: {:?}; the give-back {back:?}",
        gold.get()
    );
    for l in seen.borrow().iter() {
        println!("{l}");
    }
    for g in &p.games {
        println!("game {g:?}");
    }
    let gs = global(&p.run, "Game Systems");
    let rewards = gs
        .and_then(|g| p.run.vm.field(g, "card game rewards"))
        .map(|v| p.run.vm.value(v));
    for tier in [
        "card rewards - rare",
        "card rewards - uncommon",
        "card rewards - common",
    ] {
        let n = rewards
            .and_then(|r| p.run.vm.field(r, tier))
            .map(|v| p.run.vm.value(v))
            .and_then(|t| p.run.vm.field(t, "tier rewards"))
            .map(|v| p.run.vm.value(v))
            .and_then(|v| p.run.vm.set(v).map(|s| s.len()));
        println!("{tier}: {n:?} rewards");
    }
    assert!(p.stops.is_empty(), "{:#?}", p.stops);
    let (c, start, gain) = first
        .take()
        .expect("the coins report raised after a won game past the tutorial");
    assert_eq!(
        (c.start, c.gained),
        (start, gain),
        "the read is his script's counts"
    );
    assert_eq!(
        last_board.borrow().as_deref(),
        Some(cards::WON),
        "the coins after a won board"
    );
    let gold = gold.get().expect("his figure's gold as the board came");
    assert!(gold > 0, "gold on him before the game: {gold}");
    assert_eq!(c.start, gold, "the start is the gold he held");
    assert_eq!(c.gained, 0, "his reward tiers pay nothing");
    println!("load at end: {}", load());
}

/// The triple door between the upper town and the far yard
/// (`Door_Template(4)`, with `(5)` and `(7)` on its place) and the key its
/// lock takes, on its ledge west of the upper town (openspec AS.328).
const TRIPLE_DOOR: &str = "Door_Template(4)";
const TOP_KEY: &str = "Key Spawner(2)";

/// Setup_005's controller and its foes, the far yard's (openspec AS.328).
const SETUP_005: &str = "Setup_005_Controller";

/// The town's block (Setup_004's checker's), the north street's spike gate
/// and the way up to the top key off the town (openspec AS.1425): the
/// north-west ramp's foot in the town, then up the ramp onto the plateau,
/// south through the gate along the north street, over the block at its
/// path's end onto the key ledge's ramp and up it. Points read off the
/// level's collision (the as-205-last lane's `bin/hmap.py`).
const TOWN_BLOCK: &str = "Push_Block_Template(14)";
const TOP_STREET_GATE: &str = "Spike_Gate_Wooden_Template(4)";
const NORTH_WEST_RAMP_FOOT: Vec3 = Vec3::new(-30.5, 33.4, -13.0);

/// The lobbers' ledge's south-west corner, where the way down by the clown
/// barrels starts (`as-205-doors/logs/ledge2.log`'s put).
const LEDGE_CORNER: Vec3 = Vec3::new(-30.02, 38.85, -51.66);
const UP_TO_THE_TOP_KEY: [(f32, f32); 12] = [
    (-31.5, -10.0),
    (-32.5, -4.5),
    (-35.0, 1.0),
    (-40.0, 0.5),
    (-41.6, -9.0),
    (-41.6, -20.0),
    (-41.8, -25.5),
    (-41.9, -29.6),
    (-42.6, -34.0),
    (-42.6, -48.0),
    (-46.0, -46.0),
    (-47.0, -42.5),
];
/// Off the key's ledge north, down into the pocket by Auric's door, and
/// east out of it into the town.
const OFF_THE_KEYS_LEDGE: [(f32, f32); 5] = [
    (-47.5, -38.0),
    (-47.5, -33.0),
    (-47.0, -29.6),
    (-34.0, -29.6),
    (-30.0, -24.0),
];
/// Past the east street's gap (the east block in its pit, crossed by the
/// flood's walk as the lobbers' leg crosses it), then south along the
/// street and up the slope west onto the triple door's street.
const PAST_THE_EAST_GAP: Vec3 = Vec3::new(4.5, 36.7, -40.0);
const UP_TO_THE_DOORS_STREET: [(f32, f32); 5] = [
    (4.5, -46.0),
    (3.5, -54.0),
    (-4.0, -56.5),
    (-12.0, -58.0),
    (-20.0, -62.0),
];

/// [`walk_near`] within `cap` steps, or false: where the flood is off by
/// `near` or more, or he doesn't arrive.
#[allow(clippy::too_many_arguments)]
fn try_walk_near(
    run: &mut Run,
    stops: &mut Vec<String>,
    scenes: &mut Vec<(u32, String)>,
    trail: &mut Trail,
    to: Vec3,
    near: f32,
    cap: u32,
) -> bool {
    let (way, off) = way_to(run, run.hero().pivot, to);
    if off >= near {
        return false;
    }
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let (mut next, mut stood_in) = (0, 0);
    for _ in 0..cap {
        trail.note(run);
        if scene_step(run, stops, scenes, &mut stood_in) {
            continue;
        }
        let at = run.hero().pivot;
        if flat(at, to) < 1.6 || flat(at, *way.last().unwrap()) < 0.7 {
            return true;
        }
        next = (next..(next + 6).min(way.len()))
            .min_by(|a, b| flat(at, way[*a]).total_cmp(&flat(at, way[*b])))
            .unwrap();
        let aim = way[next..]
            .iter()
            .find(|c| flat(at, **c) > 1.5)
            .unwrap_or(way.last().unwrap());
        run.bench.view = (aim.x - at.x).atan2(aim.z - at.z).to_degrees();
        run.bench.hold_view = true;
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    false
}

thread_local! {
    /// What a drive past Setup_004 had to stand in by a hook (a put), each
    /// with its step: its stops ([`on_to_the_far_yard`]).
    static HOOKS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// AS.328's walk on from Setup_004's end on `setup`: the key off its ledge
/// on the upper town, turned in the triple door with △, and through it into
/// the far yard, Dreadbeard's intro played as a hero comes near.
fn on_to_the_far_yard(setup: Setup) -> AtCali {
    let AtCali {
        at:
            AtSetup002sEnd {
                mut run,
                mut stops,
                mut scenes,
                mut trail,
                topups,
            },
        lowest,
        started,
    } = on_to_setup_004s_end(setup);
    println!(
        "Setup_004's end at step {} at {}, {:.1} s",
        run.steps,
        run.hero().pivot,
        started.elapsed().as_secs_f64()
    );
    let me = run.hero().pivot;
    for (name, to) in [
        ("the key", run.at(TOP_KEY)),
        ("the triple door", run.at(TRIPLE_DOOR)),
        ("the far yard", run.at(SETUP_005)),
    ] {
        let (way, off) = way_to(&run, me, to);
        println!(
            "from {me} to {name} {to}: {} cells, {off:.1} m off",
            way.len()
        );
    }
    // Off the lobbers' ledge where Setup_004 ended, down into the town as
    // a kid goes: the stick held along the ledge straight at its south-west
    // corner, then held at 315 down by the clown barrels (eight headings
    // from a put at the corner, `as-205-doors/logs/ledge2.log`). A stick
    // held at 225 took Tree Rex's scripts to the corner from where his walk
    // ended Setup_004; Eruptor, back on from Setup_003's end (openspec
    // AS.1940), ends it elsewhere, where 225 leaves him on the ledge and the
    // flood's way down drops into a pocket 40 m off any walk to the town.
    for _ in 0..600 {
        let me = run.hero().pivot;
        if me.x < -29.9 && me.z < -51.4 {
            break;
        }
        run.bench.view = (LEDGE_CORNER.x - me.x)
            .atan2(LEDGE_CORNER.z - me.z)
            .to_degrees();
        run.bench.hold_view = true;
        trail.note(&run);
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    for _ in 0..240 {
        if run.hero().pivot.y < 34.0 && run.hero().footing.supported {
            break;
        }
        run.bench.view = 315.0;
        run.bench.hold_view = true;
        trail.note(&run);
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    let down = run.hero().pivot;
    assert!(down.y < 34.0, "down off the lobbers' ledge: {down}");
    println!(
        "down off the ledge at {}, step {}",
        run.hero().pivot,
        run.steps
    );
    // The key, walked as a kid walks to it (openspec AS.1425; the
    // as-205-last lane's NOTES.md). Its ledge has one way up, a ramp whose
    // foot stands 3.5 m over the town, and between that foot and the north
    // street's end lies the town's block at its path's end: its solid 12 ft
    // high (its script's 0.8 of its 15 ft side), flush with both, a bridge.
    // Setup_004's checker takes it within 10 ft, which only its path's end
    // is (0.69 m off; the cell before is 5.3 m off), so Setup_004's end
    // leaves it there. The north street opens onto the plateau through the
    // spike gate Setup_004's left door's foes hold up (`Spike_Gate_Wooden_
    // Template(4)`'s open set), down once they're gone; the plateau is up
    // the town's north-west ramp.
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let checker = run.at("Setup_004_Pushblock_Checker");
    let b14 = run.at(TOWN_BLOCK);
    println!(
        "the town's block at {b14}, {:.2} m off its checker",
        flat(b14, checker)
    );
    assert!(
        flat(b14, checker) < 1.0,
        "the town's block short of its end: {}",
        run.at(TOWN_BLOCK)
    );
    assert_eq!(
        behaviour(&run, TOP_STREET_GATE),
        "spikes in down position - wait to be raised",
        "the north street's gate"
    );
    walk_to(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        NORTH_WEST_RAMP_FOOT,
        1.5,
    );
    assert!(
        go_by(
            &mut run,
            &mut stops,
            &mut scenes,
            &mut trail,
            &UP_TO_THE_TOP_KEY,
            600
        ),
        "up to the top key"
    );
    let at = run.hero().pivot;
    println!("on the key's ledge at {at}, step {}", run.steps);
    assert!(at.y > 37.5, "on the key's ledge, over the town: {at}");
    let key = run.at(TOP_KEY);
    let mut stood_in = 0;
    for _ in 0..600 {
        if key_held(&run) {
            break;
        }
        if !scene_step(&mut run, &mut stops, &mut scenes, &mut stood_in) {
            let at = run.hero().pivot;
            run.bench.view = (key.x - at.x).atan2(key.z - at.z).to_degrees();
            step(&mut run, &mut stops, Stick::new(0.0, 0.5), [false; 4]);
        }
    }
    println!(
        "the key at step {}: {} at {}",
        run.steps,
        key_held(&run),
        run.hero().pivot
    );
    assert!(key_held(&run), "the upper town's key taken");
    trail.mark(&run, "top-key");
    // To the triple door the short way down: off the ledge's north side
    // into the pocket by Auric's door and east out of it, which shoves the
    // town's block back along its path (with the block at its end it closes
    // the pocket's way into the town, and walking east from the pocket
    // shoves it; the as-205-last review's `pocket1.log`), then up the
    // north-east ramp and round by the right door's square onto the east
    // street (the lobbers' leg's way), south along it and up the slope west
    // onto the door's street, the far yard south of the door.
    let end = run.at(TOWN_BLOCK);
    assert!(
        go_by(
            &mut run,
            &mut stops,
            &mut scenes,
            &mut trail,
            &OFF_THE_KEYS_LEDGE,
            600
        ),
        "off the key's ledge into the pocket and out east"
    );
    let shoved = flat(run.at(TOWN_BLOCK), end);
    println!(
        "out of the pocket at {}, step {}; the town's block shoved back {shoved:.2} m",
        run.hero().pivot,
        run.steps
    );
    assert!(shoved > 4.0, "the town's block shoved back east: {shoved}");
    for to in [RAMP_FOOT, RAMP_TOP] {
        walk_to(&mut run, &mut stops, &mut scenes, &mut trail, to, 1.5);
    }
    let door = run.at(TRIPLE_DOOR);
    let before = door + Vec3::new(0.0, 0.0, 3.0);
    assert!(
        go_by(
            &mut run,
            &mut stops,
            &mut scenes,
            &mut trail,
            &ROUND_TO_THE_EAST_STREET,
            600
        ),
        "round to the east street"
    );
    for to in [BRIDGE_END, PAST_THE_EAST_GAP] {
        walk_to(&mut run, &mut stops, &mut scenes, &mut trail, to, 1.5);
    }
    let mut street = UP_TO_THE_DOORS_STREET.to_vec();
    street.push((before.x, before.z));
    assert!(
        go_by(&mut run, &mut stops, &mut scenes, &mut trail, &street, 600),
        "up to the triple door"
    );
    println!(
        "before the door at {}, step {}",
        run.hero().pivot,
        run.steps
    );
    assert!(
        tap_until(&mut run, &mut stops, 900, &|r| behaviour(r, TRIPLE_DOOR)
            == "done"),
        "the triple door open: {}",
        behaviour(&run, TRIPLE_DOOR)
    );
    assert!(!key_held(&run), "the key in its lock");
    println!("the triple door open at step {}", run.steps);
    trail.mark(&run, "triple-door");
    // Through it into the far yard.
    let yard = run.at(SETUP_005);
    if !try_walk_near(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        yard,
        3.0,
        3000,
    ) {
        println!(
            "STOP through the triple door: no walk from {}; put in the yard",
            run.hero().pivot
        );
        HOOKS.with_borrow_mut(|h| h.push(format!("put in the far yard at step {}", run.steps)));
        run.put(yard + Vec3::new(0.0, 0.3, 0.0), 180.0);
    }
    println!(
        "in the far yard at step {} at {}; scenes {:?}",
        run.steps,
        run.hero().pivot,
        &scenes[scenes.len().saturating_sub(4)..]
    );
    trail.mark(&run, "far-yard");
    AtCali {
        at: AtSetup002sEnd {
            run,
            stops,
            scenes,
            trail,
            topups,
        },
        lowest,
        started,
    }
}

/// openspec AS.328: level 205 from Setup_004's end through the triple door
/// into the far yard, by the pad as a kid plays it. Nothing stops and
/// nothing is put (AS.1425). On Eruptor from Setup_003's end (AS.1940,
/// AS.1950): it says nothing of a Giant past there.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_way_on_from_setup_004s_end_reaches_the_far_yard() {
    let AtCali {
        at: AtSetup002sEnd { stops, .. },
        started,
        ..
    } = on_to_the_far_yard(Setup {
        spare: Some(TREE_REX),
        ..setup()
    });
    println!("{:.1} s", started.elapsed().as_secs_f64());
    assert!(stops.is_empty(), "{stops:#?}");
    let hooks = HOOKS.with_borrow(Clone::clone);
    assert!(hooks.is_empty(), "a put on the way (AS.1425): {hooks:?}");
    println!("load at end: {}", load());
}

/// Setup_005's foes, the far yard's waves (openspec AS.328), as
/// `level_205::WAY` lists them.
const SETUP_005_FOES: [&str; 26] = [
    "Enemy_Biclops_Heavy_S2(6)",
    "Enemy_Biclops_Heavy_S2(7)",
    "Enemy_Cyclops_Near(10)",
    "Enemy_Cyclops_Near(11)",
    "Enemy_Cyclops_Near(12)",
    "Enemy_Cyclops_Near(23)",
    "Enemy_Cyclops_Near(24)",
    "Enemy_Cyclops_Near(25)",
    "Enemy_Cyclops_Near(26)",
    "Enemy_Elf_Heavy_S2(6)",
    "Enemy_Elf_Heavy_S2(7)",
    "Enemy_Elf_Lobber(11)",
    "Enemy_Elf_Lobber(12)",
    "Enemy_Elf_Lobber(13)",
    "Enemy_Elf_Lobber(14)",
    "Enemy_Elf_Lobber(17)",
    "Enemy_Elf_Lobber(18)",
    "Enemy_Chompy(17)",
    "Enemy_Chompy(18)",
    "Enemy_Chompy(19)",
    "Enemy_Chompy(20)",
    "Enemy_Chompy(21)",
    "Enemy_Chompy(22)",
    "Enemy_Chompy(23)",
    "Enemy_Chompy(24)",
    "Enemy_Chompy(25)",
];

/// openspec AS.328, AS.287: level 205 from Setup_004's end to its level
/// end, by the pad wherever a kid plays it, on Eruptor from Setup_003's end
/// (AS.1940, AS.1950: it says nothing of a Giant past there): the key and the triple door,
/// Setup_005's waves fought by their own triggers out of the far yard's
/// two houses, Dreadbeard's scenes, his question answered yes and his card
/// game played on the VM by the harness until won (a loss replays it), his
/// outro, the completion screen, its continue, the movie and the change to
/// the hub. Nothing stops and nothing is put: the key and the triple door
/// walked (AS.1425). The walk to Setup_004's end stands in Fangs' and the
/// jailed pirate's games won (`card_house_stand_in`, `jail_stand_in`).
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_way_on_from_setup_004s_end_to_the_hub() {
    use guacamole::level_205::{self, FINALE_SCENE};
    use guacamole::scripts::MovieEnd;
    let AtCali {
        at:
            AtSetup002sEnd {
                mut run,
                mut stops,
                mut scenes,
                mut trail,
                ..
            },
        started,
        ..
    } = on_to_the_far_yard(Setup {
        spare: Some(TREE_REX),
        ..setup()
    });
    run.world.plays_movies = true;
    run.world.sequence.shows_completion = true;
    // Dreadbeard's game played on the VM by the harness, as Fangs' is
    // (openspec AS.366): nothing counts his game won without the game.
    run.world.card_streams.play_games();
    let scene_state = |run: &Run| {
        let (h, _) = run.placed(FINALE_SCENE);
        run.vm
            .placement_of(h)
            .and_then(|id| run.vm.local(id, level_205::SCENE_STATE))
            .and_then(|v| run.vm.value(v).as_f32())
    };
    // Setup_005 by its own triggers: its waves out of the two houses,
    // between them Dreadbeard's scenes, fought until its controller goes.
    let goal = run.at(SETUP_005);
    let foes: Vec<&str> = SETUP_005_FOES
        .iter()
        .copied()
        .filter(|n| behaviour(&run, n) != "removed")
        .collect();
    let fought = fight(&mut run, &mut stops, SETUP_005, &foes, goal, 30000);
    scenes.extend(fought.scenes.iter().cloned());
    trail.0.extend(fought.trail.iter().copied());
    for (step, n, b) in fought.log.iter().filter(|(_, n, _)| *n == SETUP_005) {
        println!("  {step} {n} {b}");
    }
    println!(
        "Setup_005 {} at step {}, the scene at {:?}, him at {}; lowest {:?}, top-ups {}",
        if fought.ended { "ended" } else { "not ended" },
        run.steps,
        scene_state(&run),
        run.hero().pivot,
        fought.lowest,
        fought.topups.len()
    );
    assert!(
        fought.ended,
        "Setup_005: {:?}",
        &fought.log[fought.log.len().saturating_sub(12)..]
    );
    trail.mark(&run, "setup-005-end");
    // Dreadbeard: his question answered yes, his game played until he's
    // beaten (a loss replays it), his loot's reports accepted as a player
    // reads them.
    let mut asked = Vec::new();
    let mut player = cards::Player::new(cards::Policy::Strong);
    let mut boards: Vec<(u32, String)> = Vec::new();
    let from = run.steps;
    while run.world.sequence.completion.is_none() {
        assert!(
            run.steps < from + 30000,
            "no completion screen by step {}: the scene at {:?}, {:?}",
            run.steps,
            scene_state(&run),
            &scenes[scenes.len().saturating_sub(6)..]
        );
        if let Some(p) = guacamole::prompt::up(&run.vm, &run.world) {
            asked.push(match p.question {
                guac_script::Value::Object(o) => run.vm.program().name_of(o).map(str::to_owned),
                _ => None,
            });
            assert!(
                run.with_host(|vm, host| guacamole::prompt::answer(vm, host, &p, true))
                    .unwrap_or_else(|h| panic!("the answer: {h}"))
            );
        }
        if guacamole::card_game::hand_offer(&run.vm).is_some() {
            let played = run
                .with_host(|vm, host| {
                    guacamole::card_game::play_hand(
                        vm,
                        host,
                        &guacamole::card_game::HandChoice::Recommended,
                    )
                })
                .unwrap_or_else(|h| panic!("the hand select's answer: {h}"));
            assert!(played, "the hand select answered");
        }
        if let Some(b) = cards::board(&run) {
            if boards.last().is_none_or(|(_, l)| *l != b) {
                boards.push((run.steps, b));
            }
            run.bench.pads[0] = player.pad(&run);
            stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
            cards::hero_back(&mut run);
            continue;
        }
        cards::hero_back(&mut run);
        if let Some(cs) = cutscene_name(&run)
            && scenes.last().is_none_or(|(_, n)| *n != cs)
        {
            scenes.push((run.steps, cs));
        }
        let me = run.hero().pivot;
        let by = run.at(level_205::BY_DREADBEARD);
        // His loot's reports are accepted wherever he stands, as a kid
        // presses on through them: Dreadbeard's third scene sets him at the
        // card table, 3.6 m from Dreadbeard's spot on this walk (and in
        // chotchki's playtest of 2026-11-29), and he stays disabled through
        // the reports, so no stick moves him; the press alone clears them.
        let loot = behaviour(&run, level_205::DREADBEARD) == "wait for loot theatrics";
        if cutscene_name(&run).is_none() && !loot && (me.x - by.x).hypot(me.z - by.z) > 3.0 {
            run.bench.view = (by.x - me.x).atan2(by.z - me.z).to_degrees();
            run.bench.hold_view = true;
            step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
        } else {
            let accept = run.steps % 20 < 2;
            still(&mut run, &mut stops, [accept, false, false, false]);
        }
    }
    let ends: Vec<&(u32, String)> = boards
        .iter()
        .filter(|(_, b)| b.as_str() == cards::WON || b.as_str() == "lost")
        .collect();
    println!(
        "the completion screen at {}; asked {asked:?}; his games' ends {ends:?}; scenes {:?}",
        run.steps,
        &scenes[scenes.len().saturating_sub(8)..]
    );
    assert_eq!(
        ends.last().map(|e| e.1.as_str()),
        Some(cards::WON),
        "his last game won on the board"
    );
    assert!(
        run.world.removed(run.placed(level_205::DREADBEARD).0),
        "Dreadbeard off"
    );
    run.world
        .sequence
        .completion
        .as_mut()
        .unwrap()
        .continue_asked = true;
    let continued_at = run.steps;
    while run.world.level_end_movie().is_none() {
        assert!(run.steps < continued_at + 60, "no movie by {}", run.steps);
        still(&mut run, &mut stops, [false; 4]);
    }
    run.world.movie_playing();
    for _ in 0..30 {
        still(&mut run, &mut stops, [false; 4]);
    }
    run.world.movie_over(MovieEnd::Skipped);
    let over_at = run.steps;
    while run.world.level_change().is_none() {
        assert!(run.steps < over_at + 60, "no level change by {}", run.steps);
        still(&mut run, &mut stops, [false; 4]);
    }
    let change = run.world.level_change().cloned().unwrap();
    println!(
        "the change at {}: {change:?}, {:.1} s",
        run.steps,
        started.elapsed().as_secs_f64()
    );
    assert_eq!(change.name, HUB_1);
    let hooks = HOOKS.with_borrow(Clone::clone);
    println!("the drive's hooks (its stops): {hooks:?}");
    // Walked from Setup_004's end with no put (openspec AS.1425): a put is
    // a walk lost.
    assert!(hooks.is_empty(), "{hooks:?}");
    if let Some(out) = std::env::var_os("GUAC_TRAIL_OUT") {
        let points: Vec<[f32; 3]> = trail.0.iter().map(|p| p.to_array()).collect();
        let marks: Vec<(usize, &str)> = trail.1.clone();
        let json = format!(
            "{{\"points\":{points:?},\"marks\":{:?}}}",
            marks
                .iter()
                .map(|(i, n)| format!("{i}:{n}"))
                .collect::<Vec<_>>()
        );
        std::fs::write(out, json).expect("the trail written");
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// Setup_005's foes, taken off once a wave has had its time
/// ([`level_205s_far_yards_waves_knock_him_off_its_edge_and_back`]).
const FAR_YARD_FOES: [&str; 26] = [
    "Enemy_Biclops_Heavy_S2(6)",
    "Enemy_Biclops_Heavy_S2(7)",
    "Enemy_Cyclops_Near(10)",
    "Enemy_Cyclops_Near(11)",
    "Enemy_Cyclops_Near(12)",
    "Enemy_Cyclops_Near(23)",
    "Enemy_Cyclops_Near(24)",
    "Enemy_Cyclops_Near(25)",
    "Enemy_Cyclops_Near(26)",
    "Enemy_Elf_Heavy_S2(6)",
    "Enemy_Elf_Heavy_S2(7)",
    "Enemy_Elf_Lobber(11)",
    "Enemy_Elf_Lobber(12)",
    "Enemy_Elf_Lobber(13)",
    "Enemy_Elf_Lobber(14)",
    "Enemy_Elf_Lobber(17)",
    "Enemy_Elf_Lobber(18)",
    "Enemy_Chompy(17)",
    "Enemy_Chompy(18)",
    "Enemy_Chompy(19)",
    "Enemy_Chompy(20)",
    "Enemy_Chompy(21)",
    "Enemy_Chompy(22)",
    "Enemy_Chompy(23)",
    "Enemy_Chompy(24)",
    "Enemy_Chompy(25)",
];

/// Where an elf's hit carried a standing hero over the far yard's west
/// edge, which has no wall and nothing under it (openspec AS.1423).
const FAR_YARD_EDGE: Vec3 = Vec3::new(-43.80, 42.36, -84.06);

/// openspec AS.1562: on the far yard's west edge, standing and attacking
/// at chotchki's point-21 place through Setup_005's six waves, the hits
/// that knock him over the edge set him back on the yard the step after,
/// as the original sets back a hero a bite carries past an open edge
/// (AS.1501); he never drops under the yard, and the waves run to the
/// controller's end. On the base he fell to the floor of the world five
/// times in 12,000 steps and Setup_005 slept on each fall. Each wave's
/// foes are taken off 2,500 steps after it opens (standing alone he
/// swings through two), his health topped up under 150; a stall of 6,000
/// steps on one controller behaviour ends it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_far_yards_waves_knock_him_off_its_edge_and_back() {
    println!("load before: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_205(&mut stops);
    for k in 0..400u32 {
        still(
            &mut run,
            &mut stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
    }
    run.put(Vec3::new(-27.0, 42.36, -93.0), 180.0);
    let ctl = "Setup_005_Controller";
    let (mut put, mut last, mut since) = (None, String::new(), 0u32);
    let (mut lowest, mut setbacks, mut ended) = (f32::MAX, Vec::new(), None);
    for k in 0..30_000u32 {
        let scene = cutscene_name(&run).is_some();
        if put.is_none()
            && k > 200
            && !scene
            && behaviour(&run, ctl) != "check if pan done equals 1"
        {
            run.put(FAR_YARD_EDGE, 270.0);
            put = Some(run.steps);
        }
        if let (Some(hp), Some(m)) = (run.health(), run.minion)
            && hp < 150.0
        {
            guacamole::scripts::set_health(&mut run.vm, m, 250);
        }
        let attack = put.is_some() && k % 40 < 20;
        let before = run.hero().pivot;
        step(
            &mut run,
            &mut stops,
            Stick::new(0.0, 0.0),
            [attack, false, false, scene && k % 20 == 10],
        );
        let p = run.hero().pivot;
        if put.is_some() {
            lowest = lowest.min(p.y);
            if p.distance(before) > 1.0 && before.x < FAR_YARD_EDGE.x {
                setbacks.push((run.steps, before, p));
            }
        }
        let b = behaviour(&run, ctl);
        if b == "removed" {
            ended = Some(run.steps);
            break;
        }
        if b != last {
            println!("step {}: {ctl} {b}, he at {p}", run.steps);
            last = b;
            since = 0;
        }
        since += 1;
        assert!(since < 6000, "stalled at {last} by step {}", run.steps);
        if put.is_some() && k.is_multiple_of(2500) {
            let up: Vec<&str> = FAR_YARD_FOES
                .iter()
                .copied()
                .filter(|n| !matches!(behaviour(&run, n).as_str(), "removed" | "asleep" | "-"))
                .collect();
            for n in &up {
                let (h, _) = run.placed(n);
                run.vm.remove(h);
                let obj = run
                    .world
                    .handles()
                    .iter()
                    .find(|(_, v)| **v == h)
                    .map(|(o, _)| *o);
                if let Some(o) = obj {
                    run.world.take_off(o);
                }
            }
        }
    }
    println!(
        "put at {put:?}; ended {ended:?}; set back {} times {:?}; lowest {lowest:.3}; load after: {}",
        setbacks.len(),
        &setbacks[..setbacks.len().min(6)],
        load()
    );
    // Where each set-back put him, and how far past the edge each began
    // (the as-knock-back review: his trail's newest point each time).
    for (k, from, to) in &setbacks {
        println!("  set back at step {k}: from {from} to {to}");
    }
    assert!(stops.is_empty(), "{stops:?}");
    assert!(ended.is_some(), "Setup_005 never ended");
    assert!(!setbacks.is_empty(), "no hit knocked him past the edge");
    assert!(lowest > 40.0, "he fell: lowest {lowest}");
}

/// openspec AS.2195 (the as-205-posts review: a Giant held in the alley
/// before the shop that holds the key door's button) as a kid's order leaves
/// the town: past Setup_004's end, with Tree Rex swapped in where it ended.
/// `Cali_Town` stands in that alley only until Setup_004 starts (her
/// placement's place; her intro walks her out to the street), so she's at
/// her talk place now. What closes the alley from the street is the town's
/// block at its path's end, where Setup_004's checker needs it: a Giant
/// steered at the shop from the street stays east of it, as any hero does.
/// The way in is the level's other one: up the north-west ramp, along the
/// north street over the block, up the key ledge's ramp and off its north
/// side into the pocket by Auric's door, round the bench, in, the button's
/// crowd broken by his attacks, onto the button: the key door's post off.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_a_giant_reaches_the_shops_button_by_the_key_ledge_after_setup_004() {
    const POST: &str = "Spike_Gate_Wooden_Template(1)";
    println!("load at start: {}", load());
    let AtCali {
        at:
            AtSetup002sEnd {
                mut run,
                mut stops,
                mut scenes,
                mut trail,
                ..
            },
        ..
    } = on_to_setup_004s_end(Setup {
        spare: Some(TREE_REX),
        ..setup()
    });
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let cali = run.at("Cali_Town");
    let her_place = run_waypoints()[1];
    println!("Setup_004's end at step {}; Cali at {cali}", run.steps);
    assert!(
        flat(cali, her_place) < 1.0,
        "Cali at her talk place, out of the alley: {cali}"
    );
    let block = run.at(TOWN_BLOCK);
    let checker = run.at("Setup_004_Pushblock_Checker");
    assert!(
        flat(block, checker) < 1.0,
        "the town's block at its end: {block}"
    );
    run.swap_to().unwrap_or_else(|h| panic!("the swap: {h}"));
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert_eq!(run.toy, TREE_REX.toy, "Tree Rex in");
    assert!(wider_than_eruptor(&run) > 1.0, "a Giant's body");
    let inside = |r: &Run| r.hero().pivot.y < -250.0;
    // By the key door's house (put there in the town as Setup_004's end
    // leaves it), then on the stick along the street at the shop: the
    // block holds him east of it.
    run.put(Vec3::new(-14.22, 33.2, -29.45), 270.0);
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    head_for(
        &mut run,
        &mut stops,
        Vec3::new(-30.0, 33.2, -30.0),
        900,
        false,
        &inside,
    );
    head_for(
        &mut run,
        &mut stops,
        Vec3::new(-36.0, 33.1, -30.2),
        900,
        false,
        &inside,
    );
    let reached = head_for(
        &mut run,
        &mut stops,
        Vec3::new(-49.8, 33.0, -31.6),
        900,
        false,
        &inside,
    );
    let held = run.hero().pivot;
    println!("from the street at the shop: held at {held}");
    assert!(
        !reached && !inside(&run),
        "past the block from the street: {held}"
    );
    assert!(
        held.x > block.x + 2.0,
        "held east of the block: {held} (it at {block})"
    );
    // The way in: from there to the north-west ramp's foot, then up over
    // the block onto the key ledge and down into the pocket.
    walk_to(
        &mut run,
        &mut stops,
        &mut scenes,
        &mut trail,
        NORTH_WEST_RAMP_FOOT,
        1.5,
    );
    assert!(
        go_by(
            &mut run,
            &mut stops,
            &mut scenes,
            &mut trail,
            &UP_TO_THE_TOP_KEY,
            600
        ),
        "up to the key's ledge at {}",
        run.hero().pivot
    );
    println!(
        "on the key's ledge at {}, step {}",
        run.hero().pivot,
        run.steps
    );
    assert!(
        go_by(
            &mut run,
            &mut stops,
            &mut scenes,
            &mut trail,
            &OFF_THE_KEYS_LEDGE[..2],
            600
        ),
        "into the pocket at {}",
        run.hero().pivot
    );
    println!("in the pocket at {}, step {}", run.hero().pivot, run.steps);
    head_for(
        &mut run,
        &mut stops,
        Vec3::new(-49.8, 33.0, -31.6),
        600,
        false,
        &inside,
    );
    let door = run.at("Interior_Door(5)");
    head_for(&mut run, &mut stops, door, 900, false, &inside);
    assert!(inside(&run), "into the shop: {}", run.hero().pivot);
    println!("in the shop at step {}", run.steps);
    for _ in 0..90 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let button = run.at("SpecialButton");
    let off = head_for(&mut run, &mut stops, button, 3000, true, &|r| {
        behaviour(r, POST) == "removed"
    }) && {
        let mut k = 0;
        while behaviour(&run, POST) != "removed" && k < 1500 {
            still(&mut run, &mut stops, [false; 4]);
            k += 1;
        }
        behaviour(&run, POST) == "removed"
    };
    println!(
        "the post {} at step {}, him at {}",
        behaviour(&run, POST),
        run.steps,
        run.hero().pivot
    );
    assert!(off, "the key door's post off by the shop's button");
    // And out again by his own legs (the as-pt04-holds review): out of the
    // shop by its exit's box, then east out of the pocket, which shoves the
    // town's block back along its path, and along the street to the key
    // door's house. The pocket's only other side is the key ledge's wall.
    let exit = {
        let id = run.placement("Interior_Controller_5");
        let v = run.vm.local(id, "exit teleporter").expect("the exit's box");
        match run.vm.value(v) {
            guac_script::Value::Entity(e) => run.world.actor(e).map(|a| a.position),
            _ => None,
        }
        .expect("the exit's box placed")
    };
    let outside = head_for(&mut run, &mut stops, exit, 1200, false, &|r| {
        r.hero().pivot.y > 0.0
    }) && {
        let mut k = 0;
        while inside(&run) && k < 600 {
            still(&mut run, &mut stops, [false; 4]);
            k += 1;
        }
        !inside(&run)
    };
    println!(
        "out of the shop at {}, step {}",
        run.hero().pivot,
        run.steps
    );
    assert!(outside, "out of the shop: {}", run.hero().pivot);
    let end = run.at(TOWN_BLOCK);
    assert!(
        go_by(
            &mut run,
            &mut stops,
            &mut scenes,
            &mut trail,
            &OFF_THE_KEYS_LEDGE[2..],
            600
        ),
        "east out of the pocket: {}",
        run.hero().pivot
    );
    let shoved = flat(run.at(TOWN_BLOCK), end);
    println!(
        "out of the pocket at {}, step {}; the town's block shoved back {shoved:.2} m",
        run.hero().pivot,
        run.steps
    );
    assert!(shoved > 4.0, "the town's block shoved back east: {shoved}");
    let house = Vec3::new(-14.22, 33.2, -29.45);
    assert!(
        head_for(&mut run, &mut stops, house, 900, false, &inside),
        "back at the key door's house: {}",
        run.hero().pivot
    );
    println!("by the key door's house at step {}", run.steps);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The as-pt04-holds review: the town as chotchki left it at his point 21
/// (capture `2026-12-05T04-10-34.429Z-pad`): Setup_004's foes beaten and its
/// controller waiting on the town's block, the block asleep at its file's
/// place where the street crosses it, `Cali_Town` gone from the alley since
/// Setup_004's start. Tree Rex, as Setup_004's first fights leave him, on
/// the stick from the key door's house west along the street over the
/// block, into the alley and the shop, the button's crowd broken by his
/// attacks, onto the button (the post off), out by the exit's box and back
/// along the street to the house. No put: the alley is open to a Giant
/// until the block is pushed into place, which is what closes it
/// ([`level_205s_a_giant_reaches_the_shops_button_by_the_key_ledge_after_setup_004`]).
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_a_giant_walks_the_street_into_the_shop_while_setup_004_waits_on_its_block() {
    const POST: &str = "Spike_Gate_Wooden_Template(1)";
    println!("load at start: {}", load());
    let AtCali {
        at:
            AtSetup002sEnd {
                mut run,
                mut stops,
                mut scenes,
                mut trail,
                ..
            },
        ..
    } = on_to_setup_004(
        Setup {
            spare: Some(TREE_REX),
            ..setup()
        },
        true,
    );
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    assert_eq!(run.toy, TREE_REX.toy, "Tree Rex in");
    assert_eq!(
        behaviour(&run, "Setup_004_Controller"),
        "check if pushblock is in place"
    );
    let block = run.at(TOWN_BLOCK);
    assert_eq!(behaviour(&run, TOWN_BLOCK), "asleep", "the town's block");
    assert!(
        flat(block, Vec3::new(-28.15, 32.85, -29.62)) < 0.5,
        "the town's block at its file's place: {block}"
    );
    let cali = run.at("Cali_Town");
    println!("at the block's wait, step {}; Cali at {cali}", run.steps);
    assert!(
        flat(cali, Vec3::new(-41.53, 33.05, -30.6)) > 5.0,
        "Cali out of the alley: {cali}"
    );
    let inside = |r: &Run| r.hero().pivot.y < -250.0;
    let house = Vec3::new(-14.22, 33.2, -29.45);
    walk_to(&mut run, &mut stops, &mut scenes, &mut trail, house, 1.5);
    println!("by the house at {}, step {}", run.hero().pivot, run.steps);
    for to in [
        Vec3::new(-30.0, 33.2, -30.0),
        Vec3::new(-36.0, 33.1, -30.2),
        Vec3::new(-49.8, 33.0, -31.6),
    ] {
        assert!(
            head_for(&mut run, &mut stops, to, 900, false, &inside),
            "along the street toward {to}: held at {}",
            run.hero().pivot
        );
    }
    let door = run.at("Interior_Door(5)");
    head_for(&mut run, &mut stops, door, 900, false, &inside);
    assert!(inside(&run), "into the shop: {}", run.hero().pivot);
    println!("in the shop at step {}", run.steps);
    for _ in 0..90 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let button = run.at("SpecialButton");
    let off = head_for(&mut run, &mut stops, button, 3000, true, &|r| {
        behaviour(r, POST) == "removed"
    }) && {
        let mut k = 0;
        while behaviour(&run, POST) != "removed" && k < 1500 {
            still(&mut run, &mut stops, [false; 4]);
            k += 1;
        }
        behaviour(&run, POST) == "removed"
    };
    println!("the post {} at step {}", behaviour(&run, POST), run.steps);
    assert!(off, "the key door's post off by the shop's button");
    let exit = {
        let id = run.placement("Interior_Controller_5");
        let v = run.vm.local(id, "exit teleporter").expect("the exit's box");
        match run.vm.value(v) {
            guac_script::Value::Entity(e) => run.world.actor(e).map(|a| a.position),
            _ => None,
        }
        .expect("the exit's box placed")
    };
    head_for(&mut run, &mut stops, exit, 1200, false, &|r| {
        r.hero().pivot.y > 0.0
    });
    let mut k = 0;
    while inside(&run) && k < 600 {
        still(&mut run, &mut stops, [false; 4]);
        k += 1;
    }
    println!(
        "out of the shop at {}, step {}",
        run.hero().pivot,
        run.steps
    );
    assert!(!inside(&run), "out of the shop: {}", run.hero().pivot);
    for to in [
        Vec3::new(-36.0, 33.1, -30.2),
        Vec3::new(-30.0, 33.2, -30.0),
        house,
    ] {
        assert!(
            head_for(&mut run, &mut stops, to, 900, false, &inside),
            "back along the street toward {to}: held at {}",
            run.hero().pivot
        );
    }
    println!("back by the house at step {}", run.steps);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AV.30: the third crane by the air element's gate, its wheel and
/// its mast run their own scripts (`level_205::AIR_CRANE`). Handed over, he
/// is set by the wheel (`SpinCrank3`) and taps △ every 20 steps until the
/// crane (`Crane(3)`) starts round: it swings 90 degrees and its mast with
/// it. Unlisted, the wheel
/// answered nothing and the crane stood at its placed facing.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_third_crane_turns_at_its_wheel() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_205(&mut stops);
    for k in 0..3000u32 {
        still(
            &mut run,
            &mut stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
        if k > 200 && cutscene_name(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    let (_, wheel) = run.placed("SpinCrank3");
    let before = (facing(&run, "Crane(3)"), facing(&run, "Crane_Head(2)"));
    let mut turned = None;
    for side in 0..8 {
        let f = side as f32 * 45.0;
        let back = Vec3::new(-f.to_radians().sin(), 0.0, -f.to_radians().cos()) * 1.5;
        run.put(wheel + back + Vec3::new(0.0, 0.5, 0.0), f);
        for k in 0..400u32 {
            // △ until the crane starts round, then hands off.
            let press = turned.is_none() && k % 20 == 10;
            still(&mut run, &mut stops, [false, false, false, press]);
            let now = facing(&run, "Crane(3)");
            if turn_of(now, before.0) > 1.0 && turned.is_none() {
                turned = Some((side, run.steps, facing(&run, "Crane_Head(2)")));
            }
            if k % 50 == 0 {
                println!(
                    "  side {side} step {}: crane {now:.1} mast {:.1} wheel {} crane {}",
                    run.steps,
                    facing(&run, "Crane_Head(2)"),
                    behaviour(&run, "SpinCrank3"),
                    behaviour(&run, "Crane(3)")
                );
            }
        }
        if turned.is_some() {
            break;
        }
    }
    for _ in 0..300 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let after = (facing(&run, "Crane(3)"), facing(&run, "Crane_Head(2)"));
    println!("the third crane: {before:?} to {after:?}, turned {turned:?}");
    assert!(turned.is_some(), "the wheel turned the crane: {after:?}");
    let swung = turn_of(after.0, before.0);
    assert!((swung - 90.0).abs() < 1.0, "a quarter turn: {swung}");
    // The mast takes its own facing at its first tick, as the crane wakes;
    // from the turn's start it swings with the crane.
    let mast_from = turned.unwrap().2;
    assert!(
        (turn_of(after.1, mast_from) - swung).abs() < 2.0,
        "its mast with it: from {mast_from} to {}",
        after.1
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// How far apart two facings are, degrees, 0 to 180.
fn turn_of(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// A music play as a step reads it (openspec AS.2243): a `mu_` bed's or the
/// card game's board music, its name and its volume percent as the scripts
/// have set it (the hand select's slide is a volume write).
fn music_now(run: &Run) -> Vec<(String, f32)> {
    let mut now: Vec<(String, f32)> = run
        .world
        .plays()
        .iter()
        .filter_map(|p| {
            let name = p.name.as_deref()?;
            (name.starts_with("mu_") || name == CARD_MUSIC)
                .then(|| (name.to_owned(), run.world.play_params(p).volume_percent))
        })
        .collect();
    now.sort_by(|a, b| a.0.cmp(&b.0));
    now
}

/// How long the driver looks at the hand select before taking the
/// recommended hand (openspec AS.2243): six seconds, past the starter's
/// 5 s fade of the music.
const HAND_LOOK: u32 = 360;

/// The card game's board music (`CardGame_Setup.ai`'s, in
/// `cardgame_streaming`'s sounds part).
const CARD_MUSIC: &str = "snd_ph_card_game_music";

/// Whether `name` plays in `now` ([`music_now`]), and at what volume.
fn playing(now: &[(String, f32)], name: &str) -> Option<f32> {
    now.iter().find(|(n, _)| n == name).map(|m| m.1)
}

/// What the music did through a card pirate's games ([`pirates_games`]),
/// read every step: at the first hand select offered, at the first board,
/// the step the board music first played, each game's start and end steps
/// and last board, and the music at the run's last step.
#[derive(Debug, Default)]
struct GameMusic {
    at_offer: Option<(u32, Vec<(String, f32)>)>,
    /// The music at each step the hand select's offer stood.
    offer_trail: Vec<(u32, Vec<(String, f32)>)>,
    at_board: Option<(u32, Vec<(String, f32)>)>,
    card_music_from: Option<u32>,
    games: Vec<(u32, u32, Option<String>)>,
    /// Every step's music from the first game's start, by step.
    trail: Vec<(u32, Vec<(String, f32)>)>,
}

/// Which game a card pirate deals ([`pirates_games`]): with the starter
/// stones given, a game dealt through the hand select; or the card house
/// pirate's first
/// game on a fresh save, the tutorial, in a story session (no hand select).
#[derive(Debug, Clone, Copy, PartialEq)]
enum GameKind {
    Dealt,
    Tutorial,
}

/// A card pirate's games on `run`, the hero already in his room
/// (`CardStreams::play_games`): walked to `by` (x, z) and his talk pressed,
/// each question answered yes as the TV's modal answers it ([`scene_step`]);
/// each of `plans` a game, a quit by the board's own confirm at the player's
/// first pick, else played by its policy to the board's report, accepted;
/// seeded as the board starts; the hand select's recommended hand taken.
/// Over 120 steps after the last game's end (a quit or a win: the board
/// gone; a loss: the replay's start), or stalled `STALL` steps.
fn pirates_games(
    run: &mut Run,
    stops: &mut Vec<String>,
    pirate: &str,
    by: Vec3,
    plans: &[(Option<cards::Policy>, u32)],
    kind: GameKind,
) -> GameMusic {
    run.world.card_streams.play_games();
    run.world.card_streams.answer_hands_on_screen();
    if kind == GameKind::Dealt {
        // The starter stones collected, so his game isn't the tutorial and
        // deals through the hand select (openspec AS.1385's).
        let given = run
            .with_host(guacamole::card_game::give_starter_stones)
            .unwrap_or_else(|h| panic!("the starter stones: {h}"));
        assert!(given, "the starter stones given");
    }
    // The story session served as the TV serves it (`fangs_games_with`'s),
    // for the card house pirate's first game, the tutorial.
    let mut session = (kind == GameKind::Tutorial)
        .then(|| guacamole::story_save::Session::new(Some("01FANGSHOST".into())));
    let mut serve = |run: &mut Run| {
        let Some(session) = session.as_mut() else {
            return;
        };
        run.with_host(|vm, host| guacamole::story_save::serve(vm, host, session, LEVEL_205))
            .unwrap_or_else(|h| panic!("the story's session: {h}"));
        if session.take_write().is_some() {
            session.written(&mut run.world.save, Ok(()));
        }
    };
    let mut music = GameMusic::default();
    let (mut scenes, mut stood_in) = (Vec::new(), 0);
    let mut player = cards::Player::new(cards::Policy::Naive);
    let (mut was, mut last_board, mut quit_sent) = (None::<String>, None::<String>, false);
    let start = run.steps;
    let mut last_end = start;
    let mut ended_at = None::<u32>;
    let mut finished = false;
    while run.steps - last_end < STALL {
        let on = music.games.iter().position(|g| g.1 == 0);
        let plan = plans.get(on.unwrap_or(music.games.len())).copied();
        let board = cards::board(run);
        if guacamole::card_game::hand_offer(&run.vm).is_some() {
            let offered = music.at_offer.get_or_insert((run.steps, music_now(run))).0;
            music.offer_trail.push((run.steps, music_now(run)));
            // A kid's look at his hand: the offer held `HAND_LOOK` steps,
            // as long as the starter's fade, before the recommended hand.
            if run.steps < offered + HAND_LOOK {
                still(run, stops, [false; 4]);
                continue;
            }
            let played = run
                .with_host(|vm, host| {
                    guacamole::card_game::play_hand(
                        vm,
                        host,
                        &guacamole::card_game::HandChoice::Recommended,
                    )
                })
                .unwrap_or_else(|h| panic!("the hand select's answer: {h}"));
            assert!(played, "the hand select answered");
        }
        if board.is_some() {
            if music.at_board.is_none() {
                music.at_board = Some((run.steps, music_now(run)));
            }
            player.policy = plan.and_then(|p| p.0).unwrap_or(cards::Policy::Naive);
            run.bench.pads[0] = player.pad(run);
            stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        } else if LOOT_WAITS.contains(&behaviour(run, pirate).as_str()) {
            // His loot's reports, each passed on the player's accept.
            let press = run.steps % 20 < 2;
            still(run, stops, [press, false, false, false]);
        } else if cutscene_name(run).is_some_and(|c| c.ends_with("Prompt")) {
            // His game's prompt scene (the card house's `Casino Prompt`)
            // waits on the talk button.
            let press = plan.is_some() && run.steps.is_multiple_of(20);
            still(run, stops, [false, false, false, press]);
        } else if !scene_step(run, stops, &mut scenes, &mut stood_in) {
            let me = run.hero().pivot;
            let (dx, dz) = (by.x - me.x, by.z - me.z);
            let press = plan.is_some() && run.steps.is_multiple_of(20);
            if dx.hypot(dz) < 1.0 || ended_at.is_some() {
                still(run, stops, [false, false, false, press]);
            } else {
                run.bench.view = dx.atan2(dz).to_degrees();
                step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
            }
        }
        cards::hero_back(run);
        serve(run);
        let now = cards::board(run);
        if !music.games.is_empty() {
            let m = music_now(run);
            if music.card_music_from.is_none() && playing(&m, CARD_MUSIC).is_some() {
                music.card_music_from = Some(run.steps);
            }
            music.trail.push((run.steps, m));
        }
        if let Some(i) = on {
            let replay =
                was.as_deref() == Some(cards::LOST) && now.as_deref() == Some(cards::GAME_START);
            if (was.is_some() && now.is_none()) || replay {
                music.games[i].1 = run.steps;
                music.games[i].2 = last_board.clone();
                last_end = run.steps;
                ended_at = Some(run.steps);
            }
        }
        if now.as_deref() == Some(cards::GAME_START)
            && was.as_deref() != now.as_deref()
            && let Some(&(_, seed)) = plans.get(music.games.len())
        {
            cards::seed(run, seed);
            music.games.push((run.steps, 0, None));
            quit_sent = false;
        }
        if music.games.last().is_some_and(|g| g.1 == 0)
            && plans[music.games.len() - 1].0.is_none()
            && now.as_deref() == Some(cards::PICK_STONE)
            && !quit_sent
        {
            quit_sent = run
                .with_host(guacamole::card_game::quit)
                .unwrap_or_else(|h| panic!("the quit: {h}"));
        }
        if now.is_some() {
            last_board.clone_from(&now);
        }
        // A quit or a win ends what a run can play: no replay follows (a
        // loss's board may go a step before its replay's comes).
        if was.is_some() && now.is_none() && last_board.as_deref() != Some(cards::LOST) {
            finished = true;
        }
        was = now;
        if (finished || music.games.len() == plans.len())
            && music.games.iter().all(|g| g.1 > 0)
            && ended_at.is_some_and(|e| run.steps > e + 120)
            && !LOOT_WAITS.contains(&behaviour(run, pirate).as_str())
        {
            break;
        }
    }
    println!(
        "games {:?}; at the hand select {:?}; at the board {:?}; board music from {:?}; {} stops",
        music.games,
        music.at_offer,
        music.at_board,
        music.card_music_from,
        stops.len()
    );
    music
}

/// The hero walked out of the room whose controller `unit`'s file places as
/// `controller`: on the stick to its arrival point (its second waypoint),
/// then into its exit's box (its third) until he stands out of the rooms
/// (over -100 m), then still `settle` steps. The step he came out at.
fn out_of_the_room(
    run: &mut Run,
    stops: &mut Vec<String>,
    controller: &str,
    settle: u32,
    watch: &[&str],
) -> Outside {
    let [arrival, exit] = run
        .files
        .placed
        .iter()
        .find(|p| p.name == controller && p.obj.unit == LEVEL)
        .map(|p| [1, 2].map(|i| run.files.points[&p.waypoints[i]]))
        .expect("the room's arrival and exit waypoints");
    let mut to = arrival;
    let mut out = None;
    for _ in 0..2400u32 {
        if run.hero().pivot.y > -100.0 {
            out = Some(run.steps);
            break;
        }
        let mut scenes = Vec::new();
        if scene_step(run, stops, &mut scenes, &mut 0) {
            continue;
        }
        let me = run.hero().pivot;
        if (to.x - me.x).hypot(to.z - me.z) < 1.0 {
            to = exit;
        }
        run.bench.view = (to.x - me.x).atan2(to.z - me.z).to_degrees();
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    let out = out.unwrap_or_else(|| panic!("never out of {controller}: {}", run.hero().pivot));
    let mut outside = Outside {
        out,
        music: Vec::new(),
        read_at: None,
        back_in: None,
        noticed: None,
    };
    for _ in 0..settle {
        still(run, stops, [false; 4]);
        if outside.noticed.is_none()
            && watch
                .iter()
                .any(|n| !["idle", "disabled"].contains(&behaviour(run, n).as_str()))
        {
            outside.noticed = Some(run.steps);
        }
        if run.hero().pivot.y < -100.0 {
            outside.back_in = Some(run.steps);
            break;
        }
        let now = music_now(run);
        if outside.read_at.is_none() && playing(&now, ROOM_BED).is_none() {
            outside.read_at = Some(run.steps);
            outside.music = now;
        }
    }
    if outside.read_at.is_none() {
        outside.music = music_now(run);
    }
    outside
}

/// A hero walked out of a room ([`out_of_the_room`]): the step he came
/// out; the music the first step the room's bed was gone while he was out
/// (or at the settle's end) and that step; the step he was back in, if a
/// foe's knock put him there; and the step the first of the foes watched
/// left its idle.
struct Outside {
    out: u32,
    music: Vec<(String, f32)>,
    read_at: Option<u32>,
    back_in: Option<u32>,
    noticed: Option<u32>,
}

/// The rooms' own bed (the card house's and the boathouse's).
const ROOM_BED: &str = "mu_205_v2_inside";

/// The dock's Cyclopes by the boathouse's door: woken as he comes out, they
/// take their first start's ranges (openspec AS.3476) and come for a hero
/// standing there.
const DOCK_CYCLOPES: [&str; 2] = ["Enemy_Cyclops_Near(1)", "Enemy_Cyclops_Near(2)"];

/// Where a card pirate's games are played for their music (openspec
/// AS.2243): the card house's Fangs, or the boathouse pirate
/// (`CardGame_Chance`) in the room through the dock's door
/// (`Interior_Controller_7`, the one chotchki warped in by), before the
/// galleon scene takes him off (`205_Kali.ai` sets `BoatmasterState` 2,
/// which his room's scene removes him on).
#[derive(Debug, Clone, Copy, PartialEq)]
enum CardRoom {
    House,
    Boathouse,
}

/// What a kid hears round a card game in `room` ([`CardRoom`]): the music
/// through `plans` ([`pirates_games`]); then, given back and 600 steps
/// still, the music in the room; then walked out by the room's exit, the
/// step he came out, the music 600 steps on, the dynamic controller's
/// flags as he came out (`key picked up`, `in combat`, `intro music
/// switch`, `interior switcher`) and the beds started from 60 steps before
/// he came out.
struct RoundAGame {
    music: GameMusic,
    inside: Vec<(String, f32)>,
    out: u32,
    outside: Vec<(String, f32)>,
    flags: [Option<i32>; 4],
    beds_out: Vec<(u32, String)>,
    /// The step the room's bed was gone with him out, `outside` read there
    /// ([`out_of_the_room`]).
    read_at: Option<u32>,
    /// The step a foe's knock put him back in the room, if one did.
    back_in: Option<u32>,
    /// The step a dock Cyclops left its idle while he stood there.
    noticed: Option<u32>,
    stops: Vec<String>,
    kind: GameKind,
    leave: bool,
}

fn round_a_game(
    room: CardRoom,
    plans: &[(Option<cards::Policy>, u32)],
    kind: GameKind,
    leave: bool,
) -> RoundAGame {
    BEDS.with_borrow_mut(Vec::clear);
    let (mut run, mut stops, pirate, controller) = match room {
        CardRoom::House => {
            let AtTheCardHouse {
                mut run, mut stops, ..
            } = to_the_card_house();
            // Into the house at its door, as the house pirate's games walk in.
            for _ in 0..600 {
                if run.hero().pivot.y < -300.0 {
                    break;
                }
                run.bench.view = (38.7f32 - run.hero().pivot.x)
                    .atan2(51.2 - run.hero().pivot.z)
                    .to_degrees();
                step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
            }
            (
                run,
                stops,
                guacamole::level_205::CARD_HOUSE_PIRATE,
                "Interior_Controller_4",
            )
        }
        CardRoom::Boathouse => {
            let AtSetup002sEnd {
                mut run, mut stops, ..
            } = on_to_setup_002s_end_with(setup());
            // Set down at the dock's door, in its box.
            let (_, door) = run.placed("Interior_Controller_7");
            run.put(door, 0.0);
            for _ in 0..600 {
                if run.hero().pivot.y < -250.0 {
                    break;
                }
                still(&mut run, &mut stops, [false; 4]);
            }
            (run, stops, "CardGame_Chance", "Interior_Controller_7")
        }
    };
    assert!(
        run.hero().pivot.y < -250.0,
        "in the room: {}",
        run.hero().pivot
    );
    let by = match room {
        CardRoom::House => Vec3::new(377.0, -304.4, 288.3),
        CardRoom::Boathouse => run.placed(pirate).1 + Vec3::new(1.5, 0.0, 0.0),
    };
    let music = pirates_games(&mut run, &mut stops, pirate, by, plans, kind);
    // Given back as the TV gives him back, and let go by his spawn's hold.
    let mut scenes = Vec::new();
    let free = (0..3000).any(|_| {
        cards::hero_back(&mut run);
        if run.minion.is_some_and(|m| {
            !run.vm.removed(m) && run.vm.behaviour(m).is_some_and(|b| b != "disabled")
        }) {
            return true;
        }
        if !scene_step(&mut run, &mut stops, &mut scenes, &mut 0) {
            still(&mut run, &mut stops, [false; 4]);
        }
        false
    });
    assert!(free, "given back: {}", behaviour(&run, pirate));
    for _ in 0..600 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let inside = music_now(&run);
    if leave && room == CardRoom::House {
        // The house's key taken, as the walk on from the house pirate's win takes it:
        // its gate's killer (`Gate_Killer(1)`) goes with it and the spike
        // gate across the house's way out with that.
        let key = Vec3::new(357.5, -304.3, 286.2);
        let mut scenes = Vec::new();
        for _ in 0..1200 {
            let me = run.hero().pivot;
            if (key.x - me.x).hypot(key.z - me.z) < 1.5 {
                break;
            }
            if !scene_step(&mut run, &mut stops, &mut scenes, &mut 0) {
                run.bench.view = (key.x - me.x).atan2(key.z - me.z).to_degrees();
                step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
            }
        }
        for _ in 0..60 {
            still(&mut run, &mut stops, [false; 4]);
        }
        assert!(key_held(&run), "the card house's key taken");
    }
    let flags = [
        "key picked up",
        "in combat",
        "intro music switch",
        "interior switcher",
    ]
    .map(|f| sound_flag(&run, f));
    let mut read = (None, None, None);
    let watch: &[&str] = match room {
        CardRoom::Boathouse => &DOCK_CYCLOPES,
        CardRoom::House => &[],
    };
    let (out, outside, beds_out) = match leave {
        true => {
            let o = out_of_the_room(&mut run, &mut stops, controller, 600, watch);
            read = (o.read_at, o.back_in, o.noticed);
            (o.out, o.music, beds_from(o.out.saturating_sub(60)))
        }
        false => (0, Vec::new(), Vec::new()),
    };
    println!(
        "{room:?} {plans:?}: inside after {inside:?}; out at {out} with flags {flags:?}, beds {beds_out:?}, then {outside:?} (read at, back in, noticed {read:?}); load {}",
        load()
    );
    RoundAGame {
        music,
        inside,
        out,
        outside,
        flags,
        beds_out,
        read_at: read.0,
        back_in: read.1,
        noticed: read.2,
        stops,
        kind,
        leave,
    }
}

/// The bed 205's interior watcher plays as a hero leaves `room`, by its
/// SHUTDOWN's own picks (`snd_interior_watcher_205.ai`, by the watcher's
/// id: the card house's 2, the boathouse's 4) off the dynamic controller's
/// flags ([`RoundAGame::flags`]).
fn bed_going_out(room: CardRoom, flags: [Option<i32>; 4]) -> &'static str {
    let [key, combat, intro, interior] = flags.map(|f| f.unwrap_or(0));
    match room {
        CardRoom::House if key == 1 => "mu_205_v2_combat_percussive",
        CardRoom::Boathouse if interior != 0 => "mu_205_v2_town_combat",
        _ if combat == 1 && intro == 0 => "mu_205_v2_intro_gameplay",
        _ => "mu_205_v2_explore_thin",
    }
}

/// openspec AS.2243's reads of one round ([`round_a_game`]) a kid ends by
/// leaving: the hand select fading the house's bed and keeping it; the
/// board music from the first game's board; after the game, given back,
/// the room's own bed and no board music or deck bed; out of the room, the
/// watcher's own bed started as he came out and not before, the room's bed
/// gone.
fn assert_round(room: CardRoom, r: &RoundAGame) {
    assert!(r.stops.is_empty(), "{:#?}", r.stops);
    if r.kind == GameKind::Tutorial {
        assert!(
            r.music.at_offer.is_none(),
            "the tutorial deals with no hand select"
        );
    } else {
        assert_hand_select(r);
    }
    assert_board_and_after(room, r);
}

/// The hand select fading the room's bed and keeping it ([`assert_round`]).
fn assert_hand_select(r: &RoundAGame) {
    const INSIDE: &str = "mu_205_v2_inside";
    let (offered, at_offer) = r.music.at_offer.as_ref().expect("a hand select");
    assert!(playing(at_offer, INSIDE).is_some(), "{at_offer:?}");
    // Faded, not stopped: the bed plays through the whole offer, its volume
    // slid to 0 by the starter.
    assert!(
        r.music
            .offer_trail
            .iter()
            .all(|(_, m)| playing(m, INSIDE).is_some()),
        "the bed stopped under the hand select"
    );
    let least = r
        .music
        .offer_trail
        .iter()
        .filter_map(|(_, m)| playing(m, INSIDE))
        .fold(f32::MAX, f32::min);
    assert!(least < 1.0, "faded to {least} by step {offered}");
}

/// The board music from the board, the room's bed after, the deck's once
/// he's out ([`assert_round`]).
fn assert_board_and_after(room: CardRoom, r: &RoundAGame) {
    const INSIDE: &str = "mu_205_v2_inside";
    let first = r.music.games.first().expect("a game").0;
    let from = r.music.card_music_from.expect("the board music played");
    assert!((first..first + 10).contains(&from), "{from} for {first}");
    let (_, at_board) = r.music.at_board.as_ref().expect("a board");
    assert!(playing(at_board, INSIDE).is_some(), "{at_board:?}");
    // No step without music from the first game's start to the games' end:
    // a stretch a kid hears as the music gone (openspec AS.2243's review).
    let silent: Vec<u32> = r
        .music
        .trail
        .iter()
        .filter(|(_, m)| m.is_empty())
        .map(|(s, _)| *s)
        .collect();
    assert!(
        silent.is_empty(),
        "no music at {} steps, from {:?}",
        silent.len(),
        silent.first()
    );
    assert_eq!(playing(&r.inside, CARD_MUSIC), None, "{:?}", r.inside);
    assert!(
        playing(&r.inside, INSIDE).is_some_and(|v| v > 50.0),
        "the room's bed back up: {:?}",
        r.inside
    );
    assert!(
        r.inside.iter().all(|(n, _)| n == INSIDE),
        "only the room's bed: {:?}",
        r.inside
    );
    if !r.leave {
        return;
    }
    let deck = bed_going_out(room, r.flags);
    // Read while he's out: the boathouse's door has the dock's Cyclopes by
    // it, who come for him and can knock him back in.
    let gone = r.read_at.expect("the room's bed gone with him out");
    assert!(
        r.back_in.is_none_or(|b| gone < b),
        "the bed gone at {gone}, back in at {:?}",
        r.back_in
    );
    if room == CardRoom::Boathouse {
        assert!(
            r.noticed.is_some_and(|n| n < r.out + 120),
            "the dock's Cyclopes notice him at their door: {:?}, out at {}",
            r.noticed,
            r.out
        );
    }
    assert_eq!(playing(&r.outside, INSIDE), None, "{:?}", r.outside);
    assert!(
        playing(&r.outside, deck).is_some(),
        "{deck}: {:?}",
        r.outside
    );
    let started = r
        .beds_out
        .iter()
        .find(|(_, n)| n == deck)
        .map(|b| b.0)
        .expect("started as he came out");
    assert!(
        (r.out.saturating_sub(2)..r.out + 30).contains(&started),
        "{deck} from {started}, out at {}",
        r.out
    );
}

/// openspec AS.2243: the card house pirate's game (dealt, the starter
/// stones given) quit at the player's first pick, the music a kid hears
/// round it by the plays list: the house's bed faded under the hand select,
/// the board music from the board, the house's bed back after (the base
/// bench, missing the card streams' sounds, played the deck's bed inside).
/// He isn't walked out: the house's spike gate
/// (`Spike_Gate_Wooden_Template(5)`) stands across its way out until the pirate's
/// outro after his first game won wakes its killer.
#[test]
#[ignore = "reads the Giants dump"]
fn card_house_music_round_a_quit_game() {
    println!("load at start: {}", load());
    let r = round_a_game(
        CardRoom::House,
        &[(None, FANGS_SEEDS[0])],
        GameKind::Dealt,
        false,
    );
    assert_eq!(
        r.music.games[0].2.as_deref(),
        Some(cards::PICK_STONE),
        "{:?}",
        r.music.games
    );
    assert_round(CardRoom::House, &r);
}

/// openspec AS.2243: as [`card_house_music_round_a_quit_game`], a lost game
/// whose replay is quit: through the replay the board music plays on and the
/// house's bed is off (the replay is a game of its own); after it, the
/// house's bed.
#[test]
#[ignore = "reads the Giants dump"]
fn card_house_music_round_a_lost_game() {
    println!("load at start: {}", load());
    let r = round_a_game(
        CardRoom::House,
        &[
            (Some(cards::Policy::Weak), FANGS_SEEDS[1]),
            (None, FANGS_SEEDS[0]),
        ],
        GameKind::Dealt,
        false,
    );
    assert_eq!(r.music.games[0].2.as_deref(), Some(cards::LOST));
    let replay = &r.music.games[1];
    let through: Vec<_> = r
        .music
        .trail
        .iter()
        .filter(|(s, _)| (replay.0 + 120..replay.1).contains(s))
        .collect();
    assert!(!through.is_empty());
    assert!(
        through.iter().all(|(_, m)| playing(m, CARD_MUSIC).is_some()
            && playing(m, "mu_205_v2_explore_thin").is_none()),
        "{:?}",
        through.first()
    );
    assert_round(CardRoom::House, &r);
}

/// A strong player's games, each loss's replay played again on the next
/// seed, till one is won ([`pirates_games`] ends at a game won).
const STRONG_TILL_WON: [(Option<cards::Policy>, u32); 6] = [
    (Some(cards::Policy::Strong), 4),
    (Some(cards::Policy::Strong), 2),
    (Some(cards::Policy::Strong), 3),
    (Some(cards::Policy::Strong), 5),
    (Some(cards::Policy::Strong), 7),
    (Some(cards::Policy::Strong), 11),
];

/// openspec AS.2243: the card house pirate's first game on a fresh save, the tutorial (no
/// hand select), won in a story session and through his loot and outro:
/// the board music from the board, the house's bed after, and, the house's
/// key taken (its way out's spike gate goes with it), the bed the watcher
/// gives going out once the hero walks out (a lost one's replays played on
/// till one's won).
#[test]
#[ignore = "reads the Giants dump"]
fn card_house_music_round_a_won_game() {
    println!("load at start: {}", load());
    let r = round_a_game(CardRoom::House, &STRONG_TILL_WON, GameKind::Tutorial, true);
    assert_eq!(r.music.games.last().unwrap().2.as_deref(), Some(cards::WON));
    assert_round(CardRoom::House, &r);
}

/// openspec AS.2243 (AS.2210's half): the boathouse pirate's game
/// (`CardGame_Chance`, through the dock's door) quit, the music round it
/// as [`card_house_music_round_a_quit_game`] reads the card house's: the
/// room's own bed after, the deck's once he's out.
#[test]
#[ignore = "reads the Giants dump"]
fn boathouse_music_round_a_quit_game() {
    println!("load at start: {}", load());
    let r = round_a_game(
        CardRoom::Boathouse,
        &[(None, FANGS_SEEDS[0])],
        GameKind::Dealt,
        true,
    );
    assert_eq!(r.music.games[0].2.as_deref(), Some(cards::PICK_STONE));
    assert_round(CardRoom::Boathouse, &r);
}

/// openspec AS.2243: the boathouse pirate's game lost and its replay quit.
#[test]
#[ignore = "reads the Giants dump"]
fn boathouse_music_round_a_lost_game() {
    println!("load at start: {}", load());
    let r = round_a_game(
        CardRoom::Boathouse,
        &[
            (Some(cards::Policy::Weak), FANGS_SEEDS[1]),
            (None, FANGS_SEEDS[0]),
        ],
        GameKind::Dealt,
        true,
    );
    assert_eq!(r.music.games[0].2.as_deref(), Some(cards::LOST));
    assert_round(CardRoom::Boathouse, &r);
}

/// openspec AS.2243: the boathouse pirate's game won.
#[test]
#[ignore = "reads the Giants dump"]
fn boathouse_music_round_a_won_game() {
    println!("load at start: {}", load());
    let r = round_a_game(CardRoom::Boathouse, &STRONG_TILL_WON, GameKind::Dealt, true);
    assert_eq!(r.music.games.last().unwrap().2.as_deref(), Some(cards::WON));
    assert_round(CardRoom::Boathouse, &r);
}

/// A kid leaving the boathouse by the dock's door again and again (the
/// review of openspec AS.3476): from Setup_002's end set down in the
/// boathouse, out of the door and `settle` steps there, standing or mashing
/// South two steps in four; knocked back in, out again, up to `tries` times.
/// Each try: whether he was back in, the least health he had out there.
struct DoorTries {
    tries: Vec<(bool, f32)>,
    died: bool,
    /// Each step the room's bed started or stopped while he was out, and
    /// whether it then played.
    flips: Vec<(u32, bool)>,
}

fn out_of_the_dock_door_again(seed: u32, mash: bool, tries: u32, settle: u32) -> DoorTries {
    let AtSetup002sEnd {
        mut run, mut stops, ..
    } = on_to_setup_002s_end_with(Setup {
        stream: Some(seed),
        ..setup()
    });
    let (_, door) = run.placed("Interior_Controller_7");
    run.put(door, 0.0);
    for _ in 0..600 {
        if run.hero().pivot.y < -250.0 {
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(run.hero().pivot.y < -250.0, "in the boathouse");
    let mut out = DoorTries {
        tries: Vec::new(),
        died: false,
        flips: Vec::new(),
    };
    let mut bed = playing(&music_now(&run), ROOM_BED).is_some();
    for _ in 0..tries {
        let o = out_of_the_room(&mut run, &mut stops, "Interior_Controller_7", 0, &[]);
        let mut least = run.health().unwrap_or(0.0);
        let mut back = false;
        for _ in 0..settle {
            let hit = mash && run.steps % 4 < 2;
            still(&mut run, &mut stops, [hit, false, false, false]);
            let h = run.health().unwrap_or(0.0);
            least = least.min(h);
            let now = playing(&music_now(&run), ROOM_BED).is_some();
            if now != bed {
                out.flips.push((run.steps, now));
                bed = now;
            }
            if h <= 0.0 {
                out.died = true;
                break;
            }
            if run.hero().pivot.y < -100.0 {
                back = true;
                break;
            }
        }
        println!(
            "stream {seed} mash {mash}: out at {}, back in {back} at {}, least health {least}",
            o.out, run.steps
        );
        out.tries.push((back, least));
        if out.died || !back {
            break;
        }
        // Back in: let the room's warp settle before he walks out again.
        for _ in 0..120 {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    out
}

/// The review of openspec AS.3476 (205's dock door, woken Cyclopes): a
/// standing and a mashing kid out of the boathouse on five streams, each
/// try's outcome printed; none dies at the door and none is knocked back
/// in on every try.
#[test]
#[ignore = "reads the Giants dump"]
fn the_dock_door_left_again_on_five_streams() {
    println!("load at start: {}", load());
    let mut rows = Vec::new();
    for mash in [false, true] {
        for seed in [5489, 1, 2, 3, 4] {
            let t = out_of_the_dock_door_again(seed, mash, 4, 1500);
            println!(
                "stream {seed} mash {mash}: tries {:?} died {} the bed out there (step, playing) {:?}; load {}",
                t.tries,
                t.died,
                t.flips,
                load()
            );
            rows.push((seed, mash, t));
        }
    }
    for (seed, mash, t) in &rows {
        assert!(!t.died, "stream {seed} mash {mash} died at the door");
        // The bed may still be playing as he steps out; once it stops it
        // never starts again while he stays out.
        assert!(
            t.flips.iter().skip_while(|f| f.1).filter(|f| f.1).count() == 0
                || t.tries.iter().any(|(back, _)| *back),
            "stream {seed} mash {mash}: the room's bed came back with him out: {:?}",
            t.flips
        );
        assert!(
            t.tries.iter().any(|(back, _)| !back),
            "stream {seed} mash {mash} knocked back in every try: {:?}",
            t.tries
        );
    }
}
