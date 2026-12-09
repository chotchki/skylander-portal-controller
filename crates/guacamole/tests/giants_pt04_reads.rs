//! chotchki's playtest of 2026-12-04 on level 205, the as-pt04-reads lane's
//! points (openspec AS.2073, AS.2074), headless with guacamole's host on the
//! TV's listing for the level. Ignored by default; they read
//! `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_pt04_reads -- --ignored --nocapture`

use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::Mode;
use guacamole::script_engine::Pad;

mod common;

use common::*;

const LEVEL_205: &str = "level_205_piratecards";

/// The round room's trunk his capture has her aim on.
const TRUNK: &str = "mabu_trunk(2)";

/// Where she stood in his capture (`2026-12-05T03-33-22.871Z-pad`).
const HER_SPOT: Vec3 = Vec3::new(379.98, -297.0, 390.15);

/// The round room's door: its controller warps the hero in and wakes the
/// room's props (put in without it they sleep and nothing breaks).
const ROOM_DOOR: &str = "Interior_Controller_1";

fn setup(character: Option<Character>) -> Setup {
    Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
        character,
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
}

fn still(run: &mut Run, stops: &mut Vec<String>, actions: [bool; 4]) {
    step(run, stops, Stick::new(0.0, 0.0), actions);
}

/// A hero's figure: his archive is his load file lowercased under `character/`.
fn hero(load_file: &'static str, toy: u16) -> Character {
    Character {
        archive: Box::leak(format!("character/{}.bld", load_file.to_lowercase()).into_boxed_str()),
        load_file,
        toy,
    }
}

/// The run joined at 205's start, its intro played (not skipped).
fn joined(stops: &mut Vec<String>, character: Option<Character>) -> Run {
    let (mut run, _) = run_on_level(Mode::Play, LEVEL_205, setup(character));
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    run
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

/// `who` past 205's intro (skipped) and into the round room by its door,
/// settled there.
fn in_the_room(stops: &mut Vec<String>, who: Character) -> Run {
    let mut run = joined(stops, Some(who));
    for k in 0..400u32 {
        still(
            &mut run,
            stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
    }
    run.put(run.placed(ROOM_DOOR).1, 0.0);
    let inside = (0..600u32).find(|_| {
        still(&mut run, stops, [false; 4]);
        run.hero().pivot.y < -250.0
    });
    assert!(
        inside.is_some(),
        "into the round room: {}",
        run.hero().pivot
    );
    for _ in 0..120 {
        still(&mut run, stops, [false; 4]);
    }
    run
}

/// `who` past 205's intro (skipped) and into the round room by its door,
/// then put `dist` m from [`TRUNK`] on the line to [`HER_SPOT`] (or walked
/// into it until held, for `None`): the step the trunk breaks under attack 1
/// pressed every 40 steps with the view on it, within `cap` steps.
fn throws_at_the_trunk(who: Character, dist: Option<f32>, cap: u32) -> Option<u32> {
    let mut stops = Vec::new();
    let mut run = in_the_room(&mut stops, who);
    let trunk = run.at(TRUNK);
    let toward = |run: &mut Run| {
        let me = run.hero().pivot;
        run.bench.view = (trunk.x - me.x).atan2(trunk.z - me.z).to_degrees();
        run.bench.hold_view = true;
    };
    let along = (HER_SPOT - trunk).normalize();
    run.put(trunk + along * dist.unwrap_or(3.6), 297.35);
    for _ in 0..90 {
        still(&mut run, &mut stops, [false; 4]);
    }
    if dist.is_none() {
        for _ in 0..120 {
            toward(&mut run);
            step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
        }
        for _ in 0..30 {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    let from = run.hero().pivot;
    let gap = (from - trunk).length();
    assert!(!taken(&run, TRUNK), "standing before the throws");
    let broke = (0..cap).find(|k| {
        toward(&mut run);
        still(&mut run, &mut stops, [k % 40 < 4, false, false, false]);
        taken(&run, TRUNK)
    });
    println!(
        "{} {:?}: from {from} ({gap:.2} m to the trunk's pivot), broken at {broke:?}; stops {stops:?}",
        who.load_file, dist
    );
    assert!(stops.is_empty(), "{stops:#?}");
    broke
}

/// openspec AS.2073 (capture `2026-12-05T03-33-22.871Z-pad`): Chill's
/// javelin, aimed at a trunk, holds 3 ft over the ground under it
/// (`Projectiles.ai`'s trace ground); with the trunk's own top for that
/// ground it flew over every trunk. Her first throw breaks the round room's
/// trunk from 1.8 m (where he stood), 3.6 m and walked into it until held.
#[test]
#[ignore = "reads the Giants dump"]
fn chills_javelin_breaks_a_trunk_from_near_far_and_point_blank() {
    println!("load at start: {}", load());
    for dist in [Some(1.8), Some(3.6), None] {
        let broke = throws_at_the_trunk(hero("106_IceSorc", 106), dist, 240);
        // Her throw spawns its javelin about 5 steps after the press; one
        // throw is 40 steps.
        assert!(
            broke.is_some_and(|k| k < 40),
            "broken by her first throw from {dist:?}: {broke:?}"
        );
    }
    println!("load at end: {}", load());
}

/// openspec AS.2073: a second hero whose shot holds over the ground under
/// its target (`019_GoldBullet`, Trigger Happy's) breaks the same trunk
/// from 1.8 m.
#[test]
#[ignore = "reads the Giants dump"]
fn a_second_ranged_hero_breaks_the_trunk_from_near() {
    println!("load at start: {}", load());
    let broke = throws_at_the_trunk(hero("019_GoldenCheat", 19), Some(1.8), 240);
    assert!(broke.is_some(), "broken from 1.8 m: {broke:?}");
    println!("load at end: {}", load());
}

/// openspec AS.2214: Zook's rocket is born against his own body; its solid
/// doesn't meet actors, and stopped there by the engine's sweep it hung where
/// it was born until his next shot. From 1.8 m his first breaks the trunk.
#[test]
#[ignore = "reads the Giants dump"]
fn zooks_first_rocket_breaks_the_trunk_from_near() {
    println!("load at start: {}", load());
    let broke = throws_at_the_trunk(hero("025_BamBazooker", 25), Some(1.8), 240);
    assert!(
        broke.is_some_and(|k| k < 40),
        "broken by his first rocket from 1.8 m: {broke:?}"
    );
    println!("load at end: {}", load());
}

/// openspec AS.2074 (capture `2026-12-05T03-32-02.997Z-pad`): 205's arrival
/// scene stands `Mechanic_Clone` by the tent for Bowers, who sleeps through
/// it (his own hat goes with his sleep). The double's own script hangs
/// `Pirate_Hat_Showman` on his node 0 at 130 % at its STARTUP: the hat is on
/// him from the first step he's in the scene to the scene's end.
#[test]
#[ignore = "reads the Giants dump"]
fn the_arrival_scenes_mechanic_wears_his_hat_from_his_first_step() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined(&mut stops, None);
    // Every double running the double's script is listed, the outro's
    // too, which this run never reaches (the as-pt04-reads review: the
    // outro's left off passed the walk below).
    let doubles: Vec<String> = run
        .files
        .placed
        .iter()
        .filter(|p| {
            p.script
                .as_deref()
                .is_some_and(|s| s.ends_with("/205_Mechanic_Clone.ai"))
        })
        .map(|p| p.name.clone())
        .collect();
    assert_eq!(doubles.len(), 2, "{doubles:?}");
    for p in run
        .files
        .placed
        .iter()
        .filter(|p| doubles.contains(&p.name))
    {
        let script = p.script.as_deref().unwrap();
        assert!(
            run.vm.config().whitelist.lists(&p.name, script),
            "{} off the listing",
            p.name
        );
    }
    let (mut first, mut steps_in, mut hatted) = (None, 0u32, 0u32);
    for _ in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        let Some(double) = run.world.clones().into_iter().find(|&h| {
            run.world.name(h) == "Mechanic_Clone" && run.world.actor(h).is_some_and(|a| !a.removed)
        }) else {
            if first.is_some() {
                break;
            }
            continue;
        };
        first.get_or_insert(run.steps);
        steps_in += 1;
        let hat = run.world.clones().into_iter().find(|&h| {
            run.world.name(h) == "Pirate_Hat_Showman"
                && run
                    .world
                    .actor(h)
                    .is_some_and(|a| !a.removed && run.world.node_owner(a.attach) == Some(double))
        });
        let Some(hat) = hat else {
            panic!(
                "no hat on the scene's mechanic at step {} ({steps_in} steps in)",
                run.steps
            );
        };
        hatted += 1;
        if steps_in == 1 {
            let scale = run.world.actor(double).unwrap().scale;
            let hat_scale = run.world.actor(hat).unwrap().scale;
            println!(
                "first step {}: him at {scale:?}, the hat at {hat_scale:?}",
                run.steps
            );
            assert_eq!(scale, [130.0; 3], "his script's 130 %");
            assert_eq!(hat_scale, [130.0; 3], "the hat's 130 %");
        }
    }
    println!(
        "the double from step {first:?}, {steps_in} steps, hatted on {hatted}; stops {stops:?}"
    );
    assert!(first.is_some(), "the scene's mechanic");
    assert!(steps_in > 1000, "through the scene: {steps_in}");
    // The pirate himself, awake as the double goes, wears his own hat at
    // his own script's 155 % (`205_Mechanic.ai`): the scene's end grows
    // him from the double's 130 %, both the disc's numbers.
    let (pirate, _) = run.placed("Bowers");
    let mut awake = None;
    for _ in 0..300u32 {
        let id = run.vm.placement_of(pirate).expect("the tent pirate");
        if !run.vm.asleep(id) && !run.vm.removed(id) {
            awake = Some(run.steps);
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    let awake = awake.expect("the tent pirate awake after the scene");
    let hat = run.world.clones().into_iter().find(|&h| {
        run.world.name(h) == "Pirate_Hat_Showman"
            && run
                .world
                .actor(h)
                .is_some_and(|a| !a.removed && run.world.node_owner(a.attach) == Some(pirate))
    });
    let scale = run.world.actor(pirate).unwrap().scale;
    println!(
        "the pirate awake at step {awake}, at {scale:?}, hatted {}",
        hat.is_some()
    );
    assert!(hat.is_some(), "his own hat on him");
    assert_eq!(scale, [155.0; 3], "his script's 155 %");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The round room's pinata nearest its middle, then the rest of its
/// breakables, broken in turn until the loot system's draw drops a coin.
const ROOM_BREAKABLES: [&str; 9] = [
    "pinata(4)",
    "mabu_trunk(2)",
    "mabu_trunk(19)",
    "barrel_clown_intact(26)",
    "barrel_clown_intact(27)",
    "barrel_clown_intact(28)",
    "pinata(6)",
    "mabu_trunk(18)",
    "barrel_clown_intact(29)",
];

/// A breakable of the round room broken: the hero put 2.6 m off it toward
/// the room's middle, his first attack pressed with his view on it; where
/// that doesn't break it in 90 steps (something stands between), from the
/// next of eight headings round it. The step it broke at.
fn break_in_the_room(run: &mut Run, stops: &mut Vec<String>, name: &str) -> Option<u32> {
    let at = run.at(name);
    let middle = run.at("trg_lvl_205_boat_chamber");
    let toward = (middle.x - at.x).atan2(middle.z - at.z);
    let mut k = 0;
    for turn in 0..8 {
        let a = toward + turn as f32 * std::f32::consts::FRAC_PI_4;
        run.put(at + Vec3::new(a.sin(), 0.0, a.cos()) * 2.6, 0.0);
        for _ in 0..40 {
            still(run, stops, [false; 4]);
        }
        for j in 0..90u32 {
            let me = run.hero().pivot;
            run.bench.view = (at.x - me.x).atan2(at.z - me.z).to_degrees();
            run.bench.hold_view = true;
            still(run, stops, [j % 30 < 4, false, false, false]);
            k += 1;
            if taken(run, name) {
                return Some(k);
            }
        }
    }
    None
}

/// Each new clone's name, last place, last alpha and the step it went,
/// over `steps` steps of standing still.
type Seen = std::collections::BTreeMap<guac_script::Handle, (String, Vec3, u32, Option<u32>)>;
fn watch_clones(
    run: &mut Run,
    stops: &mut Vec<String>,
    before: &std::collections::BTreeSet<guac_script::Handle>,
    seen: &mut Seen,
    steps: u32,
) {
    for k in 0..steps {
        still(run, stops, [false; 4]);
        for h in run.world.clones() {
            if before.contains(&h) {
                continue;
            }
            let name = run.world.name(h).to_owned();
            let e = seen.entry(h).or_insert((name, Vec3::ZERO, 255, None));
            match run.world.actor(h).filter(|a| !a.removed) {
                Some(a) => (e.1, e.2) = (a.position, a.tint & 0xff),
                None => {
                    e.3.get_or_insert(k);
                }
            }
        }
    }
}

/// openspec AS.2332: a pinata broken in the round room. Its candy (the
/// `food_bonbon` pieces, its archetype's debris set: no script, so no
/// health in them; no breakable on 205 produces food) is thrown off at
/// 60-75 ft/s with level contact off by its own files, fades out and is gone
/// 1.5 s on, as the destructibles system makes every debris piece. A coin
/// the loot system drops from the room's breakables (a draw: broken in turn
/// until one drops) lands on the room's floor near what dropped it, and a
/// hero beside it picks it up (one drops on the default stream).
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_round_room_pinata_scatters_fading_candy_and_its_coin_is_picked_up() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = in_the_room(&mut stops, hero("026_StealthElf", 26));
    let middle = run.at("trg_lvl_205_boat_chamber");
    let floor = run.at(ROOM_BREAKABLES[0]).y;
    let mut coins = Vec::new();
    for (i, name) in ROOM_BREAKABLES.iter().enumerate() {
        let before: std::collections::BTreeSet<_> = run.world.clones().into_iter().collect();
        let from = run.at(name);
        let broke = break_in_the_room(&mut run, &mut stops, name);
        assert!(broke.is_some(), "{name} broken");
        let mut seen = Seen::new();
        watch_clones(&mut run, &mut stops, &before, &mut seen, 150);
        if i == 0 {
            let candy: Vec<_> = seen
                .iter()
                .filter(|(_, e)| e.0.contains("bonbon"))
                .collect();
            println!(
                "{name} broken at {broke:?}; candy {:?}",
                candy
                    .iter()
                    .map(|(_, e)| (&e.0, e.2, e.3))
                    .collect::<Vec<_>>()
            );
            assert!(!candy.is_empty(), "its candy thrown");
            // Level contact off by its files: every piece leaves the room
            // through its wall or floor as it fades, 12-16 m under the floor
            // when it goes (AS.2450 asks the original). Swept against the
            // level, those that meet the wall stop there.
            assert!(
                candy.iter().all(|(_, e)| e.1.y < floor - 5.0),
                "candy past the room's floor: {:?}",
                candy.iter().map(|(_, e)| e.1).collect::<Vec<_>>()
            );
            for (h, (name, _, alpha, gone)) in &candy {
                assert!(
                    run.vm.placement_of(**h).is_none(),
                    "{name} runs no script: no health in it"
                );
                assert!(
                    gone.is_some_and(|k| k <= 100) && *alpha <= 0x10,
                    "{name} faded out ({alpha:#x}) and gone 1.5 s on: {gone:?}"
                );
            }
        }
        coins.extend(
            seen.iter()
                .filter(|(_, e)| e.0.contains("Coin") && e.3.is_none())
                .map(|(h, e)| (*h, e.0.clone(), e.1, from)),
        );
        if !coins.is_empty() {
            println!("a coin from {name}: {coins:?}");
            break;
        }
    }
    // The draw drops one on the default stream; on another it may drop
    // none from all nine (stream 3).
    println!("coins {coins:?}");
    assert!(
        !coins.is_empty() || std::env::var("GUAC_TEST_STREAM").is_ok(),
        "a coin dropped in the room"
    );
    for (h, name, at, from) in coins {
        let flat = Vec3::new(at.x - from.x, 0.0, at.z - from.z).length();
        assert!(
            (at.y - floor).abs() < 0.3 && flat < 5.0,
            "{name} rests on the room's floor by what dropped it: {at}"
        );
        let toward_middle = Vec3::new(middle.x - at.x, 0.0, middle.z - at.z).normalize();
        run.put(Vec3::new(at.x, floor, at.z) + toward_middle * 0.9, 0.0);
        let got = (0..120u32).find(|_| {
            still(&mut run, &mut stops, [false; 4]);
            run.world.actor(h).is_none_or(|a| a.removed)
        });
        assert!(got.is_some(), "{name} picked up by a hero beside it");
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The round room's trunk furthest from its middle (openspec AS.2451).
const SECOND_TRUNK: &str = "mabu_trunk(19)";

/// openspec AS.2451, AS.2331: Chill faces [`SECOND_TRUNK`] from each of
/// eight sides, walked on the floor from 2.4 m out toward 3.6 m out (let go
/// 0.9 m short, she slides on; or as far as the room's wall lets her), and
/// her first throw breaks it. Her spear
/// touches by its capsule laid along it; stood upright over the spear, the
/// capsule passed over the trunk from four sides.
#[test]
#[ignore = "reads the Giants dump"]
fn chills_javelin_breaks_the_second_trunk_from_every_side() {
    println!("load at start: {}", load());
    let mut missed = Vec::new();
    for heading in [0.0f32, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0] {
        let mut stops = Vec::new();
        let mut run = in_the_room(&mut stops, hero("106_IceSorc", 106));
        let trunk = run.at(SECOND_TRUNK);
        let out = Vec3::new(heading.to_radians().sin(), 0.0, heading.to_radians().cos());
        run.put(trunk + out * 2.4, heading);
        for _ in 0..30 {
            still(&mut run, &mut stops, [false; 4]);
        }
        let to = trunk + out * 3.6;
        for _ in 0..240 {
            let me = run.hero().pivot;
            let left = Vec3::new(to.x - me.x, 0.0, to.z - me.z);
            if left.length() < 0.9 {
                break;
            }
            run.bench.view = left.x.atan2(left.z).to_degrees();
            run.bench.hold_view = true;
            step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
        }
        for _ in 0..20 {
            still(&mut run, &mut stops, [false; 4]);
        }
        let me = run.hero().pivot;
        let face = (trunk.x - me.x).atan2(trunk.z - me.z).to_degrees();
        run.put(me, face);
        for _ in 0..12 {
            run.bench.view = face;
            run.bench.hold_view = true;
            still(&mut run, &mut stops, [false; 4]);
        }
        let from = run.hero().pivot;
        let gap = Vec3::new(from.x - trunk.x, 0.0, from.z - trunk.z).length();
        assert!(
            (from.y - trunk.y).abs() < 0.3,
            "on the trunk's floor from {heading}: {from}"
        );
        assert!(!taken(&run, SECOND_TRUNK), "standing before the throw");
        let broke = (0..40u32).find(|k| {
            run.bench.view = face;
            run.bench.hold_view = true;
            still(&mut run, &mut stops, [*k < 4, false, false, false]);
            taken(&run, SECOND_TRUNK)
        });
        println!("from {heading}: {gap:.2} m off at {from}, broken at {broke:?}");
        assert!(stops.is_empty(), "{stops:#?}");
        if broke.is_none() {
            missed.push(heading);
        }
    }
    assert!(missed.is_empty(), "her first throw missed from {missed:?}");
    println!("load at end: {}", load());
}

const LEVEL_213: &str = "level_213_tutotial";

/// openspec AS.2331, the oracle's reads (2026-12-08, the as-fly-oracle
/// lane): Chill's first throw on 213 from where the oracle stood her, real
/// timing, three boots each, breaks `gourd_01(10)` and `pottery_2(5)` from
/// anchor A and `gourd_01(12)` from 2.4 m north-north-east of it. Her
/// spear's touch capsule lies along it; stood upright over it, ours missed
/// both from anchor A. (From 2.24 m west of `gourd_01(12)` the oracle
/// leaves it standing 8 boots of 9 and ours breaks it: AS.2525.)
#[test]
#[ignore = "reads the Giants dump"]
fn chills_first_throws_on_213_break_as_the_oracles() {
    println!("load at start: {}", load());
    let throws: [(&str, [f32; 3], f32, bool); 3] = [
        ("gourd_01(10)", [31.156, 51.453, -73.036], 164.46, true),
        ("pottery_2(5)", [31.138, 51.457, -73.021], 210.08, true),
        ("gourd_01(12)", [22.996, 53.081, -77.624], 202.87, true),
    ];
    for (target, at, facing, breaks) in throws {
        let mut stops = Vec::new();
        let (mut run, _) =
            run_on_level(Mode::Play, LEVEL_213, setup(Some(hero("106_IceSorc", 106))));
        for _ in 0..2 {
            stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        }
        run.join().unwrap_or_else(|h| panic!("{h}"));
        for _ in 0..60 {
            still(&mut run, &mut stops, [false; 4]);
        }
        let at = Vec3::from_array(at);
        run.put(at + Vec3::Y * 0.3, facing);
        for _ in 0..40 {
            run.bench.view = facing;
            run.bench.hold_view = true;
            still(&mut run, &mut stops, [false; 4]);
        }
        let (h, _) = run.placed(target);
        let gone = |run: &Run| run.world.actor(h).is_none_or(|a| a.removed);
        assert!(!gone(&run), "{target} standing before the throw");
        let broke = (0..50u32).find(|k| {
            run.bench.view = facing;
            run.bench.hold_view = true;
            still(&mut run, &mut stops, [*k < 6, false, false, false]);
            gone(&run)
        });
        println!("{target} from {at}: broken at {broke:?}, the oracle's {breaks}");
        assert!(stops.is_empty(), "{stops:#?}");
        assert_eq!(broke.is_some(), breaks, "{target} from {at}: {broke:?}");
    }
    println!("load at end: {}", load());
}
