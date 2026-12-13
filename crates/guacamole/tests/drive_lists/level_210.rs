//! Level 210's list for the test driver (openspec AS.2850), from the level's
//! own start to the terrace the first fight's jump pad throws him onto.

use guac_drive::{Cond, Goal, Health, Leg, Outcome, Place, Policy, Reach};
use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use std::cell::RefCell;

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

/// House Left_3's door, whose box warps him into the room the card gate
/// stands in, and the street east of it.
const LEFT_3: &str = "Interior_controller_First_Village_Left_3";
const EAST_OF_LEFT_3: Vec3 = Vec3::new(61.0, -15.5, -200.6);
/// 2 m east of the card gate's player, inside his talk's reach.
const BY_THE_CARD_PLAYER: Vec3 = Vec3::new(374.9, -300.2, 212.9);
/// East of the room's spike gate, past the room's tables.
const BY_THE_CARD_GATE: Vec3 = Vec3::new(372.0, -300.2, 220.5);
/// Where `Key Spawner(5)` puts the room key, behind the spike gate.
const ROOM_KEY: Vec3 = Vec3::new(356.5, -300.2, 218.3);
/// Where the room sets him down from any of the three doors that share it.
const ROOM_DOOR: Vec3 = Vec3::new(398.9, -300.2, 211.0);
/// 3 m north of the town square's post, inside its talk range.
const AT_SQUARE_POST: Vec3 = Vec3::new(73.2, -15.5, -206.7);
/// Where `Key Spawner(4)` puts the terrace key, behind the fences the
/// square's post's swap spawns.
const TERRACE_KEY: Vec3 = Vec3::new(30.9, -9.5, -209.3);
/// The terrace's south-east corner, over the street's drop.
const OFF_THE_TERRACE: Vec3 = Vec3::new(40.0, -15.5, -236.0);
/// The east gate's two locks are 3.6 m apart along it: he stands before each.
const BEFORE_LOCK_1: Vec3 = Vec3::new(103.5, -15.5, -230.5);
const BEFORE_LOCK_2: Vec3 = Vec3::new(103.5, -15.5, -225.5);

/// Past Setup_001 (the first seven legs of [`to_the_terrace`]): into house
/// Left_3, the card gate's game played to a win by a strong player (a loss's
/// replay played again on the next seed, [`strong_till_won`]), the room key taken out
/// to the street, the square's post swapped flat, the pad to the terrace,
/// its fences broken and its key taken, and both keys turned in the east
/// gate, which opens.
fn to_the_east_gate() -> Vec<Leg> {
    let mut legs: Vec<Leg> = to_the_terrace().into_iter().take(7).collect();
    let terrace: Vec<Leg> = to_the_terrace().into_iter().skip(7).collect();
    legs.extend([
        Leg::reach("to house Left_3's door", Place::At(EAST_OF_LEFT_3), 1200),
        Leg::custom("into house Left_3", "into the room", 600),
        Leg::new(
            "to the card gate's player",
            Goal::Reach {
                to: Place::At(BY_THE_CARD_PLAYER),
                within: Some(1.0),
            },
            900,
        ),
        Leg::custom("the card gate's game won", "card gate", 80_000),
        Leg::new(
            "the card gate's watcher",
            Goal::Until(Cond::removed(GATE_WATCHER)),
            300,
        ),
        Leg::new(
            "by the card gate",
            Goal::Reach {
                to: Place::At(BY_THE_CARD_GATE),
                within: Some(1.5),
            },
            900,
        ),
        Leg::new(
            "the room key",
            Goal::Reach {
                to: Place::At(ROOM_KEY),
                within: Some(1.5),
            },
            900,
        ),
        Leg::new(
            "back to the room's door",
            Goal::Reach {
                to: Place::At(ROOM_DOOR),
                within: Some(1.5),
            },
            1200,
        ),
        Leg::custom("out of the house", "out of the room", 600),
        Leg::reach("to the square's post", Place::At(AT_SQUARE_POST), 900),
        Leg::custom("the square's post", "square post", 3000),
    ]);
    legs.extend(terrace);
    legs.extend([
        Leg::custom("the terrace's fences", "fences", 3000),
        Leg::new(
            "the terrace key",
            Goal::Reach {
                to: Place::At(TERRACE_KEY),
                within: Some(2.0),
            },
            900,
        ),
        Leg::custom("down off the terrace", "off the terrace", 900),
        Leg::reach(
            "round the end house's door again",
            Place::At(PAST_END_HOUSE),
            900,
        ),
        Leg::new(
            "the east gate's first lock",
            Goal::Press {
                at: Place::At(BEFORE_LOCK_1),
                within: 1.5,
                button: 3,
                mash: false,
                until: Cond::Local(EAST_GATE.into(), "keys turned".into(), 1),
            },
            1500,
        ),
        Leg::new(
            "the east gate's second lock",
            Goal::Press {
                at: Place::At(BEFORE_LOCK_2),
                within: 1.5,
                button: 3,
                mash: false,
                until: Cond::is(EAST_GATE, "done"),
            },
            1500,
        ),
    ]);
    legs
}

/// `legs` played on the test driver from [`saved_run`]'s start, the story's
/// session served every step and the TV's modal answering a question yes
/// once it has been up 90 steps; the run, its session and the report.
fn driven(
    stops: &mut Vec<String>,
    named: &Named<'_>,
    legs: &[Leg],
) -> (Run, RefCell<Session>, guac_drive::Report) {
    let (mut run, session) = saved_run(stops);
    let session = RefCell::new(session);
    let mut up = 0u32;
    let report = play_with(
        &mut run,
        stops,
        named,
        legs,
        policy_210(),
        &mut |piece, run, stops| east_gate_piece(piece, run, stops, &session),
        &mut |run, _| {
            serve(run, &mut session.borrow_mut());
            up = answer_after(run, up, 90);
        },
    );
    (run, session, report)
}

/// The custom pieces of [`to_the_east_gate`], the story's `session` served
/// through the card game as every step serves it.
fn east_gate_piece(
    piece: &str,
    run: &mut Run,
    stops: &mut Vec<String>,
    session: &RefCell<Session>,
) -> Outcome {
    match piece {
        "terrace" => up_onto_the_terrace(run, stops),
        "into the room" => {
            let door = run.at(LEFT_3);
            for _ in 0..380u32 {
                let at = run.hero().pivot;
                run.bench.view = (door.x - at.x).atan2(door.z - at.z).to_degrees();
                run.bench.hold_view = true;
                step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
                if run.hero().pivot.y < -250.0 {
                    for _ in 0..200 {
                        still(run, stops, [false; 4]);
                    }
                    return Outcome::Reached {
                        how: Reach::Planned,
                        ratio: 1.0,
                    };
                }
            }
            Outcome::Unmet {
                cond: format!("never in the room: {}", run.hero().pivot),
            }
        }
        "card gate" => {
            let seed = stream_seed(None);
            let sitting = card_gate_sitting(run, stops, &strong_till_won(seed), &mut |run| {
                serve(run, &mut session.borrow_mut());
            });
            if sitting.won() {
                Outcome::Reached {
                    how: Reach::Planned,
                    ratio: 1.0,
                }
            } else {
                Outcome::Unmet {
                    cond: format!("the card gate's game not won: {:?}", sitting.games),
                }
            }
        }
        "out of the room" => {
            for _ in 0..380u32 {
                run.bench.view = 45.0;
                run.bench.hold_view = true;
                step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
                if run.hero().pivot.y > -100.0 {
                    for _ in 0..200 {
                        still(run, stops, [false; 4]);
                    }
                    return Outcome::Reached {
                        how: Reach::Planned,
                        ratio: 1.0,
                    };
                }
            }
            Outcome::Unmet {
                cond: format!("never out of the room: {}", run.hero().pivot),
            }
        }
        "square post" => {
            let before = global(run, "Global_World_State");
            let mut asked = 0;
            for k in 0..3000u32 {
                asked = answer_after(run, asked, 90);
                let tri = k % 20 == 10
                    && cutscene_name(run).is_none()
                    && !guacamole::anchors::scene_holds(&run.vm);
                still(run, stops, [false, false, false, tri]);
                if global(run, "Global_World_State") != before
                    && cutscene_name(run).is_none()
                    && !guacamole::anchors::scene_holds(&run.vm)
                {
                    return Outcome::Reached {
                        how: Reach::Planned,
                        ratio: 1.0,
                    };
                }
            }
            Outcome::Unmet {
                cond: "the square's post never swapped".into(),
            }
        }
        "to the bomb" => {
            // The flat world's fence stands between the bomb post and the
            // bomb: a kid steering at the bomb, swinging once it holds him.
            let (mut last, mut held) = (run.hero().pivot, 0u32);
            for k in 0..3000u32 {
                let at = run.hero().pivot;
                let bomb = run
                    .world
                    .clones()
                    .into_iter()
                    .filter(|h| !run.world.removed(*h) && run.world.name(*h) == BOMB)
                    .find_map(|h| run.world.actor(h).map(|a| a.position));
                let Some(bomb) = bomb else {
                    step(run, stops, Stick::new(0.0, 0.0), [false; 4]);
                    continue;
                };
                if Vec3::new(bomb.x - at.x, 0.0, bomb.z - at.z).length() < 3.0 {
                    return Outcome::Reached {
                        how: Reach::Planned,
                        ratio: 1.0,
                    };
                }
                run.bench.view = (bomb.x - at.x).atan2(bomb.z - at.z).to_degrees();
                run.bench.hold_view = true;
                held = if at.distance(last) < 0.02 {
                    held + 1
                } else {
                    0
                };
                last = at;
                let swing = held > 10 && k % 20 == 0;
                let push = if swing { 0.0 } else { 1.0 };
                step(
                    run,
                    stops,
                    Stick::new(0.0, push),
                    [swing, false, false, false],
                );
            }
            Outcome::Unmet {
                cond: format!("never by the bomb: {}", run.hero().pivot),
            }
        }
        "fences" | "Setup_002's fence" => {
            // A kid steering at what's behind them, swinging once one holds
            // him: the router plans no way through a fence. The terrace's
            // end when no fence stands; Setup_002's, two sections across its
            // ground, once he's through the gap he broke.
            let terrace = piece == "fences";
            let goal = if terrace {
                TERRACE_KEY
            } else {
                SETUP_002_GROUND
            };
            let (mut last, mut held) = (run.hero().pivot, 0u32);
            for k in 0..2800u32 {
                let fences = run
                    .world
                    .clones()
                    .into_iter()
                    .filter(|h| !run.world.removed(*h) && run.world.name(*h) == FENCE)
                    .count();
                let at = run.hero().pivot;
                let through =
                    !terrace && Vec3::new(goal.x - at.x, 0.0, goal.z - at.z).length() < 2.0;
                if (terrace && fences == 0) || through {
                    return Outcome::Reached {
                        how: Reach::Planned,
                        ratio: 1.0,
                    };
                }
                run.bench.view = (goal.x - at.x).atan2(goal.z - at.z).to_degrees();
                run.bench.hold_view = true;
                held = if at.distance(last) < 0.02 {
                    held + 1
                } else {
                    0
                };
                last = at;
                let swing = held > 10 && k % 20 == 0;
                let push = if swing { 0.0 } else { 1.0 };
                step(
                    run,
                    stops,
                    Stick::new(0.0, push),
                    [swing, false, false, false],
                );
            }
            Outcome::Unmet {
                cond: "a fence stands".into(),
            }
        }
        "off the terrace" => {
            // The street is a drop below its south edge, which the router
            // doesn't plan: a kid walks off it.
            for k in 0..800u32 {
                let at = run.hero().pivot;
                let to = if k < 300 && at.distance(OFF_THE_TERRACE) > 1.5 {
                    OFF_THE_TERRACE
                } else {
                    PAST_END_HOUSE
                };
                run.bench.view = (to.x - at.x).atan2(to.z - at.z).to_degrees();
                run.bench.hold_view = true;
                step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
                if run.hero().footing.supported && run.hero().pivot.y < -14.0 {
                    return Outcome::Reached {
                        how: Reach::Planned,
                        ratio: 1.0,
                    };
                }
            }
            Outcome::Unmet {
                cond: format!("still on the terrace: {}", run.hero().pivot),
            }
        }
        other => panic!("no piece {other}"),
    }
}

/// openspec AS.2856: past Setup_001 on the test driver, the east gate
/// (`Door_Template_Skylanders_2(1)`, id 2) takes two keys, the room key from
/// behind house Left_3's card gate (its game's win stood in: the TV's card
/// game plays only in a `played-card-games` build; stand-in ledger
/// `dev-entry`) and the terrace's from behind the fences the square's post
/// spawns; both turned, it opens and Setup_002's controller wakes. A quit
/// there with the keys spent resumes at hub stage 1, 210 not done. The seed
/// is the run's stream (`GUAC_TEST_STREAM`, else 5489). Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_east_gate_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "210 to the east gate",
        suite: "giants_level_210",
        test: "drive_lists::level_210s_east_gate_driven",
        seed,
    };
    let mut stops = Vec::new();
    let (mut run, session, report) = driven(&mut stops, &named, &to_the_east_gate());
    assert_passed(&report, &named, &run);
    let door = run.placement(EAST_GATE);
    let locals = |v: &str| run.vm.local(door, v).map(|v| run.vm.value(v));
    assert_eq!(locals("locks on door"), Some(Value::Int(2)));
    assert_eq!(locals("locks openned"), Some(Value::Int(2)));
    assert!(!run.vm.asleep(run.placement("Setup_002_Controller")));
    assert!(stops.is_empty(), "{stops:#?}");
    let (_, quit) = quit_save(&mut run, &mut session.borrow_mut());
    assert!(
        !story_save::done(&quit, "Level_210_Wilikins"),
        "210 not done"
    );
    assert_eq!(
        story_save::resume(Some(&quit)),
        story_save::Resume::Hub("level_hub_2_stage_1".into())
    );
}

/// Setup_002's trigger west of its swappers, which its controller wakes
/// once the east gate is open.
const SETUP_002_TRIGGER: Vec3 = Vec3::new(132.0, -15.5, -227.0);
/// The middle of Setup_002's ground, among its swappers.
const SETUP_002_GROUND: Vec3 = Vec3::new(150.0, -15.5, -227.0);

/// Past the east gate ([`to_the_east_gate`]): Setup_002's trigger, the fire
/// Chompy's reveal, and its foes beaten, the reveal's fire Chompy, the fire
/// Chompies its swappers spawn and the Tree Rex.
fn through_setup_002() -> Vec<Leg> {
    let mut legs = to_the_east_gate();
    legs.extend([
        Leg::new(
            "to Setup_002's trigger",
            Goal::Reach {
                to: Place::At(SETUP_002_TRIGGER),
                within: Some(2.0),
            },
            1500,
        ),
        Leg::new(
            "the fire Chompy's reveal",
            Goal::Until(Cond::removed(REVEAL)),
            1500,
        )
        .must(Cond::seen(REVEAL_SCENE)),
        // Zone 2's switch west of the trigger (`Turn_on_Zone_2`) puts a
        // flat-world fence on the fight's ground.
        Leg::custom("Setup_002's fence", "Setup_002's fence", 3000),
        Leg::new(
            "Setup_002",
            Goal::EndGroup {
                set: None,
                members: guacamole::level_210::WAY_2
                    .placements
                    .iter()
                    .chain(guacamole::level_210::WAY_2.clones)
                    .map(|s| (*s).to_owned())
                    .collect(),
                except: Vec::new(),
                // Its foes gone: the controller removes itself as it wakes
                // them, so its removal ends nothing (the as-210-way2 lane).
                until: None,
                home: Some(Place::At(SETUP_002_GROUND)),
            },
            6000,
        ),
    ]);
    legs
}

/// openspec AS.2946: past the east gate on the test driver, Setup_002's
/// trigger plays the fire Chompy's reveal, and the reveal's fire Chompy,
/// the swappers' fire Chompies and the Tree Rex are beaten, its controller
/// gone. The seed is the run's stream (`GUAC_TEST_STREAM`, else 5489).
/// Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_setup_002_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "210 through Setup_002",
        suite: "giants_level_210",
        test: "drive_lists::level_210s_setup_002_driven",
        seed,
    };
    let mut stops = Vec::new();
    let (run, _session, report) = driven(&mut stops, &named, &through_setup_002());
    assert_passed(&report, &named, &run);
    let fight = report.leg("Setup_002").expect("its leg");
    println!(
        "Setup_002: fought {:?}, lost {:.0}, fed {}, health at the end {:?}",
        fight.fought,
        fight.lost,
        fight.fed,
        run.health()
    );
    // Its foes met and fought, not walked past: the controller is gone as
    // it wakes them, so a leg ending on its removal fought nothing.
    assert!(!fight.fought.is_empty(), "{fight:?}");
    assert!(run.vm.removed(run.placement(SETUP_002)));
    assert!(stops.is_empty(), "{stops:#?}");
}

/// Setup_002's post, faced from its front (it answers a press only within
/// its 120° field of view, `WorldSwapper.ai`).
const BEFORE_SETUP_002_POST: Vec3 = Vec3::new(141.7, -15.5, -229.5);
/// North of Setup_003's first trigger, among the magnets' line.
const AMONG_THE_MAGNETS: Vec3 = Vec3::new(210.5, -15.5, -210.0);
/// The bomb post (`WorldSwapper(10)`), faced from its front.
const BEFORE_BOMB_POST: Vec3 = Vec3::new(211.1, -15.5, -187.2);
/// The flat world's bomb, which the bomb post's swapper (`Swapping_Bomb`)
/// spawns.
const BOMB: &str = "bomb_templ8(1)";
/// The wall across the way to Setup_003's first Chompies.
const BOMB_WALL: &str = "Breakable_StoneWall_3(3)";

/// Past Setup_002 ([`through_setup_002`]): real by its post (the flat
/// world's bridge east is a cut-out a kid can't cross), Setup_003's first
/// trigger, north up the magnets' line to the bomb post, flat by it, and to
/// the bomb its swapper spawns behind the flat world's fence.
fn to_the_bomb() -> Vec<Leg> {
    let mut legs = through_setup_002();
    legs.extend([
        Leg::new(
            "to Setup_002's post",
            Goal::Reach {
                to: Place::At(BEFORE_SETUP_002_POST),
                within: Some(1.0),
            },
            1500,
        ),
        Leg::custom("Setup_002's post", "square post", 3000),
        Leg::new(
            "to Setup_003's first trigger",
            Goal::Reach {
                to: Place::thing("Setup_003_Trigger(1)"),
                within: Some(2.0),
            },
            2500,
        ),
        Leg::reach("up the magnets' line", Place::At(AMONG_THE_MAGNETS), 2500),
        Leg::new(
            "to the bomb post",
            Goal::Reach {
                to: Place::At(BEFORE_BOMB_POST),
                within: Some(1.0),
            },
            2500,
        ),
        Leg::custom("the bomb post", "square post", 3000),
        Leg::custom("to the bomb", "to the bomb", 3000),
    ]);
    legs
}

/// openspec AS.2948: past Setup_002 on the test driver, to the bomb by the
/// way the zone switches leave: Setup_002's fence broken, real by its post,
/// Setup_003's first trigger woken, flat by the bomb post and the bomb
/// reached through the fence before it. Where the list ends a kid is held:
/// the bomb takes his push and stops (AS.2952), so the wall stands. The
/// seed is the run's stream (`GUAC_TEST_STREAM`, else 5489). Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_way_to_the_bomb_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "210 to the bomb",
        suite: "giants_level_210",
        test: "drive_lists::level_210s_way_to_the_bomb_driven",
        seed,
    };
    let mut stops = Vec::new();
    let (run, _session, report) = driven(&mut stops, &named, &to_the_bomb());
    assert_passed(&report, &named, &run);
    let controller = run.placement("Setup_003_Controller");
    assert_eq!(
        run.vm.behaviour(controller),
        Some("check 2nd trigger"),
        "Setup_003's first trigger"
    );
    assert_eq!(global(&run, "Global_World_State"), Some(Value::Int(1)));
    assert!(!run.vm.removed(run.placement(BOMB_WALL)), "the wall stands");
    assert!(stops.is_empty(), "{stops:#?}");
}
