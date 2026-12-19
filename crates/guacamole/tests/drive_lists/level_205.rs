//! Level 205's lists for the test driver (openspec AV.22), beside the old
//! walks they mean to replace; today's functions reached through `super::`.

use guac_drive::{Axis, Cond, Goal, Health, Leg, Outcome, Place, Policy, Reach};
use guac_motion::seam::Vec3;

use super::common::drive::{Named, assert_passed, play_with};
use super::*;

/// The cannon pushed along its track by its face on `heading` until
/// `until`.
fn push(name: &'static str, heading: f32, until: Cond) -> Leg {
    Leg::new(
        name,
        Goal::Push {
            block: PUSH_CANNON.into(),
            heading,
            until,
        },
        3000,
    )
}

/// From Setup_003's end to Setup_004's wait on the town's block: the gate's
/// pirate's intro wakes the cannon; the cannon west and fired at the
/// lever's wall (today's `fire_at`); east until it rests short of the
/// unturned turntable; the lever; east over the turntable and fired at the
/// cell's wall; the jailed pirate's scene (today's stand-in loop); through
/// the gate's pirate's gate; Setup_004's first fights. `by` is where the
/// old walk stood for the gate's pirate's intro, `door` the gate's door.
fn setup_004_first(by: Vec3, door: Vec3) -> Vec<Leg> {
    vec![
        Leg::new(
            "to the gate's pirate",
            Goal::Reach {
                to: Place::At(by),
                within: Some(4.0),
            },
            3000,
        ),
        Leg::until(
            "his intro wakes the cannon",
            Cond::All(vec![
                Cond::starts(PUSH_CANNON, "1."),
                Cond::Local(GATE_PIRATE.into(), "speakerinit".into(), 1),
            ]),
            1500,
        )
        .must(Cond::seen("Gate Pirate Intro")),
        push(
            "the cannon west",
            -90.0,
            Cond::Beyond(PUSH_CANNON.into(), Axis::X, -34.0, true),
        ),
        Leg::custom("the lever's wall", "fire at the lever's wall", 3000),
        push(
            "east, short of the turntable",
            90.0,
            Cond::All(vec![
                Cond::Moved(PUSH_CANNON.into(), 3.0),
                Cond::Rests(PUSH_CANNON.into(), 120),
            ]),
        )
        .must(Cond::Beyond(PUSH_CANNON.into(), Axis::X, -22.0, true)),
        Leg::new(
            "the lever",
            Goal::Press {
                at: Place::thing(LEVER),
                within: 3.0,
                button: 3,
                mash: false,
                until: Cond::is(LEVER, "finallydone"),
            },
            1500,
        ),
        push(
            "east over the turntable",
            90.0,
            Cond::Beyond(PUSH_CANNON.into(), Axis::X, -7.5, false),
        ),
        Leg::custom("the cell's wall", "fire at the cell's wall", 3000),
        Leg::custom("the jailed pirate's scene", "the jail", 3000),
        Leg::new(
            "to his gate",
            Goal::Reach {
                to: Place::thing("GatePirate_CollisionChecker"),
                within: Some(2.0),
            },
            6000,
        ),
        Leg::until(
            "through his gate",
            Cond::Local(GATE_PIRATE.into(), "speakerinit".into(), 5),
            3000,
        )
        .must(Cond::seen("Gate Pirate Outro"))
        .must(Cond::HeroBeyond(Axis::Z, door.z, true)),
        Leg::new(
            "Setup_004's first fights",
            Goal::EndGroup {
                set: None,
                members: SETUP_004_FOES.map(str::to_owned).to_vec(),
                except: Vec::new(),
                until: Some(Cond::is(
                    "Setup_004_Controller",
                    "check if pushblock is in place",
                )),
                home: Some(Place::thing("Setup_004_Trigger(1)")),
            },
            12_000,
        )
        .must(Cond::seen("IGC_Cyclops_Heavy"))
        .must(Cond::removed(SETUP_004_FOES[0]))
        .must(Cond::removed(SETUP_004_FOES[1]))
        .must(Cond::removed(SETUP_004_FOES[2])),
    ]
}

/// openspec AV.22: [`level_205s_way_on_from_setup_003s_end_ends_setup_004`]
/// on the test driver, as far as Setup_004's wait on the town's block. The
/// start is the old test's: today's walk to Setup_003's end (with Tree Rex
/// its spare) and Eruptor swapped back on. The seed is the run's stream
/// (`GUAC_TEST_STREAM`, else 5489).
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_way_on_from_setup_003s_end_to_setup_004s_block_driven() {
    let named = Named {
        list: "205 setup_004's first",
        suite: "giants_level_205",
        test: "drive_lists::level_205s_way_on_from_setup_003s_end_to_setup_004s_block_driven",
        seed: stream_seed(None),
    };
    let AtCali {
        at:
            AtSetup002sEnd {
                mut run,
                mut stops,
                mut scenes,
                mut trail,
                ..
            },
        ..
    } = on_to_setup_003s_end(Setup {
        spare: Some(TREE_REX),
        ..setup()
    });
    run.swap_back()
        .unwrap_or_else(|h| panic!("the swap back: {h}"));
    let pirate = run.at(GATE_PIRATE);
    let by = Vec3::new(pirate.x + 4.0, pirate.y, pirate.z + 10.0);
    let door = run.at("Door_Template(1)");
    let mut stood_in = 0u32;
    // What the list leaves and comes back past (openspec AS.3566): the
    // lever's turntable, behind him as he fights Setup_004's first, wakes
    // again as the fights bring him back.
    run.sleepers = Some(super::common::sleepers::Sleepers::of(&run));
    let report = play_with(
        &mut run,
        &mut stops,
        &named,
        &setup_004_first(by, door),
        Policy {
            health: Health::Fed {
                under: 0.5,
                to: 1.0,
                most: 20,
            },
            ..Policy::default()
        },
        &mut |piece, run, stops| {
            match piece {
                "fire at the lever's wall" => {
                    fire_at(run, stops, &mut scenes, &mut trail, LEVER_WALL);
                }
                "fire at the cell's wall" => {
                    fire_at(run, stops, &mut scenes, &mut trail, CELL_WALL);
                }
                "the jail" => {
                    for _ in 0..3000 {
                        if local_int(run, JAIL_SCENE, "speakerinit") == Some(7) {
                            break;
                        }
                        guacamole::level_205::jail_stand_in(&mut run.vm, &mut run.world, LEVEL);
                        if !scene_step(run, stops, &mut scenes, &mut stood_in) {
                            still(run, stops, [false; 4]);
                        }
                    }
                    assert_eq!(local_int(run, JAIL_SCENE, "speakerinit"), Some(7));
                    // Its scene plays in this piece's own steps, which the
                    // driver doesn't see.
                    assert!(
                        scenes.iter().any(|(_, n)| n == "Cage Pirate Intro"),
                        "{scenes:?}"
                    );
                }
                other => panic!("no piece {other}"),
            }
            Outcome::Reached {
                how: Reach::Planned,
                ratio: 1.0,
            }
        },
        &mut |run, _| {
            // What the old walks' scene steps do for a kid: a prompt
            // answered yes as the TV's modal answers it, the card house
            // stood in where no card game plays.
            if let Some(p) = guacamole::prompt::up(&run.vm, &run.world) {
                assert!(
                    run.with_host(|vm, host| guacamole::prompt::answer(vm, host, &p, true))
                        .unwrap_or_else(|h| panic!("the answer: {h}"))
                );
            }
            if !run.world.card_streams.plays_games() {
                guacamole::level_205::card_house_stand_in(&mut run.vm, &mut run.world, LEVEL);
            }
        },
    );
    assert_passed(&report, &named, &run);
    assert!(stops.is_empty(), "{stops:#?}");
    let sleepers = run.sleepers.take().unwrap();
    sleepers.print("205 from Setup_003's end to Setup_004's block");
    assert!(
        !sleepers.returns().is_empty(),
        "nothing it changed woke again"
    );
    // The lever comes back armed and turns the turntable again, its scene
    // not again: AS.3600 asks the original.
    let undone = sleepers.undone(&[
        ("205_Switch_For_Track.ai", "AS.3600"),
        ("205_FakePlate.ai", "AS.3600"),
        // A dealer whose game was played waits for a player again after its
        // sleep: AS.3603 asks the original whether that's its rematch.
        ("CardPirate_Template.ai", "AS.3603"),
    ]);
    assert!(undone.is_empty(), "{undone:#?}");
}
