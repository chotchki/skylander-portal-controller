//! Level 206's list for the test driver (openspec AS.3202), from the
//! opening's set-down into the troll house, through its fight and past its
//! spike gate to the bombs.

use guac_drive::{Cond, Goal, Leg, Outcome, Place, Policy, Reach};
use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;

use super::common::drive::{Named, assert_passed, play_with};
use super::*;

/// 4 m east of the first-wall scene's trigger, on the way from the start.
const PAST_FIRST_WALL: Vec3 = Vec3::new(-346.4, 22.5, -299.0);
/// Before the troll house's door, where its rooms set him back out.
const BEFORE_DOOR: Vec3 = Vec3::new(-334.6, 22.5, -308.7);
/// The troll house's door box, which takes him into its rooms.
const DOOR: Vec3 = Vec3::new(-329.2, 22.4, -311.0);

/// From the start: the opening watched, the first-wall scene by the
/// balloonist, the troll house's door, its fight's trigger and its two
/// trolls beaten, the set taken off, and past the room's spike gate, which
/// lowers with it, to the bombs' spawner.
pub fn into_the_troll_house() -> Vec<Leg> {
    vec![
        Leg::new("the opening", Goal::Until(Cond::removed(INTRO)), 4500),
        // Through the scene's trigger, a thin box across the way.
        Leg::reach(
            "through the first wall's trigger",
            Place::At(PAST_FIRST_WALL),
            1500,
        ),
        Leg::new(
            "the first-wall scene",
            Goal::Until(Cond::removed(FIRST_WALL)),
            3000,
        )
        .must(Cond::seen(FIRST_WALL_SCENE)),
        Leg::reach("before the troll house's door", Place::At(BEFORE_DOOR), 900),
        Leg::custom("through the troll house's door", "inside", 600),
        Leg::new(
            "to Setup_001",
            Goal::Reach {
                to: Place::thing(SETUP_001),
                within: Some(6.0),
            },
            900,
        ),
        Leg::new(
            "Setup_001",
            Goal::EndGroup {
                set: None,
                members: TROLLS.iter().map(|s| (*s).to_owned()).collect(),
                except: Vec::new(),
                until: Some(Cond::removed(SETUP_001)),
                home: None,
            },
            9000,
        ),
        Leg::new(
            "past the spike gate to the bombs",
            Goal::Reach {
                to: Place::thing(BOMBS),
                within: Some(3.0),
            },
            1500,
        ),
    ]
}

/// A kid at the door: the stick held toward the door's box (the router
/// sees the door's solid across the line) until it warps him into its
/// rooms, then let go until he stands there (below y -250).
pub fn inside(run: &mut Run, stops: &mut Vec<String>) -> Outcome {
    for _ in 0..600u32 {
        let at = run.hero().pivot;
        let push = if in_the_house(run) {
            Stick::new(0.0, 0.0)
        } else {
            run.bench.view = (DOOR.x - at.x).atan2(DOOR.z - at.z).to_degrees();
            run.bench.hold_view = true;
            Stick::new(0.0, 1.0)
        };
        step(run, stops, push, [false; 4]);
        if in_the_house(run) && run.hero().footing.supported {
            return Outcome::Reached {
                how: Reach::Planned,
                ratio: 1.0,
            };
        }
    }
    Outcome::Unmet {
        cond: format!("never in the house: {}", run.hero().pivot),
    }
}

/// The policy for 206's first stretch.
pub fn policy_206() -> Policy {
    Policy::default()
}

/// openspec AS.3202: level 206 from its start into the troll house,
/// through Setup_001 and past its spike gate on the test driver. The seed is the run's stream
/// (`GUAC_TEST_STREAM`, else 5489). At the end both trolls are gone and the
/// controller with its set; the quit's save made there resumes at hub
/// stage 2 with seven done and 206 not. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_way_through_the_troll_house_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "206 through the troll house",
        suite: "giants_level_206",
        test: "drive_lists::level_206s_way_through_the_troll_house_driven",
        seed,
    };
    let mut stops = Vec::new();
    let (mut run, mut session) = saved_run(&mut stops);
    let report = play_with(
        &mut run,
        &mut stops,
        &named,
        &into_the_troll_house(),
        policy_206(),
        &mut |piece, run, stops| {
            assert_eq!(piece, "inside");
            inside(run, stops)
        },
        &mut |run, _| serve(run, &mut session),
    );
    assert_passed(&report, &named, &run);
    for t in TROLLS {
        assert!(run.vm.removed(run.placement(t)), "{t} beaten");
    }
    assert!(
        run.vm.removed(run.placement(SETUP_001)),
        "its set taken off"
    );
    let (gate, _) = run.placed(SPIKE_GATE);
    let lowered = run
        .vm
        .placement_of(gate)
        .and_then(|id| run.vm.behaviour(id))
        .is_some_and(|b| b.starts_with("spikes in down position"));
    assert!(lowered, "the spike gate down");
    assert!(
        off_list_clean(&run),
        "{:#?}",
        guacamole::off_list::lines(&run.vm, LEVEL)
    );
    assert!(stops.is_empty(), "{stops:#?}");
    let (_, quit) = quit_save(&mut run, &mut session);
    println!("the quit's save: done {:?}", done_titles(&quit));
    assert_eq!(done_titles(&quit).len(), 7, "seven done");
    assert_eq!(
        story_save::resume(Some(&quit)),
        story_save::Resume::Hub("level_hub_2_stage_2".into())
    );
}
