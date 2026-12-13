//! No one-way trips (openspec AS.3038): every running teleporter and jump
//! pad on each landed level, ridden or read to where it sets a hero down,
//! and from that landing a walk back to the level's own ground. A landing
//! has a way back when the walkable ground flooded from it comes back to
//! where he left, opens out into the level (4,000 cells), or holds another
//! running teleporter start or jump pad to leave by; where the flood
//! closes, a full stick on eight headings from the landing has the last
//! word, passing if one walks him onto ground the launch point's flood
//! reaches. Found at chotchki's
//! 2026-12-13 playtest: 208's ship part's ledge, where an end is only a
//! place to land and the way down was a brick wall that couldn't be beaten
//! off the listing (AS.3035).
//!
//! What the flood treats as passable: a brick wall whose script runs and
//! the bricks it lays (`scripts::WALL_SCRIPTS`), since a kid beats them;
//! every other solid as the world holds it with him stood at the landing
//! (a placement's solid stands once he's in its range).

mod common;

use std::collections::{HashMap, HashSet, VecDeque};

use guac_motion::seam::{BodyId, PhysicsSeam, Pose, Quat, Shape, Vec3};
use guac_motion::stick::Stick;
use guac_motion::{edge, ground};
use guac_script::Mode;
use guacamole::script_engine::{Engine, Pad};

use common::*;

const TELEPORTER: &str = "/Teleporter.ai";
const JUMP_PAD: &str = "/PR_PvP_jumpPad.ai";
const WALL: &str = "/Brick_Wall_Spawner.ai";
const BRICK: &str = "C:/tfb/Content/Levels/Includes/GameElement_BrickWall/Scripts/brick.ai";
/// Levels whose join leaves him held, with why: their pads can't be
/// ridden from the join, so each reads `Held` and doesn't fail; the test
/// asserts he IS held there, so the excuse can't outlive its cause.
const HELD_AT_JOIN: [(&str, &str); 1] = [(
    "level_209_giantrobot",
    "hung in the war machine from the join (the opening's ride, AS.3043)",
)];
/// A flood this big has opened out into the level.
const OPEN: usize = 4000;
/// Within this of where he left (across the ground, and up or down), the
/// flood has walked him back.
const BACK: f32 = 3.0;
/// A small hero's body as the flood stands it in a cell, from knee height
/// up (0.45-1.45 m), so a slope or a step under him doesn't count, a wall
/// does.
const BODY: Shape = Shape::Capsule {
    radius: 0.25,
    half_segment: 0.25,
};
const FOOT_GAP: f32 = 0.45;

/// Whether a small hero stands at `at` clear of every solid (the bodies in
/// `through` aside): the rays alone miss a convex solid they start inside,
/// as the ground finder's do, so a cell inside a wall's box would count.
fn room(world: &dyn PhysicsSeam, at: Vec3, through: &[BodyId]) -> bool {
    let centre = at + Vec3::Y * (FOOT_GAP + 0.25 + 0.25);
    world
        .contacts(&BODY, Pose::new(centre, Quat::IDENTITY), 0.0, through)
        .is_empty()
}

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

fn step(run: &mut Run, stops: &mut Vec<String>, stick: Stick) {
    run.bench.pads[0] = Pad {
        stick,
        actions: [false; 4],
        connected: true,
    };
    stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
}

fn flat(a: Vec3, b: Vec3) -> f32 {
    Vec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

/// The level joined, its opening scene or landing pod let go of him.
fn joined(level: &str, stops: &mut Vec<String>) -> Run {
    let (mut run, _) = run_on_level(Mode::Play, level, setup());
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    if level == "level_214_tutotial_2" {
        stops.extend(skip_214s_intro(&mut run).iter().map(ToString::to_string));
    }
    for k in 0..9000 {
        if k > 200 && free(&run) {
            break;
        }
        step(&mut run, stops, Stick::new(0.0, 0.0));
    }
    run
}

/// He's his own: no scene holds him, he isn't hung, the cutscene state is
/// 0 and he stands on something.
fn free(run: &Run) -> bool {
    let state = run
        .vm
        .program()
        .global_named("Cutscene State")
        .and_then(|c| run.vm.global_peek(c))
        .and_then(|v| run.vm.value(v).as_i32());
    !guacamole::anchors::scene_holds(&run.vm)
        && !run.hero().hung
        && state.unwrap_or(0) == 0
        && run.hero().footing.supported
}

/// One pad's trip: where it was, where it set him down, how that landing
/// leaves, or why it wasn't ridden.
#[derive(Debug)]
struct Trip {
    pad: String,
    from: Vec3,
    landed: Option<Vec3>,
    way: Way,
}

#[derive(Debug, PartialEq)]
enum Way {
    /// The flood walked back to where he left.
    Back,
    /// The flood opened out into the level.
    Open(usize),
    /// Another running start or pad to leave by.
    Exit(String),
    /// The flood closed, but the stick on this heading walked him from the
    /// landing onto ground the launch point's own flood reaches.
    WalkedBack(f32),
    /// None of those: a one-way trip, with the flood's size.
    Stuck(usize),
    /// Never free of a scene to ride it: untested, so a failure.
    Held,
    /// Not ridden (a pad that didn't throw him there, a start with no end).
    Inert(&'static str),
    /// Its way on waits on what a kid's walk there does first, walked out
    /// by the named test ([`WALKED`]).
    Walked(&'static str),
}

/// Landings whose way on a flood at the level's start can't hold, each
/// with the test that walks a kid out of it: 201's teleporter ends by the
/// life area's first vine bridge, which its switch grows on his way in.
const WALKED: &[(&str, &str, &str)] = &[(
    "level_201",
    "TeleporterStart(1)",
    "giants_level_201::the_life_area_is_walked_on_past_its_second_bridge_and_out",
)];

/// The level's placements running `script` that it wakes (its own file,
/// state 4), by name, with each one's id.
fn running(run: &Run, script: &str) -> Vec<(String, i32)> {
    let wl = run.vm.config().whitelist.clone();
    let mut v: Vec<(String, i32)> = run
        .files
        .placed
        .iter()
        .filter(|p| p.obj.unit == LEVEL && p.activity_state == 4)
        .filter(|p| {
            p.script
                .as_deref()
                .is_some_and(|s| s.ends_with(script) && wl.lists(&p.name, s))
        })
        .map(|p| (p.name.clone(), p.id as i32))
        .collect();
    v.sort();
    v
}

/// The bodies the flood walks through: each running brick wall's box and
/// each brick it laid whose script runs (`brick`, `brick2`).
fn beatable(run: &Run) -> Vec<BodyId> {
    let mut v = vec![HERO_BODY];
    for (name, _) in running(run, WALL) {
        let (h, _) = run.placed(&name);
        if let Some(b) = run.bench.body(h) {
            v.push(b);
        }
    }
    let wl = &run.vm.config().whitelist;
    for h in run.world.clones() {
        let name = run.world.name(h);
        if ["brick", "brick2"].contains(&name.as_str())
            && wl.lists(&name, BRICK)
            && run.world.actor(h).is_some_and(|a| !a.removed)
            && let Some(b) = run.bench.body(h)
        {
            v.push(b);
        }
    }
    v
}

fn key(p: Vec3) -> (i32, i32, i32) {
    (
        p.x.floor() as i32,
        (p.y / 1.5).floor() as i32,
        p.z.floor() as i32,
    )
}

/// The walkable ground from `from`: cells a metre across, a step up to
/// 0.7 m, a drop as far as the edge rule lets him step off (ground within
/// 225 ft, `guac_motion::edge::WALKABLE_RANGE`), never through a wall at
/// knee height, each cell one a small hero stands in ([`room`]), the bodies
/// in `through` aside; at most [`OPEN`] cells.
fn flood(run: &Run, from: Vec3, through: &[BodyId]) -> Vec<Vec3> {
    let world = &run.bench.world;
    let start = ground::ray(world, from + Vec3::Y, Vec3::NEG_Y, 3.0, &[HERO_BODY])
        .map_or(from, |h| h.point);
    let mut seen: HashSet<(i32, i32, i32)> = HashSet::from([key(start)]);
    let mut cells = vec![start];
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        if cells.len() >= OPEN {
            break;
        }
        for (dx, dz) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let over = p + Vec3::new(dx, 0.7, dz);
            let Some(hit) = ground::ray(
                world,
                over,
                Vec3::NEG_Y,
                0.7 + edge::WALKABLE_RANGE,
                &[HERO_BODY],
            ) else {
                continue;
            };
            if hit.normal.y < 0.65 {
                continue;
            }
            let to = hit.point;
            let (a, b) = (
                p + Vec3::Y * 0.8,
                Vec3::new(to.x, to.y.max(p.y) + 0.8, to.z),
            );
            let d = b - a;
            if ground::ray(world, a, d, d.length(), through).is_some() || !room(world, to, through)
            {
                continue;
            }
            if seen.insert(key(to)) {
                cells.push(to);
                queue.push_back(to);
            }
        }
    }
    cells
}

/// How `landed` leaves: back to `from`, out into the level, or by another
/// running start or pad (`exits`, the one ridden aside).
fn way_from(run: &Run, landed: Vec3, from: Vec3, pad: &str, exits: &[(String, Vec3)]) -> Way {
    let cells = flood(run, landed, &beatable(run));
    if cells
        .iter()
        .any(|c| flat(*c, from) < BACK && (c.y - from.y).abs() < BACK)
    {
        return Way::Back;
    }
    if cells.len() >= OPEN {
        return Way::Open(cells.len());
    }
    for (name, at) in exits.iter().filter(|(n, _)| n != pad) {
        if cells
            .iter()
            .any(|c| flat(*c, *at) < 1.5 && (c.y - at.y).abs() < 2.0)
        {
            return Way::Exit(name.clone());
        }
    }
    Way::Stuck(cells.len())
}

/// Ridden as a kid rides one: set down 2.5 m behind it, the stick on along
/// its facing until thrown and landed (900 steps at most, 300 to be thrown).
fn ride_pad(run: &mut Run, stops: &mut Vec<String>, pad: &str) -> Result<Vec3, &'static str> {
    let (h, _) = run.placed(pad);
    let (at, f) = {
        let a = run.world.actor(h).unwrap();
        (a.position, a.angles.facing)
    };
    let fwd = Vec3::new(f.to_radians().sin(), 0.0, f.to_radians().cos());
    // A scene a landing woke (a teleporter stood on) holds him: waited out,
    // or the pad isn't ridden and the trip says so.
    let mut k = 0;
    while !free(run) && k < 6000 {
        step(run, stops, Stick::new(0.0, 0.0));
        k += 1;
    }
    if !free(run) {
        return Err("held, never free to ride it");
    }
    run.put(at - fwd * 2.5 + Vec3::new(0.0, 0.5, 0.0), f);
    for _ in 0..10 {
        step(run, stops, Stick::new(0.0, 0.0));
    }
    let mut thrown = None;
    let mut landed = None;
    for k in 0..900u32 {
        let me = run.hero().pivot;
        if thrown.is_none() && me.y > at.y + 1.0 && !run.hero().footing.supported {
            thrown = Some(run.steps);
        }
        if thrown.is_none() && k > 300 {
            break;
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
        step(run, stops, Stick::new(0.0, 1.0));
    }
    run.bench.hold_view = false;
    for _ in 0..30 {
        step(run, stops, Stick::new(0.0, 0.0));
    }
    landed
        .map(|_| run.hero().pivot)
        .ok_or("didn't throw him here")
}

/// A closed flood's second look, the stick's: set down at `landed`, a full
/// stick 600 steps on each of eight headings; the first heading that ends
/// on ground the flood from `from` reaches (within a metre and a half
/// across, 2 m up or down), if any.
fn walk_back(run: &mut Run, stops: &mut Vec<String>, landed: Vec3, from: Vec3) -> Option<f32> {
    let home = flood(run, from, &beatable(run));
    let mut found = None;
    for k in 0..8u8 {
        let heading = f32::from(k) * 45.0;
        run.put(landed, 0.0);
        for _ in 0..10 {
            step(run, stops, Stick::new(0.0, 0.0));
        }
        for _ in 0..600 {
            run.bench.view = heading;
            run.bench.hold_view = true;
            step(run, stops, Stick::new(0.0, 1.0));
        }
        let me = run.hero().pivot;
        if run.hero().footing.supported
            && home
                .iter()
                .any(|c| flat(*c, me) < 1.5 && (c.y - me.y).abs() < 2.0)
        {
            found = Some(heading);
            break;
        }
    }
    run.bench.hold_view = false;
    found
}

/// A stuck trip's second look, taken right after it (before a later trip
/// wakes anything that would hold him).
fn walked_back(
    run: &mut Run,
    stops: &mut Vec<String>,
    way: Way,
    landed: Option<Vec3>,
    from: Vec3,
) -> Way {
    match (way, landed) {
        (Way::Stuck(n), Some(l)) => match walk_back(run, stops, l, from) {
            Some(heading) => Way::WalkedBack(heading),
            None => Way::Stuck(n),
        },
        (way, _) => way,
    }
}

/// Every running teleporter pair and jump pad of `level`, each landing's
/// way back. Panics naming each one-way trip.
fn no_one_way_trips(level: &str) -> Vec<Trip> {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined(level, &mut stops);
    let held_at_join = HELD_AT_JOIN.iter().find(|(l, _)| *l == level);
    assert_eq!(
        !free(&run),
        held_at_join.is_some(),
        "{level}: held after the join {}, listed as held {held_at_join:?}",
        !free(&run)
    );
    let teleporters = running(&run, TELEPORTER);
    let pads = running(&run, JUMP_PAD);
    let mut exits: Vec<(String, Vec3)> = teleporters
        .iter()
        .filter(|(_, id)| id % 2 == 0)
        .map(|(n, _)| (n.clone(), run.at(n)))
        .collect();
    exits.extend(pads.iter().map(|(n, _)| (n.clone(), run.at(n))));
    let mut trips = Vec::new();
    // The pads first, from the level as he joined it: after a teleporter
    // ride 203's `PvP_JumpPad_behind_start_hidden` no longer throws, and a
    // landing stood on can wake a scene (208's) that `ride_pad` waits out.
    for (pad, _) in &pads {
        let from = run.at(pad);
        let landed = ride_pad(&mut run, &mut stops, pad);
        let (landed, way) = match landed {
            Err(why) if why.starts_with("held") => (None, Way::Held),
            Err(why) => (None, Way::Inert(why)),
            Ok(l) => (Some(l), way_from(&run, l, from, pad, &exits)),
        };
        let way = walked_back(&mut run, &mut stops, way, landed, from);
        trips.push(Trip {
            pad: pad.clone(),
            from,
            landed,
            way,
        });
    }
    // A start (even id) sends him to the teleporter whose id is its own
    // plus one (`Teleporter.ai`); an end does nothing.
    for (start, id) in teleporters.iter().filter(|(_, id)| id % 2 == 0) {
        let from = run.at(start);
        let end = teleporters.iter().find(|(_, e)| *e == id + 1);
        let trip = match end {
            None => Trip {
                pad: start.clone(),
                from,
                landed: None,
                way: Way::Inert("no running end"),
            },
            Some((end, _)) => {
                let landed = run.at(end);
                // Stood there first: what wakes in his range stands its
                // solids (a wall's box) as it would around a kid carried in.
                run.put(landed, 0.0);
                for _ in 0..90 {
                    step(&mut run, &mut stops, Stick::new(0.0, 0.0));
                }
                let walked = WALKED
                    .iter()
                    .find(|(l, p, _)| *l == level && p == start)
                    .map(|(_, _, t)| *t);
                let way = match walked {
                    Some(t) => Way::Walked(t),
                    None => way_from(&run, landed, from, start, &exits),
                };
                let way = walked_back(&mut run, &mut stops, way, Some(landed), from);
                Trip {
                    pad: start.clone(),
                    from,
                    landed: Some(landed),
                    way,
                }
            }
        };
        trips.push(trip);
    }
    for t in &trips {
        println!(
            "TRIP {level}\t{}\tfrom {}\tlanded {:?}\t{:?}",
            t.pad, t.from, t.landed, t.way
        );
    }
    let stuck: Vec<&Trip> = trips
        .iter()
        .filter(|t| match t.way {
            Way::Stuck(_) => true,
            Way::Held => held_at_join.is_none(),
            _ => false,
        })
        .collect();
    assert!(stuck.is_empty(), "{level}: one-way trips {stuck:#?}");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
    trips
}

/// The pads a level runs that its test must find: what it rides, so a level
/// whose listing loses them fails here and not silently.
fn found(trips: &[Trip], names: &[&str]) {
    let seen: HashMap<&str, &Way> = trips.iter().map(|t| (t.pad.as_str(), &t.way)).collect();
    for n in names {
        assert!(seen.contains_key(n), "{n} not among {:?}", seen.keys());
    }
}

/// The pads that throw him from the level as he joined it: each must land
/// him somewhere, so a trip that stops being ridden (an `Inert` passes)
/// fails here.
fn threw(trips: &[Trip], names: &[&str]) {
    for n in names {
        let t = trips.iter().find(|t| t.pad == *n);
        assert!(
            t.is_some_and(|t| t.landed.is_some()),
            "{n} didn't throw him: {t:?}"
        );
    }
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_201_has_no_one_way_trips() {
    let trips = no_one_way_trips("level_201");
    found(&trips, &["TeleporterStart(1)"]);
    threw(&trips, &["PvP_JumpPad_NORMAL(2)", "PvP_JumpPad_NORMAL(5)"]);
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_203_has_no_one_way_trips() {
    let trips = no_one_way_trips("level_203_the_machine");
    found(&trips, &["TeleporterStart_introduction"]);
    threw(
        &trips,
        &[
            "PvP_JumpPad_NORMAL(8)",
            "PvP_JumpPad_ON_to_final_moving_blocks",
            "PvP_JumpPad_start_hidden",
            "PvP_JumpPad_behind_start_hidden",
        ],
    );
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_205_has_no_one_way_trips() {
    let trips = no_one_way_trips("level_205_piratecards");
    threw(
        &trips,
        &[
            "PvP_JumpPad_SUPER(2)",
            "PvP_JumpPad_SUPER(3)",
            "PvP_JumpPad_SUPER(4)",
            "PvP_JumpPad_SUPER(5)",
            "PvP_JumpPad_SUPER(6)",
        ],
    );
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_208_has_no_one_way_trips() {
    let trips = no_one_way_trips("level_208_ice");
    found(
        &trips,
        &[
            "TeleporterStart(1)",
            "TeleporterStart(2)",
            "TeleporterStart(3)",
        ],
    );
    threw(
        &trips,
        &[
            "PvP_JumpPad_NORMAL(1)",
            "PvP_JumpPad_NORMAL(10)",
            "PvP_JumpPad_NORMAL(11)",
            "PvP_JumpPad_NORMAL(12)",
            "PvP_JumpPad_NORMAL(13)",
            "PvP_JumpPad_NORMAL(14)",
            "PvP_JumpPad_NORMAL(16)",
            "PvP_JumpPad_NORMAL(2)_dont tilt",
            "PvP_JumpPad_NORMAL(3)",
            "PvP_JumpPad_NORMAL(6)",
            "PvP_JumpPad_NORMAL(7)",
            "PvP_JumpPad_NORMAL(8)",
            "PvP_JumpPad_NORMAL(9)",
        ],
    );
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_209_has_no_one_way_trips() {
    let trips = no_one_way_trips("level_209_giantrobot");
    found(&trips, &["TeleporterStart(1)", "TeleporterStart(2)"]);
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_210_has_no_one_way_trips() {
    no_one_way_trips("level_210_thevillage");
}

#[test]
#[ignore = "reads the Giants dump"]
fn chapter_1_first_stage_has_no_one_way_trips() {
    let trips = no_one_way_trips("level_213_tutotial");
    threw(
        &trips,
        &[
            "PvP_JumpPad_NORMAL(10)",
            "PvP_JumpPad_NORMAL(11)",
            "PvP_JumpPad_NORMAL(2)",
            "PvP_JumpPad_NORMAL(3)",
            "PvP_JumpPad_NORMAL(4)",
            "PvP_JumpPad_NORMAL(6)",
            "PvP_JumpPad_NORMAL(7)",
            "PvP_JumpPad_NORMAL(8)",
        ],
    );
}

#[test]
#[ignore = "reads the Giants dump"]
fn chapter_1_second_stage_has_no_one_way_trips() {
    let trips = no_one_way_trips("level_214_tutotial_2");
    threw(
        &trips,
        &[
            "PvP_JumpPad_NORMAL(1)",
            "PvP_JumpPad_NORMAL(2)",
            "PvP_JumpPad_SUPER(4)",
            "PvP_JumpPad_SUPER(5)",
            "PvP_JumpPad_SUPER(6)",
            "PvP_JumpPad_SUPER(7)",
        ],
    );
}
