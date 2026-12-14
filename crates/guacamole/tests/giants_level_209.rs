//! Level 209 (openspec AS.1801, AS.1802), headless with guacamole's host on
//! the TV's listing for the level: Eruptor joined at its start, its opening
//! played to its end or skipped as a player skips it, then the first war
//! machine ride by his pad alone, no put. Ignored by default; they read
//! `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_level_209 -- --ignored --nocapture`
//!
//! No recording of 209 exists: every step is the level's own scripts.

use std::collections::{HashMap, VecDeque};

use guac_motion::ground;
use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::{Mode, Value};
use guacamole::script_engine::{Pad, PadRest};
use guacamole::turret;

mod common;
#[path = "drive_lists/level_209.rs"]
mod drive_lists;

use common::*;

const LEVEL_209: &str = "level_209_giantrobot";

/// The first ride's war machine.
const MACHINE: &str = "PandoranWarMachine_Base(1)";

/// Where the first ride sets him down: `_Init_Temp(1)`, the first area's
/// restart point.
const AREA_1: Vec3 = Vec3::new(126.588, 19.855, 748.710);

/// Where the arrival's jump puts him down after it (openspec AS.1803):
/// `_Init_Temp(1)`'s first waypoint, 3.7 m from the set-down.
const ARRIVED: Vec3 = Vec3::new(127.819, 19.850, 752.162);

/// The scene the first area's controller plays as he lands there.
const ARRIVAL: &str = "209_FirstDamArrival";

/// Setup_001's six (`Setup_001_Enemies`): its lobber and five Chompies.
const SETUP_001_FOES: [&str; 6] = [
    "Enemy_PandoranLobber(1)",
    "Enemy_Chompy(1)",
    "Enemy_Chompy(2)",
    "Enemy_Chompy(3)",
    "Enemy_Chompy(4)",
    "Enemy_Chompy(5)",
];

/// Setup_001's controller.
const SETUP_001: &str = "Setup_001_Controller";

/// The two copters that hover and fight the machine until shot down.
const FIGHTERS: [&str; 2] = ["Enemy_Copter(13)", "Enemy_Copter(15)"];

/// The ledges' two generators, whose bursts fill the machine's power.
const GENERATORS: [&str; 2] = ["Energizer(1)", "Energizer(2)"];

/// The ledges' runners, beaten by the machine's walk, fist or shockwave.
const RUNNERS: [&str; 3] = [
    "PandoranGrunt_PWM",
    "PandoranGrunt_PWM(1)",
    "PandoranGruntSimple_PWM",
];

/// The machine's shot: the common turret's fire projectile, its game's
/// attack (`New Turret - Attack`).
const SHOT: &str = "New_Turret_Projectile_Fire";

/// Steps a ride may stand with the machine unmoved before it counts as a
/// stall (10 s), once its turret is active.
const STALL: u32 = 600;

fn setup() -> Setup {
    Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
        static_nodes: true,
        ..Setup::default()
    }
}

fn step(run: &mut Run, stops: &mut Vec<String>, stick: Stick, right: Stick, actions: [bool; 4]) {
    step_shoulders(run, stops, stick, right, actions, [false; 4]);
}

/// One step with the shoulders (L1, R1, L2, R2) held as given too.
fn step_shoulders(
    run: &mut Run,
    stops: &mut Vec<String>,
    stick: Stick,
    right: Stick,
    actions: [bool; 4],
    shoulders: [bool; 4],
) {
    // A stuck bomb shaken off as a kid does (openspec AS.2390), unless the
    // test lets it blow.
    let actions = if LET_BOMBS_BLOW.get() {
        actions
    } else {
        shaking(run, actions)
    };
    run.bench.pads[0] = Pad {
        stick,
        actions,
        connected: true,
    };
    run.bench.rest[0] = PadRest {
        right,
        shoulders,
        ..PadRest::default()
    };
    stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
}

thread_local! {
    /// Set by a test that lets a stuck bomb blow on him (openspec AS.2390),
    /// or for every walk by `GUAC_TEST_LET_BOMBS_BLOW` (a kid who never
    /// shakes one off); otherwise every step shakes one off as a kid does
    /// ([`shaking`]).
    static LET_BOMBS_BLOW: std::cell::Cell<bool> =
        std::cell::Cell::new(std::env::var_os("GUAC_TEST_LET_BOMBS_BLOW").is_some());
}

fn still(run: &mut Run, stops: &mut Vec<String>, actions: [bool; 4]) {
    let c = Stick::new(0.0, 0.0);
    step(run, stops, c, c, actions);
}

/// The run joined at its start, its opening held until the join lets it go.
fn joined_209(stops: &mut Vec<String>) -> Run {
    let (mut run, _) = run_on_level(Mode::Play, LEVEL_209, setup());
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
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

fn global(run: &Run, name: &str) -> Option<Value> {
    let g = run.vm.program().global_named(name)?;
    run.vm.global_peek(g).map(|v| run.vm.value(v))
}

/// The machine's torso, the actor the right stick turns.
fn torso(run: &Run) -> Option<(Vec3, f32)> {
    let id = run.placement(MACHINE);
    let Value::Entity(t) = run.vm.value(run.vm.local(id, "torsoref")?) else {
        return None;
    };
    run.world.actor(t).map(|a| (a.position, a.angles.facing))
}

/// The opening played (`skip` taps △ through it, as a player skips it):
/// its scene ran, and it hands him to the first machine, hung on it. The
/// step it ended.
fn opening(run: &mut Run, stops: &mut Vec<String>, skip: bool) -> u32 {
    let mut played = false;
    for k in 0..4000u32 {
        still(run, stops, [false, false, false, skip && k % 20 == 10]);
        let scene = cutscene_name(run);
        if scene.as_deref() == Some("209_OpeningIGC") {
            played = true;
        }
        if played && scene.is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    assert!(played, "the opening's scene ran");
    let ended = run.steps;
    assert!(
        run.vm.removed(run.placement("OpeningIGC_Controller")),
        "the opening's controller off"
    );
    for _ in 0..60 {
        still(run, stops, [false; 4]);
    }
    assert!(run.hero().hung, "in the machine: {}", run.hero().pivot);
    let (at, _) = torso(run).expect("the machine's torso");
    let me = run.hero().pivot;
    assert!(
        Vec3::new(me.x - at.x, 0.0, me.z - at.z).length() < 6.0,
        "on the torso: {me} against {at}"
    );
    ended
}

/// The machine's turret calibrated by the left stick onto its circle, as
/// level 214's turrets are, to its game.
fn calibrate(run: &mut Run, stops: &mut Vec<String>) {
    let c = Stick::new(0.0, 0.0);
    for _ in 0..1200 {
        let Some(v) = turret::view(&run.vm, &run.world) else {
            still(run, stops, [false; 4]);
            continue;
        };
        if v.state.ends_with("State - Active") {
            return;
        }
        let s = match (v.calibration, v.pointer) {
            (Some(at), Some(p)) => Stick::new(
                ((at[0] - p[0]) / 40.0).clamp(-1.0, 1.0),
                (-(at[1] - p[1]) / 40.0).clamp(-1.0, 1.0),
            ),
            _ => c,
        };
        step(run, stops, s, c, [false; 4]);
    }
    panic!(
        "the turret never active: {:?}",
        turret::view(&run.vm, &run.world)
    );
}

/// The right stick toward the nearest fighter awake within 200 m of the
/// torso: pushed right turns it right.
fn aim(run: &Run) -> Option<Stick> {
    let (from, facing) = torso(run)?;
    let at = FIGHTERS
        .iter()
        .filter(|n| !matches!(behaviour(run, n).as_str(), "asleep" | "removed" | "-"))
        .filter_map(|n| run.world.actor(run.placed(n).0).map(|a| a.position))
        .filter(|p| p.distance(from) < 200.0)
        .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))?;
    let want = (at.x - from.x).atan2(at.z - from.z).to_degrees();
    let off = (want - facing + 540.0).rem_euclid(360.0) - 180.0;
    Some(Stick::new((-off / 5.0).clamp(-1.0, 1.0), 0.0))
}

/// What the player's pad does through a ride.
#[derive(Clone, Copy, PartialEq)]
enum Play {
    /// The right stick on the nearest fighter, the bottom face held down
    /// (the machine fires while it's held), the left face pressed every
    /// 1.5 s (its punch) and the right face every 5 s (its shockwave, once
    /// its power is up).
    Fight,
    /// [`Play::Fight`] with no shockwave: its power kept.
    Charge,
}

/// What a ride came to.
struct Ride {
    /// Steps with the machine walking, start to set-down.
    steps: u32,
    /// The copters killed (`Copters_Killed`).
    killed: i32,
    /// The furthest the torso turned off the machine's own facing, degrees.
    turned: f32,
    /// The furthest the machine's own turn buffer went, the script's sum of
    /// the right stick's pushes.
    buffer: f32,
    /// The furthest a shot flew from the torso, metres.
    flew: f32,
    /// Steps a shockwave (`SmartBombActor` clone) stood.
    bombs: usize,
    /// The machine's power at its highest (`powervalue`, 0-100).
    power: i32,
    /// The power its shockwaves spent, summed over each drop.
    spent: i32,
    /// The most things one shockwave met (its `hitactors`).
    bomb_hits: usize,
    /// The ride's loot count at its end (`Loot_Acquired`).
    loot: i32,
}

/// The ride from an active turret to the set-down at the first area, the
/// pad by `play`. Fails on a stall.
fn ride(run: &mut Run, stops: &mut Vec<String>, play: Play) -> Ride {
    let c = Stick::new(0.0, 0.0);
    let id = run.placement(MACHINE);
    let (mut last, mut unmoved, mut turned) = (Vec3::ZERO, 0u32, 0.0f32);
    let (mut buffer, mut flew) = (0.0f32, 0.0f32);
    let template = |name: &str| {
        run.files
            .placed
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.obj)
    };
    let (bullet, bomb) = (template(SHOT), template("SmartBombActor"));
    let mut bombs = 0usize;
    let (mut power, mut spent, mut was, mut bomb_hits) = (0i32, 0i32, 0i32, 0usize);
    let started = run.steps;
    for k in 0..12_000u32 {
        if run.vm.removed(id) && !run.hero().hung {
            break;
        }
        let (stick, actions) = match play {
            Play::Fight => (
                aim(run).unwrap_or(c),
                [true, k % 90 == 45, k % 300 == 150, false],
            ),
            Play::Charge => (aim(run).unwrap_or(c), [true, k % 90 == 45, false, false]),
        };
        step(run, stops, c, stick, actions);
        if let Some((at, facing)) = torso(run) {
            let base = run
                .world
                .actor(run.placed(MACHINE).0)
                .map_or(facing, |a| a.angles.facing);
            turned = turned.max(((facing - base + 540.0).rem_euclid(360.0) - 180.0).abs());
            for (_, a) in run.world.actors() {
                if a.template.is_some() && a.template == bullet && !a.removed {
                    flew = flew.max(a.position.distance(at));
                }
            }
            for (h, a) in run.world.actors() {
                if a.template.is_some() && a.template == bomb && !a.removed {
                    bombs += 1;
                    let hit = run
                        .vm
                        .placement_of(h)
                        .and_then(|b| run.vm.local(b, "hitactors"))
                        .and_then(|v| run.vm.set(run.vm.value(v)).map(|s| s.len()));
                    bomb_hits = bomb_hits.max(hit.unwrap_or(0));
                }
            }
            if let Some(Value::Int(p)) = run.vm.local(id, "powervalue").map(|v| run.vm.value(v)) {
                power = power.max(p);
                spent += (was - p).max(0);
                was = p;
            }
            match run.vm.local(id, "turnbuffer").map(|v| run.vm.value(v)) {
                Some(Value::Float(b)) => buffer = buffer.max(b.abs()),
                Some(Value::Int(b)) => buffer = buffer.max(b.unsigned_abs() as f32),
                _ => {}
            }
            unmoved = if at.distance(last) < 0.01 {
                unmoved + 1
            } else {
                0
            };
            last = at;
            assert!(
                unmoved < STALL,
                "the machine stalled at {at}, step {}",
                run.steps
            );
        }
    }
    println!("power {power} at most");
    for f in FIGHTERS {
        println!(
            "{f}: {} at {}",
            behaviour(run, f),
            run.world
                .actor(run.placed(f).0)
                .map_or(Vec3::ZERO, |a| a.position)
        );
    }
    let int = |g| match global(run, g) {
        Some(Value::Int(n)) => n,
        _ => 0,
    };
    Ride {
        steps: run.steps - started,
        killed: int("Copters_Killed"),
        turned,
        buffer,
        flew,
        bombs,
        power,
        spent,
        bomb_hits,
        loot: int("Loot_Acquired"),
    }
}

/// Set down on foot at the first area, the arrival played (openspec
/// AS.1803: the area's controller plays it as he lands, a war machine prop
/// carrying him to the dam and back down to the set-down), and walking on
/// from there.
fn set_down(run: &mut Run, stops: &mut Vec<String>) {
    assert!(run.vm.removed(run.placement(MACHINE)), "the machine off");
    let down = run.hero().pivot;
    assert!(
        down.distance(AREA_1) < 1.0,
        "set down at the first area: {down}"
    );
    let mut arrived = false;
    for _ in 0..3000 {
        still(run, stops, [false; 4]);
        let scene = cutscene_name(run);
        arrived |= scene.as_deref() == Some(ARRIVAL);
        if arrived && scene.is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    assert!(arrived, "the arrival played");
    for _ in 0..60 {
        still(run, stops, [false; 4]);
    }
    let me = run.hero().pivot;
    assert!(!run.hero().hung, "off the machine");
    assert!(run.hero().footing.supported, "on the ground at {me}");
    assert!(me.distance(ARRIVED) < 2.0, "at the first area: {me}");
    let c = Stick::new(0.0, 0.0);
    for _ in 0..120 {
        step(run, stops, Stick::new(0.0, 1.0), c, [false; 4]);
    }
    let moved = run.hero().pivot.distance(me);
    println!("walked {moved:.2} m from {me}");
    assert!(moved > 3.0, "{moved}");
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
    // Pinned on a corner with no foe in the way (pushing, not moving for
    // 45 played steps): 40 steps sideways, a side each time, then routed
    // again. A rule elsewhere can move where he comes in by centimetres
    // (AS.2407's pieces moved Setup_005's fight; the av-loud-inert-review).
    let (mut anchor, mut side, mut aside): (Option<(u32, Vec3)>, f32, u32) = (None, 1.0, 0);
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
        if near.is_some() || far <= 2.5 || aside > 0 {
            anchor = None;
        } else {
            match anchor {
                Some((_, p)) if flat(me, p) > 0.25 => anchor = Some((fought.played, me)),
                Some((at, _)) if fought.played >= at + 45 => {
                    (aside, side, anchor, routed) = (40, -side, None, 0);
                }
                Some(_) => {}
                None => anchor = Some((fought.played, me)),
            }
        }
        let to = if aside > 0 {
            aside -= 1;
            let d = Vec3::new(aim.x - me.x, 0.0, aim.z - me.z).normalize_or_zero();
            me + Vec3::new(-d.z, 0.0, d.x) * side * 4.0
        } else if pressed > 240 {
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
            Stick::new(0.0, 0.0),
            [swing, false, false, false],
        );
    }
}

/// openspec AS.1801, AS.1802: the opening played to its end hands him to
/// the first war machine; calibrated by the left stick, it walks its path
/// by itself while his right stick turns its torso onto the copters and
/// the bottom face shoots them down, and at its path's end it sets him
/// down on foot in the first area. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_opening_and_first_ride_by_his_pad() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    let ended = opening(&mut run, &mut stops, false);
    calibrate(&mut run, &mut stops);
    let r = ride(&mut run, &mut stops, Play::Fight);
    println!(
        "opening over at {ended}; ride {} steps, {} copters shot down, torso turned {:.1} deg, turn buffer {:.1}, a shot {:.1} m out at most, a shockwave {} steps",
        r.steps, r.killed, r.turned, r.buffer, r.flew, r.bombs
    );
    // The first fighter hovers over the canyon as the machine comes and is
    // shot down; the second wakes late, by the first area, and this
    // driver's aim (the torso's heading alone, no tilt) needn't reach it
    // before the ride ends.
    assert!(r.killed >= 1, "a fighter shot down: {}", r.killed);
    assert_eq!(
        behaviour(&run, FIGHTERS[0]),
        "removed",
        "the first shot down"
    );
    assert!(
        r.buffer >= 20.0,
        "his right stick in the machine's turn: {}",
        r.buffer
    );
    assert!(r.flew > 30.0, "its shots flew: {} m", r.flew);
    // openspec AS.1842: the ledges' generators fill its power as it walks
    // past them, and the right face, pressed every 5 s, spends 50 of it on
    // a shockwave that meets what stands about the machine.
    println!(
        "power {} at most, {} spent, a shockwave {} steps meeting {} at most, loot {}",
        r.power, r.spent, r.bombs, r.bomb_hits, r.loot
    );
    assert_eq!(r.power, 100, "the generators filled its power");
    for g in GENERATORS {
        assert_eq!(behaviour(&run, g), "deathsequence", "{g} burst");
    }
    assert!(r.bombs > 0, "a shockwave stood");
    assert!(r.spent >= 50, "its power spent: {}", r.spent);
    assert!(r.bomb_hits >= 1, "the shockwave met something");
    for n in RUNNERS {
        assert_eq!(behaviour(&run, n), "removed", "{n} beaten");
    }
    assert!(r.loot > 0, "the ledges' loot: {}", r.loot);
    set_down(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
}

/// openspec AS.1801: the opening skipped by △ hands him to the machine
/// all the same.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_opening_skipped_hands_him_to_the_machine() {
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    let ended = opening(&mut run, &mut stops, true);
    println!("skipped, over at {ended}");
    assert!(ended < 1500, "skipped: {ended}");
    calibrate(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
}

/// openspec AS.1802, AS.1842: a player who does nothing once his turret is
/// on rides until the ledges' turrets have shot the machine's health away
/// (nothing of his own turns, fires or punches); lost, it starts its ride
/// again from its own start with him still in it, and from there his pad
/// fights it through to the first area.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_idle_player_is_lost_to_the_ledges_and_rides_again() {
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    opening(&mut run, &mut stops, true);
    calibrate(&mut run, &mut stops);
    let start = run.at(MACHINE);
    let id = run.placement(MACHINE);
    let (mut lost_at, mut again) = (None, None);
    let mut buffer = 0.0f32;
    for _ in 0..9000 {
        still(&mut run, &mut stops, [false; 4]);
        match run.vm.local(id, "turnbuffer").map(|v| run.vm.value(v)) {
            Some(Value::Float(b)) => buffer = buffer.max(b.abs()),
            Some(Value::Int(b)) => buffer = buffer.max(b.unsigned_abs() as f32),
            _ => {}
        }
        let at = run.world.actor(run.placed(MACHINE).0).unwrap().position;
        let dead = matches!(
            run.vm.local(id, "dead").map(|v| run.vm.value(v)),
            Some(Value::Int(d)) if d != 0
        );
        if dead && lost_at.is_none() {
            lost_at = Some((at, run.steps));
        }
        if lost_at.is_some() && !dead && at.distance(start) < 5.0 {
            again = Some(run.steps);
            break;
        }
        assert!(
            !run.vm.removed(id),
            "the idle ride ended at {at}, step {}",
            run.steps
        );
    }
    let (lost, when) = lost_at.expect("the ledges' turrets shot it down");
    let again = again.expect("its ride again from its own start");
    println!("idle: lost at {lost}, step {when}; again from its start at step {again}");
    assert!(run.hero().hung, "still in it");
    assert!(buffer < 1.0, "the torso turned by nobody's stick: {buffer}");
    let r = ride(&mut run, &mut stops, Play::Fight);
    println!("the ride again {} steps, fought", r.steps);
    set_down(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
}

/// The machine's health as its combat info holds it (`Combat - Get
/// Creature Info ` on `Active_Robot`); none once it's off.
fn machine_health(run: &mut Run) -> Option<f32> {
    let robot = global(run, "Active_Robot").filter(|v| *v != Value::Null)?;
    let (_, back) = run
        .with_host(|vm, host| {
            vm.call_with(
                None,
                "Combat - Get Creature Info ",
                &[("creature", robot)],
                &["creature info"],
                host,
            )
        })
        .ok()?;
    let info = run.vm.value(back.first().copied().flatten()?);
    run.vm.field(info, "hp").map(|v| run.vm.value(v))?.as_f32()
}

/// The ledges' turrets standing (`Automaton_Turret` clones), where each is.
fn turrets(run: &Run) -> Vec<Vec3> {
    let t = run
        .files
        .placed
        .iter()
        .find(|p| p.name == "Automaton_Turret")
        .map(|p| p.obj);
    run.world
        .actors()
        .filter(|(_, a)| a.template.is_some() && a.template == t && !a.removed)
        .map(|(_, a)| a.position)
        .collect()
}

/// openspec AS.1842 (the as-209-area1 review): a kid who holds fire and
/// turns the torso onto whatever shoots at him, never punching and never
/// firing the shockwave, keeps the machine to the set-down. The aim: the
/// nearest standing turret or fighter within 60 degrees of the torso's
/// facing and 200 m, else the nearest within 160 m. The turrets hurt the
/// machine on the way (300 a shot at the save's default difficulty).
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_ride_fire_held_and_aimed_reaches_the_first_area() {
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    opening(&mut run, &mut stops, true);
    calibrate(&mut run, &mut stops);
    let id = run.placement(MACHINE);
    let c = Stick::new(0.0, 0.0);
    let (mut full, mut low, mut lost, mut read) = (None, f32::MAX, false, 0u32);
    let shot = run
        .files
        .placed
        .iter()
        .find(|p| p.name == "Projectile_Automaton")
        .map(|p| p.obj);
    let mut shots = std::collections::HashSet::new();
    for _ in 0..9000 {
        if run.vm.removed(id) && !run.hero().hung {
            break;
        }
        let mut seen = turrets(&run);
        seen.extend(
            FIGHTERS
                .iter()
                .filter(|n| !matches!(behaviour(&run, n).as_str(), "asleep" | "removed" | "-"))
                .filter_map(|n| run.world.actor(run.placed(n).0).map(|a| a.position)),
        );
        let right = torso(&run)
            .and_then(|(from, facing)| {
                let bearing = |p: &Vec3| {
                    let want = (p.x - from.x).atan2(p.z - from.z).to_degrees();
                    let off = (want - facing + 540.0).rem_euclid(360.0) - 180.0;
                    (off, Vec3::new(p.x - from.x, 0.0, p.z - from.z).length())
                };
                let near = |ok: &dyn Fn(f32, f32) -> bool| {
                    seen.iter()
                        .map(bearing)
                        .filter(|(o, d)| ok(*o, *d))
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                };
                near(&|o, d| o.abs() < 60.0 && d < 200.0).or_else(|| near(&|_, d| d < 160.0))
            })
            .map_or(c, |(off, _)| Stick::new((-off / 5.0).clamp(-1.0, 1.0), 0.0));
        step(&mut run, &mut stops, c, right, [true, false, false, false]);
        lost |= matches!(
            run.vm.local(id, "dead").map(|v| run.vm.value(v)),
            Some(Value::Int(d)) if d != 0
        );
        shots.extend(
            run.world
                .actors()
                .filter(|(_, a)| a.template.is_some() && a.template == shot)
                .map(|(h, _)| h),
        );
        if let Some(h) = machine_health(&mut run) {
            full.get_or_insert(h);
            low = low.min(h);
            read += 1;
        }
    }
    let full = full.expect("the machine's health read");
    println!(
        "fire held and aimed: health {full} down to {low} at its lowest, read {read} steps, {} turret shots, lost {lost}",
        shots.len()
    );
    assert!(shots.len() >= 10, "the turrets shot at it: {}", shots.len());
    assert!(read > 1000, "its health read along the ride: {read}");
    assert!(!lost, "the machine kept");
    assert!(low <= full - 1500.0, "the turrets hurt it: {full} to {low}");
    set_down(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
}

/// openspec AS.1802: the machine losing its health starts its ride again
/// from its own start with him in it, and the ride still ends in the first
/// area.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_first_machine_lost_starts_its_ride_again() {
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    opening(&mut run, &mut stops, true);
    calibrate(&mut run, &mut stops);
    let start = run.at(MACHINE);
    // Its death 600 steps in, its torso by then well down the canyon.
    let mut reset_to = None;
    let id = run.placement(MACHINE);
    for _ in 0..600 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let before = run.world.actor(run.placed(MACHINE).0).unwrap().position;
    assert!(before.distance(start) > 20.0, "under way: {before}");
    assert!(run.vm.set_local(id, "dead", Value::Int(1)), "its death");
    for _ in 0..900 {
        still(&mut run, &mut stops, [false; 4]);
        let now = run.world.actor(run.placed(MACHINE).0).unwrap().position;
        if now.distance(start) < 5.0 {
            reset_to = Some(now);
            break;
        }
    }
    let reset_to = reset_to.expect("back at its start");
    assert!(run.hero().hung, "still in it");
    println!("lost at {before}, again from {reset_to}");
    let r = ride(&mut run, &mut stops, Play::Fight);
    println!("the ride again {} steps", r.steps);
    set_down(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
}

/// openspec AS.1862: his figure taken off the portal mid-ride (the TV's
/// deactivate) and put back 2 s later: the new actor is hung in the machine
/// again, the ride goes on and sets him down in the first area. Nothing
/// stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_figure_lifted_mid_ride_rides_on_to_the_first_area() {
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    opening(&mut run, &mut stops, true);
    calibrate(&mut run, &mut stops);
    for _ in 0..1500 {
        still(&mut run, &mut stops, [false; 4]);
    }
    // Where he rides on the torso, its own offset from it as it walks.
    let offset = |run: &Run| {
        let (at, _) = torso(run).expect("the machine's torso");
        let me = run.hero().pivot;
        Vec3::new(me.x - at.x, me.y - at.y, me.z - at.z)
    };
    let before = offset(&run);
    assert!(run.hero().hung, "in the machine before");
    run.deactivate().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let after = offset(&run);
    println!("off the torso {before} before the lift, {after} back");
    assert!(run.hero().hung, "hung again: {}", run.hero().pivot);
    assert!(
        after.length() < before.length() + 2.0,
        "on the torso where he rode: {after} against {before}"
    );
    let r = ride(&mut run, &mut stops, Play::Charge);
    println!("the ride on {} steps", r.steps);
    set_down(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
}

/// openspec AS.1863: R1 in the machine, its power charged. The TV's attack
/// table raises the second action (the punch) on R1, and the machine reads
/// `r1 button` by name for its shockwave too; but its input starts the
/// punch on the second action and ends that tick there, before the
/// shockwave's check, so one R1 press punches alone and keeps the power.
/// The right face then fires the shockwave and spends 50.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_r1_in_the_machine_punches_and_the_right_face_fires_its_shockwave() {
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    opening(&mut run, &mut stops, true);
    calibrate(&mut run, &mut stops);
    let id = run.placement(MACHINE);
    let power = |run: &Run| match run.vm.local(id, "powervalue").map(|v| run.vm.value(v)) {
        Some(Value::Int(p)) => p,
        _ => 0,
    };
    let c = Stick::new(0.0, 0.0);
    let mut charged = false;
    for k in 0..6000u32 {
        // Fire held and a punch every 1.5 s, as Play::Charge: the fist
        // bursts the generators.
        let right = aim(&run).unwrap_or(c);
        step(
            &mut run,
            &mut stops,
            c,
            right,
            [true, k % 90 == 45, false, false],
        );
        if power(&run) >= 100 {
            charged = true;
            break;
        }
    }
    assert!(charged, "the generators filled its power");
    // Let the burst's own beat pass, then one R1 press, as the TV's table
    // raises it: the second action with R1 held.
    for _ in 0..30 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let bomb = run
        .files
        .placed
        .iter()
        .find(|p| p.name == "SmartBombActor")
        .map(|p| p.obj);
    let bombs = |run: &Run| {
        run.world
            .actors()
            .filter(|(_, a)| a.template.is_some() && a.template == bomb && !a.removed)
            .count()
    };
    let punch = |run: &Run| match run.vm.local(id, "punchsequence").map(|v| run.vm.value(v)) {
        Some(Value::Int(p)) => p,
        _ => 0,
    };
    let before = power(&run);
    assert_eq!(bombs(&run), 0, "no shockwave before the press");
    assert_eq!(punch(&run), 0, "no punch before the press");
    step_shoulders(
        &mut run,
        &mut stops,
        c,
        c,
        [false, true, false, false],
        [false, true, false, false],
    );
    let (mut punched, mut fired) = (false, false);
    for _ in 0..60 {
        punched |= punch(&run) != 0;
        fired |= bombs(&run) > 0;
        still(&mut run, &mut stops, [false; 4]);
    }
    println!(
        "power {before} before R1, {} after; punched {punched}, shockwave {fired}",
        power(&run)
    );
    assert!(punched, "R1 punched");
    assert!(!fired, "R1 fired no shockwave");
    assert_eq!(power(&run), before, "its power kept");
    // The punch played out, the right face: the shockwave.
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    still(&mut run, &mut stops, [false, false, true, false]);
    let mut fired = false;
    for _ in 0..60 {
        fired |= bombs(&run) > 0;
        still(&mut run, &mut stops, [false; 4]);
    }
    println!("the right face: shockwave {fired}, power {}", power(&run));
    assert!(fired, "the right face fired the shockwave");
    assert_eq!(power(&run), before - 50, "the shockwave spent 50");
    assert!(stops.is_empty(), "{stops:?}");
}

/// The opening skipped, the ride fought through and the arrival played:
/// on foot in the first area as `character` (Eruptor by default).
fn in_the_first_area(character: Option<Character>, stops: &mut Vec<String>) -> Run {
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_209,
        Setup {
            character,
            ..setup()
        },
    );
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    opening(&mut run, stops, true);
    calibrate(&mut run, stops);
    ride(&mut run, stops, Play::Fight);
    set_down(&mut run, stops);
    run
}

/// openspec AS.1803: Setup_001 from the level's real start, no put. Set
/// down in the first area, the arrival played, his own attacks take on
/// the lobber and its five Chompies as its controller wakes them (the
/// lobber's intro first); all six beaten, the controller takes itself off.
/// Nothing stops. What it cost him printed.
fn setup_001_won(character: Option<Character>) {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = in_the_first_area(character, &mut stops);
    let start = run.steps;
    let f = fight_to(
        &mut run,
        &mut stops,
        &SETUP_001_FOES,
        &[SETUP_001],
        Vec3::new(134.0, 19.8, 705.0),
        6000,
        &|r: &Run| behaviour(r, SETUP_001) == "removed",
    );
    for (s, n, b) in &f.log {
        println!("  {s} {n} {b}");
    }
    println!(
        "Setup_001 over {} steps on (played {}), scenes {:?}, health {:?}",
        run.steps - start,
        f.played,
        f.scenes,
        f.health
    );
    assert!(f.ended, "Setup_001 won");
    assert!(
        f.scenes.iter().any(|(_, n)| n == "209_IGC_Arkeyan_Lobber"),
        "the lobber's intro: {:?}",
        f.scenes
    );
    // Each turned on him, but one he may fell from idle first (as-209-area2:
    // with ride 1's copter platform given its file's id back at its reset,
    // Eruptor fells Chompy (1) in one blow before it does). `disabled`
    // doesn't count: the lobber's intro sets every awake foe so before any
    // blow (the as-209-area2 review).
    let turned: Vec<&str> = SETUP_001_FOES
        .into_iter()
        .filter(|n| f.log.iter().any(|(_, m, b)| m == n && b == "battle"))
        .collect();
    assert!(turned.contains(&SETUP_001_FOES[0]), "the lobber fought him");
    assert!(
        turned.len() + 1 >= SETUP_001_FOES.len(),
        "turned on him: {turned:?}"
    );
    for n in SETUP_001_FOES {
        assert_eq!(behaviour(&run, n), "removed", "{n} beaten");
    }
    assert!(f.health.1 > 0.0, "he stands: {:?}", f.health);
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
}

/// openspec AS.1803: Setup_001 won by a level-1 Eruptor.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_setup_001_won_by_eruptor() {
    setup_001_won(None);
}

/// openspec AS.1803: Setup_001 won by Tree Rex's scripts and attacks, on
/// his own capsule from the set-down on (AS.1872: the bench takes his
/// scripts' solid as the TV does). On Eruptor's sphere, the bench's body
/// for every hero when this was written, the lobber and its Chompies never
/// touched him (430 of 430 left, 1,886 steps); on his capsule they do
/// (358 left, 1,751 steps, the as-giant-holds review), a bigger target.
/// What the TV shows of him there is not this test's.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_setup_001_won_by_tree_rex() {
    setup_001_won(Some(TREE_REX));
}

/// The player notifications up now (openspec AS.1910), each by its
/// string's name.
fn lessons_up(run: &Run) -> Vec<String> {
    guacamole::announcements::lessons(&run.vm, &run.world)
        .into_iter()
        .map(|l| match l.string {
            Value::Object(o) => run.vm.program().name_of(o).unwrap_or("?").to_owned(),
            other => format!("{other:?}"),
        })
        .collect()
}

/// What stands in the machine's way for its fist: the arches, the tunnels
/// and the bridges, the first ride's punch targets on its path.
const PUNCH_TARGETS: [&str; 9] = [
    "Platform_Bridge(1)",
    "Platform_Bridge(2)",
    "Arch_template(1)",
    "Arch_template(2)",
    "Arch_template(3)",
    "Arch_template(4)",
    "Tunnel_01",
    "Tunnel_01(1)",
    "Tunnel_01(2)",
];

/// The first ride's lessons in the order the level's controller teaches
/// them (`LavaWalk_Controller.ai`'s walkthrough): fire, punch, turn, then
/// once its power is up the shockwave and the generators.
const LESSONS: [&str; 5] = [
    "Hint_01_FireButton_PS3",
    "Hint_02_PunchButton_PS3",
    "Hint_03_Turn_360",
    "Hint_04_Shockwave_PS3",
    "Hint_05_Generators",
];

/// openspec AS.1910: the opening skipped, its skip line comes up and goes;
/// along the first ride fought as [`Play::Fight`] fights it, each lesson
/// comes up once, in its order, stays a few seconds and goes down, the
/// punch's before the machine comes within reach of the first thing on its
/// path a punch breaks, and nothing is up as it sets him down.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_ride_lessons_come_up_at_their_moments_and_go_down() {
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    let mut up: Vec<(String, u32, Option<u32>)> = Vec::new();
    // Each lesson's words as read, by its name (its own, not another's),
    // and the steps a line read up while a scene held the screen.
    let words: std::cell::RefCell<HashMap<String, String>> = Default::default();
    let under: std::cell::RefCell<Vec<u32>> = Default::default();
    let track = |run: &Run, up: &mut Vec<(String, u32, Option<u32>)>| {
        let now = lessons_up(run);
        let scene = cutscene_name(run).is_some() || guacamole::anchors::scene_holds(&run.vm);
        if scene && !now.is_empty() {
            under.borrow_mut().push(run.steps);
        }
        for (n, l) in now
            .iter()
            .zip(guacamole::announcements::lessons(&run.vm, &run.world))
        {
            words
                .borrow_mut()
                .entry(n.clone())
                .or_insert_with(|| l.text.unwrap_or_default());
        }
        for l in &now {
            if !up.iter().any(|(n, _, end)| n == l && end.is_none()) {
                up.push((l.clone(), run.steps, None));
            }
        }
        for (n, _, end) in up.iter_mut() {
            if end.is_none() && !now.contains(n) {
                *end = Some(run.steps);
            }
        }
    };
    let c = Stick::new(0.0, 0.0);
    for k in 0..1500u32 {
        still(&mut run, &mut stops, [false, false, false, k % 20 == 10]);
        track(&run, &mut up);
        if run.hero().hung
            && cutscene_name(&run).is_none()
            && turret::view(&run.vm, &run.world).is_some()
        {
            break;
        }
    }
    calibrate(&mut run, &mut stops);
    track(&run, &mut up);
    let id = run.placement(MACHINE);
    let mut reached: HashMap<&str, u32> = HashMap::new();
    for k in 0..12_000u32 {
        if run.vm.removed(id) && !run.hero().hung {
            break;
        }
        let actions = [true, k % 90 == 45, k % 300 == 150, false];
        let right = aim(&run).unwrap_or(c);
        step(&mut run, &mut stops, c, right, actions);
        track(&run, &mut up);
        if let Some((at, _)) = torso(&run) {
            for t in PUNCH_TARGETS {
                if run.at(t).distance(at) < 40.0 {
                    reached.entry(t).or_insert(run.steps);
                }
            }
        }
    }
    let down = run.steps;
    for _ in 0..240 {
        still(&mut run, &mut stops, [false; 4]);
        track(&run, &mut up);
    }
    println!("lessons {up:?}");
    let mut first = reached.iter().collect::<Vec<_>>();
    first.sort_by_key(|(_, s)| **s);
    println!("in reach of a punch: {first:?}; set down at {down}");
    assert_eq!(
        up.first().map(|u| u.0.as_str()),
        Some("Hint_Dam1"),
        "the skip's line"
    );
    let ride: Vec<&(String, u32, Option<u32>)> = up.iter().skip(1).collect();
    assert_eq!(
        ride.iter().map(|u| u.0.as_str()).collect::<Vec<_>>(),
        LESSONS,
        "each once, in order"
    );
    for (n, from, to) in &up {
        let to = to.unwrap_or_else(|| panic!("{n} never went down"));
        assert!(
            (120..=400).contains(&(to - from)),
            "{n} up {} steps",
            to - from
        );
    }
    let punch = ride[1].1;
    let (target, at) = first.first().expect("something on its path in reach");
    assert!(
        punch < **at,
        "the punch's lesson at {punch}, {target} in reach at {at}"
    );
    assert!(lessons_up(&run).is_empty(), "none left up");
    // The review's bends (as-209-teach-review): each lesson reads words of
    // its own (a read that gave every lesson one line passed the order
    // above), and none reads up while a scene holds the screen.
    let words = words.into_inner();
    let mut seen: Vec<&String> = Vec::new();
    for n in LESSONS {
        let w = words.get(n).unwrap_or_else(|| panic!("{n} read no words"));
        assert!(!w.trim().is_empty(), "{n} read empty");
        assert!(!seen.contains(&w), "{n} read another lesson's words");
        seen.push(w);
    }
    assert_eq!(under.into_inner(), Vec::<u32>::new(), "up under a scene");
    assert!(stops.is_empty(), "{stops:?}");
}

/// The first area's timer door and its two eyes (openspec AS.1890).
const DOOR_1: &str = "Timer_Door_Template(3)";
const EYES_1: [&str; 2] = ["Timer_Eyeball_Template(10)", "Timer_Eyeball_Template(11)"];

/// An eye open to a hit: up and its hurt check waiting (`damagestate` 0).
fn eye_open(run: &Run, eye: &str) -> bool {
    matches!(
        run.vm
            .local(run.placement(eye), "damagestate")
            .map(|v| run.vm.value(v)),
        Some(Value::Int(0))
    )
}

/// The door open by its script: both eyes shut within its countdown sink
/// it its own height and take its body off for one more countdown, then it
/// rises again. Read off the door itself: more than 2 m under its file's
/// place.
fn door_open(run: &Run) -> bool {
    let (h, file) = run.placed(DOOR_1);
    run.world
        .actor(h)
        .is_some_and(|a| a.position.y < file.y - 2.0)
}

/// The door's countdown now, its time left and its whole time, seconds:
/// the `Timer_Object` clone its `timerref` holds, its `UI - Create Timer`
/// structure; none while no countdown runs.
fn door_clock(run: &Run) -> Option<(f32, f32)> {
    let d = run.placement(DOOR_1);
    let Value::Entity(h) = run.vm.value(run.vm.local(d, "timerref")?) else {
        return None;
    };
    let p = run.vm.placement_of(h).filter(|p| !run.vm.removed(*p))?;
    let timer = run.vm.value(run.vm.local(p, "localstructure")?);
    let left = run
        .vm
        .value(run.vm.field(timer, "time remaining")?)
        .as_f32()?;
    let init = run.vm.value(run.vm.field(timer, "init time")?).as_f32()?;
    Some((left, init))
}

/// The sprites the TV draws over the level now, by template name, once each
/// (openspec AS.1930: a timer's clock box among them).
fn clock_drawn(run: &mut Run) -> Vec<String> {
    let mut names: Vec<String> = run
        .world
        .drawn_sprites()
        .into_iter()
        .map(|q| q.sprite)
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Where a kid stands for each eye (openspec AS.1964): on the ledge 8 m
/// from its eye, `Timer_Eyeball_Template(10)` (a lob from the floor below
/// meets the ledge's lip, and from under 3 m it flies over an eye 3.4 m up),
/// and on the floor 12 m west of `(11)`. Eruptor's lob shuts either from up
/// to 12 m; the two stands are 13.8 m apart, off the ledge's lip.
const EYE_STANDS: [Vec3; 2] = [
    Vec3::new(130.2, 22.76, 716.5),
    Vec3::new(143.0, 20.3, 711.7),
];

/// On the ledge well in from its lip, the way up to the first stand.
const LEDGE_IN: Vec3 = Vec3::new(121.5, 22.76, 713.0);

/// A heading across the ground from `from` to `to`, degrees.
fn heading_to(from: Vec3, to: Vec3) -> f32 {
    (to.x - from.x).atan2(to.z - from.z).to_degrees()
}

fn flat(a: Vec3, b: Vec3) -> f32 {
    Vec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

/// Straight at `to` with the stick full, as a kid runs at a spot he sees
/// (off a ledge's lip if it's on the way), until within a metre or `cap`
/// steps; whether he got there.
fn run_at(run: &mut Run, stops: &mut Vec<String>, to: Vec3, cap: u32) -> bool {
    for _ in 0..cap {
        let me = run.hero().pivot;
        if flat(me, to) < 1.0 {
            return true;
        }
        run.bench.view = heading_to(me, to);
        run.bench.hold_view = true;
        step(
            run,
            stops,
            Stick::new(0.0, 1.0),
            Stick::new(0.0, 0.0),
            [false; 4],
        );
    }
    false
}

/// His primary at `eye` from where he stands, as a kid aims: the stick held
/// full at it 8 steps to turn him (under a quarter of its travel turns
/// nothing), then let go and the bottom face tapped every 20 steps; the
/// steps until it shut, none by `cap`.
fn shoot_eye(run: &mut Run, stops: &mut Vec<String>, eye: &str, cap: u32) -> Option<u32> {
    let target = run.at(eye);
    for i in 0..cap {
        if !eye_open(run, eye) {
            return Some(i);
        }
        run.bench.view = heading_to(run.hero().pivot, target);
        run.bench.hold_view = true;
        let push = if i < 8 { 1.0 } else { 0.0 };
        let fire = i >= 8 && (i - 8).is_multiple_of(20);
        step(
            run,
            stops,
            Stick::new(0.0, push),
            Stick::new(0.0, 0.0),
            [fire, false, false, false],
        );
    }
    None
}

/// openspec AS.1890, AS.1964: from the level's real start, Setup_001 won,
/// both eyes up and the door shut, the door opened as a kid opens it: from
/// the ledge 8 m off `Timer_Eyeball_Template(10)` his lob shuts it (its
/// countdown starts), he runs straight off the lip to 12 m from `(11)` and
/// shuts it before the countdown ends, all in one countdown with no miss;
/// the door sinks open for its time and he walks on through it, south.
/// Nothing stops. (The bench used to walk to 2.5 m of each eye, 429-480
/// steps eye to eye against the 360 of the countdown, and passed only when
/// Setup_001's fight had shut eye (10) by chance.)
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_timer_door_opens_to_his_attacks() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = in_the_first_area(None, &mut stops);
    let f = fight_to(
        &mut run,
        &mut stops,
        &SETUP_001_FOES,
        &[SETUP_001],
        Vec3::new(134.0, 19.8, 705.0),
        6000,
        &|r: &Run| behaviour(r, SETUP_001) == "removed",
    );
    assert!(f.ended, "Setup_001 won");
    let from = run.steps;
    let mut drawn_with_clock: Vec<Vec<String>> = Vec::new();
    let past = |r: &Run| r.hero().pivot.z < 690.0;
    let through = Vec3::new(136.0, 19.9, 684.0);
    // The door's countdown read each step (the review's pin, below), and
    // the step it first sank.
    let clock: std::cell::RefCell<Vec<(u32, f32, f32)>> = Default::default();
    let sank: std::cell::Cell<Option<u32>> = Default::default();
    let tick = |r: &Run| {
        if let Some((left, init)) = door_clock(r) {
            clock.borrow_mut().push((r.steps, left, init));
        }
        if sank.get().is_none() && door_open(r) {
            sank.set(Some(r.steps));
        }
    };
    let failed = |r: &Run| match r
        .vm
        .local(r.placement(DOOR_1), "times_failed")
        .map(|v| r.vm.value(v))
    {
        Some(Value::Int(n)) => n,
        _ => 0,
    };
    // Both eyes up and no countdown running: a shot during Setup_001's
    // fight may have shut one; its countdown runs out and it opens again.
    for _ in 0..1200 {
        if EYES_1.iter().all(|e| eye_open(&run, e)) && door_clock(&run).is_none() {
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(
        EYES_1.iter().all(|e| eye_open(&run, e)) && door_clock(&run).is_none() && !door_open(&run),
        "both eyes up and the door shut before the round"
    );
    let misses = failed(&run);
    let f = fight_to(
        &mut run,
        &mut stops,
        &[],
        &[],
        LEDGE_IN,
        1500,
        &|r: &Run| flat(r.hero().pivot, LEDGE_IN) < 1.0,
    );
    assert!(f.ended, "up on the ledge: {}", run.hero().pivot);
    assert!(
        run_at(&mut run, &mut stops, EYE_STANDS[0], 300),
        "at the ledge's stand"
    );
    let first = shoot_eye(&mut run, &mut stops, EYES_1[0], 300);
    let started = run.steps;
    tick(&run);
    println!("{} shut {first:?} from {}", EYES_1[0], run.hero().pivot);
    assert!(first.is_some(), "the ledge eye shut from 8 m");
    // The door reads its shut eyes on its own tick and clones its countdown.
    for _ in 0..10 {
        if door_clock(&run).is_some() {
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(
        door_clock(&run).is_some(),
        "the countdown started at its hit"
    );
    assert!(
        run_at(&mut run, &mut stops, EYE_STANDS[1], 300),
        "at the floor's stand"
    );
    tick(&run);
    // openspec AS.1930: while a countdown runs the TV draws its clock.
    drawn_with_clock.push(clock_drawn(&mut run));
    let second = shoot_eye(&mut run, &mut stops, EYES_1[1], 300);
    let eye_to_eye = run.steps - started;
    // The countdown's time left as the far eye shut (the door reads it on
    // its next tick).
    let left = door_clock(&run).map(|c| c.0);
    tick(&run);
    println!(
        "{} shut {second:?} from {}: eye to eye {eye_to_eye} steps, the countdown at {left:?} s",
        EYES_1[1],
        run.hero().pivot
    );
    assert!(second.is_some(), "the far eye shut from 12 m");
    assert_eq!(failed(&run), misses, "both shut within one countdown");
    // A kid's line leaves seconds of it (Eruptor's about 2.8 s); walking
    // up to each eye from the ledge leaves under one.
    assert!(
        left.is_some_and(|l| l >= 2.0),
        "two seconds or more to spare: {left:?}"
    );
    for _ in 0..60 {
        if door_open(&run) {
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
        tick(&run);
    }
    assert!(door_open(&run), "the door sank");
    let f = fight_to(&mut run, &mut stops, &[], &[], through, 900, &|r: &Run| {
        tick(r);
        past(r) || !door_open(r)
    });
    println!(
        "past the door at {} after {} steps ({} from the far eye), door down {}",
        run.hero().pivot,
        run.steps - from,
        f.played,
        door_open(&run)
    );
    assert!(past(&run), "past the door: {}", run.hero().pivot);
    // Its window is one countdown: it rises again and its eyes open, the
    // way shut once more behind him.
    // Its time in steps (the review's pin): `UI - Create Timer` counts
    // `time remaining` down by `combat control data`'s game time a frame,
    // 1/60 s a step on our loop, from the door's `Door_Time` (6.0 on 209,
    // the level's own global) and 0.05 more a miss; so 6 s is 360 steps,
    // and the door rises within its countdown and the slides' 0.75 s
    // after the window's timer starts.
    let door_time = match global(&run, "Door_Time") {
        Some(Value::Float(t)) => t,
        Some(Value::Int(t)) => t as f32,
        other => panic!("Door_Time {other:?}"),
    };
    assert_eq!(door_time, 6.0, "209's Door_Time");
    let mut rose = None;
    for _ in 0..900 {
        still(&mut run, &mut stops, [false; 4]);
        tick(&run);
        if !door_open(&run) && EYES_1.iter().all(|e| eye_open(&run, e)) {
            rose = Some(run.steps);
            break;
        }
    }
    println!("the door up again, its eyes open, at {rose:?}");
    assert!(rose.is_some(), "the door rose and its eyes opened");
    println!("drawn with a countdown running: {drawn_with_clock:?}");
    assert!(
        !drawn_with_clock.is_empty(),
        "a countdown read between the eyes"
    );
    for names in &drawn_with_clock {
        for want in ["ClockFrame", "ClockHand"] {
            assert!(names.iter().any(|n| n == want), "{want} drawn: {names:?}");
        }
        assert!(
            names.len() > 4,
            "the clock's box and digits drawn: {names:?}"
        );
    }
    assert_eq!(door_clock(&run), None, "no countdown once it rose");
    let after = clock_drawn(&mut run);
    assert!(
        !after.iter().any(|n| n.starts_with("Clock")),
        "the clock gone with its countdown: {after:?}"
    );
    let clock = clock.into_inner();
    let sank = sank.get().expect("the door sank");
    // Each countdown's whole time is the door's 6 s and 0.05 s a miss.
    for &(at, _, init) in &clock {
        let k = (init - door_time) / 0.05;
        assert!(
            k > -1e-3 && (k - k.round()).abs() < 1e-3,
            "a countdown of {init} s at {at}"
        );
    }
    // The window's countdown: the one read after the door sank.
    let window: Vec<&(u32, f32, f32)> = clock.iter().filter(|c| c.0 >= sank).collect();
    let init = window.first().expect("the window's countdown read").2;
    assert!(
        (init - (door_time + 0.05 * misses as f32)).abs() < 1e-4,
        "its time {init} against {door_time} and {misses} misses"
    );
    for w in clock.windows(2) {
        let ((a, l0, _), (b, l1, _)) = (w[0], w[1]);
        if b == a + 1 && l1 > 0.0 {
            // A step counts 1/60 s or, the step it's made, nothing; a read
            // at or over the last is a countdown made anew (the window's,
            // cloned as the door sinks: 6.05 then 6.050003).
            assert!(
                (l0 - l1 - 1.0 / 60.0).abs() < 1e-4 || l1 >= l0,
                "one step counts 1/60 s: {l0} to {l1} at {b}"
            );
        }
    }
    let counted = window.iter().filter(|c| c.1 > 0.0).count() as f32;
    assert!(
        (counted - init * 60.0).abs() <= 2.0,
        "the window counted {counted} steps, its time {init} s"
    );
    let held = rose.unwrap() - sank;
    println!("the door down {held} steps, its countdown {counted} of them");
    assert!(
        (held as f32) <= init * 60.0 + 45.0 + 240.0,
        "the door rose {held} steps after it sank, its time {init} s"
    );
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
}

/// Setup_001 won and the first timer door passed as a kid passes it (both
/// eyes from their stands, [`EYE_STANDS`]): his place south of the door.
fn past_the_first_door(run: &mut Run, stops: &mut Vec<String>) {
    let f = fight_to(
        run,
        stops,
        &SETUP_001_FOES,
        &[SETUP_001],
        Vec3::new(134.0, 19.8, 705.0),
        6000,
        &|r: &Run| behaviour(r, SETUP_001) == "removed",
    );
    assert!(f.ended, "Setup_001 won");
    let past = |r: &Run| r.hero().pivot.z < 690.0;
    for _ in 0..3 {
        for _ in 0..1200 {
            if EYES_1.iter().all(|e| eye_open(run, e)) && door_clock(run).is_none() {
                break;
            }
            still(run, stops, [false; 4]);
        }
        fight_to(run, stops, &[], &[], LEDGE_IN, 1500, &|r: &Run| {
            flat(r.hero().pivot, LEDGE_IN) < 1.0
        });
        run_at(run, stops, EYE_STANDS[0], 300);
        shoot_eye(run, stops, EYES_1[0], 300);
        run_at(run, stops, EYE_STANDS[1], 300);
        shoot_eye(run, stops, EYES_1[1], 300);
        let at = run.steps;
        fight_to(
            run,
            stops,
            &[],
            &[],
            Vec3::new(136.0, 19.9, 684.0),
            900,
            &|r: &Run| past(r) || (!door_open(r) && r.steps > at + 120),
        );
        if past(run) {
            return;
        }
    }
    panic!("past the first door: {}", run.hero().pivot);
}

/// The stick held full at `to` for at most `cap` steps or till within a
/// metre: the least x he reached and every hurt (step, x, health).
fn push_at(
    run: &mut Run,
    stops: &mut Vec<String>,
    to: Vec3,
    cap: u32,
) -> (f32, Vec<(u32, f32, f32)>) {
    let (mut least, mut hurts) = (f32::MAX, Vec::new());
    let mut last = run.health();
    for i in 0..cap {
        let me = run.hero().pivot;
        if flat(me, to) < 1.0 {
            break;
        }
        run.bench.view = heading_to(me, to);
        run.bench.hold_view = true;
        step(
            run,
            stops,
            Stick::new(0.0, 1.0),
            Stick::new(0.0, 0.0),
            [false; 4],
        );
        least = least.min(run.hero().pivot.x);
        if run.health() != last {
            last = run.health();
            hurts.push((i, run.hero().pivot.x, last.unwrap_or(0.0)));
        }
    }
    (least, hurts)
}

/// openspec AS.1962, AS.1963, AS.1891: from the level's real start, past
/// the first timer door as a kid passes it, west along the corridor: the
/// first fence stands still across its east end (x 129.4) till the coil is
/// worked, holding him and hurting each touch; at the coil the prompt is
/// up and △ mashed works it, its startup sets the fence going and the fence
/// hops along the corridor, passed; at the spike gate the scene plays, the
/// gate holds him while its grunt stands, the grunt walked and beaten opens
/// it and he goes through, past the second fence; Setup_003's lobber and
/// grunts walked and beaten, its controller takes itself off. Nothing
/// stops; no health written, no put. (Eruptor's body for every hero.)
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_coil_starts_the_fence_and_the_way_west_reaches_setup_003() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = in_the_first_area(None, &mut stops);
    coil_and_way_west(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
}

/// The coil test's way ([`level_209s_coil_starts_the_fence_and_the_way_west_reaches_setup_003`]):
/// from past the first area's set-down, through the timer door, the coil,
/// both fences and the spike gate to Setup_003 won, each piece asserted.
fn coil_and_way_west(run: &mut Run, stops: &mut Vec<String>) {
    past_the_first_door(run, stops);
    println!("past the door at {} step {}", run.hero().pivot, run.steps);
    let east = Vec3::new(136.0, 20.0, 682.3);
    let f = fight_to(run, stops, &[], &[], east, 900, &|r: &Run| {
        flat(r.hero().pivot, east) < 1.0
    });
    assert!(f.ended, "at the corridor's east end");
    assert_eq!(behaviour(run, "ElectricFence"), "waitforactivation");
    // The fence still: held at its wall across the corridor, hurt.
    for z in [682.3, 677.5, 687.0] {
        let hp = run.health().unwrap();
        let (mut least, mut hurts) = push_at(run, stops, Vec3::new(100.0, 23.0, z), 70);
        // Leaned on till its first touch, up to 80 steps more (openspec
        // AS.2379: under another session's draws he can reach the wall
        // later, at step 74 with `Setup::stream` 1; with the TV's stream the
        // first touch comes by step 58, so its walk is the same).
        for i in 0..80 {
            if !hurts.is_empty() {
                break;
            }
            let (l, h) = push_at(run, stops, Vec3::new(100.0, 23.0, z), 1);
            least = least.min(l);
            hurts = h.into_iter().map(|(_, x, hp)| (70 + i, x, hp)).collect();
        }
        println!("into the still fence at z {z}: least x {least:.2}, hurts {hurts:?}");
        assert!(least > 129.4, "held east of the fence at z {z}: {least}");
        assert!(run.health().unwrap() < hp, "its touch hurt at z {z}");
        push_at(run, stops, east, 200);
    }
    // The coil, south of the door's way out: its prompt up, △ mashed.
    let out = Vec3::new(136.0, 19.9, 689.0);
    fight_to(run, stops, &[], &[], out, 900, &|r: &Run| {
        flat(r.hero().pivot, out) < 1.0
    });
    let coil = run.at("Shake_Coil_Template(1)");
    // The coil stands solid: 3.4 m from its pivot is as near as he gets.
    let f = fight_to(run, stops, &[], &[], coil, 1200, &|r: &Run| {
        flat(r.hero().pivot, coil) < 4.0
    });
    assert!(f.ended, "at the coil: {}", run.hero().pivot);
    assert_eq!(behaviour(run, "Shake_Coil_Template(1)"), "check shake");
    assert!(
        !guacamole::announcements::hints(&run.vm, &run.world).is_empty(),
        "the coil's prompt up"
    );
    // Its pad icon laid out where the TV draws its prompt (openspec AS.1984).
    let icons = run.world.drawn_icons();
    println!("the coil's pad icon: {icons:?}");
    assert!(
        icons.iter().any(|i| i.sprite == "PS3Controller"),
        "the gesture's pad icon laid out: {icons:?}"
    );
    let c = Stick::new(0.0, 0.0);
    let from = run.steps;
    while behaviour(run, "Shake_Coil_Template(1)") == "check shake" {
        assert!(run.steps < from + 600, "the coil worked by △");
        let k = run.steps - from;
        step(run, stops, c, c, [false, false, false, k % 8 < 4]);
    }
    println!("the coil worked in {} steps", run.steps - from);
    for _ in 0..600 {
        if behaviour(run, "FirstFenceStartup") == "removed"
            && behaviour(run, "ElectricFence") != "waitforactivation"
        {
            break;
        }
        still(run, stops, [false; 4]);
    }
    assert_eq!(behaviour(run, "FirstFenceStartup"), "removed");
    assert!(
        run.world.drawn_icons().is_empty(),
        "the pad icon down with the gesture"
    );
    assert_ne!(behaviour(run, "ElectricFence"), "waitforactivation");
    // Past the hopping fence, from the corridor's east end.
    for to in [out, east] {
        fight_to(run, stops, &[], &[], to, 900, &|r: &Run| {
            flat(r.hero().pivot, to) < 1.0
        });
    }
    let mut past = false;
    for _ in 0..4 {
        let (least, hurts) = push_at(run, stops, Vec3::new(92.0, 23.0, 682.3), 900);
        println!("west past the hopping fence: least x {least:.2}, hurts {hurts:?}");
        if run.hero().pivot.x < 93.0 {
            past = true;
            break;
        }
    }
    assert!(past, "past the first fence: {}", run.hero().pivot);
    // The spike gate: the scene, then held while its grunt stands.
    const GATE: &str = "Spike_Gate_Metal_Template(3)";
    let grunt = WAY_2_FOES[0];
    let grunt_file = run.placed(grunt).1;
    let near = Vec3::new(70.0, 23.7, 680.2);
    fight_to(run, stops, &[], &[], near, 1800, &|r: &Run| {
        flat(r.hero().pivot, near) < 1.0 && cutscene_name(r).is_none()
    });
    // Its grunt's script runs and stands awake by the gate (WAY_2 lists
    // and walks it), before what its scene did is read.
    let b = behaviour(run, grunt);
    assert!(
        !["-", "?", "asleep", "removed"].contains(&b.as_str()),
        "the gate's grunt awake by it: {b}"
    );
    assert_eq!(behaviour(run, "IGC_Arkeyan_Near2_Trigger"), "removed");
    let (least, _) = push_at(run, stops, Vec3::new(55.0, 23.7, 680.2), 240);
    println!(
        "into the shut gate: least x {least:.2}, the gate {}",
        behaviour(run, GATE)
    );
    // He never fired into it: the grunt stands and the gate is shut.
    assert_ne!(behaviour(run, grunt), "removed", "its grunt stands");
    assert!(least > 63.0, "held by the shut gate: {least}");
    let mut lowered = false;
    // How far its grunt got from its file's place: walked, it chases him.
    let strayed = std::cell::Cell::new(0f32);
    let g = fight_to(
        run,
        stops,
        &WAY_2_FOES,
        &[GATE],
        Vec3::new(50.0, 23.5, 682.0),
        8000,
        &|r: &Run| {
            if let Some(a) = r.world.actor(r.placed(grunt).0).filter(|a| !a.removed) {
                strayed.set(strayed.get().max(flat(a.position, grunt_file)));
            }
            r.hero().pivot.x < 52.0
        },
    );
    for (s, n, b) in &g.log {
        if n == GATE && b == "lower spikes" {
            lowered = true;
        }
        println!("  {s} {n} {b}");
    }
    println!(
        "the gate: past at {} step {}, health {:?}, its grunt strayed {:.1} m",
        run.hero().pivot,
        run.steps,
        g.health,
        strayed.get()
    );
    assert!(g.ended, "through the gate");
    assert!(lowered, "the gate lowered its spikes for the won fight");
    assert!(
        g.log.iter().any(|(_, n, b)| n == grunt && b == "battle"),
        "its grunt fought him"
    );
    assert!(strayed.get() > 1.0, "its grunt walked: {}", strayed.get());
    assert_eq!(behaviour(run, grunt), "removed", "its grunt beaten");
    // Setup_003.
    // How far each of its three got from its file's place.
    let files: Vec<Vec3> = WAY_3_FOES.iter().map(|n| run.placed(n).1).collect();
    let strayed: std::cell::RefCell<[f32; 3]> = Default::default();
    let g = fight_to(
        run,
        stops,
        &WAY_3_FOES,
        &["Setup_003_Controller"],
        Vec3::new(30.0, 20.5, 684.0),
        8000,
        &|r: &Run| {
            for (i, n) in WAY_3_FOES.iter().enumerate() {
                if let Some(a) = r.world.actor(r.placed(n).0).filter(|a| !a.removed) {
                    let mut s = strayed.borrow_mut();
                    s[i] = s[i].max(flat(a.position, files[i]));
                }
            }
            behaviour(r, "Setup_003_Controller") == "removed"
        },
    );
    for (s, n, b) in &g.log {
        println!("  {s} {n} {b}");
    }
    let strayed = strayed.into_inner();
    println!(
        "Setup_003 over at {} step {}, health {:?}, its three strayed {strayed:?} m",
        run.hero().pivot,
        run.steps,
        g.health
    );
    assert!(g.ended, "Setup_003 won");
    assert!(
        strayed.iter().any(|d| *d > 1.0),
        "its foes walked: {strayed:?}"
    );
    for n in WAY_3_FOES {
        assert!(
            g.log.iter().any(|(_, m, b)| m == n && b == "battle"),
            "{n} fought him"
        );
        assert_eq!(behaviour(run, n), "removed", "{n} beaten");
    }
    assert!(g.health.1 > 0.0, "he stands: {:?}", g.health);
}

/// The spike gate's fight ([`guacamole::level_209::WAY_2`]).
const WAY_2_FOES: [&str; 1] = ["PandoranGrunt(1)"];

/// Setup_003's fight ([`guacamole::level_209::WAY_3`]).
const WAY_3_FOES: [&str; 3] = [
    "Enemy_PandoranLobber(2)",
    "PandoranGrunt(2)",
    "PandoranGrunt(3)",
];

/// The run as [`joined_209`], with `character` on the portal in Eruptor's
/// place.
fn joined_209_as(stops: &mut Vec<String>, character: Character) -> Run {
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_209,
        Setup {
            character: Some(character),
            ..setup()
        },
    );
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    run
}

/// openspec AS.1872's lane: a Giant in the first war machine. Tree Rex,
/// hung in the machine by the opening, rides on his capsule at the scale
/// the seat's script sets (65 % of his own here, against his 100 % on
/// foot), is carried the whole first ride without the ride stalling on his
/// body, and is set down on foot in the first area on his full capsule (the
/// original's walk body, AS.1872), walking on. Nothing stops. The pad fights
/// the ride by the bench's rule: with the ledges listed (AS.1842) an idle
/// ride loses the machine to its turrets, whoever sits in it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_first_ride_carries_a_giant_to_the_first_area() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_209_as(&mut stops, TREE_REX);
    opening(&mut run, &mut stops, true);
    let seated = *run.hero().solid();
    let scale = run
        .world
        .actor(run.hero)
        .map(|a| a.scale)
        .unwrap_or_default();
    println!("in the seat {seated:?}, scale {scale:?}");
    calibrate(&mut run, &mut stops);
    let r = ride(&mut run, &mut stops, Play::Fight);
    println!("a Giant's ride {} steps", r.steps);
    set_down(&mut run, &mut stops);
    let walking = *run.hero().solid();
    println!("set down on {walking:?}");
    assert!(
        (reach_of(&walking) - 2.0836).abs() < 1e-3,
        "on foot on his own capsule: {walking:?}"
    );
    assert!(
        reach_of(&seated) < reach_of(&walking),
        "smaller in the seat: {seated:?} against {walking:?}"
    );
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
}

/// The second timer door on the key ledge ([`guacamole::level_209::KEY_LEDGE`]).
const DOOR_2: &str = "Timer_Door_Template(1)";

/// Its four eyes: on the yard floor by the pad, on the shelf north-west of
/// it, on the slope up and on the ledge.
const EYES_2: [&str; 4] = [
    "Timer_Eyeball_Template(1)",
    "Timer_Eyeball_Template(2)",
    "Timer_Eyeball_Template(3)",
    "Timer_Eyeball_Template(4)",
];

/// The key door the two keys open.
const KEY_DOOR: &str = "Door_Template_Skylanders_2(1)";

/// Where a kid stands for each of the second door's eyes after the first
/// (shot from the yard floor 7 m off): the slope's foot (eye 3, 9 m) and
/// the ledge north of eye 4 (12 m); eye 2 from where the pad sets him down.
const SLOPE_STAND: Vec3 = Vec3::new(0.7, 23.85, 720.7);
const LEDGE_STAND: Vec3 = Vec3::new(-5.0, 27.6, 699.0);

/// The keys he holds: `Key Pickup`s following him (`grabbed by player`).
fn keys_held(run: &Run) -> usize {
    run.world
        .actors()
        .filter(|(h, a)| {
            !a.removed
                && run.world.name_of_value(Value::Entity(*h)).as_deref() == Some("Key Pickup")
                && run
                    .vm
                    .placement_of(*h)
                    .and_then(|p| run.vm.behaviour(p))
                    .is_some_and(|b| b.eq_ignore_ascii_case("grabbed by player"))
        })
        .count()
}

/// The second door's countdown's time left, none while none runs.
fn door_2_clock(run: &Run) -> Option<f32> {
    let d = run.placement(DOOR_2);
    let Value::Entity(h) = run.vm.value(run.vm.local(d, "timerref")?) else {
        return None;
    };
    let p = run.vm.placement_of(h).filter(|p| !run.vm.removed(*p))?;
    let timer = run.vm.value(run.vm.local(p, "localstructure")?);
    run.vm
        .value(run.vm.field(timer, "time remaining")?)
        .as_f32()
}

/// The second door sunk open: more than 4 m under its file's place.
fn door_2_open(run: &Run) -> bool {
    let (h, file) = run.placed(DOOR_2);
    run.world
        .actor(h)
        .is_some_and(|a| a.position.y < file.y - 4.0)
}

/// openspec AS.1981: from the level's real start, Setup_003 won, the key
/// door's two keys as a kid gets them: the yard's key picked up; at the
/// second timer door's first eye on the yard floor his lob shuts it, the
/// jump pad by the yard throws him up and his stick held north-west sets
/// him on the shelf, where eye 2 is shot, then eye 3 from the slope's foot
/// and eye 4 from the ledge, each eye restarting the door's 6 s countdown
/// with time to spare; the door sinks, he runs through to the ledge's key,
/// holds both, drops off the ledge's lip to the yard floor, and with △
/// tapped at the key door it turns both keys and opens; he walks in. No
/// put, no health written. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_second_key_by_the_pad_and_the_ledge_door_opens_the_key_door() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = in_the_first_area(None, &mut stops);
    coil_and_way_west(&mut run, &mut stops);
    through_the_key_door(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
}

/// [`level_209s_second_key_by_the_pad_and_the_ledge_door_opens_the_key_door`]'s
/// line from Setup_003 won to inside the key door, each piece asserted.
fn through_the_key_door(run: &mut Run, stops: &mut Vec<String>) {
    // The yard's key.
    let k2 = run.at("Key Spawner(2)");
    fight_to(run, stops, &[], &[], k2, 1500, &|r: &Run| keys_held(r) == 1);
    assert_eq!(keys_held(run), 1, "the yard's key held");
    // The second door's first eye, from the yard floor 7 m off.
    let e1 = run.at(EYES_2[0]);
    let s1 = Vec3::new(e1.x + 4.0, 19.9, e1.z - 5.0);
    let f = fight_to(run, stops, &[], &[], s1, 2000, &|r: &Run| {
        flat(r.hero().pivot, s1) < 0.8
    });
    assert!(f.ended, "at eye 1's stand: {}", run.hero().pivot);
    let from = run.steps;
    while !EYES_2
        .iter()
        .all(|e| eye_open(run, e) && behaviour(run, e) == "wait")
    {
        assert!(run.steps < from + 600, "the door's eyes up");
        still(run, stops, [false; 4]);
    }
    let shut = shoot_eye(run, stops, EYES_2[0], 300);
    assert!(shut.is_some(), "eye 1 shut");
    let mut legs = Vec::new();
    let mut leg = run.steps;
    // The pad, his stick held north-west through the throw.
    let pad = run.at("PvP_JumpPad_NORMAL(4)");
    run_at(run, stops, Vec3::new(pad.x + 2.0, 19.9, pad.z - 2.0), 200);
    let (mut thrown, mut top) = (false, 0f32);
    for _ in 0..300 {
        run.bench.view = 315.0;
        run.bench.hold_view = true;
        step(
            run,
            stops,
            Stick::new(0.0, 1.0),
            Stick::new(0.0, 0.0),
            [false; 4],
        );
        top = top.max(run.hero().pivot.y);
        thrown |= run.hero().pivot.y > pad.y + 3.0;
        if thrown && run.hero().footing.supported {
            break;
        }
    }
    let shelf = run.hero().pivot;
    println!("thrown to y {top:.1}, set down at {shelf}");
    assert!(top > pad.y + 8.0, "the pad threw him: {top}");
    assert!(shelf.y > 22.0, "on the shelf: {shelf}");
    for (eye, stand) in [
        (EYES_2[1], None),
        (EYES_2[2], Some(SLOPE_STAND)),
        (EYES_2[3], Some(LEDGE_STAND)),
    ] {
        if let Some(stand) = stand {
            fight_to(run, stops, &[], &[], stand, 600, &|r: &Run| {
                flat(r.hero().pivot, stand) < 1.0
            });
        }
        let shut = shoot_eye(run, stops, eye, 300);
        assert!(shut.is_some(), "{eye} shut from {}", run.hero().pivot);
        legs.push(run.steps - leg);
        leg = run.steps;
        // The countdown starts again at each eye not the last.
        if eye != EYES_2[3] {
            for _ in 0..3 {
                still(run, stops, [false; 4]);
            }
            assert!(
                door_2_clock(run).is_some_and(|t| t > 5.9),
                "{eye} restarted the countdown: {:?}",
                door_2_clock(run)
            );
        }
    }
    println!("legs eye to eye {legs:?} of a 360-step countdown");
    assert!(legs.iter().all(|l| *l < 340), "each leg inside: {legs:?}");
    // Through the sunk door to the ledge's key.
    let key1 = run.at("Key Spawner(1)");
    for to in [
        Vec3::new(-3.0, 27.3, 681.0),
        Vec3::new(-1.0, 27.3, 668.0),
        key1,
    ] {
        run_at(run, stops, to, 300);
    }
    assert!(
        door_2_open(run) || run.hero().pivot.z < 670.0,
        "the door sank"
    );
    assert!(
        run.hero().pivot.z < 667.0,
        "through it: {}",
        run.hero().pivot
    );
    for _ in 0..60 {
        still(run, stops, [false; 4]);
    }
    assert_eq!(keys_held(run), 2, "both keys held");
    // Off the ledge's lip to the yard floor and to the key door.
    run_at(run, stops, Vec3::new(5.0, 27.2, 669.0), 300);
    run_at(run, stops, Vec3::new(13.0, 19.8, 669.0), 300);
    for _ in 0..60 {
        still(run, stops, [false; 4]);
    }
    assert!(
        run.hero().pivot.y < 21.0,
        "down in the yard: {}",
        run.hero().pivot
    );
    let door = run.at(KEY_DOOR);
    let at_door = Vec3::new(door.x + 1.5, 19.9, door.z + 3.0);
    fight_to(run, stops, &[], &[], at_door, 1200, &|r: &Run| {
        flat(r.hero().pivot, at_door) < 1.0
    });
    let (mut turned, mut log) = (0, Vec::new());
    let c = Stick::new(0.0, 0.0);
    for k in 0..900u32 {
        step(run, stops, c, c, [false, false, false, k % 8 < 4]);
        let b = behaviour(run, KEY_DOOR);
        if log.last() != Some(&b) {
            turned += usize::from(b == "turn the key");
            log.push(b.clone());
        }
        if b == "done" {
            break;
        }
    }
    println!("the key door: {log:?}");
    assert_eq!(turned, 2, "both keys turned");
    assert_eq!(behaviour(run, KEY_DOOR), "done", "the key door open");
    let inside = Vec3::new(20.0, 20.0, 652.0);
    let f = fight_to(run, stops, &[], &[], inside, 1200, &|r: &Run| {
        flat(r.hero().pivot, inside) < 1.0
    });
    println!("inside at {} step {}", run.hero().pivot, run.steps);
    assert!(f.ended, "through the key door: {}", run.hero().pivot);
}

/// The first lock (openspec AS.1982) and the second war machine its win
/// wakes.
const LOCK_1: &str = "Lock_Template_2";
const MACHINE_2: &str = "PandoranWarMachine_Base(2)";

/// The run as [`in_the_first_area`], playing lock puzzles as a
/// `played-lock-puzzles` build does, with the placements that build lists
/// for 209 ([`guacamole::lock_puzzle::listed`]).
fn in_the_first_area_playing_locks(stops: &mut Vec<String>) -> Run {
    in_the_first_area_playing_locks_with(stops, None)
}

/// [`in_the_first_area_playing_locks`] with `spare` linked for
/// [`Run::swap_to`].
fn in_the_first_area_playing_locks_with(stops: &mut Vec<String>, spare: Option<Character>) -> Run {
    let locks: &'static [&'static str] = Box::leak(
        guacamole::lock_puzzle::listed(LEVEL_209)
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_209,
        Setup {
            placements: locks,
            spare,
            ..setup()
        },
    );
    run.world.lock_puzzles.play();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    opening(&mut run, stops, true);
    calibrate(&mut run, stops);
    ride(&mut run, stops, Play::Fight);
    set_down(&mut run, stops);
    run
}

/// openspec AS.1982: from the level's real start, through the key door as
/// a kid goes, the first lock on its plateau talked to by △: its board is
/// `LP_209_Easy`, solved by its fewest turns posted as a pad posts them
/// (within its perfect count); the lock reads the win and bursts, the area's
/// controller plays `209_FirstDamOpened`, takes both fences and the spike
/// gate off, and the second war machine wakes. No put, no health written.
/// Nothing stops. (With ride 2 unlisted, AS.1844, the scene's end lets him
/// go over the canyon: not asserted here.)
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_first_lock_won_on_its_board_plays_the_dam_and_wakes_the_second_machine() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = in_the_first_area_playing_locks(&mut stops);
    coil_and_way_west(&mut run, &mut stops);
    through_the_key_door(&mut run, &mut stops);
    // Up the slope to the lock on its plateau.
    let by = Vec3::new(29.4, 21.6, 650.1);
    let f = fight_to(&mut run, &mut stops, &[], &[], by, 1500, &|r: &Run| {
        flat(r.hero().pivot, by) < 2.5
    });
    // The lock's pedestal stands solid: about 2 m off is as near as he gets.
    assert!(f.ended, "by the lock: {}", run.hero().pivot);
    let lock_at = run.at(LOCK_1);
    let lock = run.placed(LOCK_1).0;
    assert_eq!(behaviour(&run, MACHINE_2), "asleep");
    let mut up = false;
    for k in 0..900u32 {
        run.bench.view = heading_to(run.hero().pivot, lock_at);
        run.bench.hold_view = true;
        let press = match k % 40 {
            0 => [false, false, false, true],
            20 => [true, false, false, false],
            _ => [false; 4],
        };
        let push = if k < 8 { 1.0 } else { 0.0 };
        step(
            &mut run,
            &mut stops,
            Stick::new(0.0, push),
            Stick::new(0.0, 0.0),
            press,
        );
        if run
            .world
            .lock_puzzles
            .live
            .as_ref()
            .is_some_and(|l| l.puzzle.is_some() && l.lock == Some(lock))
        {
            up = true;
            break;
        }
    }
    assert!(
        up,
        "the board up by talk: the lock {}",
        behaviour(&run, LOCK_1)
    );
    let (name, way, perfect) = {
        let live = run.world.lock_puzzles.live.as_ref().unwrap();
        let p = live.puzzle.as_ref().unwrap();
        (
            live.name.clone(),
            p.solve().expect("the board wins"),
            p.board.counts[0],
        )
    };
    println!(
        "the board {name:?}: fewest {} against perfect {perfect}",
        way.len()
    );
    assert_eq!(name.as_deref(), Some("LP_209_Easy"), "the lock's own board");
    assert!(way.len() as u32 <= perfect, "the fewest rate perfect");
    for t in &way {
        let x = if *t == guacamole::lock_rules::Turn::Right {
            1.0
        } else {
            -1.0
        };
        for _ in 0..8 {
            step(
                &mut run,
                &mut stops,
                Stick::new(x, 0.0),
                Stick::new(0.0, 0.0),
                [false; 4],
            );
        }
        for _ in 0..8 {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    let (mut scene, mut woke, from) = (None, false, run.steps);
    let gates = [
        "ElectricFence",
        "ElectricFence(1)",
        "Spike_Gate_Metal_Template(3)",
    ];
    let mut gates_off = false;
    while !woke {
        assert!(
            run.steps < from + 3000,
            "the second machine woke: {} after {:?}",
            behaviour(&run, MACHINE_2),
            scene
        );
        still(&mut run, &mut stops, [false; 4]);
        if scene.is_none() {
            scene = cutscene_name(&run).map(|s| (run.steps, s));
        }
        gates_off |= gates.iter().all(|g| behaviour(&run, g) == "removed");
        woke = behaviour(&run, MACHINE_2) != "asleep";
    }
    println!(
        "won: ends {:?}, the scene {scene:?}, the machine awake at step {}",
        run.world.lock_puzzles.ends, run.steps
    );
    assert_eq!(
        run.world.lock_puzzles.ends.last(),
        Some(&guacamole::lock_puzzle::WON)
    );
    assert_eq!(behaviour(&run, LOCK_1), "removed", "the lock burst");
    assert_eq!(
        scene.map(|(_, s)| s).as_deref(),
        Some("209_FirstDamOpened"),
        "the dam's scene"
    );
    assert!(gates_off, "the fences and the gate taken off");
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
}

/// Where the second ride sets him down: `_Init_Temp(2)`, the second area's
/// restart point (openspec AS.1844).
const AREA_2: Vec3 = Vec3::new(120.476, 33.761, -136.862);

/// The scene the second area's controller plays as he lands there.
const ARRIVAL_2: &str = "209_SecondDamArrival";

/// The second machine's torso, the actor the right stick turns.
fn torso_2(run: &Run) -> Option<(Vec3, f32)> {
    let id = run.placement(MACHINE_2);
    let Value::Entity(t) = run.vm.value(run.vm.local(id, "torsoref")?) else {
        return None;
    };
    run.world.actor(t).map(|a| (a.position, a.angles.facing))
}

/// The second ride's copters, by name.
const FIGHTERS_2: [&str; 4] = [
    "Enemy_Copter(3)",
    "Enemy_Copter(5)",
    "Enemy_Copter(6)",
    "Enemy_Copter(7)",
];

/// From inside the key door, up to the first lock and its board won by
/// posted turns, as [`level_209s_first_lock_won_on_its_board_plays_the_dam_and_wakes_the_second_machine`]
/// plays it. The step the last turn went in.
fn won_the_first_lock(run: &mut Run, stops: &mut Vec<String>) -> u32 {
    let by = Vec3::new(29.4, 21.6, 650.1);
    let f = fight_to(run, stops, &[], &[], by, 1500, &|r: &Run| {
        flat(r.hero().pivot, by) < 2.5
    });
    assert!(f.ended, "by the lock: {}", run.hero().pivot);
    let lock_at = run.at(LOCK_1);
    let lock = run.placed(LOCK_1).0;
    let mut up = false;
    for k in 0..900u32 {
        run.bench.view = heading_to(run.hero().pivot, lock_at);
        run.bench.hold_view = true;
        let press = match k % 40 {
            0 => [false, false, false, true],
            20 => [true, false, false, false],
            _ => [false; 4],
        };
        let push = if k < 8 { 1.0 } else { 0.0 };
        step(
            run,
            stops,
            Stick::new(0.0, push),
            Stick::new(0.0, 0.0),
            press,
        );
        if run
            .world
            .lock_puzzles
            .live
            .as_ref()
            .is_some_and(|l| l.puzzle.is_some() && l.lock == Some(lock))
        {
            up = true;
            break;
        }
    }
    assert!(up, "the board up by talk");
    let way = {
        let live = run.world.lock_puzzles.live.as_ref().unwrap();
        live.puzzle
            .as_ref()
            .unwrap()
            .solve()
            .expect("the board wins")
    };
    println!("the board's turns: {way:?}");
    for t in &way {
        let x = if *t == guacamole::lock_rules::Turn::Right {
            1.0
        } else {
            -1.0
        };
        for _ in 0..8 {
            step(
                run,
                stops,
                Stick::new(x, 0.0),
                Stick::new(0.0, 0.0),
                [false; 4],
            );
        }
        for _ in 0..8 {
            still(run, stops, [false; 4]);
        }
    }
    run.steps
}

/// What the second ride came to.
struct Ride2 {
    /// Steps from the active turret to the set-down.
    steps: u32,
    /// Times the machine was lost and rode again.
    lost: u32,
    /// Its health at its lowest.
    low: f32,
    /// The copters killed by its end (`Copters_Killed`, ride 1's counted).
    killed: i32,
    /// Every place a turret stood on the way, to the metre.
    turrets: std::collections::BTreeSet<(i32, i32, i32)>,
}

/// Each standing turret's place, to the metre, into `into`.
fn note_turrets(run: &Run, into: &mut std::collections::BTreeSet<(i32, i32, i32)>) {
    for t in turrets(run) {
        into.insert((t.x.round() as i32, t.y.round() as i32, t.z.round() as i32));
    }
}

/// The second ride from an active turret to its end, the right stick on
/// the nearest standing turret or copter (within 60 degrees of the torso
/// and 200 m, else the nearest within 160 m), fire held, and with `punch`
/// the left face every 1.5 s. Each loss: he is still hung in it and it
/// rides again from its own start. With `until_lost` it ends at the first
/// loss; with `fire` false he holds nothing. Fails on a stall or past `cap`
/// steps.
fn ride_2(
    run: &mut Run,
    stops: &mut Vec<String>,
    fire: bool,
    punch: bool,
    until_lost: bool,
    cap: u32,
) -> Ride2 {
    let c = Stick::new(0.0, 0.0);
    let id = run.placement(MACHINE_2);
    let start = run.steps;
    let (mut lost, mut low, mut was_dead) = (0u32, f32::MAX, false);
    let (mut last, mut unmoved) = (Vec3::ZERO, 0u32);
    let mut lost_at = None;
    let mut seen_turrets = std::collections::BTreeSet::new();
    loop {
        note_turrets(run, &mut seen_turrets);
        if run.vm.removed(id) && !run.hero().hung {
            break;
        }
        assert!(run.steps < start + cap, "the ride past {cap} steps");
        let mut seen = turrets(run);
        seen.extend(
            FIGHTERS_2
                .iter()
                .filter(|n| !matches!(behaviour(run, n).as_str(), "asleep" | "removed" | "-"))
                .filter_map(|n| run.world.actor(run.placed(n).0).map(|a| a.position)),
        );
        let right = torso_2(run)
            .and_then(|(from, facing)| {
                let bearing = |p: &Vec3| {
                    let want = (p.x - from.x).atan2(p.z - from.z).to_degrees();
                    let off = (want - facing + 540.0).rem_euclid(360.0) - 180.0;
                    (off, Vec3::new(p.x - from.x, 0.0, p.z - from.z).length())
                };
                let near = |ok: &dyn Fn(f32, f32) -> bool| {
                    seen.iter()
                        .map(bearing)
                        .filter(|(o, d)| ok(*o, *d))
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                };
                near(&|o, d| o.abs() < 60.0 && d < 200.0).or_else(|| near(&|_, d| d < 160.0))
            })
            .map_or(c, |(off, _)| Stick::new((-off / 5.0).clamp(-1.0, 1.0), 0.0));
        let k = run.steps - start;
        step(
            run,
            stops,
            c,
            right,
            [fire, punch && k % 90 == 45, false, false],
        );
        let dead = matches!(
            run.vm.local(id, "dead").map(|v| run.vm.value(v)),
            Some(Value::Int(d)) if d != 0
        );
        if dead && !was_dead {
            lost += 1;
            lost_at = Some(run.steps);
            if until_lost {
                break;
            }
        }
        was_dead = dead;
        if let Some(h) = machine_health(run) {
            low = low.min(h);
        }
        // Lost or not, he never leaves it until its end.
        if !run.vm.removed(id) {
            assert!(
                run.hero().hung,
                "out of the machine at {}, step {} (lost at {lost_at:?})",
                run.hero().pivot,
                run.steps
            );
        }
        if let Some((at, _)) = torso_2(run) {
            unmoved = if at.distance(last) < 0.01 {
                unmoved + 1
            } else {
                0
            };
            last = at;
            assert!(
                unmoved < STALL,
                "the machine stalled at {at}, step {}",
                run.steps
            );
        }
    }
    let killed = match global(run, "Copters_Killed") {
        Some(Value::Int(n)) => n,
        _ => 0,
    };
    Ride2 {
        steps: run.steps - start,
        lost,
        low,
        killed,
        turrets: seen_turrets,
    }
}

/// Set down on foot at the second area, its arrival played, on his feet
/// with the HUD's hero and walking on.
fn set_down_2(run: &mut Run, stops: &mut Vec<String>) {
    assert!(run.vm.removed(run.placement(MACHINE_2)), "the machine off");
    let down = run.hero().pivot;
    assert!(
        down.distance(AREA_2) < 1.0,
        "set down at the second area: {down}"
    );
    let mut arrived = false;
    for _ in 0..3000 {
        still(run, stops, [false; 4]);
        let scene = cutscene_name(run);
        arrived |= scene.as_deref() == Some(ARRIVAL_2);
        if arrived && scene.is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    assert!(arrived, "the arrival played");
    for _ in 0..60 {
        still(run, stops, [false; 4]);
    }
    let me = run.hero().pivot;
    assert!(!run.hero().hung, "off the machine");
    assert!(run.hero().footing.supported, "on the ground at {me}");
    assert!(me.distance(AREA_2) < 3.0, "at the second area: {me}");
    let c = Stick::new(0.0, 0.0);
    for _ in 0..120 {
        step(run, stops, Stick::new(0.0, 1.0), c, [false; 4]);
    }
    let moved = run.hero().pivot.distance(me);
    println!("arrived at {me}, walked {moved:.2} m");
    assert!(moved > 3.0, "{moved}");
}

/// The dam's scene from the lock's win to the second machine: he is never
/// under the first area's ground (y 15) on the way, and once the scene ends
/// he is hung on the machine's torso within 30 steps and stays so. The step
/// the scene ended.
fn handed_to_the_second_machine(run: &mut Run, stops: &mut Vec<String>) -> u32 {
    let (mut scene, mut ended, mut hung_at) = (None, None, None);
    let from = run.steps;
    loop {
        assert!(run.steps < from + 4000, "the hand-over: {:?}", scene);
        still(run, stops, [false; 4]);
        let me = run.hero().pivot;
        assert!(
            me.y > 15.0,
            "under the first area at {me}, step {}",
            run.steps
        );
        let cs = cutscene_name(run);
        if scene.is_none() {
            scene = cs.clone();
        }
        if scene.is_some()
            && ended.is_none()
            && cs.is_none()
            && !guacamole::anchors::scene_holds(&run.vm)
        {
            ended = Some(run.steps);
        }
        if let Some(e) = ended {
            if run.hero().hung && hung_at.is_none() {
                hung_at = Some(run.steps);
            }
            assert!(
                run.steps <= e + 30 || hung_at.is_some(),
                "not hung 30 steps on: {me}"
            );
            if run.steps >= e + 60 {
                break;
            }
        }
    }
    assert_eq!(
        scene.as_deref(),
        Some("209_FirstDamOpened"),
        "the dam's scene"
    );
    let ended = ended.unwrap();
    println!("the scene ended at {ended}, hung at {hung_at:?}");
    // The machine wakes on the scene's last step and hangs him on the next:
    // never long enough to fall.
    assert!(
        hung_at.is_some_and(|h| h <= ended + 2),
        "hung within 2 steps of the scene's end ({ended}): {hung_at:?}"
    );
    assert!(run.hero().hung, "hung at the scene's end + 60");
    let (at, _) = torso_2(run).expect("the second machine's torso");
    let me = run.hero().pivot;
    assert!(
        Vec3::new(me.x - at.x, 0.0, me.z - at.z).length() < 6.0,
        "on its torso: {me} against {at}"
    );
    ended
}

/// openspec AS.1844, AS.2000: from the level's real start, the first lock
/// won as a kid wins it, the dam's scene ends with him hung in the second
/// war machine, never under the first area's ground (unlisted, it let him
/// fall 31 m to the canyon floor). Calibrated by the left stick, the ride
/// played first by aimed fire alone, which loses the machine to the
/// ledges' turrets (the disc's numbers); lost, it rides again from its own
/// start with him in it. Then aimed fire with a punch every 1.5 s keeps it
/// to its end, where it sets him down at `_Init_Temp(2)`; the second area's
/// controller plays its arrival and he stands, on his feet, and walks. A
/// full stick on eight headings from there (put back at the set-down
/// between them) never takes him under its ground. No health written.
/// Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_first_lock_hands_him_to_the_second_machine_and_it_sets_him_down_in_the_second_area() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = in_the_first_area_playing_locks(&mut stops);
    coil_and_way_west(&mut run, &mut stops);
    through_the_key_door(&mut run, &mut stops);
    assert_eq!(behaviour(&run, MACHINE_2), "asleep");
    let solved = won_the_first_lock(&mut run, &mut stops);
    let ended = handed_to_the_second_machine(&mut run, &mut stops);
    println!("the lock solved at {solved}, the scene's end at {ended}");
    calibrate(&mut run, &mut stops);
    let start = run.at(MACHINE_2);
    // Aimed fire alone: lost to the turrets.
    let first = ride_2(&mut run, &mut stops, true, false, true, 12_000);
    println!(
        "aimed fire alone: lost {} after {} ride steps",
        first.lost, first.steps
    );
    assert_eq!(first.lost, 1, "the machine lost");
    let lost_at = run.steps;
    let again = loop {
        assert!(run.steps < lost_at + 900, "back at its start");
        still(&mut run, &mut stops, [false; 4]);
        assert!(
            run.hero().hung,
            "in it through the loss: {}",
            run.hero().pivot
        );
        let at = run.at(MACHINE_2);
        if at.distance(start) < 5.0 {
            break at;
        }
    };
    println!("again from {again} (its start {start})");
    // Aimed fire and punches: through, its copters shot down.
    let killed_before = match global(&run, "Copters_Killed") {
        Some(Value::Int(n)) => n,
        _ => 0,
    };
    let r = ride_2(&mut run, &mut stops, true, true, false, 12_000);
    println!(
        "punching: {} ride steps, lost {}, health at its lowest {}, copters killed {}",
        r.steps, r.lost, r.low, r.killed
    );
    assert_eq!(r.lost, 0, "kept to its end");
    assert!(
        r.killed > killed_before,
        "its copters shot down: {killed_before} to {}",
        r.killed
    );
    set_down_2(&mut run, &mut stops);
    let from = AREA_2;
    for h in [0.0f32, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0] {
        run.put(from, h);
        for _ in 0..30 {
            still(&mut run, &mut stops, [false; 4]);
        }
        let (mut far, mut low) = (0f32, f32::MAX);
        for _ in 0..900 {
            run.bench.view = h;
            run.bench.hold_view = true;
            step(
                &mut run,
                &mut stops,
                Stick::new(0.0, 1.0),
                Stick::new(0.0, 0.0),
                [false; 4],
            );
            far = far.max(flat(run.hero().pivot, from));
            low = low.min(run.hero().pivot.y);
        }
        println!("heading {h}: {far:.1} m, lowest y {low:.1}");
        assert!(low > 30.0, "under the second area on {h}: {low}");
    }
    // What stands in the second area past the set-down, as this build lists it.
    for n in [
        "AreaSetup_2_Dam",
        "Setup_005_Controller",
        "Enemy_TreeRex(1)",
        "Enemy_PandoranLobber(3)",
        "PandoranGrunt(4)",
        "Door_Template_Skylanders_2(2)",
        "Lock_Template_4",
        "PandoranWarMachine_Base(3)",
    ] {
        println!("  {n}: {}", behaviour(&run, n));
    }
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
}

/// Ride 2's copter platforms: id 4 in the file, no turret of their own.
const COPTER_PLATFORMS_2: [&str; 5] = [
    "Platform_Round",
    "Platform_Round(2)",
    "Platform_Round(4)",
    "Platform_Round(8)",
    "Platform_Round(21)",
];

/// openspec AS.2026: the second machine lost three times by a kid who holds
/// nothing, from the level's real start as a kid plays it. Its loss resets its
/// canyon set, and each copter platform comes back as its file has it: no
/// turret stands on one on any go (kept at the 0 their STARTUP writes, they
/// woke on the next go as turret platforms: 7 turrets on go 1, 19 on go 2).
/// Every turret seen on any go stands on a platform whose file id carries
/// one. (Each go's count follows how far it rode: lost sooner, it passes
/// fewer.) No health written. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_second_machine_lost_comes_back_with_its_first_gos_turrets() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = in_the_first_area_playing_locks(&mut stops);
    coil_and_way_west(&mut run, &mut stops);
    through_the_key_door(&mut run, &mut stops);
    won_the_first_lock(&mut run, &mut stops);
    handed_to_the_second_machine(&mut run, &mut stops);
    calibrate(&mut run, &mut stops);
    let start = run.at(MACHINE_2);
    let copters: Vec<(&str, Vec3)> = COPTER_PLATFORMS_2.iter().map(|n| (*n, run.at(n))).collect();
    // The platforms whose file id carries a turret (1: the bridges and the
    // automaton platforms).
    let carriers: Vec<Vec3> = run
        .files
        .placed
        .iter()
        .filter(|p| {
            p.id == 1
                && p.name.starts_with("Platform_")
                && guacamole::level_209::RIDE_2_LEDGES.contains(&p.name.as_str())
        })
        .map(|p| Vec3::from_array(p.position))
        .collect();
    let mut goes = Vec::new();
    for go in 1..=3 {
        let r = ride_2(&mut run, &mut stops, false, false, true, 12_000);
        let mut seen = r.turrets.clone();
        if r.lost == 1 {
            // Back at its start, the turrets that wake on the way counted.
            let lost_at = run.steps;
            loop {
                assert!(run.steps < lost_at + 900, "back at its start");
                still(&mut run, &mut stops, [false; 4]);
                note_turrets(&run, &mut seen);
                if run.at(MACHINE_2).distance(start) < 5.0 {
                    break;
                }
            }
        }
        println!(
            "go {go}: lost {} after {} ride steps, health at its lowest {}, {} turrets: {:?}",
            r.lost,
            r.steps,
            r.low,
            seen.len(),
            seen
        );
        for &(x, y, z) in &seen {
            let t = Vec3::new(x as f32, y as f32, z as f32);
            for (n, at) in &copters {
                assert!(
                    flat(t, *at) > 3.0,
                    "go {go}: a turret on {n} at {t} (its place {at})"
                );
            }
            assert!(
                carriers.iter().any(|c| flat(t, *c) < 12.0),
                "go {go}: a turret at {t} on no turret platform"
            );
        }
        goes.push(seen);
        if r.lost == 0 {
            break;
        }
    }
    println!(
        "turrets a go: {:?}",
        goes.iter().map(|g| g.len()).collect::<Vec<_>>()
    );
    assert_eq!(goes.len(), 3, "lost on every go");
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
}

/// Setup_005's eight (`Setup_005_Enemies`).
const SETUP_005_FOES: [&str; 8] = [
    "Enemy_TreeRex(1)",
    "Enemy_PandoranLobber(3)",
    "PandoranGrunt(4)",
    "PandoranGrunt(5)",
    "PandoranGrunt(6)",
    "Enemy_Chompy(9)",
    "Enemy_Chompy(10)",
    "Enemy_Chompy(11)",
];

/// From the level's real start to the second area's set-down as a kid plays
/// it (ride 2 by aimed fire and punches), `giant` swapped in there with
/// Tree Rex; then out of the set-down's terrace by its north end, past
/// Setup_005's trigger, onto the fight's floor, and Setup_005 fought by his
/// own attacks until its eight are beaten; then the timer door south off its
/// floor opened and walked past ([`door_4_south`]). Nothing put, no health
/// written. His health on arrival and at the end.
fn setup_005_won(giant: bool) -> (f32, f32) {
    let (mut run, mut stops, arrived, left) = setup_005_won_run(giant);
    door_4_south(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
    (arrived, left)
}

/// [`setup_005_won`] to the fight's end: the run, its stops, his health on
/// arrival and at the end.
fn setup_005_won_run(giant: bool) -> (Run, Vec<String>, f32, f32) {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = in_the_first_area_playing_locks_with(&mut stops, giant.then_some(TREE_REX));
    coil_and_way_west(&mut run, &mut stops);
    through_the_key_door(&mut run, &mut stops);
    won_the_first_lock(&mut run, &mut stops);
    handed_to_the_second_machine(&mut run, &mut stops);
    calibrate(&mut run, &mut stops);
    let r = ride_2(&mut run, &mut stops, true, true, false, 12_000);
    assert_eq!(r.lost, 0, "ride 2 kept");
    set_down_2(&mut run, &mut stops);
    if giant {
        run.swap_to().unwrap_or_else(|h| panic!("{h}"));
        for _ in 0..90 {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    let arrived = run.health().expect("his health");
    println!("arrived with {arrived} at step {}", run.steps);
    for n in SETUP_005_FOES {
        assert!(
            !matches!(behaviour(&run, n).as_str(), "removed" | "-"),
            "{n} standing at the set-down"
        );
    }
    let ctl = "Setup_005_Controller";
    for by in [
        Vec3::new(124.0, 34.3, -124.0),
        Vec3::new(140.0, 35.5, -113.0),
    ] {
        let f = fight_to(&mut run, &mut stops, &[], &[], by, 900, &|r: &Run| {
            flat(r.hero().pivot, by) < 1.5
        });
        assert!(f.ended, "to {by}: at {}", run.hero().pivot);
    }
    let goal = Vec3::new(150.0, 35.9, -134.0);
    let f = fight_to(
        &mut run,
        &mut stops,
        &SETUP_005_FOES,
        &[ctl],
        goal,
        8000,
        &|r: &Run| r.health().is_none() || behaviour(r, ctl) == "removed",
    );
    for (s, n, b) in f.log.iter().filter(|(_, _, b)| {
        !matches!(
            b.as_str(),
            "battle" | "throwbomb" | "attack" | "disabled" | "idle"
        )
    }) {
        println!("  {s} {n} {b}");
    }
    let left = run.health();
    println!(
        "Setup_005: over {} after {} played steps, his health {:?}",
        f.ended, f.played, left
    );
    let left = left.expect("he stands");
    for n in SETUP_005_FOES {
        assert_eq!(behaviour(&run, n), "removed", "{n} beaten");
    }
    assert_eq!(behaviour(&run, ctl), "removed", "its controller off");
    (run, stops, arrived, left)
}

/// The timer door south off Setup_005's floor (openspec AS.2022): shut till
/// its three eyes are; from the floor he shoots the west ledge's eye, the
/// north ledge's and the floor's (each from within 10 m, each leg inside the
/// door's 6 s), it sinks and he walks south past it. A full stick on eight
/// headings from there never takes him under its floor.
fn door_4_south(run: &mut Run, stops: &mut Vec<String>) {
    door_4_through(run, stops);
    for h in [0.0f32, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0] {
        run.put(SOUTH_OF_DOOR_4, h);
        for _ in 0..30 {
            still(run, stops, [false; 4]);
        }
        let (mut far, mut low) = (0f32, f32::MAX);
        for _ in 0..900 {
            run.bench.view = h;
            run.bench.hold_view = true;
            step(
                run,
                stops,
                Stick::new(0.0, 1.0),
                Stick::new(0.0, 0.0),
                [false; 4],
            );
            far = far.max(flat(run.hero().pivot, SOUTH_OF_DOOR_4));
            low = low.min(run.hero().pivot.y);
        }
        println!(
            "south of the door, heading {h}: {far:.1} m, lowest y {low:.1}, ends {}",
            run.hero().pivot
        );
        assert!(low > 30.0, "under the floor on {h}: {low}");
    }
}

/// Where [`door_4_through`] leaves him, south of the door.
const SOUTH_OF_DOOR_4: Vec3 = Vec3::new(150.5, 35.5, -158.0);

/// [`door_4_south`]'s door: its three eyes shot and him south past it.
fn door_4_through(run: &mut Run, stops: &mut Vec<String>) {
    let door = "Timer_Door_Template(4)";
    let file_y = run.placed(door).1.y;
    let south = SOUTH_OF_DOOR_4;
    // Shut, though an eye the fight's swings met has sunk it a step.
    assert!(run.at(door).y > file_y - 2.0, "shut before its eyes");
    let eyes = [
        "Timer_Eyeball_Template(12)",
        "Timer_Eyeball_Template(13)",
        "Timer_Eyeball_Template(14)",
    ];
    // An eye the fight shut opens again as its countdown runs out: a run at
    // all three starts with them open.
    for k in 0.. {
        if eyes.iter().all(|e| eye_open(run, e)) {
            break;
        }
        assert!(k < 600, "the eyes open again");
        still(run, stops, [false; 4]);
    }
    for e in eyes {
        let at = run.at(e);
        let f = fight_to(run, stops, &[], &[], at, 600, &|r: &Run| {
            flat(r.hero().pivot, at) < 10.0
        });
        assert!(f.ended, "to {e}: at {}", run.hero().pivot);
        let shut = shoot_eye(run, stops, e, 300);
        println!(
            "{e} shut in {shut:?} steps, the door at y {:.2}",
            run.at(door).y
        );
        assert!(shut.is_some(), "{e} shut");
    }
    let f = fight_to(run, stops, &[], &[], south, 1500, &|r: &Run| {
        flat(r.hero().pivot, south) < 2.0
    });
    println!(
        "past the door: {} at {}, the door at y {:.2} (its file's {file_y:.2})",
        f.ended,
        run.hero().pivot,
        run.at(door).y
    );
    assert!(f.ended, "south past the door: at {}", run.hero().pivot);
}

/// openspec AS.2021: Setup_005 won by Tree Rex, swapped in at the
/// set-down as a kid brings a Giant from ride 2: its eight, the three
/// Chompies the controller counts with them among them, each beaten, the
/// lobber walked down off its ledge on the way, the controller's set off;
/// then the timer door south off its floor opened by its three eyes and
/// walked past (AS.2022). (Eruptor arriving with 183 of 290 wins or dies by
/// how it's fought, AS.2286.)
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_setup_005_won_by_tree_rex() {
    let (arrived, left) = setup_005_won(true);
    assert!(left > 0.0 && left <= arrived, "{arrived} to {left}");
}

/// The shocks of the grunts' swings standing within `reach` of him.
fn grunt_shocks_within(run: &Run, reach: f32) -> usize {
    let t = run
        .files
        .placed
        .iter()
        .find(|p| p.name == "PandoranGrunt_AOE")
        .map(|p| p.obj);
    let me = run.hero().pivot;
    run.world
        .actors()
        .filter(|(_, a)| t.is_some() && a.template == t && !a.removed)
        .filter(|(_, a)| a.position.distance(me) <= reach)
        .count()
}

/// openspec AS.2315: a full grunt's blow is the shock its swing clones
/// (`PandoranGrunt_AOE`), its sword's own hurt skipped. From the set-down as
/// a kid arrives (Eruptor, nothing written), out past Setup_005's trigger
/// and onto the terrace's north end under the west ledge, where he stands
/// still: a grunt comes up onto the ledge over him and swings, and within
/// 1,500 steps a shock hurts him. (Unlisted, the shock ran nothing and he
/// stood unhurt for 3,000 steps with a grunt swinging 4 m above him; listed,
/// the first came 716 steps after he stood.)
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_grunts_swing_hurts_a_hero_standing_below_their_ledge() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = in_the_first_area_playing_locks_with(&mut stops, None);
    coil_and_way_west(&mut run, &mut stops);
    through_the_key_door(&mut run, &mut stops);
    won_the_first_lock(&mut run, &mut stops);
    handed_to_the_second_machine(&mut run, &mut stops);
    calibrate(&mut run, &mut stops);
    let r = ride_2(&mut run, &mut stops, true, true, false, 12_000);
    assert_eq!(r.lost, 0, "ride 2 kept");
    set_down_2(&mut run, &mut stops);
    let by = Vec3::new(124.0, 34.3, -124.0);
    let f = fight_to(&mut run, &mut stops, &[], &[], by, 900, &|r: &Run| {
        flat(r.hero().pivot, by) < 1.5
    });
    assert!(f.ended, "to the trigger: at {}", run.hero().pivot);
    let spot = Vec3::new(126.5, 34.3, -124.5);
    let f = fight_to(&mut run, &mut stops, &[], &[], spot, 900, &|r: &Run| {
        r.hero().pivot.distance(spot) < 1.0
    });
    assert!(f.ended, "under the ledge: at {}", run.hero().pivot);
    let mut was = run.health().expect("his health");
    println!(
        "standing at {} with {was} at step {}",
        run.hero().pivot,
        run.steps
    );
    let mut hurt = None;
    for k in 0..1500u32 {
        still(&mut run, &mut stops, [false; 4]);
        let now = run.health().unwrap_or(0.0);
        if now < was {
            let shocks = grunt_shocks_within(&run, 5.0);
            println!("step {k}: {was} to {now}, grunt shocks within 5 m: {shocks}");
            if shocks > 0 {
                hurt = Some(k);
                break;
            }
        }
        was = now;
    }
    println!("load at end: {}", load());
    assert!(hurt.is_some(), "no grunt's shock hurt him in 1,500 steps");
    assert!(stops.is_empty(), "{stops:?}");
}

/// A full stick held on eight headings from `from`, 900 steps each, him put
/// back there between them: never under `floor`, and never held (each heading
/// takes him `free` metres or more from `from`). The farthest each went.
fn eight_headings(
    run: &mut Run,
    stops: &mut Vec<String>,
    from: Vec3,
    floor: f32,
    free: f32,
) -> Vec<f32> {
    let mut fars = Vec::new();
    for h in [0.0f32, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0] {
        run.put(from, h);
        for _ in 0..30 {
            still(run, stops, [false; 4]);
        }
        let (mut far, mut low) = (0f32, f32::MAX);
        for _ in 0..900 {
            run.bench.view = h;
            run.bench.hold_view = true;
            step(
                run,
                stops,
                Stick::new(0.0, 1.0),
                Stick::new(0.0, 0.0),
                [false; 4],
            );
            far = far.max(flat(run.hero().pivot, from));
            low = low.min(run.hero().pivot.y);
        }
        println!(
            "from {from}, heading {h}: {far:.1} m, lowest y {low:.1}, ends {}, health {:?}",
            run.hero().pivot,
            run.health()
        );
        assert!(low > floor, "under the floor on {h}: {low}");
        assert!(far >= free, "held on {h}: {far}");
        fars.push(far);
    }
    fars
}

/// The second coil's yard, south of the timer door (openspec AS.2022).
const COIL_2: &str = "Shake_Coil_Template(2)";
/// The fence the second coil starts, across the way west's mouth.
const FENCE_2: &str = "ElectricFence(2)";
/// Where the corridor west ends, at the foot of the climb to Setup_006.
const CORRIDOR_WEST: Vec3 = Vec3::new(37.0, 35.8, -152.5);

/// openspec AS.2022, the second coil: south past Setup_005's timer door the
/// way west is the second fence, standing still across its mouth (x 142.8),
/// holding him and hurting each touch; the second coil, in the round yard
/// south, has its prompt and pad icon up and △ mashed works it; its startup
/// pans and sets the fence hopping, and he goes west past it along the
/// corridor to its west end. A full stick on eight headings from there never
/// takes him under its floor nor holds him. From the level's real start,
/// Tree Rex swapped in at the second set-down, nothing put on the way (the
/// headings put him back at their spot), no health written. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_second_coil_starts_its_fence_and_the_corridor_takes_him_west() {
    let (mut run, mut stops, _, _) = setup_005_won_run(true);
    door_4_through(&mut run, &mut stops);
    coil_2_and_the_corridor(&mut run, &mut stops, true);
    eight_headings(&mut run, &mut stops, CORRIDOR_WEST, 30.0, 3.0);
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
}

/// From south of the timer door: the still fence leaned on (with `lean`),
/// the coil worked by △, the hopping fence passed and the corridor walked to
/// its west end.
fn coil_2_and_the_corridor(run: &mut Run, stops: &mut Vec<String>, lean: bool) {
    assert_eq!(behaviour(run, FENCE_2), "waitforactivation");
    assert_eq!(behaviour(run, "SecondFenceStartup"), "wait");
    // Still, across the way west's mouth: held and hurt.
    for z in [-153.5f32, -150.5].into_iter().filter(|_| lean) {
        let hp = run.health().unwrap();
        let (least, hurts) = push_at(run, stops, Vec3::new(100.0, 39.9, z), 70);
        println!("into the still fence at z {z}: least x {least:.2}, hurts {hurts:?}");
        assert!(least > 142.8, "held east of the fence at z {z}: {least}");
        assert!(run.health().unwrap() < hp, "its touch hurt at z {z}");
        push_at(run, stops, SOUTH_OF_DOOR_4, 200);
    }
    let coil = run.at(COIL_2);
    let f = fight_to(run, stops, &[], &[], coil, 1500, &|r: &Run| {
        flat(r.hero().pivot, coil) < 5.0
    });
    assert!(f.ended, "at the coil: {}", run.hero().pivot);
    for _ in 0..60 {
        if behaviour(run, COIL_2) == "check shake" {
            break;
        }
        still(run, stops, [false; 4]);
    }
    assert_eq!(behaviour(run, COIL_2), "check shake");
    assert!(
        !guacamole::announcements::hints(&run.vm, &run.world).is_empty(),
        "the coil's prompt up"
    );
    let icons = run.world.drawn_icons();
    assert!(
        icons.iter().any(|i| i.sprite == "PS3Controller"),
        "the gesture's pad icon laid out: {icons:?}"
    );
    let c = Stick::new(0.0, 0.0);
    let from = run.steps;
    while behaviour(run, COIL_2) == "check shake" {
        assert!(run.steps < from + 600, "the coil worked by △");
        let k = run.steps - from;
        step(run, stops, c, c, [false, false, false, k % 8 < 4]);
    }
    println!("the second coil worked in {} steps", run.steps - from);
    for _ in 0..600 {
        if behaviour(run, "SecondFenceStartup") == "removed"
            && behaviour(run, FENCE_2) != "waitforactivation"
        {
            break;
        }
        still(run, stops, [false; 4]);
    }
    assert_eq!(behaviour(run, "SecondFenceStartup"), "removed");
    assert_ne!(behaviour(run, FENCE_2), "waitforactivation");
    assert!(
        run.world.drawn_icons().is_empty(),
        "the pad icon down with the gesture"
    );
    let mouth = Vec3::new(146.5, 35.5, -153.0);
    let f = fight_to(run, stops, &[], &[], mouth, 1500, &|r: &Run| {
        flat(r.hero().pivot, mouth) < 1.0
    });
    assert!(f.ended, "back at the mouth: {}", run.hero().pivot);
    let mut past = false;
    for _ in 0..4 {
        let (least, hurts) = push_at(run, stops, Vec3::new(100.0, 39.9, -153.5), 900);
        println!("west past the hopping fence: least x {least:.2}, hurts {hurts:?}");
        if run.hero().pivot.x < 101.0 {
            past = true;
            break;
        }
    }
    assert!(past, "past the second fence: {}", run.hero().pivot);
    let f = fight_to(run, stops, &[], &[], CORRIDOR_WEST, 1500, &|r: &Run| {
        flat(r.hero().pivot, CORRIDOR_WEST) < 1.5
    });
    println!(
        "the corridor's west end: {} at {}, health {:?}, step {}",
        f.ended,
        run.hero().pivot,
        run.health(),
        run.steps
    );
    assert!(f.ended, "at the corridor's west end: {}", run.hero().pivot);
}

/// Setup_006's six (`Setup_006_Enemies`).
const SETUP_006_FOES: [&str; 6] = [
    "Enemy_TreeRex(2)",
    "Enemy_TreeRex(4)",
    "Enemy_Arkeyan_Heavy(1)",
    "Enemy_PandoranLobber(4)",
    "Enemy_PandoranLobber(5)",
    "Enemy_ChompySpawner_Legs(2)",
];

/// Whether a clone of `template` stands that its script runs.
fn clone_runs(run: &Run, template: &str) -> bool {
    let Some(t) = run
        .files
        .placed
        .iter()
        .find(|p| p.name == template)
        .map(|p| p.obj)
    else {
        return false;
    };
    run.world
        .actors()
        .filter(|(_, a)| a.template == Some(t) && !a.removed)
        .any(|(h, _)| {
            run.vm
                .placement_of(h)
                .is_some_and(|i| run.vm.behaviour(i).is_some())
        })
}

/// openspec AS.2022, Setup_006: past the second coil, west along the
/// corridor and up onto the plateau its west end climbs to, as a kid comes
/// (the pizza on the corridor's south side taken first). The controller wakes
/// its six and waits at its trigger; there they fight him: the enemy Giants'
/// homing charge runs (its template on 209's encounter, steered), the
/// spawner's Chompies run (its template a walked clone). Fought by Tree Rex,
/// then by Eruptor put back on after his fall, as a kid puts his other figure
/// on. What that came to is printed, not asserted: two level-1 figures don't
/// win it (AS.2286's numbers). Nothing put, no health written. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_setup_006_wakes_at_its_trigger_and_its_six_fight() {
    let (mut run, mut stops, _, _) = setup_005_won_run(true);
    door_4_through(&mut run, &mut stops);
    coil_2_and_the_corridor(&mut run, &mut stops, false);
    let ctl = "Setup_006_Controller";
    let gate = "Spike_Gate_Metal_Template(1)";
    assert_eq!(behaviour(&run, gate), "wait to be opened");
    // The pizza on the corridor's south side, before the climb.
    let pizza = run.at("food_pizza_slice(1)");
    let was = run.health().unwrap();
    let f = fight_to(&mut run, &mut stops, &[], &[], pizza, 1500, &|r: &Run| {
        flat(r.hero().pivot, pizza) < 1.0
    });
    assert!(f.ended, "at the pizza: {}", run.hero().pivot);
    let fed = run.health().unwrap();
    println!("the pizza: {was} to {fed}");
    assert!(fed > was, "the pizza healed him");
    assert_eq!(
        behaviour(&run, ctl),
        "nature - attack",
        "waiting at its trigger"
    );
    let trigger = run.at("Setup_006_Trigger(1)");
    let ran = std::cell::Cell::new((false, false));
    let watch = |r: &Run| {
        let (h, c) = ran.get();
        ran.set((
            h || clone_runs(r, "TreeRex_special_homing_actor"),
            c || clone_runs(r, "Enemy_Chompy"),
        ));
    };
    let mut log = Vec::new();
    let mut fallen = 0;
    for _ in 0..2 {
        let f = fight_to(
            &mut run,
            &mut stops,
            &SETUP_006_FOES,
            &[ctl, gate],
            trigger,
            9000,
            &|r: &Run| {
                watch(r);
                r.health().is_none() || behaviour(r, ctl) == "removed"
            },
        );
        println!(
            "fought {} steps from {} to {:?}",
            f.played, f.health.0, f.health.1
        );
        log.extend(f.log);
        if run.health().is_some() {
            break;
        }
        fallen += 1;
        if fallen == 2 {
            break;
        }
        // His other figure put on where he fell.
        for _ in 0..120 {
            still(&mut run, &mut stops, [false; 4]);
        }
        run.swap_back().unwrap_or_else(|h| panic!("{h}"));
        for _ in 0..90 {
            still(&mut run, &mut stops, [false; 4]);
        }
        println!("Eruptor on with {:?}", run.health());
    }
    for (s, n, b) in log.iter().filter(|(_, _, b)| {
        !matches!(
            b.as_str(),
            "battle" | "attack" | "disabled" | "throwbomb" | "idle" | "?"
        )
    }) {
        println!("  {s} {n} {b}");
    }
    let beaten: Vec<&str> = SETUP_006_FOES
        .iter()
        .copied()
        .filter(|n| behaviour(&run, n) == "removed")
        .collect();
    println!(
        "Setup_006: {} figures fallen, beaten {beaten:?}, the controller {}, the gate {}",
        fallen,
        behaviour(&run, ctl),
        behaviour(&run, gate)
    );
    for n in [
        "Enemy_TreeRex(2)",
        "Enemy_TreeRex(4)",
        "Enemy_ChompySpawner_Legs(2)",
    ] {
        assert!(
            log.iter().any(|(_, m, b)| m == n && b == "battle"),
            "{n} fought him"
        );
    }
    let (homing, chompies) = ran.get();
    assert!(homing, "an enemy Giant's homing charge ran");
    assert!(chompies, "the spawner's Chompies ran");
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
}

/// The experience a figure holds at level 8 by the disc's table (openspec
/// AS.2392: what the story gives by 209 isn't counted; the as-209-west2
/// review won Setup_006 5 of 5 at level 8 and none at level 1, AS.2375).
const XP_LEVEL_8: u32 = 18_200;

/// The figure values of a level-8 figure ([`XP_LEVEL_8`]).
fn level_8() -> guacamole::figure::Values {
    guacamole::figure::Values {
        xp: XP_LEVEL_8,
        ..Default::default()
    }
}

/// The test's start for the way past Setup_006 (openspec AS.2376), with
/// [`to_setup_006s_end`]: the level's real start, playing locks, both
/// figures (Eruptor, and Tree Rex the spare) put on at level 8
/// ([`XP_LEVEL_8`]). This half: the run joined, `stream` its draws.
fn joined_at_level_8(stops: &mut Vec<String>, stream: Option<u32>) -> Run {
    println!("load at start: {}", load());
    let values = level_8();
    let locks: &'static [&'static str] = Box::leak(
        guacamole::lock_puzzle::listed(LEVEL_209)
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_209,
        Setup {
            placements: locks,
            spare: Some(TREE_REX),
            stream,
            ..setup()
        },
    );
    run.world.lock_puzzles.play();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join_with(values).unwrap_or_else(|h| panic!("{h}"));
    run
}

/// [`joined_at_level_8`]'s walk from the level's start to Setup_006's end:
/// to the second set-down as [`setup_005_won_run`], Tree Rex swapped in there;
/// Setup_005 fought, its timer door, the second coil and the corridor, the
/// pizza, and Setup_006 fought, Eruptor put back on where Tree Rex falls if he
/// does. Its six beaten, its controller off and spike gate (1) open,
/// asserted. Nothing put, no health written.
fn to_setup_006s_end(run: &mut Run, stops: &mut Vec<String>) {
    let values = level_8();
    opening(run, stops, true);
    calibrate(run, stops);
    ride(run, stops, Play::Fight);
    set_down(run, stops);
    coil_and_way_west(run, stops);
    through_the_key_door(run, stops);
    won_the_first_lock(run, stops);
    handed_to_the_second_machine(run, stops);
    calibrate(run, stops);
    let r = ride_2(run, stops, true, true, false, 12_000);
    assert_eq!(r.lost, 0, "ride 2 kept");
    set_down_2(run, stops);
    run.swap_to_with(values).unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..90 {
        still(run, stops, [false; 4]);
    }
    println!("Tree Rex on at level 8 with {:?}", run.health());
    for by in [
        Vec3::new(124.0, 34.3, -124.0),
        Vec3::new(140.0, 35.5, -113.0),
    ] {
        let f = fight_to(run, stops, &[], &[], by, 900, &|r: &Run| {
            flat(r.hero().pivot, by) < 1.5
        });
        assert!(f.ended, "to {by}: at {}", run.hero().pivot);
    }
    let ctl5 = "Setup_005_Controller";
    fight_to(
        run,
        stops,
        &SETUP_005_FOES,
        &[ctl5],
        Vec3::new(150.0, 35.9, -134.0),
        9000,
        &|r: &Run| r.health().is_none() || behaviour(r, ctl5) == "removed",
    );
    assert_eq!(behaviour(run, ctl5), "removed", "Setup_005 won");
    door_4_through(run, stops);
    coil_2_and_the_corridor(run, stops, false);
    let pizza = run.at("food_pizza_slice(1)");
    let f = fight_to(run, stops, &[], &[], pizza, 1500, &|r: &Run| {
        flat(r.hero().pivot, pizza) < 1.0
    });
    assert!(f.ended, "at the pizza: {}", run.hero().pivot);
    let ctl = "Setup_006_Controller";
    let gate = "Spike_Gate_Metal_Template(1)";
    let trigger = run.at("Setup_006_Trigger(1)");
    for leg in 0..2 {
        let f = fight_to(
            run,
            stops,
            &SETUP_006_FOES,
            &[ctl, gate],
            trigger,
            9000,
            &|r: &Run| r.health().is_none() || behaviour(r, ctl) == "removed",
        );
        println!(
            "Setup_006: {} steps from {} to {:?}",
            f.played,
            f.health.0,
            run.health()
        );
        if run.health().is_some() || leg == 1 {
            break;
        }
        for _ in 0..120 {
            still(run, stops, [false; 4]);
        }
        run.swap_back_with(values).unwrap_or_else(|h| panic!("{h}"));
        for _ in 0..90 {
            still(run, stops, [false; 4]);
        }
        println!("Eruptor on at level 8 with {:?}", run.health());
    }
    assert_eq!(behaviour(run, ctl), "removed", "Setup_006 won");
    assert_eq!(behaviour(run, gate), "lower spikes", "spike gate (1) open");
    println!(
        "Setup_006's end at step {}, {} with {:?}",
        run.steps,
        run.hero().pivot,
        run.health()
    );
}

/// A puzzle lock talked to by △ from where he stands (the stick pushed at
/// it 8 steps, △ and the bottom face in turn every 20 steps till its board
/// is up), then its board won by its fewest turns posted as a pad posts
/// them, as [`won_the_first_lock`] plays the first. Whether the board came
/// up and the turns it took.
fn the_board_won(run: &mut Run, stops: &mut Vec<String>, lock_name: &str) -> Option<usize> {
    the_board_won_named(
        run,
        stops,
        lock_name,
        &std::cell::RefCell::new(String::new()),
    )
}

/// [`the_board_won`], the board's name as the lock passed it into `name`.
fn the_board_won_named(
    run: &mut Run,
    stops: &mut Vec<String>,
    lock_name: &str,
    name: &std::cell::RefCell<String>,
) -> Option<usize> {
    let lock_at = run.at(lock_name);
    let lock = run.placed(lock_name).0;
    let mut up = false;
    for k in 0..900u32 {
        run.bench.view = heading_to(run.hero().pivot, lock_at);
        run.bench.hold_view = true;
        let press = match k % 40 {
            0 => [false, false, false, true],
            20 => [true, false, false, false],
            _ => [false; 4],
        };
        let push = if k < 8 { 1.0 } else { 0.0 };
        step(
            run,
            stops,
            Stick::new(0.0, push),
            Stick::new(0.0, 0.0),
            press,
        );
        if run
            .world
            .lock_puzzles
            .live
            .as_ref()
            .is_some_and(|l| l.puzzle.is_some() && l.lock == Some(lock))
        {
            up = true;
            break;
        }
    }
    if !up {
        return None;
    }
    let way = {
        let live = run.world.lock_puzzles.live.as_ref().unwrap();
        println!("{lock_name}'s board: {:?}", live.name);
        *name.borrow_mut() = live.name.clone().unwrap_or_default();
        live.puzzle
            .as_ref()
            .unwrap()
            .solve()
            .expect("the board wins")
    };
    println!("the board's turns: {way:?}");
    for t in &way {
        let x = if *t == guacamole::lock_rules::Turn::Right {
            1.0
        } else {
            -1.0
        };
        for _ in 0..8 {
            step(
                run,
                stops,
                Stick::new(x, 0.0),
                Stick::new(0.0, 0.0),
                [false; 4],
            );
        }
        for _ in 0..8 {
            still(run, stops, [false; 4]);
        }
    }
    Some(way.len())
}

/// Beside `lock_name`, standing on ground he was put on within 4 m of it
/// across and up or down
/// and turned to it: attack mashed (pressed 4 steps in 8) for 600 steps
/// with no bomb shaken off, then the talk button pressed every 20 steps.
/// The steps a board stood up while he mashed, and the step of the talk's
/// board (None when no board came up in 300 steps of talk).
fn mashed_beside_then_talked(
    run: &mut Run,
    stops: &mut Vec<String>,
    lock_name: &str,
) -> (u32, Option<u32>) {
    let at = run.at(lock_name);
    let lock = run.placed(lock_name).0;
    let mut stood = None;
    for (dx, dz) in [(3.0, 0.0), (-3.0, 0.0), (0.0, 3.0), (0.0, -3.0)] {
        run.put(at + Vec3::new(dx, 0.5, dz), 0.0);
        for _ in 0..30 {
            still(run, stops, [false; 4]);
        }
        let me = run.hero().pivot;
        println!("{lock_name}: put {dx} {dz} off, stands at {me}");
        if flat(me, at) < 4.0 && (me.y - at.y).abs() < 4.0 && !run.hero().hung {
            stood = Some(me);
            break;
        }
    }
    let me = stood.unwrap_or_else(|| panic!("no ground beside {lock_name} at {at}"));
    let full = run.health().unwrap_or(0.0);
    println!(
        "{lock_name}: he stands {:.2} m off at {me}, the lock {}",
        flat(me, at),
        behaviour(run, lock_name)
    );
    let up = |run: &Run| {
        run.world
            .lock_puzzles
            .live
            .as_ref()
            .is_some_and(|l| l.lock == Some(lock))
    };
    let mut mashed_up = 0;
    LET_BOMBS_BLOW.set(true);
    for k in 0..600u32 {
        run.bench.view = heading_to(run.hero().pivot, at);
        run.bench.hold_view = true;
        if k % 60 == 0 && run.health().is_some_and(|h| h < full) {
            common::drive::set_health(run, full);
        }
        step(
            run,
            stops,
            Stick::new(0.0, 0.0),
            Stick::new(0.0, 0.0),
            [k % 8 < 4, false, false, false],
        );
        mashed_up += u32::from(up(run));
    }
    let mut talked = None;
    for k in 0..300u32 {
        run.bench.view = heading_to(run.hero().pivot, at);
        run.bench.hold_view = true;
        step(
            run,
            stops,
            Stick::new(0.0, 0.0),
            Stick::new(0.0, 0.0),
            [false, false, false, k % 20 == 0],
        );
        if up(run) {
            talked = Some(k);
            break;
        }
    }
    LET_BOMBS_BLOW.set(false);
    if talked.is_some() {
        for _ in 0..600u32 {
            if run.world.lock_puzzles.live.is_none() {
                break;
            }
            run.world
                .lock_puzzles
                .press(guacamole::lock_puzzle::Press::Back);
            still(run, stops, [false; 4]);
        }
        assert!(
            run.world.lock_puzzles.live.is_none(),
            "{lock_name}'s board quit"
        );
        for _ in 0..120 {
            still(run, stops, [false; 4]);
        }
    }
    println!(
        "{lock_name}: a board up {mashed_up} of 600 mashed steps, the talk's board at {talked:?}"
    );
    (mashed_up, talked)
}

/// openspec AS.2880: a board opens by the talk button alone. Beside each of
/// the four locks 209 places (`Lock_Template_2`, `_4`, `_6` and `_7`), put
/// on ground within 4 m and turned to it, attack mashed 600 steps opens no
/// board; the talk button then opens its board, quit by back.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_locks_open_their_boards_by_the_talk_button_and_never_by_attack() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = in_the_first_area_playing_locks(&mut stops);
    for lock in [
        LOCK_1,
        "Lock_Template_4",
        "Lock_Template_6",
        "Lock_Template_7",
    ] {
        let (mashed, talked) = mashed_beside_then_talked(&mut run, &mut stops, lock);
        assert_eq!(mashed, 0, "{lock}: no board while attack is mashed");
        assert!(talked.is_some(), "{lock}: the talk button opens its board");
    }
    println!("load at end: {}", load());
}

/// The vault list's start (openspec AS.2661), the test's and said where it's
/// used: both figures at level 8 on the level's real start, playing locks, the
/// opening skipped, the first machine taken off as its path's end takes it,
/// and the hero put at `_Init_Temp(3)`, where the third machine sets him
/// down. The run's draws are `stream`'s.
fn at_the_vaults_set_down(stops: &mut Vec<String>, stream: u32) -> Run {
    let mut run = joined_at_level_8(stops, Some(stream));
    opening(&mut run, stops, true);
    let first = run.placed(MACHINE).0;
    assert!(run.vm.remove(first), "the first machine off");
    for _ in 0..120 {
        still(&mut run, stops, [false; 4]);
    }
    assert!(!run.hero().hung, "let go by the first machine");
    let (_, set_down) = run.placed("_Init_Temp(3)");
    run.put(set_down, 0.0);
    run
}

/// openspec AS.2480: every jump pad 209 places awake, found by its script
/// and not its name (`PvP_JumpPad_NORMAL(1)`, `(2)`, `(3)` and `(5)` stood
/// inert before, named by no list; `(4)`, woken by its activator past
/// Setup_003, has no range of its own and is the key ledge's test's), met
/// from the first area's set-down: walked over along its own facing, it
/// throws him up and lands him on ground he walks on from. Where each sends
/// him printed.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_every_jump_pad_throws() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = in_the_first_area(None, &mut stops);
    let pads = pads::placed_running(&run, "/PR_PvP_jumpPad.ai");
    println!("{} pads standing awake: {pads:?}", pads.len());
    for n in [1, 2, 3, 5] {
        let name = format!("PvP_JumpPad_NORMAL({n})");
        assert!(pads.contains(&name), "{name} in {pads:?}");
    }
    let full = run.health().unwrap() as i32;
    let met = pads::throw_each(&mut run, &mut stops, &pads, full);
    assert_eq!(met.len(), pads.len());
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.2390: Setup_001's lobber's bombs that meet him stick
/// (`PandoranLobber_BombSticky`, listed on 209 as on 203). From the first
/// area's set-down, its five Chompies fought down first (any bomb on him
/// shaken off meanwhile); then standing still in the lobber's sight with his
/// health set full, a bomb that sticks is let blow, and it hurts him; then
/// the next is shaken off by the top face mashed, as a kid answers its
/// prompt, and goes without hurting him. Unlisted, a bomb that met him stood
/// on him inert and none hurt him.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_lobbers_sticky_bomb_blows_on_a_still_hero_and_shakes_off() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = in_the_first_area(None, &mut stops);
    let chompies = &SETUP_001_FOES[1..];
    let lobber = SETUP_001_FOES[0];
    let at = Vec3::new(134.0, 19.8, 705.0);
    let f = fight_to(
        &mut run,
        &mut stops,
        chompies,
        &[lobber],
        at,
        6000,
        &|r: &Run| chompies.iter().all(|n| behaviour(r, n) == "removed"),
    );
    assert!(f.ended, "the Chompies beaten: {:?}", run.health());
    let full = 290;
    let blow = |run: &mut Run, stops: &mut Vec<String>, shake: bool| {
        LET_BOMBS_BLOW.set(!shake);
        if let Some(m) = run.minion {
            guacamole::scripts::set_health(&mut run.vm, m, full);
        }
        let mut was_stuck = false;
        let mut out = None;
        let (mut stuck_steps, mut prompted) = (0u32, 0u32);
        for _ in 0..4000u32 {
            let before = run.health();
            // Turned to the lobber, standing: its throws come in.
            run.bench.view = heading_to(run.hero().pivot, run.at(lobber));
            run.bench.hold_view = true;
            still(run, stops, [false; 4]);
            let now = sticky_on_him(run);
            if now {
                stuck_steps += 1;
                // Its prompt on the TV while it's on him (the gesture
                // manager's, AU.39's reader).
                if !guacamole::announcements::gesture_prompts(&run.vm, &run.world).is_empty() {
                    prompted += 1;
                }
            }
            if was_stuck && !now {
                println!("on him {stuck_steps} steps, its prompt up {prompted} of them");
                assert!(prompted > 0, "no prompt while the bomb was on him");
                out = Some((before, run.health()));
                break;
            }
            was_stuck = now;
        }
        LET_BOMBS_BLOW.set(false);
        out
    };
    // Let blow, until one hurts (his armour can turn a blast, AS.992).
    let mut blasts = Vec::new();
    for _ in 0..3 {
        let b = blow(&mut run, &mut stops, false);
        println!("let blow: {b:?} at step {}", run.steps);
        let Some((Some(before), after)) = b else {
            panic!("a bomb stuck on him and went: {b:?}")
        };
        blasts.push((before, after));
        if after.is_none_or(|a| a < before) {
            break;
        }
    }
    assert!(
        blasts.iter().any(|(b, a)| a.is_none_or(|a| a < *b)),
        "a stuck bomb let blow hurt him: {blasts:?}"
    );
    let b = blow(&mut run, &mut stops, true);
    println!("shaken off: {b:?} at step {}", run.steps);
    let Some((Some(before), Some(after))) = b else {
        panic!("a bomb stuck on him and went: {b:?}")
    };
    assert_eq!(before, after, "the shaken-off bomb didn't hurt him");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// A host profile's id for the save system's session (openspec AS.1805).
const HOST: &str = "01LEVEL209HOST";
const HUB_1: &str = "level_hub_2_stage_1";
/// Flynn at the helm and Cali on the main deck of the hub's first stage, where
/// a player talks to each (`giants_hub`'s).
const BY_FLYNN: [f32; 3] = [0.10, -4.64, 47.5];
const BY_CALI: [f32; 3] = [-10.30, -12.61, 16.91];
/// The adventure after 209 in the disc's order, by its archive.
const NEXT_LEVEL: &str = "level_210_thevillage";

/// One step with the stick let go and `actions`, then the save system's
/// requests answered as the TV's system answers them for `level`, each write
/// handed back done at once and kept.
fn saved(
    run: &mut Run,
    session: &mut guacamole::story_save::Session,
    level: &str,
    stops: &mut Vec<String>,
    rows: &mut Vec<guac_server::saves::SaveValues>,
    actions: [bool; 4],
) {
    still(run, stops, actions);
    serve(run, session, level, rows);
}

/// The save system's requests answered for `level`, a write kept.
fn serve(
    run: &mut Run,
    session: &mut guacamole::story_save::Session,
    level: &str,
    rows: &mut Vec<guac_server::saves::SaveValues>,
) {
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

/// A stored save past level 208: the first five adventures of the save's list
/// (213, 214, 201, 205, 208) done, off a fresh run's own definitions; and the
/// first six's names, 209's the sixth.
fn save_past_208() -> (String, guac_server::saves::SaveValues, Vec<String>) {
    use guacamole::story_save::{File, Layout};
    let (mut run, _) = run_on_level(Mode::Play, LEVEL_209, setup());
    for _ in 0..2 {
        run.step_play().unwrap();
    }
    let layout = Layout::read(&run.vm).expect("the save's layout");
    let slot = guacamole::story_save::words_of(&run.vm, File::Slot).unwrap();
    let header = guacamole::story_save::words_of(&run.vm, File::Header).unwrap();
    let mut params = layout.decode(File::Slot, &slot);
    params.extend(layout.decode(File::Header, &header));
    for flag in params.get_mut("level flags").unwrap().iter_mut().take(5) {
        *flag |= 1;
    }
    let six = layout.adventures[..6].to_vec();
    assert!(six[4].starts_with("Level_208"), "{six:?}");
    assert!(six[5].starts_with("Level_209"), "{six:?}");
    (
        layout.id(),
        guac_server::saves::SaveValues {
            params,
            adventures: layout.adventures.clone(),
        },
        six,
    )
}

/// The hero set down at `at`, then the talk button pressed every 20 steps
/// until a cutscene starts, and the steps run until it ends or the run changes
/// level, each question answered `yes` as the TV's modal answers it, 90 steps
/// on (205's `hub_talk`): the questions asked.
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
                Value::Object(o) => run.vm.program().name_of(o).map(str::to_owned),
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

/// openspec AS.1805: level 209's end, from the vault's set-down to the hub, on
/// a stored save past 208. The test's start is the vault list's
/// ([`at_the_vaults_set_down`]'s put), its first two steps' save asks
/// answered off the stored save. Then the vault's way as
/// `drive_lists::the_vault` plays it (the ship part's pickup, off the way by
/// the vault's teleporters, left: AS.2795); no save written on the way (so a quit anywhere on it
/// leaves the stored save as it was: the title's load goes to the hub, 209
/// still Flynn's to offer); the outro and its death scene; the completion
/// screen, 209's story goal newly done; its continue; the change to the hub's
/// first stage, 209 just done. At the hub on the carried words: six
/// adventures done, the start's save holding the
/// six done, 209's part not on the ship, and Flynn's question the one for the
/// level after 209, his yes entering it (openspec AS.2854). In 210 on the
/// words the hub carried: its opening played to its end, him handed over by
/// the level's start on his feet with the HUD up. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_end_saves_it_done_and_flynn_offers_the_next_level() {
    use guac_drive::{Health, Outcome, Policy};
    use guacamole::level_end::{COMPLETION, Status, seq};
    use guacamole::scripts::MovieEnd;
    use guacamole::ship_parts::{self, Equipped};
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let (layout, past_208, six) = save_past_208();
    let mut session = guacamole::story_save::Session::new(Some(HOST.into()));
    session.stored = Some((layout, past_208));
    let mut rows = Vec::new();
    let mut stops = Vec::new();
    // The vault list's start, the save read in its first two steps.
    let locks: &'static [&'static str] = Box::leak(
        guacamole::lock_puzzle::listed(LEVEL_209)
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_209,
        Setup {
            placements: locks,
            spare: Some(TREE_REX),
            stream: Some(5489),
            ..setup()
        },
    );
    run.world.lock_puzzles.play();
    run.world.plays_movies = true;
    run.world.sequence.shows_completion = true;
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        serve(&mut run, &mut session, LEVEL_209, &mut rows);
    }
    assert_eq!(session.report.start.as_deref(), Some("stored"));
    run.join_with(level_8()).unwrap_or_else(|h| panic!("{h}"));
    let at_start = rows.len();
    println!("saves written at the start: {at_start}");
    opening(&mut run, &mut stops, true);
    let first = run.placed(MACHINE).0;
    assert!(run.vm.remove(first), "the first machine off");
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let (_, set_down) = run.placed("_Init_Temp(3)");
    run.put(set_down, 0.0);
    // The vault's way, the ship part's pickup first.
    let legs = drive_lists::the_vault();
    let named = common::drive::Named {
        list: "209's vault, saved",
        suite: "giants_level_209",
        test: "level_209s_end_saves_it_done_and_flynn_offers_the_next_level",
        seed: 5489,
    };
    let mut vault = drive_lists::Vault::default();
    let report = common::drive::play_with(
        &mut run,
        &mut stops,
        &named,
        &legs,
        Policy {
            health: Health::AsIs,
            foes: vec!["Setup_008_Enemies".to_owned()],
            ..Policy::default()
        },
        &mut |piece, run, stops| {
            drive_lists::vault_piece(piece, run, stops, &mut vault).unwrap_or(Outcome::Unmet {
                cond: format!("no piece {piece}"),
            })
        },
        &mut |run, _| drive_lists::back_out_of_boards(run),
    );
    common::drive::assert_passed(&report, &named, &run);
    // 209's part, adventure part id 10, untaken: its pickup is down by the
    // vault's teleporters, off the story's way (openspec AS.2795).
    let part = ship_parts::report(&run.vm, &run.world);
    println!("the part: {:?}", part.stand_in);
    assert!(
        part.stand_in
            .iter()
            .all(|(id, e)| *id != 10 || *e != Equipped::Collected),
        "{:?}",
        part.stand_in
    );
    assert_eq!(rows.len(), at_start, "a save written on the way");
    // The outro to the completion screen, a movie its scenes queue taken up by
    // the TV's player and skipped after half a second.
    let mut scenes: Vec<(u32, String)> = Vec::new();
    let mut movies: Vec<String> = Vec::new();
    let from = run.steps;
    while run.world.sequence.completion.is_none() {
        if let Some(m) = run
            .world
            .level_end_movie()
            .filter(|m| m.state == guacamole::scripts::MovieState::Queued)
        {
            movies.push(m.name.clone());
            run.world.movie_playing();
            for _ in 0..30 {
                saved(
                    &mut run,
                    &mut session,
                    LEVEL_209,
                    &mut stops,
                    &mut rows,
                    [false; 4],
                );
            }
            run.world.movie_over(MovieEnd::Skipped);
        }
        assert!(
            run.steps < from + 12_000,
            "no completion screen by {}: {scenes:?}",
            run.steps
        );
        saved(
            &mut run,
            &mut session,
            LEVEL_209,
            &mut stops,
            &mut rows,
            [false; 4],
        );
        if let Some(cs) = cutscene_name(&run)
            && scenes.last().is_none_or(|(_, n)| *n != cs)
        {
            scenes.push((run.steps, cs));
        }
    }
    println!(
        "scenes {scenes:?}; movies {movies:?}; the completion screen at {}",
        run.steps
    );
    assert_eq!(movies.len(), 1, "the outro's movie scene: {movies:?}");
    let names: Vec<&str> = scenes.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(names, ["209 Outro IGC", "209 Outro IGC_DeathScene"]);
    assert_eq!(seq(&run.vm), Some(COMPLETION));
    let c = run.world.sequence.completion.clone().unwrap();
    let r = c.results.clone().expect("the objectives screen's results");
    println!("{r:#?}");
    // Three story goals, by the level's order: the two dams' (open: the put
    // skipped both areas) and the vault's, newly done.
    assert_eq!(
        r.objectives
            .iter()
            .filter(|o| o.category == 0)
            .map(|o| o.status)
            .collect::<Vec<_>>(),
        [Status::Open, Status::Open, Status::NewlyDone],
        "the story goals"
    );
    run.world
        .sequence
        .completion
        .as_mut()
        .unwrap()
        .continue_asked = true;
    let continued_at = run.steps;
    while run.world.level_change().is_none() {
        assert!(
            run.steps < continued_at + 600,
            "no level change by {}",
            run.steps
        );
        if run
            .world
            .level_end_movie()
            .is_some_and(|m| m.state == guacamole::scripts::MovieState::Queued)
        {
            println!("the level end's movie {:?}", run.world.level_end_movie());
            run.world.movie_playing();
            for _ in 0..30 {
                saved(
                    &mut run,
                    &mut session,
                    LEVEL_209,
                    &mut stops,
                    &mut rows,
                    [false; 4],
                );
            }
            run.world.movie_over(MovieEnd::Skipped);
        }
        saved(
            &mut run,
            &mut session,
            LEVEL_209,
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
        Some(&[5][..]),
        "209 just done"
    );
    assert!(stops.is_empty(), "{stops:#?}");
    let steps_209 = run.steps;
    drop(run);

    // The hub on the words carried.
    let (mut hub, _) = run_on_level(
        Mode::Play,
        HUB_1,
        Setup {
            streams: true,
            ..setup()
        },
    );
    let definition = guacamole::story_save::definition(&hub.vm, &hub.world).expect("a definition");
    hub.vm.native_first(definition);
    let id = hub.world.run();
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
    assert_eq!(global(&hub, "Levels_Completed"), Some(Value::Int(6)));
    let (mut hub_stops, mut start_rows) = (Vec::new(), Vec::new());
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
    while hub
        .vm
        .placement_of(utilities)
        .and_then(|p| hub.vm.behaviour(p))
        != Some("main")
    {
        assert!(hub.steps < 600, "the parts never hung");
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
    assert!(!ship.equipped.contains(&10), "{ship:?}");
    let saved_row = start_rows.last().expect("the hub's start saved");
    for done in &six {
        assert!(
            guacamole::story_save::done(saved_row, done),
            "{done} done in the save"
        );
    }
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
    let flynn = hub_talk(&mut hub, &mut hub_stops, Vec3::from_array(BY_FLYNN), true);
    let change = hub.world.level_change().cloned();
    let refused = hub.world.refused_level().map(|(l, k)| (l.to_owned(), k));
    println!("Cali: {cali:?}; Flynn: {flynn:?}; the level change {change:?}; refused {refused:?}");
    // Flynn's question is the one for the level after 209, and his yes enters
    // it: 210 is on `played_levels::PLAYED` (openspec AS.2854), so no refusal
    // and no notice.
    assert_eq!(flynn, [Some("210_Flynn_YES/NO_string".to_owned())]);
    assert_eq!(refused, None);
    assert_eq!(
        change
            .expect("Flynn's level change")
            .name
            .to_ascii_lowercase(),
        NEXT_LEVEL
    );
    assert!(hub_stops.is_empty(), "{hub_stops:#?}");
    let hub_steps = hub.steps;
    drop(hub);

    // 210 on the words the hub carried: its opening plays to its end and
    // hands him over by the level's start on his feet, the HUD up.
    let (mut v, _) = run_on_level(Mode::Play, NEXT_LEVEL, setup());
    let (mut v_stops, mut v_rows) = (Vec::new(), Vec::new());
    for _ in 0..2 {
        saved(
            &mut v,
            &mut session,
            NEXT_LEVEL,
            &mut v_stops,
            &mut v_rows,
            [false; 4],
        );
    }
    v.join().unwrap_or_else(|h| panic!("{h}"));
    let opening = v.placement("210_Intro_IGC");
    let mut held = 0u32;
    loop {
        saved(
            &mut v,
            &mut session,
            NEXT_LEVEL,
            &mut v_stops,
            &mut v_rows,
            [false; 4],
        );
        held += u32::from(v.hero().hung);
        if v.steps > 200
            && v.vm.removed(opening)
            && cutscene_name(&v).is_none()
            && !guacamole::anchors::scene_holds(&v.vm)
        {
            break;
        }
        assert!(v.steps < 6000, "210's opening never handed over");
    }
    for _ in 0..120 {
        saved(
            &mut v,
            &mut session,
            NEXT_LEVEL,
            &mut v_stops,
            &mut v_rows,
            [false; 4],
        );
    }
    let at = v.hero().pivot;
    println!(
        "210's opening over at {} (held {held}), him at {at}, saves {}",
        v.steps,
        v_rows.len()
    );
    assert!(v.steps > 1500, "played, not skipped: {}", v.steps);
    assert!(held > 500, "held in its scenes: {held}");
    assert!(
        at.distance(Vec3::new(63.732, -12.731, -108.652)) < 6.0,
        "by 210's start: {at}"
    );
    assert!(v.hero().footing.supported, "on his feet");
    assert!(!guacamole::scripts::player_hud_hidden(&v.vm), "the HUD up");
    assert!(v_stops.is_empty(), "{v_stops:#?}");
    println!(
        "209 {steps_209} steps, the hub {hub_steps} steps, 210 {} steps; {:.1} s; load at end: {}",
        v.steps,
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// openspec AS.2795: 209's ship part's pit, by the vault's teleporters, from
/// the vault list's start ([`at_the_vaults_set_down`]'s put). The pot over
/// the first start (`pottery_3(7)_Teleporter`) broken by his swings from
/// where the bench's way to it ends; `Teleporterchecker_209` then wakes
/// `TeleporterStart(1)`, which, walked onto, carries him down to
/// `TeleporterEnd(1)` in the pit by the part. Back up: PUT on
/// `TeleporterStart(2)` (the bench's way to it climbs the pit's side
/// instead), it carries him to `TeleporterEnd(2)` by the third coil. Off the
/// listing the start's `TeleporterHelper` never ran and neither start
/// carried him. The part's pickup waits for a story save the bench doesn't
/// start (`treasure::waits_for_the_save`, as 208's paint): taking it is the
/// TV's. A stall (no carry in 900 steps) ends it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_ship_part_teleporters_carry_him_down_and_back_up() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = at_the_vaults_set_down(&mut stops, 5489);
    for _ in 0..3000 {
        if behaviour(&run, "AreaSetup_3_Vault") == "wait" {
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    assert_eq!(
        behaviour(&run, "AreaSetup_3_Vault"),
        "wait",
        "the arrival over"
    );
    let pot = run.placed("pottery_3(7)_Teleporter").0;
    let pot_at = run.at("pottery_3(7)_Teleporter");
    let gone = |run: &Run| run.world.actor(pot).is_none_or(|a| a.removed);
    // The bench's way to the pot, then his swings at it.
    let path = way_to(&run, run.hero().pivot, pot_at);
    for p in path {
        for _ in 0..120 {
            let me = run.hero().pivot;
            if flat(me, p) < 1.0 {
                break;
            }
            run.bench.view = heading_to(me, p);
            run.bench.hold_view = true;
            step(
                &mut run,
                &mut stops,
                Stick::new(0.0, 1.0),
                Stick::new(0.0, 0.0),
                [false; 4],
            );
        }
    }
    println!(
        "by the pot at {} ({:.2} m)",
        run.hero().pivot,
        flat(run.hero().pivot, pot_at)
    );
    for k in 0..600u32 {
        if gone(&run) {
            break;
        }
        run.bench.view = heading_to(run.hero().pivot, pot_at);
        run.bench.hold_view = true;
        step(
            &mut run,
            &mut stops,
            Stick::new(0.0, if k % 60 < 6 { 0.6 } else { 0.0 }),
            Stick::new(0.0, 0.0),
            [k % 8 < 4, false, false, false],
        );
    }
    run.bench.hold_view = false;
    assert!(gone(&run), "the pot broken");
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert_eq!(
        behaviour(&run, "TeleporterStart(1)"),
        "teleport start - ready and waiting",
        "the first start woken"
    );
    // Onto the first start: carried down to the pit.
    let (start_1, end_1) = (run.at("TeleporterStart(1)"), run.at("TeleporterEnd(1)"));
    let mut down = None;
    for k in 0..900u32 {
        let me = run.hero().pivot;
        if flat(me, end_1) < 3.0 {
            down = Some(k);
            break;
        }
        let stick = if flat(me, start_1) > 0.4 { 1.0 } else { 0.0 };
        run.bench.view = heading_to(me, start_1);
        run.bench.hold_view = true;
        step(
            &mut run,
            &mut stops,
            Stick::new(0.0, stick),
            Stick::new(0.0, 0.0),
            [false; 4],
        );
    }
    run.bench.hold_view = false;
    println!("down in {down:?} steps, at {}", run.hero().pivot);
    assert!(
        down.is_some(),
        "carried down to the pit: {}",
        run.hero().pivot
    );
    let part = run.at("Legendary_Treasure_Skull_Paint(1)");
    assert!(flat(run.hero().pivot, part) < 12.0, "by the part");
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    // Back up: put on the second start.
    let (start_2, end_2) = (run.at("TeleporterStart(2)"), run.at("TeleporterEnd(2)"));
    run.put(start_2, 0.0);
    let mut up = None;
    for k in 0..900u32 {
        still(&mut run, &mut stops, [false; 4]);
        let me = run.hero().pivot;
        if flat(me, end_2) < 3.0 && (me.y - end_2.y).abs() < 3.0 {
            up = Some(k);
            break;
        }
    }
    println!("up in {up:?} steps, at {}", run.hero().pivot);
    assert!(up.is_some(), "carried back up: {}", run.hero().pivot);
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(run.hero().footing.supported, "on his feet");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}
