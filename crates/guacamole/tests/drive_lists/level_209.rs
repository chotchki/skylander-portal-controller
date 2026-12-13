//! Level 209's lists for the test driver (openspec AV.22), beside the old
//! walks they mean to replace; today's functions reached through `super::`.

use guac_drive::{Axis, Cond, Goal, Health, Leg, Outcome, Place, Policy, Reach};
use guac_motion::seam::Vec3;

use super::common::drive::{Named, assert_passed, play, play_with};
use super::*;

const FENCE: &str = "ElectricFence";
const COIL: &str = "Shake_Coil_Template(1)";
/// The corridor's east end, before the still fence.
const EAST: Vec3 = Vec3::new(136.0, 20.0, 682.3);
/// South of the first door, the coil's way out.
const OUT: Vec3 = Vec3::new(136.0, 19.9, 689.0);

/// A lean at the still fence from the corridor's east end, at `z`, until
/// its touch hurts or 300 steps (the old walk's fixed 70-step lean missed
/// the hurt on stream 1, AS.2379).
fn lean_at(name: &'static str, z: f32) -> Leg {
    Leg::new(
        name,
        Goal::Lean {
            toward: Place::At(Vec3::new(100.0, 23.0, z)),
            until: Cond::Hurt,
        },
        300,
    )
    .holds(Cond::HeroBeyond(Axis::X, 129.4, false))
    .must(Cond::is(FENCE, "waitforactivation"))
}

/// From the level's start: the opening and first ride (today's), Setup_001,
/// the first timer door (today's), the still fence leant on three times,
/// the coil mashed, west past the hopping fence, the spike gate shut while
/// its grunt stands, the grunt, through the gate, Setup_003.
fn way_west() -> Vec<Leg> {
    vec![
        Leg::custom("the opening and the first ride", "first ride", 20_000),
        Leg::new(
            "Setup_001",
            Goal::EndGroup {
                set: None,
                members: SETUP_001_FOES.map(str::to_owned).to_vec(),
                except: Vec::new(),
                until: Some(Cond::removed(SETUP_001)),
                home: Some(Place::At(Vec3::new(134.0, 19.8, 705.0))),
            },
            6000,
        )
        .must(Cond::seen("209_IGC_Arkeyan_Lobber")),
        Leg::custom("the first timer door", "first door", 12_000),
        Leg::reach("the corridor's east end", Place::At(EAST), 900)
            .must(Cond::is(FENCE, "waitforactivation")),
        lean_at("the still fence holds and hurts", 682.3)
            .must(Cond::no_way(Place::At(Vec3::new(120.0, 20.0, 682.3)))),
        Leg::reach("back to the east end", Place::At(EAST), 600),
        lean_at("the still fence, south", 677.5),
        Leg::reach("back to the east end again", Place::At(EAST), 600),
        lean_at("the still fence, north", 687.0),
        Leg::reach("to the coil's side", Place::At(OUT), 900),
        Leg::new(
            "at the coil",
            Goal::Reach {
                to: Place::thing(COIL),
                within: Some(4.0),
            },
            1200,
        )
        .must(Cond::is(COIL, "check shake")),
        Leg::new(
            "the coil",
            Goal::Press {
                at: Place::thing(COIL),
                within: 4.0,
                button: 3,
                mash: true,
                until: Cond::negate(Cond::is(COIL, "check shake")),
            },
            1800,
        ),
        Leg::until(
            "the fence starts",
            Cond::All(vec![
                Cond::removed("FirstFenceStartup"),
                Cond::negate(Cond::is(FENCE, "waitforactivation")),
            ]),
            600,
        ),
        Leg::new(
            "past the hopping fence",
            Goal::Reach {
                to: Place::At(Vec3::new(92.0, 23.0, 682.3)),
                within: Some(1.5),
            },
            3600,
        ),
        Leg::reach(
            "to the spike gate",
            Place::At(Vec3::new(70.0, 23.7, 680.2)),
            1800,
        )
        .must(Cond::removed("IGC_Arkeyan_Near2_Trigger"))
        .must(Cond::awake(WAY_2_FOES[0]))
        .must(Cond::no_way(Place::At(Vec3::new(55.0, 23.7, 680.2)))),
        Leg::end_members("its grunt", &WAY_2_FOES, 8000),
        Leg::reach(
            "through the gate",
            Place::At(Vec3::new(50.0, 23.5, 682.0)),
            3000,
        ),
        Leg::new(
            "Setup_003",
            Goal::EndGroup {
                set: None,
                members: WAY_3_FOES.map(str::to_owned).to_vec(),
                except: Vec::new(),
                until: Some(Cond::removed("Setup_003_Controller")),
                home: Some(Place::At(Vec3::new(30.0, 20.5, 684.0))),
            },
            8000,
        ),
    ]
}

/// openspec AV.22: [`level_209s_coil_starts_the_fence_and_the_way_west_reaches_setup_003`]
/// on the test driver, from the level's real start, no put, no health
/// written. The seed is the run's stream (`GUAC_TEST_STREAM`, else 5489).
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_coil_starts_the_fence_and_the_way_west_reaches_setup_003_driven() {
    let named = Named {
        list: "209 way west",
        suite: "giants_level_209",
        test: "drive_lists::level_209s_coil_starts_the_fence_and_the_way_west_reaches_setup_003_driven",
        seed: stream_seed(None),
    };
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    let report = play(
        &mut run,
        &mut stops,
        &named,
        &way_west(),
        Policy {
            health: Health::AsIs,
            ..Policy::default()
        },
        &mut |piece, run, stops| {
            match piece {
                "first ride" => {
                    opening(run, stops, true);
                    calibrate(run, stops);
                    ride(run, stops, Play::Fight);
                    set_down(run, stops);
                }
                "first door" => past_the_first_door(run, stops),
                other => panic!("no piece {other}"),
            }
            Outcome::Reached {
                how: Reach::Planned,
                ratio: 1.0,
            }
        },
    );
    assert_passed(&report, &named, &run);
    assert!(stops.is_empty(), "{stops:?}");
}

/// The climb's timer door (openspec AS.2376) and its eyes up the slope from
/// spike gate (1): (9) at its foot, (8), (7) east, (6), (5) back west under
/// the door. Each eye shut starts the door's 6.15 s countdown again; the
/// countdown out, every shut eye opens again. An eye takes his shot from
/// about 10 m (none of six tries from 14-15 m did, `p6f.log`).
const EYES_2_UP: [&str; 5] = [
    "Timer_Eyeball_Template(9)",
    "Timer_Eyeball_Template(8)",
    "Timer_Eyeball_Template(7)",
    "Timer_Eyeball_Template(6)",
    "Timer_Eyeball_Template(5)",
];
const DOOR_CLIMB: &str = "Timer_Door_Template(2)";

/// An eye shut by a hit: its `damagestate` 1, held till the door's
/// countdown runs out (then it goes through the reopening stages back to 0).
/// Not 0 alone: an eye down before he comes in range reads 0 in `init` and
/// pops up through 20 and its float stages (`eyes1.log`, stream 1).
fn eye_shut(eye: &str) -> Cond {
    Cond::Local(eye.to_owned(), "damagestate".to_owned(), 1)
}

/// An eye up and waiting for a hit: `damagestate` 0 past its `init`.
fn eye_up(eye: &str) -> Cond {
    Cond::All(vec![
        Cond::Local(eye.to_owned(), "damagestate".to_owned(), 0),
        Cond::negate(Cond::is(eye, "init")),
    ])
}

/// From Setup_006's end to the climb's door open: up the path till every eye
/// has popped up and waits, then each in turn up the climb, shot from 10 m, each leg inside the countdown; the door
/// sunk more than 6 m under its file's place (`file_y`).
pub(super) fn the_climbs_door(file_y: f32) -> Vec<Leg> {
    // Up the path toward (9) till the five have popped up (within 40 ft of
    // the door they come up).
    let mut legs = vec![
        Leg::new(
            "the climb's eyes all up",
            Goal::Reach {
                to: Place::thing(EYES_2_UP[0]),
                within: Some(6.0),
            },
            900,
        ),
        Leg::until(
            "the eyes waiting",
            Cond::All(EYES_2_UP.iter().map(|e| eye_up(e)).collect()),
            600,
        ),
    ];
    let names = [
        "eye (9), at the climb's foot",
        "eye (8)",
        "eye (7)",
        "eye (6)",
        "eye (5), under the door",
    ];
    // (9) stands on the path's first bend: shot from 10 m he stood at the
    // path's foot and the way on to (8) doubled back down, 397 steps, past the
    // countdown (`d3.log`); from 6 m he's on the path already.
    for ((eye, name), within) in EYES_2_UP
        .into_iter()
        .zip(names)
        .zip([6.0, 10.0, 10.0, 10.0, 10.0])
    {
        legs.push(Leg::new(
            name,
            Goal::Press {
                at: Place::thing(eye),
                within,
                button: 0,
                mash: false,
                until: eye_shut(eye),
            },
            900,
        ));
    }
    // The door drops 0.6 m an eye shut, so it stands 3 m low with all five;
    // shut inside one countdown, it sinks into the floor (door (4) went 8.5 m)
    // for a countdown more, its eyes opening again as it goes.
    legs.push(Leg::until(
        "the climb's door sinks open",
        Cond::Beyond(DOOR_CLIMB.to_owned(), Axis::Y, file_y - 6.0, true),
        600,
    ));
    legs
}

const SETUP_007_FOES: [&str; 3] = ["PandoranGrunt(11)", "PandoranGrunt(8)", "PandoranGrunt(9)"];

/// Through the climb's door to Setup_007's first trigger (grunt (11) sent
/// down to him), its three fought until its controller takes its set off;
/// spike gate (2), whose open set is the three, lowers its spikes.
pub(super) fn setup_007() -> Vec<Leg> {
    vec![
        Leg::reach(
            "through the door to Setup_007's trigger",
            Place::thing("Setup_007_Trigger(1)"),
            1500,
        ),
        Leg::new(
            "Setup_007",
            Goal::EndGroup {
                set: None,
                members: SETUP_007_FOES.map(str::to_owned).to_vec(),
                except: Vec::new(),
                until: Some(Cond::removed("Setup_007_Controller")),
                home: Some(Place::thing("Setup_007_Trigger(2)")),
            },
            9000,
        ),
        Leg::until(
            "spike gate (2) opens",
            Cond::is("Spike_Gate_Metal_Template(2)", "lower spikes"),
            600,
        ),
    ]
}

/// Past spike gate (2) up to the lock's tower, the board talked to and won
/// (`the second lock`, custom), and the lock gone by its own win.
pub(super) fn the_lock() -> Vec<Leg> {
    vec![
        // The lock floats 3.2 m over its tower's top (y 71.5) and its casing
        // walls the floor round it: the open floor 4.5 m east is the place
        // (the router finds no cell nearer, `a7c.log`).
        Leg::new(
            "up to the lock",
            Goal::Reach {
                to: Place::At(Vec3::new(-10.2, 71.5, -183.0)),
                within: Some(1.5),
            },
            4000,
        ),
        Leg::custom("its board", "second lock", 4000),
        Leg::until("the lock bursts", Cond::removed("Lock_Template_4"), 900),
    ]
}

/// The area's controller's end (openspec AS.2376, AS.1845): the second dam's
/// scene, then the controller's close (`the third machine`, custom: the fences
/// off, `PandoranWarMachine_Base(3)` woken and the controller gone; the
/// machine's script is off the listing while its ride is AS.1845's, so the
/// driver's sight can only call it inert).
pub(super) fn the_areas_end() -> Vec<Leg> {
    vec![
        Leg::until(
            "the second dam's scene",
            Cond::seen("209_SecondDamOpened"),
            3000,
        ),
        Leg::custom("the third machine woken", "third machine", 9000),
    ]
}

/// [`the_areas_end`]'s close, stepped with the stick let go until the area's
/// controller is gone: then the three fences gone and the third machine no
/// longer asleep (its buffer 0). Unmet with what's missing at the cap.
fn the_third_machine_woken(run: &mut Run, stops: &mut Vec<String>, cap: u32) -> Outcome {
    let machine = run.placement("PandoranWarMachine_Base(3)");
    for _ in 0..cap {
        if behaviour(run, "AreaSetup_2_Dam") == "removed" {
            break;
        }
        still(run, stops, [false; 4]);
    }
    let fences = ["ElectricFence(2)", "ElectricFence(3)", "ElectricFence(10)"];
    let missing: Vec<String> = std::iter::once(("AreaSetup_2_Dam", "removed"))
        .chain(fences.iter().map(|f| (*f, "removed")))
        .filter(|(n, b)| behaviour(run, n) != *b)
        .map(|(n, b)| format!("{n} not {b}"))
        .chain(
            run.vm
                .asleep(machine)
                .then(|| "the third machine asleep".to_owned()),
        )
        .collect();
    println!(
        "the area's end at step {}: missing {missing:?}, the machine {}",
        run.steps,
        behaviour(run, "PandoranWarMachine_Base(3)")
    );
    if missing.is_empty() {
        Outcome::Reached {
            how: Reach::Planned,
            ratio: 1.0,
        }
    } else {
        Outcome::Unmet {
            cond: missing.join(", "),
        }
    }
}

/// A kid's way out of the notch under Setup_007's ring that holds jump pad
/// (5) (openspec AS.2480): fallen in (Eruptor chasing a grunt off the ring's
/// east edge, `d7.log`), he walks onto the pad and holds the stick west once
/// thrown, back up onto the ring. The router has no way through a pad's
/// throw, so the driver can't plan it: this overrides the driver's pad while
/// he stands in the notch (within 9 m of the pad, under y 60) or rides its
/// throw.
pub(super) fn out_of_pad_5s_notch(run: &mut Run, pad: Vec3) {
    let me = run.hero().pivot;
    let near = flat(me, pad) < 9.0;
    let thrown = near && me.y > pad.y + 1.0 && !run.hero().footing.supported;
    if !(near && me.y < 60.0) && !thrown {
        return;
    }
    let to_pad = flat(me, pad) > 0.3;
    run.bench.view = if thrown || !to_pad {
        270.0
    } else {
        heading_to(me, pad)
    };
    run.bench.hold_view = true;
    run.bench.pads[0].stick = Stick::new(0.0, 1.0);
}

/// openspec AS.2376: from the level's real start, both figures at level 8
/// (the test's start, AS.2392), through Setup_006 by today's walk (custom),
/// then on the driver: the climb's door, Setup_007, the lock's board and the
/// area's end, the third war machine awake. No put, no health written; a
/// stuck bomb shaken off as a kid does. The seed is the run's stream.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_way_past_setup_006_to_the_third_machine_driven() {
    // The way to Setup_006's end is today's walk on the TV's stream (5489),
    // which streams 2 to 4 lose before it (Setup_005, the key door's keys);
    // at its end the session's draws are cut to the list's seed, so the
    // lists past it play on each stream's own dice (AV.11's area mark,
    // done here in the test's start).
    let seed = stream_seed(None);
    let named = Named {
        list: "209 past Setup_006",
        suite: "giants_level_209",
        test: "drive_lists::level_209s_way_past_setup_006_to_the_third_machine_driven",
        seed,
    };
    let mut stops = Vec::new();
    let mut run = joined_at_level_8(&mut stops, Some(5489));
    let file_y = run.placed(DOOR_CLIMB).1.y;
    let mut legs = vec![Leg::custom(
        "to Setup_006's end (today's walk)",
        "setup 006",
        60_000,
    )];
    legs.extend(the_climbs_door(file_y));
    legs.extend(setup_007());
    legs.extend(the_lock());
    legs.extend(the_areas_end());
    let pad = run.at("PvP_JumpPad_NORMAL(5)");
    let report = play_with(
        &mut run,
        &mut stops,
        &named,
        &legs,
        Policy {
            health: Health::AsIs,
            foes: vec!["Setup_007_Enemies".to_owned()],
            ..Policy::default()
        },
        &mut |piece, run, stops| {
            match piece {
                "setup 006" => {
                    to_setup_006s_end(run, stops);
                    run.generator = guac_script::Generator::seeded(seed);
                    // Eruptor put back on, as a kid swaps his figures: the
                    // driver has no way across the lock tower's top for Tree
                    // Rex's capsule, though the stick takes him (AS.2540,
                    // AV.135).
                    if run.swapped_from.is_some() {
                        run.swap_back_with(level_8())
                            .unwrap_or_else(|h| panic!("{h}"));
                        for _ in 0..90 {
                            still(run, stops, [false; 4]);
                        }
                    }
                }
                "second lock" => {
                    let turns = the_board_won(run, stops, "Lock_Template_4");
                    assert!(turns.is_some(), "the board up by talk");
                }
                "third machine" => return the_third_machine_woken(run, stops, 9000),
                other => panic!("no piece {other}"),
            }
            Outcome::Reached {
                how: Reach::Planned,
                ratio: 1.0,
            }
        },
        &mut |run, _| out_of_pad_5s_notch(run, pad),
    );
    for l in &report.legs {
        println!("  health lost in `{}`: {:.0}", l.name, l.lost);
    }
    assert_passed(&report, &named, &run);
    assert!(stops.is_empty(), "{stops:?}");
}

/// The third war machine (openspec AS.1845).
const MACHINE_3: &str = "PandoranWarMachine_Base(3)";

/// The third ride's bosses in the order the level's controller names them
/// `EnemyRobot`, and the second ride's, beaten on ride 2.
const BOSSES_3: [&str; 2] = ["EndWarMachine(3)", "EndWarMachine(2)"];
const BOSS_2: &str = "EndWarMachine(4)";

/// Where the third ride sets him down: `_Init_Temp(3)`, by the vault.
const AREA_3: Vec3 = Vec3::new(-612.65, -2.08, -574.72);

/// Steps a kid takes to answer a boss's open wind-up once its mark is up
/// (0.2 s): he reacts, he isn't a frame-perfect player.
const REACT: u32 = 12;

/// How a kid plays the third machine's pad.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Pad3 {
    /// Fire held, nothing else.
    FireOnly,
    /// His rule: fire held; the right stick on whatever shoots at him (a
    /// standing turret or an awake copter, ride 2's aim) unless a boss is
    /// named (the machine turns to it by itself then); a punch at a boss
    /// [`REACT`] steps into its open wind-up, and every half second while a
    /// ledge piece (a platform, an arch, the tunnel, a generator) stands
    /// within 60 m ahead inside 45 degrees; the shockwave once it's charged.
    Kid,
}

/// A boss's script local as a number.
fn local_f(run: &Run, name: &str, local: &str) -> Option<f32> {
    let id = run.placement(name);
    run.vm
        .local(id, local)
        .and_then(|v| run.vm.value(v).as_f32())
}

/// What a third ride came to.
#[derive(Debug, Default)]
pub(super) struct Ride3 {
    /// Ride steps, the active turret to the set-down (or the cap).
    pub steps: u32,
    /// Machines lost, and the ride step of each.
    pub lost: Vec<u32>,
    /// Each boss's health the step it was named, a go at a time.
    pub named_at: Vec<(String, f32)>,
    /// Each boss, the ride step it died.
    pub beaten: Vec<(String, u32)>,
    /// The machine's lowest health.
    pub low: f32,
    /// Whether the machine was taken off with him set down.
    pub set_down: bool,
    /// The boss's wind-ups that stood open, and of those the ones its punch
    /// mark was drawn in (`AttackButton_Sprite_PS3`).
    pub windows: u32,
    pub marked: u32,
    /// Steps the punch mark was drawn with no boss's wind-up open.
    pub stray: u32,
}

/// The third machine from his hanging in it to its set-down (or `cap` ride
/// steps): calibrated by the left stick, then `fire_only` goes played with
/// fire held alone, the rest by `pad`.
pub(super) fn third_ride(
    run: &mut Run,
    stops: &mut Vec<String>,
    fire_only: usize,
    pad: Pad3,
    cap: u32,
) -> Ride3 {
    let c = Stick::new(0.0, 0.0);
    let id = run.placement(MACHINE_3);
    assert!(run.hero().hung, "hung in the third machine");
    calibrate(run, stops);
    let mut out = Ride3 {
        low: f32::MAX,
        ..Ride3::default()
    };
    let (mut was_dead, mut open_for, mut named) = (false, 0u32, None::<String>);
    let mut was_beaten = [false; 2];
    let mut window_marked = false;
    let ledges: Vec<&str> = guacamole::level_209::RIDE_3_LEDGES.to_vec();
    let turret = run
        .files
        .placed
        .iter()
        .find(|p| p.name == "Automaton_Turret")
        .map(|p| p.obj);
    for k in 0..cap {
        if run.vm.removed(id) && !run.hero().hung {
            out.set_down = true;
            break;
        }
        let pad_now = if out.lost.len() < fire_only {
            Pad3::FireOnly
        } else {
            pad
        };
        let enemy = match global(run, "EnemyRobot") {
            Some(Value::Entity(h)) => run.world.actor(h).map(|a| a.position),
            _ => None,
        };
        let open = BOSSES_3
            .iter()
            .any(|b| local_f(run, b, "vulnerable") == Some(1.0));
        open_for = if open { open_for + 1 } else { 0 };
        if open && open_for == 1 {
            out.windows += 1;
            window_marked = false;
        }
        let mark = run
            .world
            .drawn_sprites()
            .iter()
            .any(|q| q.sprite == "AttackButton_Sprite_PS3");
        if open && !window_marked && mark {
            window_marked = true;
            out.marked += 1;
        }
        if mark && !open {
            out.stray += 1;
        }
        let mut right = c;
        let mut punch = false;
        let mut bomb = false;
        if pad_now == Pad3::Kid {
            let torso = run
                .vm
                .local(id, "torsoref")
                .map(|v| run.vm.value(v))
                .and_then(|v| match v {
                    Value::Entity(t) => run.world.actor(t).map(|a| (a.position, a.angles.facing)),
                    _ => None,
                });
            if let (Some((from, facing)), None) = (torso, enemy) {
                let mut seen: Vec<Vec3> = run
                    .world
                    .actors()
                    .filter(|(_, a)| a.template.is_some() && a.template == turret && !a.removed)
                    .map(|(_, a)| a.position)
                    .collect();
                seen.extend(
                    guacamole::level_209::RIDE_3_FOES
                        .iter()
                        .filter(|n| n.starts_with("Enemy_Copter("))
                        .filter(|n| {
                            !matches!(behaviour(run, n).as_str(), "asleep" | "removed" | "-")
                        })
                        .filter_map(|n| run.world.actor(run.placed(n).0).map(|a| a.position)),
                );
                let bearing = |p: &Vec3| {
                    let want = (p.x - from.x).atan2(p.z - from.z).to_degrees();
                    let off = (want - facing + 540.0).rem_euclid(360.0) - 180.0;
                    (off, flat(*p, from))
                };
                let near = |ok: &dyn Fn(f32, f32) -> bool| {
                    seen.iter()
                        .map(bearing)
                        .filter(|(o, d)| ok(*o, *d))
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                };
                right = near(&|o, d| o.abs() < 60.0 && d < 200.0)
                    .or_else(|| near(&|_, d| d < 160.0))
                    .map_or(c, |(off, _)| Stick::new((-off / 5.0).clamp(-1.0, 1.0), 0.0));
            }
            let ahead = run.world.actor(run.placed(MACHINE_3).0).is_some_and(|m| {
                ledges
                    .iter()
                    .filter(|n| !matches!(behaviour(run, n).as_str(), "asleep" | "removed" | "-"))
                    .filter_map(|n| run.world.actor(run.placed(n).0).map(|a| a.position))
                    .any(|p| {
                        let want = (p.x - m.position.x).atan2(p.z - m.position.z).to_degrees();
                        let off =
                            ((want - m.angles.facing + 540.0).rem_euclid(360.0) - 180.0).abs();
                        flat(p, m.position) < 60.0 && off < 45.0
                    })
            });
            punch = open_for == REACT || (ahead && k % 30 == 0);
            bomb = local_f(run, MACHINE_3, "powervalue").is_some_and(|p| p >= 50.0) && k % 30 == 15;
        }
        step(run, stops, c, right, [true, punch, bomb, false]);
        let dead = local_f(run, MACHINE_3, "dead").is_some_and(|d| d != 0.0);
        if dead && !was_dead {
            out.lost.push(k);
            println!(
                "the third machine lost at ride step {k}, at {}",
                run.hero().pivot
            );
        }
        was_dead = dead;
        if let Some(h) = machine_health(run) {
            out.low = out.low.min(h);
        }
        let now = match global(run, "EnemyRobot") {
            Some(Value::Entity(h)) => BOSSES_3
                .iter()
                .find(|b| run.placed(b).0 == h)
                .map(|b| (*b).to_owned()),
            _ => None,
        };
        if now != named {
            if let Some(b) = &now {
                let hp = creature_hp(run, b).unwrap_or(-1.0);
                println!("{b} named at ride step {k} with {hp}");
                out.named_at.push((b.clone(), hp));
            }
            named = now;
        }
        for (i, b) in BOSSES_3.iter().enumerate() {
            let now = behaviour(run, b) == "dead";
            if now && !was_beaten[i] {
                println!("{b} beaten at ride step {k}");
                out.beaten.push(((*b).to_owned(), k));
            }
            was_beaten[i] = now;
        }
        out.steps = k + 1;
    }
    out
}

/// A placement's health as its scripts hold it.
fn creature_hp(run: &mut Run, name: &str) -> Option<f32> {
    let who = Value::Entity(run.placed(name).0);
    let (_, back) = run
        .with_host(|vm, host| {
            vm.call_with(
                None,
                "Combat - Get Creature Info ",
                &[("creature", who)],
                &["creature info"],
                host,
            )
        })
        .ok()?;
    let info = run.vm.value(back.first().copied().flatten()?);
    run.vm.field(info, "hp").map(|v| run.vm.value(v))?.as_f32()
}

/// openspec AS.1845: from the level's real start (both figures at level 8, the
/// way past Setup_006 as [`level_209s_way_past_setup_006_to_the_third_machine_driven`]
/// plays it), ride 2's boss beaten on ride 2, then the third machine: two goes
/// with fire held alone, then the kid's rule ([`Pad3::Kid`]). Every loss
/// rides again from the machine's start with both bosses whole; the kid's go
/// beats (3) and (2) by his own punches, and the machine sets him down at
/// `_Init_Temp(3)`; the vault's arrival plays (openspec AS.2661) and leaves him
/// there on his feet and walking. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_third_ride_beats_its_bosses_and_sets_him_down_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "209's third ride",
        suite: "giants_level_209",
        test: "drive_lists::level_209s_third_ride_beats_its_bosses_and_sets_him_down_driven",
        seed,
    };
    let mut stops = Vec::new();
    let mut run = joined_at_level_8(&mut stops, Some(5489));
    let file_y = run.placed(DOOR_CLIMB).1.y;
    let mut legs = vec![Leg::custom(
        "to Setup_006's end (today's walk)",
        "setup 006",
        60_000,
    )];
    legs.extend(the_climbs_door(file_y));
    legs.extend(setup_007());
    legs.extend(the_lock());
    legs.extend(the_areas_end());
    legs.push(Leg::custom("the third ride", "third ride", 40_000));
    let pad = run.at("PvP_JumpPad_NORMAL(5)");
    let mut ride = None;
    let report = play_with(
        &mut run,
        &mut stops,
        &named,
        &legs,
        Policy {
            health: Health::AsIs,
            foes: vec!["Setup_007_Enemies".to_owned()],
            ..Policy::default()
        },
        &mut |piece, run, stops| {
            match piece {
                "setup 006" => {
                    to_setup_006s_end(run, stops);
                    // Ride 2's boss, named on ride 2, beaten there by its
                    // punches.
                    assert_eq!(
                        local_f(run, BOSS_2, "dead"),
                        Some(1.0),
                        "(4) beaten on ride 2"
                    );
                    run.generator = guac_script::Generator::seeded(seed);
                    if run.swapped_from.is_some() {
                        run.swap_back_with(level_8())
                            .unwrap_or_else(|h| panic!("{h}"));
                        for _ in 0..90 {
                            still(run, stops, [false; 4]);
                        }
                    }
                }
                "second lock" => {
                    let turns = the_board_won(run, stops, "Lock_Template_4");
                    assert!(turns.is_some(), "the board up by talk");
                }
                "third machine" => return the_third_machine_woken(run, stops, 9000),
                "third ride" => {
                    for _ in 0..30 {
                        if run.hero().hung {
                            break;
                        }
                        still(run, stops, [false; 4]);
                    }
                    let r = third_ride(run, stops, 2, Pad3::Kid, 40_000);
                    println!("the third ride: {r:?}");
                    let set_down = r.set_down;
                    ride = Some(r);
                    if !set_down {
                        return Outcome::Unmet {
                            cond: "the third machine's set-down".to_owned(),
                        };
                    }
                }
                other => panic!("no piece {other}"),
            }
            Outcome::Reached {
                how: Reach::Planned,
                ratio: 1.0,
            }
        },
        &mut |run, _| out_of_pad_5s_notch(run, pad),
    );
    for l in &report.legs {
        println!("  health lost in `{}`: {:.0}", l.name, l.lost);
    }
    assert_passed(&report, &named, &run);
    let r = ride.expect("the third ride played");
    // Two goes lost on fire alone, each riding again with both bosses whole.
    assert!(r.lost.len() >= 2, "fire alone lost it: {:?}", r.lost);
    for (b, hp) in &r.named_at {
        assert_eq!(*hp, 10_000.0, "{b} whole when named: {:?}", r.named_at);
    }
    // What tells him when: the punch mark drawn in every wind-up that
    // stands open.
    assert!(
        r.windows > 0 && r.marked == r.windows,
        "the punch mark drawn in {} of {} open wind-ups",
        r.marked,
        r.windows
    );
    // And only then: it goes with the wind-up (a step either side).
    assert!(
        r.stray <= 2 * r.windows,
        "the punch mark drawn {} steps with no wind-up open ({} wind-ups)",
        r.stray,
        r.windows
    );
    for b in BOSSES_3 {
        assert_eq!(behaviour(&run, b), "removed", "{b} beaten: {:?}", r.beaten);
        assert_eq!(local_f(&run, b, "dead"), Some(1.0), "{b} died");
    }
    let me = run.hero().pivot;
    assert!(me.distance(AREA_3) < 0.5, "set down by the vault: {me}");
    // The vault area's controller, by the set-down, plays its arrival and
    // sets him on `_Init_Temp(3)`'s first waypoint (openspec AS.2661).
    let mut seen = false;
    for _ in 0..3000 {
        seen |= cutscene_name(&run).as_deref() == Some("209_VaultArrival");
        if seen && behaviour(&run, "AreaSetup_3_Vault") == "wait" {
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(seen, "the vault's arrival played");
    assert_eq!(
        behaviour(&run, "AreaSetup_3_Vault"),
        "wait",
        "its controller waits on the lock"
    );
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let me = run.hero().pivot;
    assert!(
        me.distance(AREA_3) < 2.0,
        "by the set-down after the arrival: {me}"
    );
    assert!(run.hero().footing.supported, "on his feet at {me}");
    for _ in 0..90 {
        step(
            &mut run,
            &mut stops,
            Stick::new(0.0, 1.0),
            Stick::new(0.0, 0.0),
            [false; 4],
        );
    }
    let walked = flat(run.hero().pivot, me);
    println!("set down at {me}, walked {walked:.2} m");
    assert!(walked > 3.0, "walks on from the set-down: {walked}");
    assert!(stops.is_empty(), "{stops:?}");
}

/// The vault's coil, its fences on the floor strip and on the walkway, and its
/// two locks (openspec AS.2661).
const COIL_3: &str = "Shake_Coil_Template(3)";
const FLOOR_FENCES: [&str; 2] = ["ElectricFence(4)", "ElectricFence(5)"];
const WALKWAY_FENCES: [&str; 3] = ["ElectricFence(7)", "ElectricFence(8)", "ElectricFence(9)"];
const FENCE_LOCK: &str = "Lock_Template_6";
const VAULT_LOCK: &str = "Lock_Template_7";
const SETUP_008_FOES: [&str; 4] = [
    "Enemy_TreeRex(3)",
    "PandoranGrunt(10)",
    "Enemy_PandoranLobber(7)",
    "Enemy_PandoranLobber(8)",
];

/// Where the floor strip's way west ends, past fences (4) and (5).
const PAST_FENCE_5: Vec3 = Vec3::new(-700.0, -1.5, -625.6);
/// The west ledge's stairs, climbed west then round to the ledge, corner by
/// corner (`logs/fine1.log`: they rise in steps along z -603 westward, turn
/// south at x -727 and come back east to the landing at y 7).
const STAIRS: [Vec3; 6] = [
    Vec3::new(-712.0, 1.0, -603.0),
    Vec3::new(-718.0, 3.2, -603.0),
    Vec3::new(-725.0, 4.5, -603.0),
    Vec3::new(-727.0, 5.0, -609.0),
    Vec3::new(-726.0, 6.0, -614.0),
    Vec3::new(-720.0, 7.0, -620.0),
];
/// From the landing toward the ledge (the landing's west end, then the slope
/// up to the lip by Setup_008's trigger, which the trigger's leg climbs).
const LEDGE: [Vec3; 3] = [
    Vec3::new(-728.0, 8.0, -625.0),
    Vec3::new(-734.0, 9.0, -630.0),
    Vec3::new(-728.0, 10.5, -637.0),
];
/// The open floor 6 m south of the vault's lock, on its plateau.
const BY_THE_VAULT_LOCK: Vec3 = Vec3::new(-627.8, 22.3, -664.0);

thread_local! {
    /// Set while a list's lock leg plays its board: outside one a board the
    /// driver's swings opened is backed out of, as a kid does.
    static AT_A_BOARD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Boards backed out of.
    static BACKED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// A kid's back out of a board he didn't mean to open (his swings near a lock
/// talk to it): the board's back, outside a lock leg. Run before every step
/// the driver plays.
pub(super) fn back_out_of_boards(run: &mut Run) {
    if !AT_A_BOARD.get()
        && run
            .world
            .lock_puzzles
            .live
            .as_ref()
            .is_some_and(|l| l.phase == guacamole::lock_puzzle::Phase::Playing)
    {
        run.world
            .lock_puzzles
            .press(guacamole::lock_puzzle::Press::Back);
        BACKED.set(BACKED.get() + 1);
    }
}

/// The live beams of `fences`: start to mid and mid to end, off each fence's
/// own script references (`startpoint`, `midpoint`, `endpoint`).
fn beams(run: &Run, fences: &[&str]) -> Vec<(Vec3, Vec3)> {
    let mut out = Vec::new();
    for f in fences {
        let id = run.placement(f);
        if run.vm.removed(id) || run.vm.asleep(id) {
            continue;
        }
        let at = |name: &str| match run.vm.value(run.vm.local(id, name)?) {
            Value::Entity(e) => run
                .world
                .actor(e)
                .filter(|a| !a.removed)
                .map(|a| a.position),
            _ => None,
        };
        if let (Some(a), Some(b), Some(c)) = (at("startpoint"), at("midpoint"), at("endpoint")) {
            out.push((a, b));
            out.push((b, c));
        }
    }
    out
}

/// Across the ground from `p` to the segment `a`-`b`, and the segment's point
/// nearest.
fn off_segment(p: Vec3, a: Vec3, b: Vec3) -> (f32, Vec3) {
    let ab = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
    let ap = Vec3::new(p.x - a.x, 0.0, p.z - a.z);
    let t = if ab.length_squared() < 1e-6 {
        0.0
    } else {
        (ap.dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
    };
    let c = a + (b - a) * t;
    (flat(p, c), c)
}

/// What a kid does at the vault's hopping fences, to `to` (openspec AS.2661):
/// walks the way the bench plans (replanned each 2 s, round what stands) while
/// the next 3 m stay 1.2 m clear of every live beam; waits while they don't;
/// steps back from a beam within 1.5 m. Whether he got within a metre, and
/// the hits he took. With `GUAC_TEST_TRAIL` set it prints his place every
/// quarter second, the trail a Mac driver follows.
fn past_the_fences(
    run: &mut Run,
    stops: &mut Vec<String>,
    fences: &[&str],
    to: Vec3,
    cap: u32,
) -> (bool, u32) {
    let (mut hits, mut path, mut i) = (0, Vec::new(), 0usize);
    let trail = std::env::var_os("GUAC_TEST_TRAIL").is_some();
    for k in 0..cap {
        let me = run.hero().pivot;
        if trail && run.steps.is_multiple_of(15) {
            println!("trail {} {:.2} {:.2} {:.2}", run.steps, me.x, me.y, me.z);
        }
        if flat(me, to) < 1.0 {
            run.bench.hold_view = false;
            return (true, hits);
        }
        if k % 120 == 0 || i >= path.len() {
            path = way_to(run, me, to);
            i = 0;
            if path.is_empty() {
                path = vec![to];
            }
        }
        while i + 1 < path.len() && flat(path[i], me) < 1.5 {
            i += 1;
        }
        let aim = path[(i + 1).min(path.len() - 1)];
        let live = beams(run, fences);
        let dir = Vec3::new(aim.x - me.x, 0.0, aim.z - me.z).normalize_or_zero();
        let nearest = live
            .iter()
            .map(|(a, b)| off_segment(me, *a, *b))
            .min_by(|x, y| x.0.total_cmp(&y.0));
        let clear = (1..=6)
            .map(|n| me + dir * (n as f32 * 0.5))
            .all(|q| live.iter().all(|(a, b)| off_segment(q, *a, *b).0 > 1.2));
        let health = run.health();
        match nearest {
            Some((d, c)) if d < 1.5 && !clear => {
                run.bench.view = heading_to(c, me);
                run.bench.hold_view = true;
                step(
                    run,
                    stops,
                    Stick::new(0.0, 1.0),
                    Stick::new(0.0, 0.0),
                    [false; 4],
                );
            }
            _ if clear => {
                run.bench.view = heading_to(me, aim);
                run.bench.hold_view = true;
                step(
                    run,
                    stops,
                    Stick::new(0.0, 1.0),
                    Stick::new(0.0, 0.0),
                    [false; 4],
                );
            }
            _ => still(run, stops, [false; 4]),
        }
        if run.health() < health {
            hits += 1;
        }
    }
    run.bench.hold_view = false;
    (false, hits)
}

/// The stick full at each of `points` in turn, `cap` steps each, the bench's
/// way to each followed: whether he got within a metre of the last.
fn by_corners(run: &mut Run, stops: &mut Vec<String>, points: &[Vec3], cap: u32) -> bool {
    for p in points {
        if !past_the_fences(run, stops, &[], *p, cap).0 {
            return false;
        }
    }
    true
}

/// The vault area from the third machine's set-down to the vault's lock won
/// (openspec AS.2661): the arrival; the third coil mashed (its fence startup
/// done); west along the floor strip past fences (4) and (5) as they hop; the
/// west ledge's stairs; Setup_008 fought; the fence lock's board won; the
/// fourth startup done; east along the walkway past fences (7), (8), (9) as
/// they hop, round to the vault lock's plateau; its board won and the lock
/// burst.
pub(super) fn the_vault() -> Vec<Leg> {
    vec![
        Leg::until(
            "the vault's arrival",
            Cond::All(vec![
                Cond::seen("209_VaultArrival"),
                Cond::is("AreaSetup_3_Vault", "wait"),
            ]),
            3000,
        ),
        Leg::new(
            "to the third coil",
            Goal::Reach {
                to: Place::thing(COIL_3),
                within: Some(4.0),
            },
            3000,
        )
        .must(Cond::is(COIL_3, "check shake")),
        Leg::new(
            "the third coil",
            Goal::Press {
                at: Place::thing(COIL_3),
                within: 4.0,
                button: 3,
                mash: true,
                until: Cond::removed("ThirdFenceStartup"),
            },
            2400,
        ),
        Leg::custom("past fences (4) and (5)", "floor fences", 5000),
        Leg::custom("up the west ledge's stairs", "stairs", 5000),
        Leg::reach(
            "to Setup_008's trigger",
            Place::thing("Setup_008_Trigger(1)"),
            3000,
        ),
        Leg::new(
            "Setup_008",
            Goal::EndGroup {
                set: None,
                members: SETUP_008_FOES.map(str::to_owned).to_vec(),
                except: Vec::new(),
                until: Some(Cond::removed("Setup_008_Controller")),
                home: Some(Place::At(Vec3::new(-725.0, 10.5, -640.0))),
            },
            12000,
        ),
        Leg::new(
            "to the fence lock",
            Goal::Reach {
                to: Place::At(Vec3::new(-721.3, 10.5, -642.0)),
                within: Some(1.5),
            },
            3000,
        ),
        Leg::custom("the fence lock's board", "fence lock", 2000),
        Leg::until(
            "the fourth startup",
            Cond::removed("FourthFenceStartup"),
            1200,
        ),
        Leg::custom("the walkway past fences (7), (8), (9)", "walkway", 12000),
        Leg::custom("the vault lock's board", "vault lock", 2000),
        Leg::until("the vault lock bursts", Cond::removed(VAULT_LOCK), 900),
    ]
}

/// The walkway's way, the bench's from the ledge to the vault lock's plateau
/// at the fourth startup's end (`logs/fl2.log`), every fourth metre: along the
/// walkway past the vault's doors, down to the east ledge's foot, up its ramp
/// north then back south and west onto the plateau.
const WALKWAY: [Vec3; 26] = [
    Vec3::new(-714.9, 10.5, -636.6),
    Vec3::new(-702.9, 10.6, -636.6),
    Vec3::new(-694.9, 10.6, -634.6),
    Vec3::new(-687.9, 10.6, -631.6),
    Vec3::new(-677.9, 10.6, -629.6),
    Vec3::new(-665.9, 10.6, -629.6),
    Vec3::new(-656.9, 10.6, -632.6),
    Vec3::new(-651.9, 10.6, -639.6),
    Vec3::new(-647.9, 10.6, -647.6),
    Vec3::new(-643.9, 10.5, -651.6),
    Vec3::new(-631.9, 10.6, -651.6),
    Vec3::new(-619.9, 10.7, -651.6),
    Vec3::new(-614.9, 12.0, -648.6),
    Vec3::new(-614.9, 13.0, -640.6),
    Vec3::new(-614.9, 13.7, -628.6),
    Vec3::new(-612.0, 14.5, -621.0),
    Vec3::new(-608.9, 15.0, -622.6),
    Vec3::new(-608.9, 16.8, -634.6),
    Vec3::new(-610.9, 18.4, -644.6),
    Vec3::new(-614.9, 20.1, -652.6),
    Vec3::new(-621.9, 20.7, -651.6),
    Vec3::new(-630.9, 21.5, -648.6),
    Vec3::new(-635.9, 22.2, -651.6),
    Vec3::new(-630.9, 22.3, -654.6),
    Vec3::new(-627.9, 22.3, -659.6),
    BY_THE_VAULT_LOCK,
];

/// What the two boards came to: (lock, its board's name, turns).
#[derive(Debug, Default)]
pub(super) struct Vault {
    pub boards: Vec<(String, String, usize)>,
    pub hits: u32,
}

/// [`the_vault`]'s custom pieces, `None` for another list's.
pub(super) fn vault_piece(
    piece: &str,
    run: &mut Run,
    stops: &mut Vec<String>,
    out: &mut Vault,
) -> Option<Outcome> {
    let unmet = |c: &str| Some(Outcome::Unmet { cond: c.to_owned() });
    match piece {
        "floor fences" => {
            let (got, hits) = past_the_fences(run, stops, &FLOOR_FENCES, PAST_FENCE_5, 5000);
            out.hits += hits;
            if !got {
                return unmet("past fence (5)");
            }
        }
        "stairs" => {
            if !by_corners(run, stops, &STAIRS, 800) {
                return unmet("up the stairs");
            }
            // The stick straight at each: the bench's way off the landing
            // doubles back (`logs/p11.log`).
            for p in LEDGE {
                push_at(run, stops, p, 400);
            }
            run.bench.hold_view = false;
            if run.hero().pivot.y < 9.0 {
                return unmet("up to the west ledge's lip");
            }
        }
        "fence lock" | "vault lock" => {
            let lock = if piece == "fence lock" {
                FENCE_LOCK
            } else {
                VAULT_LOCK
            };
            AT_A_BOARD.set(true);
            let name = std::cell::RefCell::new(String::new());
            let turns = the_board_won_named(run, stops, lock, &name);
            AT_A_BOARD.set(false);
            let Some(turns) = turns else {
                return unmet("the board up by talk");
            };
            out.boards.push((lock.to_owned(), name.into_inner(), turns));
            for _ in 0..300 {
                still(run, stops, [false; 4]);
            }
        }
        "walkway" => {
            for p in WALKWAY {
                let (_, hits) = past_the_fences(run, stops, &WALKWAY_FENCES, p, 2400);
                out.hits += hits;
            }
            if flat(run.hero().pivot, BY_THE_VAULT_LOCK) > 1.5 {
                return unmet("by the vault's lock");
            }
        }
        _ => return None,
    }
    Some(Outcome::Reached {
        how: Reach::Planned,
        ratio: 1.0,
    })
}

/// openspec AS.2661, AS.1805, AV.22: the vault area from the third machine's
/// set-down to the level's change. The test's start, said here: both figures
/// at level 8 on the level's real start, the opening skipped, the first
/// machine taken off as its path's end takes it, and the hero PUT at
/// `_Init_Temp(3)`, where the third machine sets him down (nothing of the
/// first two areas or the rides done: the vault's controller reads none of
/// it). The real way there is [`level_209s_third_ride_beats_its_bosses_and_sets_him_down_driven`],
/// whose set-down now plays the arrival too. From the put the driver plays
/// [`the_vault`] on the run's stream and the level's own end: the outro's
/// scene and its death scene to the change to the hub's first stage. The
/// boards read as the lock ids' order has them; nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_vault_from_the_set_down_to_the_level_change_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "209's vault",
        suite: "giants_level_209",
        test: "drive_lists::level_209s_vault_from_the_set_down_to_the_level_change_driven",
        seed,
    };
    let mut stops = Vec::new();
    let mut run = at_the_vaults_set_down(&mut stops, seed);
    let mut legs = the_vault();
    legs.push(Leg::custom("the outro to the level change", "end", 12_000));
    let mut vault = Vault::default();
    let mut scenes: Vec<String> = Vec::new();
    BACKED.set(0);
    let report = play_with(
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
            if let Some(o) = vault_piece(piece, run, stops, &mut vault) {
                return o;
            }
            assert_eq!(piece, "end");
            for _ in 0..12_000 {
                if let Some(cs) = cutscene_name(run)
                    && scenes.last() != Some(&cs)
                {
                    scenes.push(cs);
                }
                if run.world.level_change().is_some() {
                    break;
                }
                still(run, stops, [false; 4]);
            }
            if run.world.level_change().is_none() {
                return Outcome::Unmet {
                    cond: "the level change".to_owned(),
                };
            }
            Outcome::Reached {
                how: Reach::Planned,
                ratio: 1.0,
            }
        },
        &mut |run, _| back_out_of_boards(run),
    );
    for l in &report.legs {
        println!("  health lost in `{}`: {:.0}", l.name, l.lost);
    }
    println!(
        "the vault: {vault:?}; boards backed out of {}; scenes {scenes:?}",
        BACKED.get()
    );
    assert_passed(&report, &named, &run);
    // The boards by the lock ids' order: the fence lock (id 2) the third of
    // `209_LevelDef`'s five, the vault's (id 3) the fourth.
    let boards: Vec<(&str, &str)> = vault
        .boards
        .iter()
        .map(|(l, b, _)| (l.as_str(), b.as_str()))
        .collect();
    assert_eq!(
        boards,
        [
            (FENCE_LOCK, "LP_209_Medium_2"),
            (VAULT_LOCK, "LP_209_Medium_Hard_2")
        ]
    );
    // The ring turned twice: at the fourth startup's end and at the vault
    // lock's win.
    assert_eq!(
        run.vm
            .local(run.placement("Vault_Ring_Controller"), "index")
            .map(|v| run.vm.value(v)),
        Some(Value::Int(2)),
        "the vault ring's turns"
    );
    for s in ["209 Outro IGC", "209 Outro IGC_DeathScene"] {
        assert!(scenes.iter().any(|n| n == s), "{s}: {scenes:?}");
    }
    assert_eq!(
        run.world.level_change().map(|c| c.name.as_str()),
        Some("level_hub_2_stage_1")
    );
    assert!(stops.is_empty(), "{stops:?}");
}

/// How [`setup_008s_board`] opens Setup_008's fence lock's board mid-fight
/// and what it does with the board up (openspec AS.2880).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Board8 {
    /// The kid shakes each sticky bomb off by the top face as the bench
    /// does; a shake by the lock talks to it (the top face is the talk's
    /// button too, the original's own). 100 steps in, his `invulnerable`
    /// cleared and a 40-point hit put through `Combat - Hurt Creature`.
    Shaken,
    /// No bomb shaken; the talk taken (its status `activated`, as the
    /// interface sets it on a fresh press of the top face) while a lobber's
    /// bomb that doesn't stick is out.
    InTheAir,
    /// [`Board8::Shaken`]'s board; 200 steps in, the shield taken off and a
    /// killing hit put through `Combat - Hurt Creature`.
    Falls,
    /// [`Board8::Shaken`]'s board; 200 steps in his figure lifted off, put
    /// back 120 steps later; 80 steps on, [`Board8::Shaken`]'s scripted hit.
    Lifted,
}

/// What [`setup_008s_board`] saw.
#[derive(Debug, Default)]
struct Board8Seen {
    /// The step the fence lock's board came up.
    opened: Option<u32>,
    /// Health he lost by the fight with the board up.
    lost_up: f32,
    /// Health the scripted hit took ([`Board8::Shaken`], [`Board8::Lifted`]).
    hit: Option<f32>,
    /// Setup_008's foes standing (not asleep, dead or gone) 20 steps after
    /// the board came up, and those of them under `State - Under Designer
    /// Control` then.
    foes_up: Vec<String>,
    foes_held: Vec<String>,
    /// Of those, the ones still under it 30 steps after the board went down.
    foes_kept: Vec<String>,
    /// His creature info's `invulnerable` 30 steps after the board went
    /// down.
    inv_after: Option<i32>,
    /// The lock's behaviour 120 steps after the board went down.
    lock_after: String,
    /// The board's last end told.
    end: Option<i32>,
    /// Whether he was among the players dying as the board went down
    /// ([`Board8::Falls`]), and the steps from the hit to it.
    fell_to_quit: Option<u32>,
    /// Whether the board stood with his new minion its player after the
    /// figure came back ([`Board8::Lifted`]).
    back_held: Option<bool>,
    /// Whether Setup_008's fight was won after, and the times his health
    /// was set back up after nearly falling outside a board.
    won: bool,
    fed: u32,
}

/// A creature's `state macro` in `combat control data`, by its handle.
fn state_of(run: &Run, h: guac_script::Handle) -> Option<String> {
    let vm = &run.vm;
    let g = vm.program().global_named("combat control data")?;
    let ds = vm.field(vm.global_peek(g)?, "creature descriptions")?;
    let d = vm
        .set(ds)?
        .iter()
        .copied()
        .find(|d| vm.field(*d, "creature").map(|c| vm.value(c)) == Some(Value::Entity(h)))?;
    match vm.value(vm.field(d, "state macro")?) {
        Value::Object(o) => vm.program().name_of(o).map(str::to_owned),
        _ => None,
    }
}

/// His creature info's `invulnerable` set to `to`, as a script that clears
/// it would.
fn set_invulnerable(run: &mut Run, to: i32) {
    let Some(mh) = run.minion.and_then(|m| run.vm.handle_of(m)) else {
        return;
    };
    let vm = &mut run.vm;
    let Some(ds) = vm
        .program()
        .global_named("combat control data")
        .and_then(|g| vm.global_peek(g))
        .and_then(|c| vm.field(c, "creature descriptions"))
        .and_then(|s| vm.set(s))
        .map(<[Value]>::to_vec)
    else {
        return;
    };
    for d in ds {
        if vm.field(d, "creature").map(|c| vm.value(c)) == Some(Value::Entity(mh))
            && let Some(ci) = vm.field(d, "creature info").map(|v| vm.value(v))
        {
            vm.set_field(ci, "invulnerable", Value::Int(to));
        }
    }
}

/// His creature info's `invulnerable`.
fn invulnerable(run: &Run) -> Option<i32> {
    let vm = &run.vm;
    let me = run.minion.and_then(|m| vm.handle_of(m))?;
    let ds = vm.field(
        vm.global_peek(vm.program().global_named("combat control data")?)?,
        "creature descriptions",
    )?;
    let d = vm
        .set(ds)?
        .iter()
        .copied()
        .find(|d| vm.field(*d, "creature").map(|c| vm.value(c)) == Some(Value::Entity(me)))?;
    vm.value(vm.field(vm.field(d, "creature info")?, "invulnerable")?)
        .as_i32()
}

/// A hit of `damage` on him put through the scripts' own `Combat - Hurt
/// Creature`, in the fence lock's name.
fn scripted_hit(run: &mut Run, damage: f32) {
    let lock = run.placement(FENCE_LOCK);
    let me = run.minion.and_then(|m| run.vm.handle_of(m)).unwrap();
    run.with_host(|vm, host| {
        vm.call_for(
            lock,
            "Combat - Hurt Creature",
            &[
                ("damage", Value::Float(damage)),
                ("target", Value::Entity(me)),
            ],
            &[],
            host,
        )
        .map(|_| ())
    })
    .unwrap_or_else(|h| panic!("the hurt: {h}"));
}

/// How many of the portal manager's `players dying` there are.
fn players_dying(run: &Run) -> usize {
    let vm = &run.vm;
    vm.program()
        .global_named("portal control data")
        .and_then(|g| vm.global_peek(g))
        .and_then(|p| vm.field(p, "players dying"))
        .and_then(|s| vm.set(s))
        .map_or(0, <[Value]>::len)
}

/// Setup_008's fight by the fence lock (`Lock_Template_6`) for a level-1
/// Eruptor from the third area's set-down on `stream`'s draws: the vault
/// list to the fight's trigger (health fed), then a kid who turns to the
/// nearest foe and mashes attack where he stands, the fence lock's board
/// opened as `how` says, backed out of 600 steps in, and the fight played
/// on to its end (health set back up below a twentieth outside a board).
fn setup_008s_board(stream: u32, how: Board8) -> Board8Seen {
    let mut stops = Vec::new();
    let mut seen = Board8Seen::default();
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
            stream: Some(stream),
            ..setup()
        },
    );
    run.world.lock_puzzles.play();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join_with(guacamole::figure::Values::default())
        .unwrap_or_else(|h| panic!("{h}"));
    opening(&mut run, &mut stops, true);
    let first = run.placed(MACHINE).0;
    assert!(run.vm.remove(first), "the first machine off");
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let (_, set_down) = run.placed("_Init_Temp(3)");
    run.put(set_down, 0.0);
    for _ in 0..3000 {
        if behaviour(&run, "AreaSetup_3_Vault") == "wait" {
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let named = Named {
        list: "209's vault to Setup_008",
        suite: "giants_level_209",
        test: "drive_lists::level_209s_setup_008",
        seed: stream,
    };
    let mut vault = Vault::default();
    let legs: Vec<Leg> = the_vault().into_iter().skip(1).take(5).collect();
    let r = play_with(
        &mut run,
        &mut stops,
        &named,
        &legs,
        Policy {
            health: Health::Fed {
                under: 0.5,
                to: 1.0,
                most: 50,
            },
            ..Policy::default()
        },
        &mut |piece, run, stops| vault_piece(piece, run, stops, &mut vault).unwrap(),
        &mut |run, _| back_out_of_boards(run),
    );
    assert_passed(&r, &named, &run);
    let full = run.health().unwrap();
    let lock = run.placed(FENCE_LOCK).0;
    let ctl = run.placement("Setup_008_Controller");
    let mut since: Option<u32> = None;
    let mut down: Option<u32> = None;
    let mut ready = 0u32;
    let mut asked = false;
    let mut hit_at: Option<u32> = None;
    let shakes = how != Board8::InTheAir;
    for k in 0..12_000u32 {
        if run.vm.removed(ctl) {
            seen.won = true;
            break;
        }
        let me = run.hero().pivot;
        let near = SETUP_008_FOES
            .iter()
            .filter_map(|f| {
                let h = run.placement(f);
                (!run.vm.removed(h) && !run.vm.asleep(h)).then(|| run.at(f))
            })
            .min_by(|a, b| flat(*a, me).total_cmp(&flat(*b, me)));
        if let Some(n) = near {
            run.bench.view = heading_to(me, n);
            run.bench.hold_view = true;
        }
        let up = run
            .world
            .lock_puzzles
            .live
            .as_ref()
            .is_some_and(|l| l.lock == Some(lock));
        if up {
            let b = *since.get_or_insert_with(|| {
                seen.opened = Some(run.steps);
                run.steps
            });
            let t = run.steps - b;
            if t == 20 {
                seen.foes_up = SETUP_008_FOES
                    .iter()
                    .filter(|f| {
                        let h = run.placement(f);
                        !run.vm.removed(h)
                            && !run.vm.asleep(h)
                            && state_of(&run, run.placed(f).0).as_deref() != Some("State - Dead")
                    })
                    .map(|f| (*f).to_owned())
                    .collect();
                seen.foes_held = seen
                    .foes_up
                    .iter()
                    .filter(|f| {
                        state_of(&run, run.placed(f).0).as_deref()
                            == Some("State - Under Designer Control")
                    })
                    .cloned()
                    .collect();
            }
            if how == Board8::Shaken && t == 99 {
                set_invulnerable(&mut run, 0);
            }
            if how == Board8::Shaken && t == 100 {
                let before = run.health().unwrap_or(0.0);
                scripted_hit(&mut run, 40.0);
                seen.hit = Some(before - run.health().unwrap_or(0.0));
            }
            if how == Board8::Falls && t == 200 {
                run.world.lock_puzzles.shielded = None;
                set_invulnerable(&mut run, 0);
                scripted_hit(&mut run, 5000.0);
                hit_at = Some(run.steps);
            }
            if how == Board8::Lifted && t == 200 {
                run.deactivate().unwrap_or_else(|h| panic!("{h}"));
            }
            if how == Board8::Lifted && t == 320 {
                run.join_with(guacamole::figure::Values::default())
                    .unwrap_or_else(|h| panic!("{h}"));
            }
            if how == Board8::Lifted && t == 399 {
                set_invulnerable(&mut run, 0);
            }
            if how == Board8::Lifted && t == 400 {
                let h = run.minion.and_then(|m| run.vm.handle_of(m));
                seen.back_held = Some(h.is_some() && run.world.lock_puzzles.player == h);
                let before = run.health().unwrap_or(0.0);
                scripted_hit(&mut run, 40.0);
                seen.hit = Some(before - run.health().unwrap_or(0.0));
            }
            if t >= 600 {
                run.world
                    .lock_puzzles
                    .press(guacamole::lock_puzzle::Press::Back);
            }
        } else if since.take().is_some() {
            down = Some(run.steps);
            if let Some(h) = hit_at {
                seen.fell_to_quit = (players_dying(&run) > 0).then(|| run.steps - h);
            }
        }
        if let Some(d) = down {
            if run.steps == d + 30 {
                seen.inv_after = invulnerable(&run);
                seen.foes_kept = seen
                    .foes_up
                    .iter()
                    .filter(|f| {
                        let h = run.placed(f).0;
                        !run.vm.removed(run.placement(f))
                            && state_of(&run, h).as_deref()
                                == Some("State - Under Designer Control")
                    })
                    .cloned()
                    .collect();
            }
            if run.steps == d + 120 {
                seen.lock_after = behaviour(&run, FENCE_LOCK);
                seen.end = run.world.lock_puzzles.ends.last().copied();
                if how == Board8::Falls {
                    return seen;
                }
            }
        }
        super::LET_BOMBS_BLOW.set(!shakes);
        if how == Board8::InTheAir && seen.opened.is_none() && !asked {
            let lk = run.placement(FENCE_LOCK);
            let standing =
                run.vm.local(lk, "toggle").map(|v| run.vm.value(v)) == Some(Value::Int(2));
            ready = if standing { ready + 1 } else { 0 };
            let flying = run.world.clones().into_iter().any(|h| {
                run.world.actor(h).is_some_and(|a| !a.removed) && {
                    let n = run.world.name(h);
                    n.contains("Bomb") && !n.contains("Sticky")
                }
            });
            if ready > 60 && flying {
                let lh = run.placed(FENCE_LOCK).0;
                let me = run.minion.and_then(|m| run.vm.handle_of(m)).unwrap();
                let st = run
                    .with_host(|vm, host| {
                        vm.call_for(
                            lk,
                            "Dialogue - Dialogue Check",
                            &[("origin", Value::Entity(lh))],
                            &["status"],
                            host,
                        )
                    })
                    .unwrap_or_else(|h| panic!("the talk's check: {h}"))
                    .1[0]
                    .expect("the talk's status");
                assert!(run.vm.set_field(st, "activated", Value::Int(1)));
                assert!(run.vm.set_reference(st, "activator", Value::Entity(me)));
                asked = true;
            }
        }
        let hp0 = run.health().unwrap_or(0.0);
        let push = near.is_some_and(|n| flat(n, me) > 3.0) && k % 60 < 20;
        step(
            &mut run,
            &mut stops,
            Stick::new(0.0, if push { 1.0 } else { 0.0 }),
            Stick::new(0.0, 0.0),
            [k % 8 < 4, false, false, false],
        );
        let hp = run.health();
        if up && run.minion.is_some() && hp.is_some() && hit_at.is_none() {
            seen.lost_up += (hp0 - hp.unwrap()).max(0.0);
        }
        if !up && hp.is_some_and(|h| h < full * 0.05) {
            seen.fed += 1;
            common::drive::set_health(&mut run, full);
        }
    }
    super::LET_BOMBS_BLOW.set(false);
    assert!(stops.is_empty(), "{stops:#?}");
    seen
}

/// The asserts every Setup_008 board shares: the board came up, the foes
/// standing then were all held by it, none hurt him by the fight while it
/// was up, its back quit it, the foes were let go and the lock stands
/// again.
fn assert_the_board_held(seen: &Board8Seen) {
    println!("{seen:?}");
    assert!(seen.opened.is_some(), "the fence lock's board came up");
    assert!(!seen.foes_up.is_empty(), "foes standing as it came up");
    assert_eq!(seen.foes_held, seen.foes_up, "every foe standing held");
    assert_eq!(seen.lost_up, 0.0, "nothing hurt him with the board up");
    assert_eq!(seen.end, Some(guacamole::lock_puzzle::QUIT), "quit by back");
    assert!(
        seen.foes_kept.is_empty(),
        "the foes let go: {:?}",
        seen.foes_kept
    );
    assert_eq!(
        seen.lock_after, "1. manage external lock ",
        "the lock stands again"
    );
    assert_eq!(seen.inv_after, Some(0), "his shield given back");
}

/// openspec AS.2880: Setup_008's fight at a level-1 Eruptor's mashing, on
/// three streams; a sticky bomb shaken off by the lock opens its board
/// (the top face is the talk's button, as in the original). With it up
/// every foe is under designer control, no foe hurts him, and a hit put
/// through the scripts with his `invulnerable` cleared takes nothing; back
/// quits it, the foes go free, the lock stands, and the fight is won after.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_setup_008s_board_holds_the_fight_and_shields_him() {
    println!("load at start: {}", load());
    for stream in 1..=3 {
        let seen = setup_008s_board(stream, Board8::Shaken);
        println!("stream {stream}");
        assert_the_board_held(&seen);
        assert_eq!(seen.hit, Some(0.0), "the scripted hit took nothing");
        assert!(seen.won, "the fight won after the board");
    }
    println!("load at end: {}", load());
}

/// openspec AS.2880: the fence lock's board taken while a lobber's bomb
/// that doesn't stick is out: it hurts him neither in the air nor landing
/// with the board up, and the board holds as with
/// [`level_209s_setup_008s_board_holds_the_fight_and_shields_him`]. This
/// kid shakes no sticky bomb off, so the fight after isn't asserted won.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_setup_008s_board_taken_with_a_bomb_in_the_air() {
    println!("load at start: {}", load());
    let seen = setup_008s_board(1, Board8::InTheAir);
    assert_the_board_held(&seen);
    println!("load at end: {}", load());
}

/// openspec AS.2880: a killing hit with the fence lock's board up (its
/// shield taken off first): he is among the players dying as the board
/// quits within 10 steps, and the lock stands again.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_setup_008s_board_quits_when_he_falls() {
    println!("load at start: {}", load());
    let seen = setup_008s_board(1, Board8::Falls);
    println!("{seen:?}");
    assert!(seen.opened.is_some(), "the fence lock's board came up");
    assert!(
        seen.fell_to_quit.is_some_and(|s| s <= 10),
        "the board quit as he fell: {:?}",
        seen.fell_to_quit
    );
    assert_eq!(seen.end, Some(guacamole::lock_puzzle::QUIT));
    assert_eq!(seen.lock_after, "1. manage external lock ");
    println!("load at end: {}", load());
}

/// openspec AS.2880 with AS.1681: his figure lifted off with the fence
/// lock's board up and put back keeps the board, his new minion its player
/// and shielded (a hit put through the scripts with his `invulnerable`
/// cleared takes nothing), and the board holds as the others do.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_setup_008s_board_keeps_a_figure_lifted_and_put_back() {
    println!("load at start: {}", load());
    let seen = setup_008s_board(1, Board8::Lifted);
    assert_the_board_held(&seen);
    assert_eq!(
        seen.back_held,
        Some(true),
        "the new minion the board's player"
    );
    assert_eq!(seen.hit, Some(0.0), "the scripted hit took nothing");
    println!("load at end: {}", load());
}
