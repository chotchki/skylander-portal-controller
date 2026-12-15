//! No one-way trips (openspec AS.3038): every running teleporter and jump
//! pad on each landed level, ridden or read to where it sets a hero down,
//! and from that landing a walk back to the level's own ground. A landing
//! has a way back when the walkable ground flooded from it
//! (`common::one_way`) comes back to where he left, or holds another
//! running teleporter start or jump pad whose own trip leaves (followed
//! onward: round to the trip it began with is a way back, a ring short of
//! it fails, AS.3110); where the flood closes, a full stick on eight
//! headings from the landing has the last word, passing if one walks him
//! onto ground the launch point's flood reaches. A landing a named level
//! test walks a kid on from passes by that test (`WALKED`), and one with
//! no proof either way is excused under its box (`UNPROVEN`); anything
//! else fails, a flood that fills its cap included. Found at chotchki's
//! 2026-12-13 playtest: 208's ship part's ledge, where an end is only a
//! place to land and the way down was a brick wall that couldn't be beaten
//! off the listing (AS.3035).
//!
//! What the flood treats as passable: a brick wall whose script runs and
//! the bricks it lays (`scripts::WALL_SCRIPTS`), since a kid beats them;
//! every other solid as the world holds it with him stood at the landing
//! (a placement's solid stands once he's in its range).

mod common;

use std::collections::HashMap;

use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::Mode;
use guacamole::script_engine::Pad;

use common::one_way::{
    CAP, JUMP_PAD, TELEPORTER, Way, beatable, exit_ends, flood, running, way_from,
};
use common::*;

/// Levels whose join leaves him held, with why: their pads can't be
/// ridden from the join, so each reads `Held` and doesn't fail; the test
/// asserts he IS held there, so the excuse can't outlive its cause.
const HELD_AT_JOIN: [(&str, &str); 1] = [(
    "level_209_giantrobot",
    "hung in the war machine from the join (the opening's ride, AS.3043)",
)];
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

/// Landings whose way on a flood at the level's start can't hold, each
/// with the test that walks a kid out of it: 201's teleporter ends by the
/// life area's first vine bridge, which its switch grows on his way in;
/// 203's introduction teleporter is the story's way on, to a walkway whose
/// gate its fight opens; 214's `SUPER(4)` drops him into the helper's
/// yard, whose fight wakes `SUPER(2)` out of it (AS.3110); 205's undead
/// area's teleporter ends on the town's floor beside the elemental wall the
/// area is entered by, a walk from the town's east block (AS.3111).
const WALKED: &[(&str, &str, &str)] = &[
    (
        "level_201",
        "TeleporterStart(1)",
        "giants_level_201::the_life_area_is_walked_on_past_its_second_bridge_and_out",
    ),
    (
        "level_203_the_machine",
        "TeleporterStart_introduction",
        "giants_level_203::level_203s_lower_walkways_fight_then_its_gate_by_his_own_play",
    ),
    (
        "level_214_tutotial_2",
        "PvP_JumpPad_SUPER(4)",
        "giants_island2::level_214s_second_island_is_walked_to_its_second_ship_part",
    ),
    (
        "level_205_piratecards",
        "TeleporterStart(1)",
        "giants_level_205::level_205s_undead_area_runs_its_puzzle_pad_and_teleporter",
    ),
];

/// Trips with no way out the suite can show and no test walking a kid on
/// from the landing, each with its box. Excused from failing, and asserted
/// still to fail, so the excuse can't outlive its cause.
const UNPROVEN: &[(&str, &str, &str)] = &[];

fn walked(level: &str, trip: &str) -> Option<&'static str> {
    WALKED
        .iter()
        .find(|(l, p, _)| *l == level && *p == trip)
        .map(|(_, _, t)| *t)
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
    let home = flood(run, from, &beatable(run), CAP);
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
    let exits = common::one_way::exits(&run);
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
            Ok(l) => (
                Some(l),
                walked(level, pad)
                    .map_or_else(|| way_from(&run, l, from, pad, &exits), Way::Walked),
            ),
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
                let way = match walked(level, start) {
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
    let ways: Vec<(String, Way)> = trips
        .iter()
        .map(|t| (t.pad.clone(), t.way.clone()))
        .collect();
    let mut failed = Vec::new();
    for t in &trips {
        let unproven = UNPROVEN.iter().any(|(l, p, _)| *l == level && *p == t.pad);
        match verdict(&t.pad, &t.way, &ways, held_at_join.is_some(), unproven) {
            Ok(why) => println!("PASS {level}\t{}\t{why}", t.pad),
            Err(why) => failed.push((t, why)),
        }
    }
    assert!(failed.is_empty(), "{level}: one-way trips {failed:#?}");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
    trips
}

/// What one trip's way says once every trip of its level is read: `Ok`
/// with what it passed by, `Err` with why it's a one-way trip. `held_ok`:
/// the level is on [`HELD_AT_JOIN`]; `unproven`: the trip is on
/// [`UNPROVEN`], which passes it only while it still fails.
fn verdict(
    pad: &str,
    way: &Way,
    ways: &[(String, Way)],
    held_ok: bool,
    unproven: bool,
) -> Result<String, String> {
    let closed = matches!(way, Way::Stuck(_) | Way::Unclosed(_));
    match way {
        _ if unproven && closed => Ok(format!("unproven, under its box: {way:?}")),
        _ if unproven => Err(format!("now leaves ({way:?}): take it off UNPROVEN")),
        Way::Stuck(_) | Way::Unclosed(_) => Err(format!("{way:?}")),
        Way::Held if held_ok => Ok("held at the join, excused".into()),
        Way::Held => Err("never free to ride it".into()),
        Way::Exit(_) => exit_ends(ways, pad)
            .map(|chain| format!("by {chain:?}"))
            .map_err(|chain| format!("its exits end nowhere that leaves: {chain:?}")),
        Way::Inert(why) => Ok(format!("not ridden: {why}")),
        Way::Back | Way::WalkedBack(_) | Way::Walked(_) => Ok(format!("{way:?}")),
    }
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

/// The Exit rule's own check (openspec AS.3110), no disc: a chain passes
/// only where it ends on a trip that leaves by itself.
#[test]
fn an_exit_passes_only_where_its_chain_leaves() {
    let ways: Vec<(String, Way)> = [
        ("a", Way::Exit("b".into())),
        ("b", Way::Exit("c".into())),
        ("c", Way::Back),
        ("d", Way::Exit("e".into())),
        ("e", Way::Stuck(12)),
        ("f", Way::Exit("g".into())),
        ("g", Way::Exit("f".into())),
        ("h", Way::Exit("nowhere".into())),
        ("i", Way::Exit("j".into())),
        ("j", Way::Inert("didn't throw him here")),
        ("k", Way::Exit("l".into())),
        ("l", Way::Unclosed(20_000)),
        ("m", Way::Exit("n".into())),
        ("n", Way::WalkedBack(45.0)),
        ("o", Way::Exit("p".into())),
        ("p", Way::Exit("q".into())),
        ("q", Way::Exit("p".into())),
    ]
    .into_iter()
    .map(|(n, w)| (n.to_string(), w))
    .collect();
    let s = |v: &[&str]| v.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(exit_ends(&ways, "a"), Ok(s(&["a", "b", "c"])));
    assert_eq!(exit_ends(&ways, "d"), Err(s(&["d", "e"])));
    assert_eq!(exit_ends(&ways, "f"), Ok(s(&["f", "g", "f"])));
    assert_eq!(exit_ends(&ways, "o"), Err(s(&["o", "p", "q", "p"])));
    assert_eq!(exit_ends(&ways, "h"), Err(s(&["h", "nowhere"])));
    assert_eq!(exit_ends(&ways, "i"), Err(s(&["i", "j"])));
    assert_eq!(exit_ends(&ways, "k"), Err(s(&["k", "l"])));
    assert_eq!(exit_ends(&ways, "m"), Ok(s(&["m", "n"])));
}

/// The suite's verdict (openspec AS.3110), no disc: what passes and what
/// fails, the excuses held to their causes.
#[test]
fn a_trips_verdict_says_what_it_means() {
    let ways: Vec<(String, Way)> = [
        ("a", Way::Exit("b".into())),
        ("b", Way::Back),
        ("c", Way::Exit("d".into())),
        ("d", Way::Unclosed(20_000)),
    ]
    .into_iter()
    .map(|(n, w)| (n.to_string(), w))
    .collect();
    let v = |pad: &str, way: Way, held_ok: bool, unproven: bool| {
        verdict(pad, &way, &ways, held_ok, unproven).is_ok()
    };
    assert!(v("x", Way::Back, false, false));
    assert!(v("x", Way::WalkedBack(90.0), false, false));
    assert!(v("x", Way::Walked("a test"), false, false));
    assert!(!v("x", Way::Stuck(400), false, false));
    assert!(!v("x", Way::Unclosed(20_000), false, false));
    assert!(v("x", Way::Unclosed(20_000), false, true));
    assert!(v("x", Way::Stuck(4_316), false, true));
    assert!(!v("x", Way::Back, false, true));
    assert!(!v("x", Way::Held, false, false));
    assert!(v("x", Way::Held, true, false));
    assert!(v("a", Way::Exit("b".into()), false, false));
    assert!(!v("c", Way::Exit("d".into()), false, false));
    assert!(v("x", Way::Inert("didn't throw him here"), false, false));
}
