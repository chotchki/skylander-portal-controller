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
    driven_on(setup(), policy_210(), stops, named, legs)
}

/// [`driven`] on another setup (a figure, a stream) and policy.
fn driven_on(
    with: Setup,
    policy: Policy,
    stops: &mut Vec<String>,
    named: &Named<'_>,
    legs: &[Leg],
) -> (Run, RefCell<Session>, guac_drive::Report) {
    let seed = stream_seed(with.stream);
    let (mut run, session) = saved_run_with(with, stops);
    let session = RefCell::new(session);
    let mut up = 0u32;
    let mut was = run.hero().pivot;
    let report = play_with(
        &mut run,
        stops,
        named,
        legs,
        policy,
        &mut |piece, run, stops| east_gate_piece(piece, run, stops, &session, seed),
        &mut |run, _| {
            serve(run, &mut session.borrow_mut());
            up = answer_after(run, up, 90);
            let at = run.hero().pivot;
            if at.y < -25.0 && at.distance(was) > 4.0 {
                SET_BACKS.set(SET_BACKS.get() + 1);
            }
            was = at;
        },
    );
    (run, session, report)
}

/// The custom pieces of [`to_the_east_gate`], the story's `session` served
/// through the card game as every step serves it; `seed` the run's stream,
/// which the card gate's strong player draws from too, so a run replays from
/// its printed seed whatever `GUAC_TEST_STREAM` holds.
fn east_gate_piece(
    piece: &str,
    run: &mut Run,
    stops: &mut Vec<String>,
    session: &RefCell<Session>,
    seed: u32,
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
        "reveal played" | "reveal skipped" => {
            // Walking at Setup_002's trigger until the fire Chompy's reveal
            // comes up; the skipping kid presses Triangle once it has been
            // up 30 steps, every 20 after. Done once it's down and its
            // controller gone.
            let skip = piece == "reveal skipped";
            let mut up: Option<u32> = None;
            for k in 0..4000u32 {
                let on = cutscene_name(run).as_deref() == Some(REVEAL_SCENE);
                if on && up.is_none() {
                    up = Some(k);
                }
                if let Some(u) = up
                    && !on
                    && !guacamole::anchors::scene_holds(&run.vm)
                    && run.vm.removed(run.placement(REVEAL))
                {
                    println!("{piece}: up {} steps", k - u);
                    return Outcome::Reached {
                        how: Reach::Planned,
                        ratio: 1.0,
                    };
                }
                match up {
                    None => {
                        let at = run.hero().pivot;
                        let to = SETUP_002_TRIGGER;
                        run.bench.view = (to.x - at.x).atan2(to.z - at.z).to_degrees();
                        run.bench.hold_view = true;
                        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
                    }
                    Some(u) => {
                        let tri = skip && k - u >= 30 && (k - u) % 20 == 10;
                        still(run, stops, [false, false, false, tri]);
                    }
                }
            }
            Outcome::Unmet {
                cond: format!("the reveal never ended: up {up:?}"),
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
        "the bomb to the walls" => bomb_to_the_walls(run, stops),
        "the bomb on him" => bomb_on_him(run, stops),
        "swapped twice where it lay" => swapped_twice_where_it_lay(run, stops),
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
        "swap at the lift post" => swap_at_the_lift_post(run, stops),
        "down the lift" => down_the_lift(run, stops),
        "the crushers as a kid" => crushers_as_a_kid(run, stops, seed),
        other => panic!("no piece {other}"),
    }
}

/// openspec AS.2856: past Setup_001 on the test driver, the east gate
/// (`Door_Template_Skylanders_2(1)`, id 2) takes two keys, the room key from
/// behind house Left_3's card gate (its game played to a win by 205's card
/// driver, AS.2945) and the terrace's from behind the fences the square's post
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

/// The reveal's leg, in steps: played more than this (250 on stream 5489,
/// 2026-12-13), skipped fewer than the other (73: Triangle at 40 steps up).
const PLAYED_REVEAL_AT_LEAST: u32 = 200;
const SKIPPED_REVEAL_AT_MOST: u32 = 120;

/// Setup_002's post, faced from its front (it answers a press only within
/// its 120° field of view, `WorldSwapper.ai`).
const BEFORE_SETUP_002_POST: Vec3 = Vec3::new(141.7, -15.5, -229.5);
/// North of Setup_003's first trigger, among the magnets' line.
const AMONG_THE_MAGNETS: Vec3 = Vec3::new(210.5, -15.5, -210.0);
/// The bomb post (`WorldSwapper(10)`), faced from its front.
const BEFORE_BOMB_POST: Vec3 = Vec3::new(211.1, -15.5, -187.2);
/// The bomb post itself.
const BOMB_POST: Vec3 = Vec3::new(214.1, -15.5, -186.6);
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

/// The bomb's place as a kid finds it, if it's in (the bomb post's
/// swapper makes one at a time).
fn the_bomb(run: &Run) -> Option<(Vec3, Vec3)> {
    run.world
        .clones()
        .into_iter()
        .filter(|h| !run.world.removed(*h) && run.world.name(*h) == BOMB)
        .find_map(|h| run.world.actor(h).map(|a| (a.position, a.velocity)))
}

/// Which bomb is in, by its clone (a burst one can be made again within
/// the step).
fn bomb_id(run: &Run) -> Option<String> {
    run.world
        .clones()
        .into_iter()
        .find(|h| !run.world.removed(*h) && run.world.name(*h) == BOMB)
        .map(|h| format!("{h:?}"))
}

/// One step steering at `to` along the ground, or standing with none.
fn steer_at(run: &mut Run, stops: &mut Vec<String>, to: Option<Vec3>) {
    let at = run.hero().pivot;
    if std::env::var_os("GUAC_BOMB_TRAIL").is_some() {
        eprintln!(
            "steer at {at:?} to {to:?} bomb {:?}",
            the_bomb(run).map(|b| b.0)
        );
    }
    let to = to.map(|to| by_the_corridor(at, to));
    match to {
        Some(to)
            if Vec3::new(to.x - at.x, 0.0, to.z - at.z).length() > 0.4 && !by_the_cave_door(to) =>
        {
            run.bench.view = (to.x - at.x).atan2(to.z - at.z).to_degrees();
            run.bench.hold_view = true;
            // Held still on the way (the flat world's fence, back after
            // each swap): a swing every 20 steps, as at the first bomb.
            let held = HELD.with(|h| {
                let (last, n) = h.get();
                let n = if at.distance(last) < 0.02 { n + 1 } else { 0 };
                h.set((at, n));
                n
            });
            let swing = held > 10 && held.is_multiple_of(20);
            let push = if swing { 0.0 } else { 1.0 };
            step(
                run,
                stops,
                Stick::new(0.0, push),
                [swing, false, false, false],
            );
        }
        _ => still(run, stops, [false; 4]),
    }
}

/// The way between the bomb post's spawn and Setup_003's wall a hero
/// walks, north to south (the corridor's middle by the magnets).
const CORRIDOR: [(f32, f32); 4] = [
    (202.3, -178.0),
    (208.9, -190.9),
    (212.5, -203.5),
    (210.5, -216.0),
];

/// How near a corridor mark counts as reached, metres: three of the four
/// are a magnet's own place (`Bomb_Magnet` 3, 4 and 5), and something there
/// holds a hero about 2.04 m off it (stream 2 stood 2.04 m from
/// (208.9, -190.9) for 6,000 steps under a 2.0 m mark, the as-210-way5 lane).
const CORRIDOR_REACHED: f32 = 2.6;

/// Where a hero at `at` steers to get to `to`: straight when they're near
/// the same stretch of the corridor, otherwise along it (walls cut the
/// straight line between its ends).
fn by_the_corridor(at: Vec3, to: Vec3) -> Vec3 {
    let p = |(x, z): (f32, f32)| Vec3::new(x, at.y, z);
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let nearest = |q: Vec3| {
        (0..CORRIDOR.len())
            .min_by(|i, j| flat(p(CORRIDOR[*i]), q).total_cmp(&flat(p(CORRIDOR[*j]), q)))
            .unwrap_or(0)
    };
    let (from, goal) = (nearest(at), nearest(to));
    if from.abs_diff(goal) < 1 || flat(at, to) < 10.0 {
        return to;
    }
    let toward = if goal > from { from + 1 } else { from - 1 };
    // Already between his nearest mark and the next one toward the goal
    // (nearer that next mark than his own mark is): on to it, not back
    // (stream 2 walked back to the third magnet from (204, -186) and stood
    // by it for 6,000 steps, the as-210-way5 lane).
    if flat(at, p(CORRIDOR[toward])) < flat(p(CORRIDOR[from]), p(CORRIDOR[toward]))
        || flat(at, p(CORRIDOR[from])) < CORRIDOR_REACHED
    {
        p(CORRIDOR[toward])
    } else {
        p(CORRIDOR[from])
    }
}

/// openspec AS.3143: a hero held just past [`CORRIDOR_REACHED`]'s old 2 m
/// from a mark on the way south (stream 2's spot, 2.04 m north-west of the
/// third magnet) steers on to the next mark, not on into the one he stands
/// by; one between the first mark and the next, nearer the first, goes on
/// to the next rather than back; one beyond the first, away from the next,
/// goes to the first.
#[test]
fn the_corridor_counts_a_magnets_mark_reached_where_it_holds_him() {
    let y = -15.5;
    let held = Vec3::new(207.4, y, -189.5);
    let south = Vec3::new(SETUP_003_WALL.0, y, SETUP_003_WALL.1);
    let next = Vec3::new(CORRIDOR[2].0, y, CORRIDOR[2].1);
    assert_eq!(by_the_corridor(held, south), next);
    let between = Vec3::new(205.0, y, -183.0);
    let second = Vec3::new(CORRIDOR[1].0, y, CORRIDOR[1].1);
    assert_eq!(by_the_corridor(between, south), second);
    let beyond = Vec3::new(200.0, y, -172.0);
    let first = Vec3::new(CORRIDOR[0].0, y, CORRIDOR[0].1);
    assert_eq!(by_the_corridor(beyond, south), first);
}

/// The magnets from the bomb post to Setup_003's wall, as the level lays
/// them (`Bomb_Magnet` 1 and 3-6's places). The second, by the first's wall
/// (`Breakable_StoneWall_3(1)`, the optional cave's door), pulls a bomb on
/// into that doorway, so a kid going south pushes past it.
const MAGNET_LINE: [(f32, f32); 5] = [
    (202.3, -175.9),
    (208.9, -190.9),
    (212.5, -203.5),
    (210.5, -216.0),
    (215.8, -224.9),
];
const LINE_WALL: (f32, f32) = (217.2, -173.5);
/// South of the post's spawn, then south-east of the first magnet: a way
/// round it beyond its pull's reach.
const ROUND_THE_FIRST: [(f32, f32); 2] = [(195.0, -185.0), (205.0, -187.0)];
/// The bomb's sphere's radius, metres (its solid at its script's scale 600).
const BOMB_RADIUS: f32 = 2.1;
const SETUP_003_WALL: (f32, f32) = (219.0, -225.5);

/// Where a kid pushes the bomb next: at the line's wall while it stands,
/// then at the line's next mark past the one the bomb is nearest.
fn next_mark(bomb: Vec3, line_open: bool) -> Vec3 {
    let v = |(x, z): (f32, f32)| Vec3::new(x, bomb.y, z);
    if !line_open {
        return v(LINE_WALL);
    }
    // West of the first magnet with the line open: round it to the south
    // first, outside its pull (a bomb it wakes on rolls east to the second
    // and on into the cave's doorway), then east past it.
    if bomb.x < ROUND_THE_FIRST[1].0 - 2.0 && bomb.z > ROUND_THE_FIRST[1].1 - 5.0 {
        let [south, east] = ROUND_THE_FIRST;
        return v(if bomb.z > south.1 + 1.0 { south } else { east });
    }
    // Past the first magnet (whose pull rolls a bomb east to the second,
    // into the doorway), at the third from the post.
    let marks: Vec<(f32, f32)> = MAGNET_LINE[1..]
        .iter()
        .copied()
        .chain([SETUP_003_WALL])
        .collect();
    let near = (0..marks.len())
        .min_by(|i, j| {
            let d = |k: usize| v(marks[k]).distance(bomb);
            d(*i).total_cmp(&d(*j))
        })
        .unwrap_or(0);
    // Short of the nearest one along the line: it; level with it or past it
    // (or within a metre and a half): the one after it.
    let last = marks.len() - 1;
    let after = (near + 1).min(last);
    let ahead = (v(marks[after]) - v(marks[near])).normalize_or_zero();
    let next = if near < last
        && ((bomb - v(marks[near])).dot(ahead) > -0.5 || v(marks[near]).distance(bomb) < 1.5)
    {
        after
    } else {
        near
    };
    v(marks[next])
}

/// Within the broken line wall's doorway, which takes a hero into the cave
/// (`Interior_controller_DoubleCave`).
fn by_the_cave_door(p: Vec3) -> bool {
    p.x > 214.0 && (p.z + 173.6).abs() < 6.0
}

/// A kid at the bomb post (`WorldSwapper(10)`) swapping the world twice:
/// walked to its front, turned to it, Triangle every 20 steps till the
/// world state changes, twice. The steps it took.
fn swap_twice_at_the_post(run: &mut Run, stops: &mut Vec<String>) -> u32 {
    BOMBS.with(|b| b.borrow_mut().swaps += 1);
    let mut k = 0;
    for _ in 0..900 {
        let at = run.hero().pivot;
        if Vec3::new(BEFORE_BOMB_POST.x - at.x, 0.0, BEFORE_BOMB_POST.z - at.z).length() < 0.8 {
            break;
        }
        steer_at(run, stops, Some(BEFORE_BOMB_POST));
        k += 1;
    }
    let at = run.hero().pivot;
    run.bench.view = (BOMB_POST.x - at.x).atan2(BOMB_POST.z - at.z).to_degrees();
    run.bench.hold_view = true;
    for _ in 0..8 {
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        k += 1;
    }
    for _ in 0..2 {
        let before = global(run, "Global_World_State");
        for j in 0..1500u32 {
            let tri = j % 20 == 10
                && cutscene_name(run).is_none()
                && !guacamole::anchors::scene_holds(&run.vm);
            still(run, stops, [false, false, false, tri]);
            k += 1;
            if global(run, "Global_World_State") != before
                && !guacamole::anchors::scene_holds(&run.vm)
            {
                break;
            }
        }
    }
    k
}

/// How a kid's bombs went ([`bomb_to_the_walls`]).
#[derive(Debug, Default)]
struct Bombs {
    /// Each push's step.
    pushes: Vec<u32>,
    /// Bombs gone (burst or lost) and bombs back in.
    gone: u32,
    back: u32,
    /// The step each wall came down.
    line_open: Option<u32>,
    setup_003_open: Option<u32>,
    /// Steps (by 60) a bomb at rest sat where only the doorway's side
    /// pushes it.
    in_the_doorway: u32,
    /// Times (by 30 steps) he stepped out from under a bomb sitting on him.
    under: u32,
    /// Times he swapped twice at the bomb post for a bomb held in the
    /// doorway or one three pushes didn't move.
    swaps: u32,
    /// Every 250 steps: the step, the bomb's place if in, the hero's.
    trail: Vec<(u32, Option<[i32; 3]>, [i32; 3])>,
}

thread_local! {
    static BOMBS: RefCell<Bombs> = RefCell::new(Bombs::default());
    /// Where [`steer_at`] last had him and for how many steps.
    static HELD: std::cell::Cell<(Vec3, u32)> = const { std::cell::Cell::new((Vec3::ZERO, 0)) };
    /// [`bomb_to_the_walls`] done once the line's wall is down and a bomb
    /// gone has come back (openspec AS.2952's verify), not at Setup_003's
    /// wall (AS.2960).
    static UP_TO_THE_LINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// openspec AS.2952: a kid with the bomb. He walks round it to its west
/// side, pushes it east at the magnets' line and runs after it, the
/// magnets (each awake only with a hero within 40 ft) rolling it on: the
/// first bomb bursts on the wall across the line (`Breakable_StoneWall_3(1)`),
/// the next, once the bomb post's swapper has made it again, rides the line
/// south to Setup_003's wall. Done once that wall is down.
fn bomb_to_the_walls(run: &mut Run, stops: &mut Vec<String>) -> Outcome {
    let line = run.placement("Breakable_StoneWall_3(1)");
    let wall = run.placement(BOMB_WALL);
    BOMBS.with(|b| *b.borrow_mut() = Bombs::default());
    let mut had = true;
    let mut moved: Option<Vec3> = None;
    let mut last_id: Option<String> = None;
    let mut pushed_from: Option<Vec3> = None;
    let mut stale = 0u32;
    let mut k = 0u32;
    let mut next_trail = 0u32;
    // Where the bomb last lay, and whether one has burst at the line's
    // wall: a kid aims the next one on down the line from the burst, and
    // ours takes the wall off the level 200-odd steps after it (stream
    // 5489 at db36a761: the burst at 242, the wall removed at 458, the next
    // bomb pushed at 418 at the wall still standing, into the cave's
    // doorway).
    let mut last_lay: Option<Vec3> = None;
    let mut burst_at_the_line = false;
    while k < 9000 {
        if run.vm.removed(line) {
            BOMBS.with(|b| {
                b.borrow_mut().line_open.get_or_insert(k);
            });
        }
        let back_after_the_line =
            BOMBS.with(|b| b.borrow().line_open.is_some() && b.borrow().back >= 1);
        if run.vm.removed(wall) || (UP_TO_THE_LINE.get() && back_after_the_line) {
            if run.vm.removed(wall) {
                BOMBS.with(|b| b.borrow_mut().setup_003_open = Some(k));
            }
            return Outcome::Reached {
                how: Reach::Planned,
                ratio: 1.0,
            };
        }
        if k >= next_trail {
            next_trail = k + std::env::var("GUAC_BOMB_TRAIL")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(250);
            let r = |p: Vec3| [p.x.round() as i32, p.y.round() as i32, p.z.round() as i32];
            let (b, h) = (the_bomb(run).map(|(b, _)| r(b)), r(run.hero().pivot));
            BOMBS.with(|t| t.borrow_mut().trail.push((k, b, h)));
            if std::env::var_os("GUAC_BOMB_TRAIL").is_some() {
                let beh = run
                    .world
                    .clones()
                    .into_iter()
                    .filter(|c| !run.world.removed(*c) && run.world.name(*c) == BOMB)
                    .filter_map(|c| run.vm.placement_of(c))
                    .map(|p| {
                        (
                            run.vm.behaviour(p),
                            run.vm.local(p, "fuse timer"),
                            run.vm.local(p, "pushed 1 time"),
                        )
                    })
                    .collect::<Vec<_>>();
                eprintln!(
                    "trail {k} bomb {b:?} hero {h:?} hp {:?} {beh:?}",
                    run.health()
                );
            }
        }
        let line_open = burst_at_the_line || run.vm.removed(line);
        let id = bomb_id(run);
        if (had && last_id.is_some() && id != last_id) || (had && id.is_none()) {
            let at_the_line =
                |p: Vec3| Vec3::new(p.x - LINE_WALL.0, 0.0, p.z - LINE_WALL.1).length() < 9.0;
            burst_at_the_line |= last_lay.is_some_and(at_the_line);
        }
        let Some((bomb, v)) = the_bomb(run) else {
            if had {
                BOMBS.with(|b| b.borrow_mut().gone += 1);
                had = false;
            }
            still(run, stops, [false; 4]);
            k += 1;
            continue;
        };
        last_lay = Some(bomb);
        if had && last_id.is_some() && id != last_id {
            // Gone and made again within the step.
            BOMBS.with(|b| {
                let mut b = b.borrow_mut();
                b.gone += 1;
                b.back += 1;
            });
            moved = None;
        }
        if !had {
            BOMBS.with(|b| b.borrow_mut().back += 1);
            had = true;
            moved = None;
        }
        last_id = id;
        // Rolling is the bomb going somewhere, read off its place step to
        // step: one wedged on him or a wall keeps the speed it can't use.
        let going = moved.is_some_and(|m: Vec3| m.distance(bomb) > 0.01);
        moved = Some(bomb);
        let at = run.hero().pivot;
        let flat_gap = Vec3::new(bomb.x - at.x, 0.0, bomb.z - at.z).length();
        if !going && flat_gap < BOMB_RADIUS && bomb.y > at.y {
            // Sitting on him (he has no body against it): he steps out
            // from under it, the way he faces away from it.
            BOMBS.with(|b| b.borrow_mut().under += 1);
            let away = Vec3::new(at.x - bomb.x, 0.0, at.z - bomb.z).normalize_or_zero();
            let away = if away == Vec3::ZERO {
                Vec3::new(0.0, 0.0, 1.0)
            } else {
                away
            };
            for _ in 0..30 {
                let at = run.hero().pivot;
                steer_at(run, stops, Some(at + away * 3.0));
                k += 1;
            }
            continue;
        }
        if going && v.length() > 3.0 {
            // Rolling: after it, a few metres behind.
            let at = run.hero().pivot;
            let to = (Vec3::new(bomb.x - at.x, 0.0, bomb.z - at.z).length() > 4.0
                && !by_the_cave_door(bomb))
            .then_some(bomb);
            steer_at(run, stops, to);
            k += 1;
            continue;
        }
        // At rest: pushed at the next mark along the magnets' line, from
        // behind, by way of whichever side keeps him off the cave's door.
        let mark = next_mark(bomb, line_open);
        let ahead = Vec3::new(mark.x - bomb.x, 0.0, mark.z - bomb.z).normalize_or_zero();
        // Straight behind it the cave's door (stream 1 at 34ff6d67: a bomb
        // resting just north of the post with Setup_003's wall the mark),
        // a kid pushes it at a slant from clear of the door.
        let dir = [0.0f32, 35.0, -35.0, 60.0, -60.0]
            .into_iter()
            .map(|deg: f32| {
                let (sin, cos) = deg.to_radians().sin_cos();
                Vec3::new(
                    ahead.x * cos + ahead.z * sin,
                    0.0,
                    ahead.z * cos - ahead.x * sin,
                )
            })
            .find(|d| !by_the_cave_door(bomb - *d * 3.2))
            .unwrap_or(ahead);
        let perp = Vec3::new(-dir.z, 0.0, dir.x);
        let at = run.hero().pivot;
        let side = if (at - bomb).dot(perp) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let side = if by_the_cave_door(bomb + perp * side * 4.5) {
            -side
        } else {
            side
        };
        if by_the_cave_door(bomb - dir * 3.2) || by_the_cave_door(bomb) {
            // Rolled into the cave's doorway: no pushing it out from inside
            // (the doorway takes him in), so he waits clear of it for the
            // bomb to go and the post to make the next.
            let waited = BOMBS.with(|b| {
                let mut b = b.borrow_mut();
                b.in_the_doorway += 1;
                b.in_the_doorway
            });
            if waited.is_multiple_of(5) {
                // Resting there (it has no fuse): the bomb post swapped
                // real and back takes it and its swapper makes the next.
                k += swap_twice_at_the_post(run, stops);
                continue;
            }
            let clear = Vec3::new(205.0, at.y, -180.0);
            for _ in 0..60 {
                steer_at(run, stops, Some(clear));
                k += 1;
            }
            continue;
        }
        for to in [
            bomb + perp * side * 4.5,
            bomb + perp * side * 4.5 - dir * 3.2,
            bomb - dir * 3.2,
        ] {
            for _ in 0..400 {
                let at = run.hero().pivot;
                if Vec3::new(to.x - at.x, 0.0, to.z - at.z).length() < 0.6 {
                    break;
                }
                steer_at(run, stops, Some(to));
                k += 1;
            }
        }
        // A push that left the bomb where it was, three times running
        // (wedged where he can't get behind it): the post swapped twice
        // makes the next.
        if pushed_from.is_some_and(|p: Vec3| p.distance(bomb) < 0.5) {
            stale += 1;
        } else {
            stale = 0;
        }
        pushed_from = Some(bomb);
        if stale >= 3 && line_open {
            stale = 0;
            pushed_from = None;
            k += swap_twice_at_the_post(run, stops);
            continue;
        }
        BOMBS.with(|b| b.borrow_mut().pushes.push(k));
        let pushed = bomb_id(run);
        for _ in 0..40 {
            // The bomb pushed gone (burst on a wall) ends the push: walked
            // on with his view on the next one, made at the spawn beside
            // him, he shoved it east under the first two magnets into the
            // cave's doorway (streams 5489, 1, 3 and 4 at db36a761). Each
            // push is aimed from where its bomb lies, as the oracle's push
            // loop aimed (openspec AS.3143).
            if bomb_id(run) != pushed {
                break;
            }
            let to = the_bomb(run).map(|(b, _)| b);
            let at = run.hero().pivot;
            if let Some(b) = to {
                run.bench.view = (b.x - at.x).atan2(b.z - at.z).to_degrees();
                run.bench.hold_view = true;
            }
            step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
            k += 1;
        }
    }
    let b = BOMBS.with(|b| format!("{:?}", b.borrow()));
    Outcome::Unmet {
        cond: format!("Setup_003's wall stands: {b}"),
    }
}

/// openspec AS.2952: [`to_the_bomb`], then the bomb pushed by the stick to
/// the walls ([`bomb_to_the_walls`]).
fn bomb_through_the_walls() -> Vec<Leg> {
    let mut legs = to_the_bomb();
    legs.push(Leg::custom(
        "the bomb to the walls",
        "the bomb to the walls",
        9000,
    ));
    legs
}

/// openspec AS.2952: the bomb on the test driver for `character` (Eruptor
/// if none), pushed by the stick: it rolls on under the magnets and breaks
/// the line's wall (the cave's door), and a bomb gone comes back from the
/// post. Nothing stops. Setup_003's wall is AS.2960's.
fn bomb_walls(character: Option<Character>, test: &str, both: bool) {
    let seed = stream_seed(None);
    let named = Named {
        list: "210's bomb to its walls",
        suite: "giants_level_210",
        test,
        seed,
    };
    let mut stops = Vec::new();
    let with = Setup {
        character,
        ..setup()
    };
    UP_TO_THE_LINE.set(!both);
    let (run, _session, report) = driven_on(
        with,
        policy_210(),
        &mut stops,
        &named,
        &bomb_through_the_walls(),
    );
    let bombs = BOMBS.with(|b| format!("{:?}", b.borrow()));
    println!("bombs: {bombs}");
    assert_passed(&report, &named, &run);
    BOMBS.with(|b| {
        let b = b.borrow();
        assert!(b.line_open.is_some(), "the line's wall stands: {b:?}");
        // Rolling, a push or two takes it there (2 pushes, 255 steps on
        // 5489); pushed along without rolling it moves once a push, and the
        // driver's 31 pushes over 6,728 steps are no kid's (AS.3093).
        let open = b.line_open.unwrap_or(u32::MAX);
        let pushed = b.pushes.iter().filter(|&&p| p < open).count();
        assert!(
            pushed <= 6 && open <= 1500,
            "the line's wall down after {pushed} pushes at step {open}: {b:?}"
        );
        assert!(
            b.gone >= 1 && b.back >= 1,
            "a gone bomb never came back: {b:?}"
        );
    });
    assert!(
        run.vm.removed(run.placement("Breakable_StoneWall_3(1)")),
        "the line's wall stands"
    );
    if both {
        BOMBS.with(|b| {
            let b = b.borrow();
            println!(
                "Setup_003's wall down at step {:?} after {} pushes",
                b.setup_003_open,
                b.pushes.len()
            );
        });
        assert!(
            run.vm.removed(run.placement(BOMB_WALL)),
            "Setup_003's wall stands"
        );
    }
    assert!(stops.is_empty(), "{stops:#?}");
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_bomb_breaks_the_line_wall_small_figure() {
    bomb_walls(
        None,
        "drive_lists::level_210s_bomb_breaks_the_line_wall_small_figure",
        false,
    );
}

/// openspec AS.2960: on past the line's wall, the next bomb pushed south
/// down the magnets' line to Setup_003's wall and that wall broken.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_bomb_breaks_both_walls_driven() {
    bomb_walls(
        None,
        "drive_lists::level_210s_bomb_breaks_both_walls_driven",
        true,
    );
}

/// openspec AS.2948: Setup_003 past its wall: its first Chompies (woken by
/// its first trigger on the way to the bomb). Its second trigger wakes a
/// mobile Chompy spawner the level doesn't list yet, and its second group's
/// swappers wait on a world change by `WorldSwapper(8)` (239.9, -8.7,
/// -148.1), which the driver doesn't reach yet (AS.3140).
fn through_setup_003() -> Vec<Leg> {
    let mut legs = bomb_through_the_walls();
    legs.extend([
        // The bomb leaves him wherever its last push did (stream 5489 at
        // b0bc3e09: by the bomb's spawn, 49 m from the wall, where the group's
        // leg lost its way): a kid walks back down the magnets' line and
        // through the broken wall to the Chompies, by the line he came up
        // (stream 1 at 47285c53: from the bomb's spawn the planner's line
        // ran him into something at (205.7, -15.7, -200.0) that held him
        // 600 steps, AV.410).
        Leg::reach("back by the bomb post", Place::At(BEFORE_BOMB_POST), 2500),
        Leg::reach(
            "back down the magnets' line",
            Place::At(AMONG_THE_MAGNETS),
            2500,
        ),
        Leg::new(
            "through Setup_003's wall",
            Goal::Reach {
                to: Place::At(Vec3::new(SETUP_003_WALL.0, -15.5, SETUP_003_WALL.1)),
                within: Some(2.0),
            },
            2500,
        ),
        Leg::new(
            "Setup_003's first Chompies",
            Goal::EndGroup {
                set: Some("Setup_003_1st_Chompies".into()),
                members: Vec::new(),
                except: Vec::new(),
                until: None,
                home: Some(Place::thing("Setup_003_Trigger(2)")),
            },
            6000,
        ),
    ]);
    legs
}
const SETUP_003_CONTROLLER: &str = "Setup_003_Controller";

/// openspec AS.2948: Setup_003 on the test driver, through both walls and
/// its first group, its controller still waiting on its second group
/// (AS.3140). The seed is the run's stream
/// (`GUAC_TEST_STREAM`, else 5489). Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_setup_003_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "210 through Setup_003",
        suite: "giants_level_210",
        test: "drive_lists::level_210s_setup_003_driven",
        seed,
    };
    let mut stops = Vec::new();
    UP_TO_THE_LINE.set(false);
    let (run, _session, report) = driven_on(
        setup(),
        policy_210(),
        &mut stops,
        &named,
        &through_setup_003(),
    );
    println!("bombs: {:?}", BOMBS.with(|b| format!("{:?}", b.borrow())));
    for leg in &report.legs {
        println!(
            "leg {} steps {} lost {} fed {} fought {:?} {:?}",
            leg.name, leg.steps, leg.lost, leg.fed, leg.fought, leg.outcome
        );
    }
    assert_passed(&report, &named, &run);
    assert!(
        !run.vm.removed(run.placement(SETUP_003_CONTROLLER)),
        "Setup_003 ended before its second group: AS.3140's pin is stale"
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// Among the second group's swappers, on their ground.
const SECOND_GROUP_GROUND: Vec3 = Vec3::new(233.0, -8.7, -156.0);
/// East of Setup_003's wall, at the foot of the ramp up north at x 242
/// (the oracle's way on, as-oracle-210 `rj2`).
const RAMP_FOOT: Vec3 = Vec3::new(242.0, -15.5, -225.6);
/// The ramp's top, by the fire Chompies.
const RAMP_TOP: Vec3 = Vec3::new(242.0, -12.7, -212.5);

/// openspec AS.3140, AS.3231: past Setup_003's first group, the way on as
/// the oracle's hero went: east under the broken wall's ledge, north up the
/// ramp at x 242 onto the second group's ground, Setup_003's second trigger
/// and the second group fought in the flat world, where he arrives, to the
/// controller's end. `WorldSwapper(8)` on that ground needn't be pressed:
/// its real world holds the group's stump and a spawner that spawns none.
fn past_setup_003() -> Vec<Leg> {
    let mut legs = through_setup_003();
    legs.extend([
        Leg::reach("east to the ramp's foot", Place::At(RAMP_FOOT), 2500),
        Leg::reach("up the ramp", Place::At(RAMP_TOP), 2500),
        Leg::new(
            "Setup_003's second trigger",
            Goal::Reach {
                to: Place::thing("Setup_003_Trigger(2)"),
                within: Some(2.0),
            },
            2500,
        ),
        Leg::new(
            "Setup_003's second group",
            Goal::EndGroup {
                set: Some("Setup_003_2nd_Enemies".into()),
                members: Vec::new(),
                except: Vec::new(),
                until: Some(Cond::Removed(SETUP_003_CONTROLLER.into())),
                home: Some(Place::At(SECOND_GROUP_GROUND)),
            },
            9000,
        ),
    ]);
    legs
}

/// openspec AS.3140, AS.3231: Setup_003 to its end on the test driver
/// ([`past_setup_003`]). The seed is the run's stream (`GUAC_TEST_STREAM`,
/// else 5489). Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_setup_003_second_group_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "210 past Setup_003",
        suite: "giants_level_210",
        test: "drive_lists::level_210s_setup_003_second_group_driven",
        seed,
    };
    let mut stops = Vec::new();
    UP_TO_THE_LINE.set(false);
    let (run, _session, report) =
        driven_on(setup(), policy_210(), &mut stops, &named, &past_setup_003());
    for leg in &report.legs {
        println!(
            "leg {} steps {} lost {} fed {} fought {:?} {:?}",
            leg.name, leg.steps, leg.lost, leg.fed, leg.fought, leg.outcome
        );
    }
    println!("hero at {} health {:?}", run.hero().pivot, run.health());
    assert_passed(&report, &named, &run);
    assert!(
        run.vm.removed(run.placement(SETUP_003_CONTROLLER)),
        "Setup_003's controller still waits"
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// One kid's Setup_003 second group: walked there on Eruptor by
/// [`past_setup_003`], `character` put on at the second trigger, then the
/// fight driven or (`mash`) Square held four steps on and four off with
/// the stick let go, till the controller ends, he dies or the mash's cap.
fn second_group_bout(character: Option<Character>, mash: bool, seed: u32, test: &str) -> Bout {
    let named = Named {
        list: "210 to Setup_003's second group",
        suite: "giants_level_210",
        test,
        seed,
    };
    let mut stops = Vec::new();
    UP_TO_THE_LINE.set(false);
    let mut legs = past_setup_003();
    let fight = legs.pop().expect("the second group's leg");
    assert_eq!(fight.name, "Setup_003's second group");
    let with = Setup {
        spare: character,
        stream: Some(seed),
        ..setup()
    };
    let (mut run, session, report) = driven_on(with, policy_210(), &mut stops, &named, &legs);
    assert_passed(&report, &named, &run);
    if character.is_some() {
        run.swap_to().unwrap_or_else(|h| panic!("{h}"));
        for _ in 0..60 {
            serve(&mut run, &mut session.borrow_mut());
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    let controller = run.placement(SETUP_003_CONTROLLER);
    let start = run.health();
    let dead = |run: &Run| run.health().is_none_or(|h| h <= 0.0);
    let mut steps = 0u32;
    if mash {
        let mut up = 0u32;
        for k in 0..MASH_CAP {
            serve(&mut run, &mut session.borrow_mut());
            up = answer_after(&mut run, up, 90);
            if dead(&run) || run.vm.removed(controller) {
                break;
            }
            step(
                &mut run,
                &mut stops,
                Stick::new(0.0, 0.0),
                [k % 4 < 2, false, false, false],
            );
            steps = k + 1;
        }
    } else {
        let unfed = Policy {
            health: Health::AsIs,
            ..policy_210()
        };
        let report = play_with(
            &mut run,
            &mut stops,
            &named,
            &[fight],
            unfed,
            &mut |piece, run, stops| east_gate_piece(piece, run, stops, &session, seed),
            &mut |run, _| serve(run, &mut session.borrow_mut()),
        );
        let leg = report.leg("Setup_003's second group").expect("its leg");
        println!("{test} {seed}: {:?}, fought {:?}", leg.outcome, leg.fought);
        steps = leg.steps;
    }
    let died = dead(&run);
    let won = !died && run.vm.removed(controller);
    assert!(stops.is_empty(), "{stops:#?}");
    Bout {
        seed,
        won,
        died,
        start,
        left: run.health(),
        steps,
    }
}

/// [`second_group_bout`] on [`BOUT_STREAMS`], each bout's end printed: a
/// measurement of three kinds of kid, unfed, not a pass. Driven, a bout can
/// end held with the driver lost at the Tree Rex (AS.3351); its leg's
/// outcome is printed beside it.
fn second_group_kids(character: Option<Character>, mash: bool, test: &str) {
    let bouts: Vec<Bout> = BOUT_STREAMS
        .iter()
        .map(|&seed| second_group_bout(character, mash, seed, test))
        .collect();
    for b in &bouts {
        let ended = if b.won {
            "won"
        } else if b.died {
            "died"
        } else {
            "held, foes up"
        };
        println!(
            "{test}: stream {} {ended} after {} steps, health {:?} -> {:?}",
            b.seed, b.steps, b.start, b.left
        );
    }
    println!(
        "{test}: {} won, {} died, {} held of {}",
        bouts.iter().filter(|b| b.won).count(),
        bouts.iter().filter(|b| b.died).count(),
        bouts.iter().filter(|b| !b.won && !b.died).count(),
        bouts.len()
    );
}

/// openspec AS.3140: Setup_003's second group for three kinds of kid on
/// [`BOUT_STREAMS`]: Eruptor driven.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_second_group_eruptor_driven() {
    second_group_kids(
        None,
        false,
        "drive_lists::level_210s_second_group_eruptor_driven",
    );
}

/// openspec AS.3140: Setup_003's second group, Cynder driven.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_second_group_small_figure_driven() {
    second_group_kids(
        Some(CYNDER),
        false,
        "drive_lists::level_210s_second_group_small_figure_driven",
    );
}

/// openspec AS.3140: Setup_003's second group, Cynder mashing Square with
/// the stick let go.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_second_group_small_figure_mashing() {
    second_group_kids(
        Some(CYNDER),
        true,
        "drive_lists::level_210s_second_group_small_figure_mashing",
    );
}

/// Outside the line wall's doorway, where both of the cave's controllers
/// (`Interior_controller_DoubleCave` and `(1)`) set a hero coming out: their
/// first waypoints, (212.8, -15.5, -173.7) and (212.9, -15.5, -172.7).
const OUT_OF_THE_CAVE: Vec3 = Vec3::new(212.8, -15.5, -173.7);
/// Inside the cave: where the doorway's controller sets him (its second
/// waypoint) and its exit box (its third, the same for both controllers).
const IN_THE_CAVE: Vec3 = Vec3::new(-160.5, -8.4, 212.9);
const CAVE_EXIT: Vec3 = Vec3::new(-172.3, -8.4, 213.0);

/// openspec AS.3327: the cave behind the line's wall, in and out. Once the
/// first bomb has burst the wall, he walks east into the doorway, is set
/// inside, walks west to the exit box and is set back outside the doorway,
/// on the bomb's side of it. The seed is the run's stream
/// (`GUAC_TEST_STREAM`, else 5489). Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_cave_takes_him_in_and_out_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "210's cave in and out",
        suite: "giants_level_210",
        test: "drive_lists::level_210s_cave_takes_him_in_and_out_driven",
        seed,
    };
    let mut legs = bomb_through_the_walls();
    legs.extend([
        Leg::reach("before the doorway", Place::At(OUT_OF_THE_CAVE), 1500),
        Leg::new(
            "into the cave",
            Goal::Lean {
                toward: Place::At(Vec3::new(224.0, -15.5, -173.7)),
                until: Cond::HeroNear(Place::At(IN_THE_CAVE), 6.0),
            },
            900,
        ),
        Leg::new(
            "out by its exit",
            Goal::Lean {
                toward: Place::At(CAVE_EXIT),
                until: Cond::HeroNear(Place::At(OUT_OF_THE_CAVE), 4.0),
            },
            900,
        ),
    ]);
    let mut stops = Vec::new();
    UP_TO_THE_LINE.set(true);
    let (run, _session, report) = driven_on(setup(), policy_210(), &mut stops, &named, &legs);
    for leg in &report.legs {
        println!("leg {} steps {} {:?}", leg.name, leg.steps, leg.outcome);
    }
    println!("hero at {}", run.hero().pivot);
    assert_passed(&report, &named, &run);
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.2948: past Setup_002 on the test driver, to the bomb by the
/// way the zone switches leave: Setup_002's fence broken, real by its post,
/// Setup_003's first trigger woken, flat by the bomb post and the bomb
/// reached through the fence before it, the wall standing. Pushed, the
/// bomb rolls on from here (AS.2952, [`bomb_walls`]); Setup_003's wall is
/// AS.2960's. The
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

/// A level-1 small figure in Eruptor's place: Cynder, the undead dragon.
const CYNDER: Character = Character {
    archive: "character/032_cynder.bld",
    load_file: "032_Cynder",
    toy: 32,
};

/// The three streams each kid fights Setup_002 on.
const BOUT_STREAMS: [u32; 3] = [5489, 7, 1031];

/// The mash kid's steps before his bout is called held.
const MASH_CAP: u32 = 8000;

/// How one kid's Setup_002 came out.
#[derive(Debug)]
struct Bout {
    seed: u32,
    won: bool,
    died: bool,
    /// His health as the fight starts, and when it ended.
    start: Option<f32>,
    left: Option<f32>,
    steps: u32,
}

/// Setup_002's foes standing: the reveal's fire Chompy, the swappers' fire
/// Chompies and the Tree Rex, each until it's taken off.
fn setup_002_foes(run: &Run) -> usize {
    let w = &guacamole::level_210::WAY_2;
    let placed = w
        .placements
        .iter()
        .filter(|n| !run.vm.removed(run.placement(n)))
        .count();
    let cloned = run
        .world
        .clones()
        .into_iter()
        .filter(|h| !run.world.removed(*h) && w.clones.contains(&run.world.name(*h).as_str()))
        .count();
    placed + cloned
}

/// openspec AS.2947: a kid's Setup_002, unfed. The way there is the driven
/// list's ([`through_setup_002`] up to the fight, the card gate won and the
/// fence broken); from the fight's start he has the health it left him. A
/// driven kid is the driver's group leg with no food; a mash-only kid lets
/// the stick go on the fight's ground and mashes South two steps in four.
/// The bout ends on the last foe gone (a win) or his health at nothing (a
/// death: his minion goes and no other joins on the bench).
fn setup_002_bout(character: Option<Character>, mash: bool, seed: u32, test: &str) -> Bout {
    let named = Named {
        list: "210 to Setup_002's fight",
        suite: "giants_level_210",
        test,
        seed,
    };
    let mut stops = Vec::new();
    let mut legs = through_setup_002();
    let fight = legs.pop().expect("Setup_002's leg");
    assert_eq!(fight.name, "Setup_002");
    // A kid walks there on Eruptor and puts the other figure on at the
    // fight: Cynder's swings break none of the terrace's fences (AS.2953).
    let with = Setup {
        spare: character,
        stream: Some(seed),
        ..setup()
    };
    let (mut run, session, report) = driven_on(with, policy_210(), &mut stops, &named, &legs);
    assert_passed(&report, &named, &run);
    if character.is_some() {
        run.swap_to().unwrap_or_else(|h| panic!("{h}"));
        for _ in 0..60 {
            serve(&mut run, &mut session.borrow_mut());
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    let start = run.health();
    let dead = |run: &Run| run.health().is_none_or(|h| h <= 0.0);
    let mut steps = 0u32;
    let mut seen = false;
    if mash {
        let mut up = 0u32;
        for k in 0..MASH_CAP {
            serve(&mut run, &mut session.borrow_mut());
            up = answer_after(&mut run, up, 90);
            let foes = setup_002_foes(&run);
            seen |= foes > 0;
            if dead(&run) || (seen && foes == 0 && k > 300) {
                break;
            }
            step(
                &mut run,
                &mut stops,
                Stick::new(0.0, 0.0),
                [k % 4 < 2, false, false, false],
            );
            steps = k + 1;
        }
    } else {
        let unfed = Policy {
            health: Health::AsIs,
            ..policy_210()
        };
        let report = play_with(
            &mut run,
            &mut stops,
            &named,
            &[fight],
            unfed,
            &mut |piece, run, stops| east_gate_piece(piece, run, stops, &session, seed),
            &mut |run, _| serve(run, &mut session.borrow_mut()),
        );
        let leg = report.leg("Setup_002").expect("its leg");
        println!("{test} {seed}: {:?}, fought {:?}", leg.outcome, leg.fought);
        steps = leg.steps;
        seen = !leg.fought.is_empty();
    }
    let died = dead(&run);
    let won = !died && seen && setup_002_foes(&run) == 0;
    assert!(stops.is_empty(), "{stops:#?}");
    Bout {
        seed,
        won,
        died,
        start,
        left: run.health(),
        steps,
    }
}

/// One kind of kid's bouts on every stream, printed, each ending won, dead
/// or (a mash kid only, who never walks to the foes) held at the mash's cap
/// with foes up.
fn setup_002_kids(character: Option<Character>, mash: bool, test: &str) {
    let bouts: Vec<Bout> = BOUT_STREAMS
        .iter()
        .map(|&seed| setup_002_bout(character, mash, seed, test))
        .collect();
    for b in &bouts {
        let ended = if b.won {
            "won"
        } else if b.died {
            "died"
        } else {
            "held, foes up"
        };
        println!(
            "{test}: stream {} {ended} after {} steps, health {:?} -> {:?}",
            b.seed, b.steps, b.start, b.left
        );
        assert!(
            b.won || b.died || (mash && b.steps == MASH_CAP),
            "a bout neither won, died nor held at the mash's cap: {b:?}"
        );
    }
    println!(
        "{test}: {} won, {} died, {} held of {}",
        bouts.iter().filter(|b| b.won).count(),
        bouts.iter().filter(|b| b.died).count(),
        bouts.iter().filter(|b| !b.won && !b.died).count(),
        bouts.len()
    );
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_setup_002_small_figure_driven() {
    setup_002_kids(
        Some(CYNDER),
        false,
        "drive_lists::level_210s_setup_002_small_figure_driven",
    );
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_setup_002_small_figure_mashing() {
    setup_002_kids(
        Some(CYNDER),
        true,
        "drive_lists::level_210s_setup_002_small_figure_mashing",
    );
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_setup_002_eruptor_driven() {
    setup_002_kids(
        None,
        false,
        "drive_lists::level_210s_setup_002_eruptor_driven",
    );
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_setup_002_eruptor_mashing() {
    setup_002_kids(
        None,
        true,
        "drive_lists::level_210s_setup_002_eruptor_mashing",
    );
}

/// Past the east gate with the fire Chompy's reveal met by `piece` ("reveal
/// played" or "reveal skipped"), then Setup_002's fence and fight as
/// [`through_setup_002`] has them.
fn reveal_then_setup_002(piece: &'static str) -> Vec<Leg> {
    let mut legs = to_the_east_gate();
    let after = through_setup_002();
    let fence = after
        .iter()
        .position(|l| l.name == "Setup_002's fence")
        .expect("the fence's leg");
    // The piece reaches only once the scene was up (a custom piece's steps
    // aren't the driver's to see scenes in, so no `must` here).
    legs.push(Leg::custom("the fire Chompy's reveal", piece, 4000));
    legs.extend(after.into_iter().skip(fence));
    legs
}

/// openspec AS.2947: the fire Chompy's reveal played to its end, how long it
/// holds him (the length the skip is measured against), and Setup_002 won
/// after it. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_fire_chompy_reveal_played_hands_over() {
    let seed = stream_seed(None);
    let named = Named {
        list: "210's reveal played",
        suite: "giants_level_210",
        test: "drive_lists::level_210s_fire_chompy_reveal_played_hands_over",
        seed,
    };
    let mut stops = Vec::new();
    let (run, _session, report) =
        driven(&mut stops, &named, &reveal_then_setup_002("reveal played"));
    assert_passed(&report, &named, &run);
    let reveal = report.leg("the fire Chompy's reveal").expect("its leg");
    println!("played: {} steps", reveal.steps);
    assert!(reveal.steps > PLAYED_REVEAL_AT_LEAST, "{}", reveal.steps);
    assert!(
        run.vm.removed(run.placement(REVEAL_CHOMPY)),
        "the reveal's Chompy left standing"
    );
    assert!(!report.leg("Setup_002").expect("its leg").fought.is_empty());
    assert!(stops.is_empty(), "{stops:#?}");
}

/// The reveal's own fire Chompy, the one its scene sends to its death.
const REVEAL_CHOMPY: &str = "Enemy_Chompy_Fire(1)";

/// Past the east gate with the fire Chompy's reveal skipped by Triangle
/// (openspec AS.2954), then the way on to the bomb as [`to_the_bomb`] has
/// it. The skip's fast-forward (`Fast Forward All Action Queues`) finishes
/// the queue's animations but has no arm for its last action, `Execute
/// State` into the kamikaze, and the end state it then sets, Death, is no
/// state of this Chompy's, so the scripts leave it `disabled` on its perch
/// till Setup_002's post's swap sets it fighting. Nothing on the way reads
/// it, so Setup_002's leg is its swappers' foes.
fn reveal_skipped_then_on() -> Vec<Leg> {
    to_the_bomb()
        .into_iter()
        .filter(|l| l.name != "to Setup_002's trigger")
        .map(|l| match l.name {
            "the fire Chompy's reveal" => {
                Leg::custom("the fire Chompy's reveal", "reveal skipped", 4000)
            }
            "Setup_002" => {
                let mut l = l;
                if let Goal::EndGroup { except, .. } = &mut l.goal {
                    except.push(REVEAL_CHOMPY.to_owned());
                }
                l
            }
            _ => l,
        })
        .collect()
}

/// openspec AS.2954: the fire Chompy's reveal skipped by Triangle (its
/// `skippable` 1) ends long before the played one and strands no one: the
/// reveal's Chompy is left standing `disabled` (the skip ends its queue
/// without its attack, and its end state is none of its states), Setup_002
/// is won without it, Setup_002's post's swap sets it fighting, and he goes
/// on to the bomb ([`reveal_skipped_then_on`]). The
/// seed is the run's stream (`GUAC_TEST_STREAM`, else 5489). Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_fire_chompy_reveal_skipped_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "210's reveal skipped",
        suite: "giants_level_210",
        test: "drive_lists::level_210s_fire_chompy_reveal_skipped_driven",
        seed,
    };
    let mut stops = Vec::new();
    let (run, _session, report) = driven(&mut stops, &named, &reveal_skipped_then_on());
    assert_passed(&report, &named, &run);
    let reveal = report.leg("the fire Chompy's reveal").expect("its leg");
    println!("skipped: {} steps", reveal.steps);
    assert!(reveal.steps < SKIPPED_REVEAL_AT_MOST, "{}", reveal.steps);
    let fight = report.leg("Setup_002").expect("its leg");
    println!(
        "Setup_002 after the skip: fought {:?}, lost {:.0}, fed {}",
        fight.fought, fight.lost, fight.fed
    );
    assert!(!fight.fought.is_empty(), "{fight:?}");
    // Left standing by the skip, it's out of `disabled` once the post has
    // swapped the world (where the hero is by then, it may have burst).
    let chompy = run.placement(REVEAL_CHOMPY);
    println!(
        "the reveal's Chompy at the end: {:?}, removed {}",
        run.vm.behaviour(chompy),
        run.vm.removed(chompy)
    );
    assert!(
        run.vm.removed(chompy) || run.vm.behaviour(chompy) != Some("disabled"),
        "the reveal's Chompy still disabled past the post"
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// Where the original's hero stood for the bomb post's swapper
/// (`Swapping_Bomb`, (191.7, -13.4, -177.7)) to make the next bomb on him
/// (the as-oracle-210 lane's read (e): it rests 1.4 m over its ground rest).
const UNDER_THE_SPAWN: Vec3 = Vec3::new(192.35, -15.5, -178.0);

/// What [`bomb_on_him`] read on each heading: the heading (degrees), the
/// bomb's speed (ft/s) and height over him as it rested on him, how far he
/// walked in [`WALK_OUT_STEPS`] and where the bomb ended.
#[derive(Debug, Clone, Copy)]
struct WalkedOut {
    heading: f32,
    resting_speed: f32,
    over_him: f32,
    /// Across the ground from him to the bomb as it rested, metres.
    apart: f32,
    walked: f32,
    bomb_moved: f32,
}

thread_local! {
    static WALKED_OUT: RefCell<Vec<WalkedOut>> = const { RefCell::new(Vec::new()) };
}

/// Steps he holds the stick to walk out from under the bomb: 60, a second
/// (the original's hero walked 4.2-5 m in 40 flips).
const WALK_OUT_STEPS: u32 = 60;

/// Steers him at `to` till he's within `within` m of it (or `cap` steps).
fn walk_to(run: &mut Run, stops: &mut Vec<String>, to: Vec3, within: f32, cap: u32) {
    for _ in 0..cap {
        let at = run.hero().pivot;
        if Vec3::new(to.x - at.x, 0.0, to.z - at.z).length() < within {
            return;
        }
        run.bench.view = (to.x - at.x).atan2(to.z - at.z).to_degrees();
        run.bench.hold_view = true;
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
    }
}

/// The bomb in pushed west off the pen's edge (the original's read (a))
/// and the next made on him where he stands still under the spawn, settled
/// 60 steps (read (e)); the steps it waited, or why it couldn't.
fn the_next_bomb_on_him(run: &mut Run, stops: &mut Vec<String>) -> Result<u32, String> {
    // The bomb in, off the edge: pushed west from its east side till
    // it's gone (a push or two; the edge is 8 m west).
    let mut gone = false;
    for _ in 0..6 {
        let Some((bomb, _)) = the_bomb(run) else {
            gone = true;
            break;
        };
        walk_to(run, stops, bomb + Vec3::new(4.5, 0.0, 3.0), 0.6, 400);
        walk_to(run, stops, bomb + Vec3::new(3.2, 0.0, 0.0), 0.6, 400);
        run.bench.view = -90.0;
        run.bench.hold_view = true;
        for _ in 0..40 {
            step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        }
        // Back under the spawn while it rolls off, standing still there
        // before the next is made.
        walk_to(run, stops, UNDER_THE_SPAWN, 0.3, 600);
        for _ in 0..600 {
            if the_bomb(run).is_none() {
                break;
            }
            still(run, stops, [false; 4]);
        }
        if the_bomb(run).is_none() {
            gone = true;
            break;
        }
    }
    if !gone {
        return Err(format!(
            "the bomb never went off the edge: {:?}",
            the_bomb(run)
        ));
    }
    // Still under the spawn till the next is made and has stood 60 steps.
    let mut settled = 0u32;
    let mut last: Option<Vec3> = None;
    for _ in 0..1200 {
        still(run, stops, [false; 4]);
        match the_bomb(run) {
            Some((b, _)) if last.is_some_and(|l: Vec3| l.distance(b) < 0.005) => settled += 1,
            Some(_) => settled = 0,
            None => {}
        }
        last = the_bomb(run).map(|b| b.0);
        if settled >= 60 {
            break;
        }
    }
    Ok(settled)
}

/// openspec AS.3326: the bomb made on him, as the original's read (e) made
/// it. For each heading: the bomb in is pushed west off the pen's edge
/// (read (a)), he stands at its spawn till the swapper makes the next on
/// him and it settles, then the stick is held full on the heading.
fn bomb_on_him(run: &mut Run, stops: &mut Vec<String>) -> Outcome {
    WALKED_OUT.with(|w| w.borrow_mut().clear());
    for heading in [90.0f32, 0.0, 180.0, -90.0] {
        let settled = match the_next_bomb_on_him(run, stops) {
            Ok(s) => s,
            Err(cond) => return Outcome::Unmet { cond },
        };
        let Some((bomb, v)) = the_bomb(run) else {
            return Outcome::Unmet {
                cond: "no bomb made at the spawn".into(),
            };
        };
        let at = run.hero().pivot;
        let read = WalkedOut {
            heading,
            resting_speed: v.length(),
            over_him: bomb.y - at.y,
            apart: Vec3::new(bomb.x - at.x, 0.0, bomb.z - at.z).length(),
            walked: 0.0,
            bomb_moved: 0.0,
        };
        println!(
            "bomb on him? heading {heading}: bomb {bomb:?} v {v:?} hero {at:?} settled {settled}"
        );
        run.bench.view = heading;
        run.bench.hold_view = true;
        for _ in 0..WALK_OUT_STEPS {
            step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        }
        let to = run.hero().pivot;
        let after = the_bomb(run).map(|b| b.0).unwrap_or(bomb);
        let read = WalkedOut {
            walked: Vec3::new(to.x - at.x, 0.0, to.z - at.z).length(),
            bomb_moved: Vec3::new(after.x - bomb.x, 0.0, after.z - bomb.z).length(),
            ..read
        };
        println!("walked out: {read:?} bomb now {after:?}");
        WALKED_OUT.with(|w| w.borrow_mut().push(read));
    }
    Outcome::Reached {
        how: Reach::Planned,
        ratio: 1.0,
    }
}

/// openspec AS.3326: the bomb the post's swapper makes on him rests on
/// him with no speed, and he walks out from under it on four headings, as
/// the original's hero did (east 3 times, north, south, west: 4.2-5 m in
/// 40 flips, the bomb pushed off or dropped beside him).
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_bomb_made_on_him_lets_him_walk_out() {
    let seed = stream_seed(None);
    let named = Named {
        list: "210's bomb made on him",
        suite: "giants_level_210",
        test: "drive_lists::level_210s_bomb_made_on_him_lets_him_walk_out",
        seed,
    };
    let mut stops = Vec::new();
    let mut legs = to_the_bomb();
    legs.push(Leg::custom("the bomb on him", "the bomb on him", 20000));
    let (run, _session, report) = driven(&mut stops, &named, &legs);
    let reads = WALKED_OUT.with(|w| w.borrow().clone());
    for r in &reads {
        println!(
            "heading {}: walked {:.2} m, the bomb moved {:.2} m",
            r.heading, r.walked, r.bomb_moved
        );
    }
    assert_passed(&report, &named, &run);
    assert_eq!(reads.len(), 4, "{reads:?}");
    for r in &reads {
        assert!(
            r.over_him > 0.5 && r.apart < BOMB_RADIUS,
            "the bomb wasn't made on him on heading {}: {r:?}",
            r.heading
        );
        assert!(
            r.resting_speed < 1.0,
            "the bomb resting on him keeps a speed on heading {}: {r:?}",
            r.heading
        );
        assert!(
            r.walked > 3.0,
            "pinned under the bomb on heading {}: {r:?}",
            r.heading
        );
    }
    assert!(stops.is_empty(), "{stops:#?}");
}

/// The real world's thing the bomb post's swapper makes in the bomb's
/// place (`SpawnSwapper.ai`, its real-world spawn).
const CAGE: &str = "RollingCage_Template(1)";

/// Where the cage stands, if it's in.
fn the_cage(run: &Run) -> Option<Vec3> {
    run.world
        .clones()
        .into_iter()
        .filter(|h| !run.world.removed(*h) && run.world.name(*h) == CAGE)
        .find_map(|h| run.world.actor(h).map(|a| a.position))
}

/// What [`swapped_twice_where_it_lay`] read on each go: where the bomb lay
/// and its speed, where it was made again, the farthest the bomb or cage
/// stood from where the bomb lay before the swaps and in the 120 steps
/// after them, and the bombs in.
#[derive(Debug, Clone, Copy)]
struct Remade {
    lay: Vec3,
    speed: f32,
    again: Option<Vec3>,
    farthest: f32,
    bombs: usize,
}

thread_local! {
    static REMADE: RefCell<Vec<Remade>> = const { RefCell::new(Vec::new()) };
}

/// openspec AS.3232: three times, the next bomb made on him (as
/// [`bomb_on_him`]), walked out of east and left where it lies, then the
/// bomb post swapped twice from its front ([`swap_twice_at_the_post`]),
/// the bomb and the cage read for 120 steps after.
fn swapped_twice_where_it_lay(run: &mut Run, stops: &mut Vec<String>) -> Outcome {
    REMADE.with(|r| r.borrow_mut().clear());
    for _ in 0..3 {
        if let Err(cond) = the_next_bomb_on_him(run, stops) {
            return Outcome::Unmet { cond };
        }
        run.bench.view = 90.0;
        run.bench.hold_view = true;
        for _ in 0..WALK_OUT_STEPS {
            step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        }
        for _ in 0..120 {
            still(run, stops, [false; 4]);
        }
        let Some((lay, v)) = the_bomb(run) else {
            return Outcome::Unmet {
                cond: "no bomb to swap".into(),
            };
        };
        // The swaps: the post's own walk and presses, step by step as a kid
        // makes them.
        let watch = std::cell::Cell::new(0.0f32);
        let far = |run: &Run| {
            let d = |p: Option<Vec3>| p.map_or(0.0, |p| p.distance(lay));
            watch.set(
                watch
                    .get()
                    .max(d(the_bomb(run).map(|b| b.0)))
                    .max(d(the_cage(run))),
            );
        };
        far(run);
        swap_twice_at_the_post(run, stops);
        for _ in 0..120 {
            still(run, stops, [false; 4]);
            far(run);
        }
        let bombs = run
            .world
            .clones()
            .into_iter()
            .filter(|h| !run.world.removed(*h) && run.world.name(*h) == BOMB)
            .count();
        let read = Remade {
            lay,
            speed: v.length(),
            again: the_bomb(run).map(|b| b.0),
            farthest: watch.get(),
            bombs,
        };
        println!("swapped twice: {read:?} cage {:?}", the_cage(run));
        REMADE.with(|r| r.borrow_mut().push(read));
    }
    Outcome::Reached {
        how: Reach::Planned,
        ratio: 1.0,
    }
}

/// openspec AS.3232: a bomb left at rest by him, the bomb post swapped
/// twice: the cage is made in the bomb's place and the bomb again in the
/// cage's, where it lay, as the original's three runs of three did to 0.01 m
/// (the as-oracle-210 lane's read (d)), three times running. On the Mac
/// TV a bomb wedged on him kept a speed it couldn't use, and the swap's
/// fade let go of it: it was made again 238 m off, off the island
/// (the as-210-way5 lane's run t5).
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_bomb_post_swapped_twice_remakes_the_bomb_where_it_lay() {
    let seed = stream_seed(None);
    let named = Named {
        list: "210's bomb swapped twice",
        suite: "giants_level_210",
        test: "drive_lists::level_210s_bomb_post_swapped_twice_remakes_the_bomb_where_it_lay",
        seed,
    };
    let mut stops = Vec::new();
    let mut legs = to_the_bomb();
    legs.push(Leg::custom(
        "swapped twice where it lay",
        "swapped twice where it lay",
        30000,
    ));
    let (run, _session, report) = driven(&mut stops, &named, &legs);
    let reads = REMADE.with(|r| r.borrow().clone());
    for r in &reads {
        println!(
            "lay {} at speed {:.2}, made again at {:?}, {:.2} m off at most, {} bombs",
            r.lay, r.speed, r.again, r.farthest, r.bombs
        );
    }
    assert_passed(&report, &named, &run);
    assert_eq!(reads.len(), 3, "{reads:?}");
    for r in &reads {
        let again = r.again.expect("no bomb after the swaps");
        assert!(
            again.distance(r.lay) < 0.5 && r.farthest < 2.0 && r.bombs == 1,
            "the bomb wasn't made again where it lay: {r:?}"
        );
    }
    assert!(stops.is_empty(), "{stops:#?}");
}

/// Before the lift's post (`WorldSwapper(8)`): 3 m along its facing (207),
/// the same rule that puts [`BEFORE_BOMB_POST`] before the bomb post.
const BEFORE_LIFT_POST: Vec3 = Vec3::new(238.5, -8.66, -150.8);
const LIFT_POST: Vec3 = Vec3::new(239.9, -8.66, -148.1);
/// On the lift at the top of its shaft (`Elevator`, world 0).
const ON_THE_LIFT: Vec3 = Vec3::new(254.2, -8.6, -160.8);
/// The lift's floor at the shaft's bottom is at y -30.9.
const LIFT_BOTTOM: f32 = -30.0;
/// The crushers' pit, north to south under their tops (AS.2949).
const PIT: [Vec3; 4] = [
    Vec3::new(256.6, -31.6, -167.0),
    Vec3::new(256.6, -31.6, -192.0),
    Vec3::new(256.0, -31.6, -215.0),
    Vec3::new(256.6, -31.6, -242.0),
];
/// The corridor's end drops onto Setup_004's ground: leaned off, since the
/// router plans no way down a drop.
const OFF_THE_PIT: Vec3 = Vec3::new(259.2, -36.0, -246.0);

thread_local! {
    /// [`level_210s_crushers_driven`]'s set-backs: steps the hero moved
    /// over 4 m at once below the lift's top.
    static SET_BACKS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// openspec AS.2949: in the world the lift runs in. A kid at
/// `WorldSwapper(8)`'s front, turned to it with a full stick held 8 steps,
/// Triangle every 20 steps till `Global_World_State` changes (in world 1
/// the lift is `Elevator_Dead_Template` and the shaft stops him).
fn swap_at_the_lift_post(run: &mut Run, stops: &mut Vec<String>) -> Outcome {
    for _ in 0..900 {
        let at = run.hero().pivot;
        if Vec3::new(BEFORE_LIFT_POST.x - at.x, 0.0, BEFORE_LIFT_POST.z - at.z).length() < 0.6 {
            break;
        }
        steer_at(run, stops, Some(BEFORE_LIFT_POST));
    }
    let at = run.hero().pivot;
    run.bench.view = (LIFT_POST.x - at.x).atan2(LIFT_POST.z - at.z).to_degrees();
    run.bench.hold_view = true;
    for _ in 0..8 {
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    let before = global(run, "Global_World_State");
    for j in 0..1500u32 {
        let tri = j % 20 == 10
            && cutscene_name(run).is_none()
            && !guacamole::anchors::scene_holds(&run.vm);
        still(run, stops, [false, false, false, tri]);
        if global(run, "Global_World_State") != before && !guacamole::anchors::scene_holds(&run.vm)
        {
            return Outcome::Reached {
                how: Reach::Planned,
                ratio: 1.0,
            };
        }
    }
    Outcome::Unmet {
        cond: format!("the world still {before:?} at the lift's post"),
    }
}

/// openspec AS.2949: onto the lift and still on it till it has carried him
/// to the shaft's bottom.
fn down_the_lift(run: &mut Run, stops: &mut Vec<String>) -> Outcome {
    for _ in 0..1500u32 {
        let at = run.hero().pivot;
        if at.y < LIFT_BOTTOM && run.hero().footing.supported {
            return Outcome::Reached {
                how: Reach::Planned,
                ratio: 1.0,
            };
        }
        let d = Vec3::new(ON_THE_LIFT.x - at.x, 0.0, ON_THE_LIFT.z - at.z);
        if d.length() < 0.5 {
            still(run, stops, [false; 4]);
        } else {
            run.bench.view = d.x.atan2(d.z).to_degrees();
            run.bench.hold_view = true;
            step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        }
    }
    Outcome::Unmet {
        cond: format!("not down the lift: {}", run.hero().pivot),
    }
}

/// openspec AS.2949: past Setup_003 ([`past_setup_003`]), the spike gate,
/// the world swapped at the lift's post, down the lift, through the
/// crushers' pit to Setup_004's trigger.
fn through_the_crushers() -> Vec<Leg> {
    let mut legs = past_setup_003();
    legs.push(Leg::reach(
        "through the spike gate",
        Place::At(Vec3::new(247.0, -8.6, -160.8)),
        2500,
    ));
    legs.push(Leg::custom(
        "swap at the lift post",
        "swap at the lift post",
        2500,
    ));
    legs.push(Leg::custom("down the lift", "down the lift", 1600));
    for (n, p) in ["pit 1", "pit 2", "pit 3", "pit 4"].into_iter().zip(PIT) {
        legs.push(Leg::reach(n, Place::At(p), 4000));
    }
    legs.push(Leg::new(
        "off the corridor's end",
        Goal::Lean {
            toward: Place::At(OFF_THE_PIT + Vec3::new(0.0, 0.0, -1.0)),
            until: Cond::HeroNear(Place::At(OFF_THE_PIT), 3.0),
        },
        900,
    ));
    legs.push(Leg::new(
        "Setup_004's trigger",
        Goal::Reach {
            to: Place::thing("Setup_004_Trigger(1)"),
            within: Some(2.0),
        },
        3000,
    ));
    legs
}

/// openspec AS.2949: the crushers driven, [`through_the_crushers`], with the
/// crushers' scripts listed. Prints each leg's hits and the set-backs; the
/// lift stays dead at the bottom. The seed is the run's stream
/// (`GUAC_TEST_STREAM`, else 5489). Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_crushers_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "210 through the crushers",
        suite: "giants_level_210",
        test: "drive_lists::level_210s_crushers_driven",
        seed,
    };
    let mut stops = Vec::new();
    UP_TO_THE_LINE.set(false);
    SET_BACKS.set(0);
    let (run, _session, report) = driven_on(
        setup(),
        policy_210(),
        &mut stops,
        &named,
        &through_the_crushers(),
    );
    for leg in &report.legs {
        println!(
            "leg {} steps {} lost {} fed {} fought {:?} {:?}",
            leg.name, leg.steps, leg.lost, leg.fed, leg.fought, leg.outcome
        );
    }
    println!(
        "hero at {} health {:?} set-backs {} reset {:?} world {:?}",
        run.hero().pivot,
        run.health(),
        SET_BACKS.get(),
        global(&run, "210_Current_Reset"),
        global(&run, "Global_World_State"),
    );
    assert_passed(&report, &named, &run);
    assert!(
        !run.vm.removed(run.placement("CrusherController")),
        "the crushers' controller gone"
    );
    // The pit runs, not only its floor walked (the as-210-way7 review: with
    // the tops' or the reset points' scripts unlisted the walk passed):
    // a top hit him and set him back, and the reset points moved on.
    let hurt: f32 = report
        .legs
        .iter()
        .filter(|l| l.name.starts_with("pit "))
        .map(|l| l.lost)
        .sum();
    assert!(
        hurt > 0.0 && SET_BACKS.get() > 0,
        "no top hit him in the pit: lost {hurt}, set-backs {}",
        SET_BACKS.get()
    );
    assert_ne!(
        global(&run, "210_Current_Reset"),
        Some(Value::Int(1)),
        "the reset point never moved on"
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// How a kid goes through the crushers ([`crushers_as_a_kid`]).
#[derive(Clone, Copy, Debug, PartialEq)]
enum CrusherKid {
    /// The stick held at the next mark all the way.
    Straight,
    /// Out from under any top; short of one, stands while the top ahead
    /// isn't fully up.
    Waits,
    /// Goes and stops at random, 20 to 80 steps at a time.
    StopGo,
}

/// What one kid met in the crushers.
#[derive(Debug, Default)]
struct CrusherRun {
    steps: u32,
    hits: u32,
    lost: f32,
    set_backs: u32,
    through: bool,
}

thread_local! {
    static KID: std::cell::Cell<CrusherKid> = const { std::cell::Cell::new(CrusherKid::Straight) };
    static CRUSHED: RefCell<CrusherRun> = RefCell::new(CrusherRun::default());
}

/// The crusher tops' places.
fn crusher_tops(run: &Run) -> Vec<Vec3> {
    run.files
        .placed
        .iter()
        .filter(|p| p.name.starts_with("Crusher_Top_Template"))
        .filter_map(|p| run.handles.get(&p.obj))
        .filter_map(|h| run.world.actor(*h))
        .filter(|a| !a.removed)
        .map(|a| a.position)
        .collect()
}

/// openspec AS.2949: from the lift's bottom to the pit's south end
/// ([`PIT`]'s last mark) as [`KID`] goes, at most 20,000 steps; a hero set
/// back makes for the first mark south of him. Hits, health lost and
/// set-backs go to [`CRUSHED`].
fn crushers_as_a_kid(run: &mut Run, stops: &mut Vec<String>, seed: u32) -> Outcome {
    let kid = KID.get();
    let mut rng = seed.wrapping_mul(2_654_435_761) | 1;
    let mut next = || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        rng
    };
    let (mut going, mut left) = (true, 20 + next() % 61);
    let mut health = run.health().unwrap_or(0.0);
    let mut was = run.hero().pivot;
    let mut c = CrusherRun::default();
    for k in 0..20_000u32 {
        let at = run.hero().pivot;
        if at.distance(was) > 4.0 {
            c.set_backs += 1;
        }
        was = at;
        let h = run.health().unwrap_or(0.0);
        if h < health {
            c.hits += 1;
            c.lost += health - h;
        }
        health = h;
        let Some(mark) = PIT.iter().copied().find(|m| m.z < at.z - 1.0) else {
            c.steps = k;
            c.through = true;
            break;
        };
        let d = Vec3::new(mark.x - at.x, 0.0, mark.z - at.z);
        let go = match kid {
            CrusherKid::Straight => true,
            CrusherKid::Waits => {
                // Never stands under a top; short of one, waits while the
                // top ahead is anywhere but fully up.
                let ahead = at + d.normalize_or_zero() * 2.5;
                let tops = crusher_tops(run);
                let flat = |t: &Vec3, p: Vec3| Vec3::new(t.x - p.x, 0.0, t.z - p.z).length();
                tops.iter().any(|t| flat(t, at) < 2.0)
                    || !tops.iter().any(|t| flat(t, ahead) < 3.0 && t.y < -26.5)
            }
            CrusherKid::StopGo => {
                left -= 1;
                if left == 0 {
                    going = !going;
                    left = 20 + next() % 61;
                }
                going
            }
        };
        if go {
            run.bench.view = d.x.atan2(d.z).to_degrees();
            run.bench.hold_view = true;
            step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
        } else {
            still(run, stops, [false; 4]);
        }
        c.steps = k + 1;
    }
    let through = c.through;
    let line = format!("{kid:?} {c:?} hero {}", run.hero().pivot);
    CRUSHED.with(|r| *r.borrow_mut() = c);
    if through {
        Outcome::Reached {
            how: Reach::Planned,
            ratio: 1.0,
        }
    } else {
        Outcome::Unmet {
            cond: format!("not through the crushers: {line}"),
        }
    }
}

/// openspec AS.2949: three kinds of kid through the crushers on three
/// streams ([`BOUT_STREAMS`]), walked there by [`through_the_crushers`]
/// with the crushers' legs as [`crushers_as_a_kid`]. Measures; asserts
/// only that each run got to the lift's bottom and nothing stopped.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_crushers_three_kids() {
    for kid in [CrusherKid::Straight, CrusherKid::Waits, CrusherKid::StopGo] {
        for seed in BOUT_STREAMS {
            let named = Named {
                list: "210 the crushers as a kid",
                suite: "giants_level_210",
                test: "drive_lists::level_210s_crushers_three_kids",
                seed,
            };
            let mut stops = Vec::new();
            UP_TO_THE_LINE.set(false);
            KID.set(kid);
            CRUSHED.with(|r| *r.borrow_mut() = CrusherRun::default());
            let mut legs: Vec<Leg> = through_the_crushers()
                .into_iter()
                .filter(|l| !l.name.starts_with("pit ") && l.name != "off the corridor's end")
                .filter(|l| l.name != "Setup_004's trigger")
                .collect();
            legs.push(Leg::custom(
                "the crushers as a kid",
                "the crushers as a kid",
                20_000,
            ));
            let with = Setup {
                stream: Some(seed),
                ..setup()
            };
            let (run, _session, report) = driven_on(with, policy_210(), &mut stops, &named, &legs);
            let down = report
                .legs
                .iter()
                .any(|l| l.name == "down the lift" && matches!(l.outcome, Outcome::Reached { .. }));
            CRUSHED.with(|r| {
                println!(
                    "KID {kid:?} stream {seed} down {down} {:?} hero {} health {:?} reset {:?}",
                    r.borrow(),
                    run.hero().pivot,
                    run.health(),
                    global(&run, "210_Current_Reset")
                )
            });
            assert!(down, "{kid:?} on {seed} never down the lift");
            assert!(stops.is_empty(), "{stops:#?}");
        }
    }
}
