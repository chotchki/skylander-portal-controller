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
