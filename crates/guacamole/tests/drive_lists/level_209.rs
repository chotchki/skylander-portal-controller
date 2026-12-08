//! Level 209's lists for the test driver (openspec AV.22), beside the old
//! walks they mean to replace; today's functions reached through `super::`.

use guac_drive::{Axis, Cond, Goal, Health, Leg, Outcome, Place, Policy, Reach};
use guac_motion::seam::Vec3;

use super::common::drive::{Named, assert_passed, play};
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
