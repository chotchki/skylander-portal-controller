//! Level 208's lists for the test driver (openspec AV.22), beside the old
//! walks they mean to replace; today's functions reached through `super::`.

use guac_drive::{Cond, Goal, Health, Leg, Outcome, Place, Policy, Reach};

use super::common::drive::{Named, assert_passed, play};
use super::*;

/// Setup_004 from its first trigger to the jump pads: the yard's floor
/// fought as one group (the level's own set less its two ledge bombers),
/// the bombers by today's `beat_the_bombers`, the pads waited on.
fn setup_004() -> Vec<Leg> {
    vec![
        Leg::until(
            "its set-up scene",
            Cond::is(SETUP_004_CONTROLLER, "circling chompies - set up scene"),
            300,
        ),
        Leg::new(
            "down past the blocker",
            Goal::Reach {
                to: Place::thing("Setup_004_Trigger(2)"),
                within: Some(2.0),
            },
            4000,
        ),
        Leg::new(
            "the yard's floor",
            Goal::EndGroup {
                set: Some("Setup_004_Enemies".into()),
                members: Vec::new(),
                except: SETUP_004_LEDGE.map(str::to_owned).to_vec(),
                until: None,
                home: Some(Place::thing("Setup_004_Trigger(2)")),
            },
            18_000,
        ),
        Leg::custom("the ledge's bombers", "beat_the_bombers", 6000),
        Leg::until(
            "the pads come on",
            Cond::All(vec![
                Cond::removed(SETUP_004_CONTROLLER),
                Cond::removed(PADS_ACTIVATOR),
                Cond::awake(PAD_4),
                Cond::awake(PAD_5),
            ]),
            900,
        ),
    ]
}

/// The policy for 208's yards: fed under half his health back to full, 20
/// times a leg at most.
fn policy_208() -> Policy {
    Policy {
        health: Health::Fed {
            under: 0.5,
            to: 1.0,
            most: 20,
        },
        ..Policy::default()
    }
}

/// openspec AV.22: [`level_208s_setup_004_with_a_melee_hero`] on the test
/// driver. The start is the old test's: Ninjini joined at the level's
/// start, the intro waited out, set down at Setup_004's first trigger (the
/// test's put, not the driver's). The seed is the run's stream
/// (`GUAC_TEST_STREAM`, else 5489).
#[test]
#[ignore = "reads the Giants dump"]
fn level_208s_setup_004_with_a_melee_hero_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "208 setup_004",
        suite: "giants_level_208",
        test: "drive_lists::level_208s_setup_004_with_a_melee_hero_driven",
        seed,
    };
    let mut stops = Vec::new();
    let mut run = joined_208_on(Some(NINJINI), None, &mut stops);
    for k in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        if k > 200 && scene_of(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    let first = run.at("Setup_004_Trigger(1)");
    run.put(first, 0.0);
    let full = run.health().expect("his health");
    let report = play(
        &mut run,
        &mut stops,
        &named,
        &setup_004(),
        policy_208(),
        &mut |piece, run, stops| {
            assert_eq!(piece, "beat_the_bombers");
            let b = beat_the_bombers(run, stops, full);
            println!("the bombers: {b:?}");
            Outcome::Reached {
                how: Reach::Planned,
                ratio: 1.0,
            }
        },
    );
    assert_passed(&report, &named, &run);
    assert!(stops.is_empty(), "{stops:#?}");
}
