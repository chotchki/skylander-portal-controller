//! Level 210's list for the test driver (openspec AS.2850), from the level's
//! own start to the terrace the first fight's jump pad throws him onto.

use guac_drive::{Cond, Goal, Health, Leg, Outcome, Place, Policy, Reach};
use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;

use super::common::drive::{Named, assert_passed, play_with};
use super::*;

/// Where he stands to talk to the first post: 3.4 m north of it, inside
/// its talk range.
const AT_POST: Vec3 = Vec3::new(80.8, -15.5, -149.0);
/// The town square, where Setup_001's foes stand when its scene ends.
const SQUARE: Vec3 = Vec3::new(85.0, -15.5, -212.0);
/// West of the end house, clear of its door's box, on the way to the pad.
const PAST_END_HOUSE: Vec3 = Vec3::new(64.0, -15.5, -220.0);

/// From the level's start: the opening watched, the first post talked to
/// and its swap answered yes, Setup_001's trigger, its scene, its seven
/// foes beaten, its exit scene, the jump pad its activator brings, the
/// terrace west of it, and a walk across the terrace.
fn to_the_terrace() -> Vec<Leg> {
    let foes = guacamole::level_210::WAY
        .clones
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    vec![
        Leg::new("the opening", Goal::Until(Cond::removed(INTRO)), 3000),
        Leg::reach("to the first post", Place::At(AT_POST), 1200),
        Leg::new(
            "the first post",
            Goal::Press {
                at: Place::thing(POST),
                within: 4.0,
                button: 3,
                mash: false,
                until: Cond::removed(POST),
            },
            2400,
        ),
        Leg::new(
            "to Setup_001's trigger",
            Goal::Reach {
                to: Place::thing(TRIGGER),
                within: Some(5.0),
            },
            1200,
        ),
        Leg::new("the town attack", Goal::Until(Cond::seen(ATTACK)), 600),
        Leg::new(
            "Setup_001",
            Goal::EndGroup {
                set: None,
                members: foes,
                except: Vec::new(),
                until: Some(Cond::GroupGone("Setup_001_Swappers".into())),
                home: Some(Place::At(SQUARE)),
            },
            12_000,
        ),
        Leg::new("its exit", Goal::Until(Cond::removed(SETUP_001)), 4000).must(Cond::seen(EXIT)),
        // North of the end house's door (its box spans z -230 to -225
        // round x 74), which a straight line from the square to the pad
        // crosses: walked into, it warps him into its room (stream 1).
        Leg::reach("round the end house's door", Place::At(PAST_END_HOUSE), 900),
        Leg::new(
            "to the jump pad",
            Goal::Reach {
                to: Place::thing(PAD),
                within: Some(1.0),
            },
            1500,
        ),
        Leg::custom("up onto the terrace", "terrace", 900),
        Leg::reach("across the terrace", Place::At(TERRACE_WEST), 900),
    ]
}

/// A kid at the pad: the stick held west, toward the terrace, while the pad
/// throws him (the router knows no pad), until he stands on it.
fn up_onto_the_terrace(run: &mut Run, stops: &mut Vec<String>) -> Outcome {
    for _ in 0..600u32 {
        run.bench.view = -90.0;
        run.bench.hold_view = true;
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        if on_the_terrace(run) {
            return Outcome::Reached {
                how: Reach::Planned,
                ratio: 1.0,
            };
        }
    }
    Outcome::Unmet {
        cond: format!("never on the terrace: {}", run.hero().pivot),
    }
}

/// The policy for 210's first stretch: 208's feeding, so a stream whose
/// blows land more often still reaches the list's end.
fn policy_210() -> Policy {
    Policy {
        health: Health::Fed {
            under: 0.5,
            to: 1.0,
            most: 20,
        },
        ..Policy::default()
    }
}

/// openspec AS.2850: level 210 from its start to the terrace on the test
/// driver, the TV's modal answering the post's question yes as a kid does
/// once it has been up 90 steps. The seed is the run's stream
/// (`GUAC_TEST_STREAM`, else 5489). At the end he stands on the terrace,
/// the world real, Setup_001 over; the quit's save made there resumes at hub
/// stage 1 with 209 done and 210 not, where Flynn offers 210 again
/// (`giants_hub`'s `flynn_sends_a_kid_past_209_into_210`). Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_way_to_the_terrace_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "210 to the terrace",
        suite: "giants_level_210",
        test: "drive_lists::level_210s_way_to_the_terrace_driven",
        seed,
    };
    let mut stops = Vec::new();
    let (mut run, mut session) = saved_run(&mut stops);
    let mut up = 0u32;
    let report = play_with(
        &mut run,
        &mut stops,
        &named,
        &to_the_terrace(),
        policy_210(),
        &mut |piece, run, stops| {
            assert_eq!(piece, "terrace");
            up_onto_the_terrace(run, stops)
        },
        &mut |run, _| {
            serve(run, &mut session);
            up = answer_after(run, up, 90);
        },
    );
    assert_passed(&report, &named, &run);
    assert_eq!(global(&run, "Global_World_State"), Some(Value::Int(0)));
    assert!(on_the_terrace(&run), "{}", run.hero().pivot);
    assert!(stops.is_empty(), "{stops:#?}");
    let (_, quit) = quit_save(&mut run, &mut session);
    println!("the quit's save: done {:?}", done_titles(&quit));
    assert_eq!(done_titles(&quit).len(), 6, "six done");
    assert!(
        !story_save::done(&quit, "Level_210_Wilikins"),
        "210 not done"
    );
    assert_eq!(
        story_save::resume(Some(&quit)),
        story_save::Resume::Hub("level_hub_2_stage_1".into())
    );
}
