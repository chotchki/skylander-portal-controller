//! Level 206's list for the test driver (openspec AS.3202), from the
//! opening's set-down into the troll house, through its fight and past its
//! spike gate to the bombs.

use guac_drive::{Cond, Goal, Leg, Outcome, Place, Policy, Reach};
use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;

use super::common::drive::{Named, assert_passed, play, play_with, set_health};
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

/// The castle wall north of the start, which a bomb or a Giant's blow opens.
const CASTLE_WALL: &str = "Breakable_Stone_Wall_Castle_206(1)";
/// Before the castle wall, between its two hint marks.
const BEFORE_CASTLE_WALL: Vec3 = Vec3::new(-337.2, 22.45, -287.5);
/// The troll house's back-room wall, which a bomb opens to a hat box.
const BACK_ROOM_WALL: &str = "Breakable_Stone_Wall_Castle_206(3)";
/// The way from the bombs out of the house: past the lowered spike gate,
/// then the exit's box by the door.
const PAST_GATE: Vec3 = Vec3::new(387.2, -297.7, 674.0);
const HOUSE_EXIT: Vec3 = Vec3::new(367.37, -297.79, 687.29);
/// Through the castle wall's gap, then down into the pit.
const IN_THE_GAP: Vec3 = Vec3::new(-339.0, 22.5, -277.0);
const PIT: Vec3 = Vec3::new(-352.0, 15.7, -268.0);
/// The pit's pad and the ledge's pad, and where each is steered to.
const PIT_PAD: &str = "PvP_JumpPad_Activate_on_enemy_death";
const LEDGE_PAD: &str = "PvP_JumpPad_NORMAL(3)";
const LEDGE: Vec3 = Vec3::new(-336.3, 25.4, -259.9);
const ROOF: Vec3 = Vec3::new(-319.9, 22.5, -247.4);
/// Before Cali by the dynamite wall, and the plunger she stands by.
const BY_CALI: Vec3 = Vec3::new(-312.0, 22.5, -284.0);
const PLUNGER: &str = "Dyna_Plunger";
const DYNAMITE_WALL: &str = "Breakable_Stone_Wall_First_Wall_Kali";
/// Setup_003's trigger, past the dynamite wall.
const SETUP_003_TRIGGER: Vec3 = Vec3::new(-292.5, 22.3, -287.6);
/// Setup_002's controller and the pit pad's activator.
pub const SETUP_002: &str = "Setup_002_Controller";
pub const PAD_ACTIVATOR: &str = "Special_Jumpad_Activator_Cleanup Flynn";

/// The bombs standing, with their behaviours.
pub fn bombs(run: &Run) -> Vec<(guac_script::Handle, String)> {
    run.world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h) == "Bomb_Template")
        .filter(|h| run.world.actor(*h).is_some_and(|a| !a.removed))
        .map(|h| {
            let b = run
                .vm
                .placement_of(h)
                .and_then(|id| run.vm.behaviour(id))
                .unwrap_or("-")
                .to_owned();
            (h, b)
        })
        .collect()
}

/// Whether he carries a bomb.
pub fn carrying(run: &Run) -> bool {
    bombs(run).iter().any(|(_, b)| b == "following player")
}

fn reached() -> Outcome {
    Outcome::Reached {
        how: Reach::Planned,
        ratio: 1.0,
    }
}

fn flat(a: Vec3, b: Vec3) -> f32 {
    Vec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

/// A kid's stick held toward `to` for a step (the view held on it).
pub fn toward(run: &mut Run, stops: &mut Vec<String>, to: Vec3, actions: [bool; 4]) {
    let at = run.hero().pivot;
    run.bench.view = (to.x - at.x).atan2(to.z - at.z).to_degrees();
    run.bench.hold_view = true;
    step(run, stops, Stick::new(0.0, 1.0), actions);
    run.bench.hold_view = false;
}

/// A kid with a bomb walks back past the lowered gate and into the exit's
/// box, which sets him outside the door; done once he stands there.
pub fn out_of_the_house(run: &mut Run, stops: &mut Vec<String>) -> Outcome {
    let mut past_gate = false;
    for _ in 0..900u32 {
        if run.hero().pivot.y > 0.0 {
            for _ in 0..30 {
                step(run, stops, Stick::new(0.0, 0.0), [false; 4]);
            }
            return reached();
        }
        past_gate |= flat(run.hero().pivot, PAST_GATE) < 1.0;
        let to = if past_gate { HOUSE_EXIT } else { PAST_GATE };
        toward(run, stops, to, [false; 4]);
    }
    Outcome::Unmet {
        cond: format!("never out of the house: {}", run.hero().pivot),
    }
}

/// He turns to `wall` and taps △ once: done when the wall is taken off, at
/// most 700 steps on (a bomb flies in under 20).
pub fn throw_at(run: &mut Run, stops: &mut Vec<String>, wall: &str) -> Outcome {
    let at = run.at(wall);
    for _ in 0..10 {
        toward(run, stops, at, [false; 4]);
    }
    if !carrying(run) {
        return Outcome::Unmet {
            cond: format!("no bomb to throw at {wall}"),
        };
    }
    for k in 0..700u32 {
        step(
            run,
            stops,
            Stick::new(0.0, 0.0),
            [false, false, false, k == 0],
        );
        if run.vm.removed(run.placement(wall)) {
            println!(
                "{wall} opened {k} steps after the throw, step {}",
                run.steps
            );
            return reached();
        }
    }
    Outcome::Unmet {
        cond: format!("{wall} stands"),
    }
}

/// Through the castle wall's gap and over the pit's rim: done once he
/// stands on the pit's floor.
pub fn into_the_pit(run: &mut Run, stops: &mut Vec<String>) -> Outcome {
    let mut in_gap = false;
    for _ in 0..900u32 {
        if run.hero().pivot.y < 18.5 && run.hero().footing.supported {
            return reached();
        }
        in_gap |= flat(run.hero().pivot, IN_THE_GAP) < 1.0;
        let to = if in_gap { PIT } else { IN_THE_GAP };
        toward(run, stops, to, [false; 4]);
    }
    Outcome::Unmet {
        cond: format!("never in the pit: {}", run.hero().pivot),
    }
}

/// Onto `pad` and, once thrown, the stick held toward `aim`: done when he
/// stands 3 m or more over the pad (at once, if a fight already left him
/// up there). Come down short, he walks onto the pad again, as a kid does,
/// three tries in all.
pub fn ride(run: &mut Run, stops: &mut Vec<String>, pad: &str, aim: Vec3) -> Outcome {
    let at = run.at(pad);
    let from = at.y;
    if run.hero().footing.supported && run.hero().pivot.y > from + 3.0 {
        println!("already over {pad}: {}", run.hero().pivot);
        return reached();
    }
    let mut short = Vec::new();
    for _ in 0..3 {
        let mut flew = false;
        let mut landed = None;
        for k in 0..900u32 {
            toward(run, stops, if flew { aim } else { at }, [false; 4]);
            flew |= run.hero().pivot.y > from + 3.0;
            if flew && k > 30 && run.hero().footing.supported {
                landed = Some(run.hero().pivot);
                break;
            }
        }
        let Some(to) = landed else {
            return Outcome::Unmet {
                cond: format!("{pad} never threw him: {}", run.hero().pivot),
            };
        };
        println!("{pad} threw him from y {from:.1} to {to}");
        if to.y > from + 3.0 {
            return reached();
        }
        short.push(to);
    }
    Outcome::Unmet {
        cond: format!("{pad} put him back down three times: {short:?}"),
    }
}

/// Down off the chimney's roof to Cali: done within 3 m of her spot.
pub fn down_to_cali(run: &mut Run, stops: &mut Vec<String>, skip: bool) -> Outcome {
    for _ in 0..1500u32 {
        if flat(run.hero().pivot, BY_CALI) < 3.0 {
            return reached();
        }
        // Her scene, which her approach plays, watched (or skipped by △
        // tapped every 20 steps when `skip`).
        if cutscene_name(run).is_some() {
            let tap = skip && run.steps % 20 == 10;
            step(run, stops, Stick::new(0.0, 0.0), [false, false, false, tap]);
        } else {
            toward(run, stops, BY_CALI, [false; 4]);
        }
    }
    Outcome::Unmet {
        cond: format!("never by Cali: {}", run.hero().pivot),
    }
}

/// To the plunger, △ tapped by it (her talk), any scene skipped by △ when
/// `skip`: done when the dynamite wall is off and no scene holds him.
pub fn the_plunger(run: &mut Run, stops: &mut Vec<String>, skip: bool) -> Outcome {
    let plunger = run.at(PLUNGER);
    for k in 0..6000u32 {
        if run.vm.removed(run.placement(DYNAMITE_WALL)) && cutscene_name(run).is_none() {
            return reached();
        }
        let tap = k % 20 == 10;
        if cutscene_name(run).is_some() {
            step(
                run,
                stops,
                Stick::new(0.0, 0.0),
                [false, false, false, skip && tap],
            );
        } else if flat(run.hero().pivot, plunger) > 2.0 {
            // A Giant's body stops him short of 2 m: △ tapped from 4 m on.
            let near = flat(run.hero().pivot, plunger) < 4.0;
            toward(run, stops, plunger, [false, false, false, tap && near]);
        } else {
            step(run, stops, Stick::new(0.0, 0.0), [false, false, false, tap]);
        }
    }
    Outcome::Unmet {
        cond: format!(
            "the dynamite wall stands, him {:.2} m off the plunger",
            flat(run.hero().pivot, plunger)
        ),
    }
}

/// East through the dynamite wall's gap to Setup_003's trigger.
pub fn east_past_the_wall(run: &mut Run, stops: &mut Vec<String>) -> Outcome {
    for _ in 0..1500u32 {
        if flat(run.hero().pivot, SETUP_003_TRIGGER) < 2.0 {
            return reached();
        }
        toward(run, stops, SETUP_003_TRIGGER, [false; 4]);
    }
    Outcome::Unmet {
        cond: format!("never past the dynamite wall: {}", run.hero().pivot),
    }
}

/// Setup_002's foes, by name.
pub fn setup_002_foes() -> Vec<String> {
    guacamole::level_206::WAY_2
        .placements
        .iter()
        .map(|s| (*s).to_owned())
        .collect()
}

/// From the bombs: one carried out of the house and thrown at the castle
/// wall; the two trolls and the Chompies the wall's fall sends at its gap
/// beaten; into the pit, where the rest come down after him; Setup_002 won
/// and the pit's pad woken; up its pad and the ledge's onto the chimney's
/// roof, down to Cali, whose scene plays; the plunger talked to and the
/// dynamite wall gone; east through its gap to Setup_003's trigger.
pub fn to_the_dynamite_wall() -> Vec<Leg> {
    vec![
        Leg::custom("out of the house with a bomb", "out", 900),
        Leg::reach(
            "before the castle wall",
            Place::At(BEFORE_CASTLE_WALL),
            1500,
        ),
        Leg::custom("the bomb at the castle wall", "throw", 800),
        Leg::new(
            "the gap's foes",
            Goal::EndGroup {
                set: None,
                members: [
                    "Enemy_Troll_Near(4)",
                    "Enemy_Troll_Near(30)",
                    "ChompyBot_Chompy_SpawnedBullet(37)",
                    "ChompyBot_Chompy_SpawnedBullet(38)",
                    "ChompyBot_Chompy_SpawnedBullet(39)",
                    "ChompyBot_Chompy_SpawnedBullet(40)",
                ]
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
                except: Vec::new(),
                until: None,
                home: None,
            },
            6000,
        ),
        Leg::custom("into the pit", "pit", 900),
        Leg::new(
            "Setup_002",
            Goal::EndGroup {
                set: None,
                members: setup_002_foes(),
                except: Vec::new(),
                until: Some(Cond::removed(SETUP_002)),
                home: None,
            },
            12000,
        ),
        Leg::new(
            "the pit's pad woken",
            Goal::Until(Cond::removed(PAD_ACTIVATOR)),
            3000,
        ),
        Leg::custom("up the pit's pad", "pit pad", 900),
        Leg::custom("up the ledge's pad", "ledge pad", 900),
        Leg::custom("down to Cali", "cali", 1500).must(Cond::removed("206_IGC_Exploding_Wall")),
        Leg::custom("the plunger", "plunger", 6000),
        Leg::custom("east past the dynamite wall", "east", 1500),
    ]
}

/// The custom pieces of [`into_the_troll_house`] and
/// [`to_the_dynamite_wall`], by name; `skip` skips Cali's scene and the
/// plunger's.
pub fn pieces(piece: &str, run: &mut Run, stops: &mut Vec<String>, skip: bool) -> Outcome {
    match piece {
        "inside" => inside(run, stops),
        "out" => out_of_the_house(run, stops),
        "throw" => throw_at(run, stops, CASTLE_WALL),
        "throw back" => throw_at(run, stops, BACK_ROOM_WALL),
        "pit" => into_the_pit(run, stops),
        "pit pad" => ride(run, stops, PIT_PAD, LEDGE),
        "ledge pad" => ride(run, stops, LEDGE_PAD, ROOF),
        "cali" => down_to_cali(run, stops, skip),
        "plunger" => the_plunger(run, stops, skip),
        "east" => east_past_the_wall(run, stops),
        other => panic!("no piece {other}"),
    }
}

/// openspec AS.3203, AS.3195, AS.3196: level 206 from its start to past
/// the dynamite wall on the test driver, a bomb the way through the castle
/// wall. The seed is the run's stream (`GUAC_TEST_STREAM`, else 5489). At
/// the end the castle wall, Setup_002 with its foes and the pad's activator
/// and the dynamite wall are off, he stands past it unfed, nothing reached
/// off the list and nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_way_to_the_dynamite_wall_driven() {
    let seed = stream_seed(None);
    let named = Named {
        list: "206 to the dynamite wall",
        suite: "giants_level_206",
        test: "drive_lists::level_206s_way_to_the_dynamite_wall_driven",
        seed,
    };
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    let mut legs = into_the_troll_house();
    legs.extend(to_the_dynamite_wall());
    let report = play(
        &mut run,
        &mut stops,
        &named,
        &legs,
        policy_206(),
        &mut |piece, run, stops| pieces(piece, run, stops, false),
    );
    assert_passed(&report, &named, &run);
    for gone in [CASTLE_WALL, SETUP_002, PAD_ACTIVATOR, DYNAMITE_WALL] {
        assert!(run.vm.removed(run.placement(gone)), "{gone} off");
    }
    for foe in guacamole::level_206::WAY_2.placements {
        assert!(run.vm.removed(run.placement(foe)), "{foe} beaten");
    }
    assert!(run.hero().pivot.x > -300.0, "past the dynamite wall");
    assert!(
        off_list_clean(&run),
        "{:#?}",
        guacamole::off_list::lines(&run.vm, LEVEL)
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// The driven way from the start up to, not including, the leg `upto`.
fn way_until(upto: &str) -> Vec<Leg> {
    let mut legs = into_the_troll_house();
    legs.extend(to_the_dynamite_wall());
    let at = legs
        .iter()
        .position(|l| l.name == upto)
        .unwrap_or_else(|| panic!("no leg {upto}"));
    legs.truncate(at);
    legs
}

/// [`to_the_dynamite_wall`] from the leg `from` on.
fn way_from(from: &str) -> Vec<Leg> {
    let legs = to_the_dynamite_wall();
    let at = legs
        .iter()
        .position(|l| l.name == from)
        .unwrap_or_else(|| panic!("no leg {from}"));
    legs.into_iter().skip(at).collect()
}

/// 206 joined with `with` in place of the suite's setup.
fn joined_206_with(stops: &mut Vec<String>, with: Setup) -> Run {
    let (mut run, _) = run_on_level(Mode::Play, LEVEL, with);
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    run
}

/// `legs` played from the start on the run's stream, passed.
fn driven(run: &mut Run, stops: &mut Vec<String>, test: &'static str, legs: &[Leg]) {
    driven_with(run, stops, test, legs, policy_206());
}

/// [`driven`] under `policy`.
fn driven_with(
    run: &mut Run,
    stops: &mut Vec<String>,
    test: &'static str,
    legs: &[Leg],
    policy: Policy,
) {
    let named = Named {
        list: "206 by the castle wall",
        suite: "giants_level_206",
        test,
        seed: stream_seed(None),
    };
    let report = play(
        run,
        stops,
        &named,
        legs,
        policy,
        &mut |piece, run, stops| pieces(piece, run, stops, false),
    );
    assert_passed(&report, &named, run);
}

/// Whether a bomb waits on the spawner to be taken.
fn bomb_waits(run: &Run) -> bool {
    let spawner = run.at(BOMBS);
    bombs(run).iter().any(|(h, b)| {
        b.starts_with("wait")
            && run
                .world
                .actor(*h)
                .is_some_and(|a| flat(a.position, spawner) < 3.0)
    })
}

/// openspec AS.3203: a bomb he carries out of the troll house and never
/// throws bursts over him: no harm to him, and a new one waits on the
/// spawner after.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_bomb_bursts_in_his_hands() {
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    driven(
        &mut run,
        &mut stops,
        "drive_lists::level_206s_bomb_bursts_in_his_hands",
        &way_until("before the castle wall"),
    );
    assert!(carrying(&run), "a bomb over him outside");
    let health = run.health();
    let mut burst = None;
    for k in 0..1200u32 {
        step(&mut run, &mut stops, Stick::new(0.0, 0.0), [false; 4]);
        if !carrying(&run) {
            burst = Some(k);
            break;
        }
    }
    let burst = burst.expect("the bomb bursts");
    println!("the bomb burst {burst} steps outside, step {}", run.steps);
    let mut waits = None;
    for k in 0..600u32 {
        still(&mut run, &mut stops, [false; 4]);
        if bomb_waits(&run) {
            waits = Some(k);
            break;
        }
    }
    println!("a bomb waits on the spawner {waits:?} steps after");
    assert_eq!(run.health(), health, "no harm to him");
    assert!(waits.is_some(), "a new bomb on the spawner");
    assert!(
        !run.vm.removed(run.placement(CASTLE_WALL)),
        "the castle wall stands"
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.3203: a bomb thrown away from the castle wall (south, along
/// the way he came) leaves it standing, and a new one waits on the spawner.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_bomb_thrown_the_wrong_way() {
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    driven(
        &mut run,
        &mut stops,
        "drive_lists::level_206s_bomb_thrown_the_wrong_way",
        &way_until("the bomb at the castle wall"),
    );
    assert!(carrying(&run), "a bomb over him at the wall");
    let away = run.hero().pivot + Vec3::new(0.0, 0.0, -20.0);
    for _ in 0..10 {
        toward(&mut run, &mut stops, away, [false; 4]);
    }
    let mut waits = None;
    for k in 0..1200u32 {
        step(
            &mut run,
            &mut stops,
            Stick::new(0.0, 0.0),
            [false, false, false, k == 0],
        );
        if k > 30 && !carrying(&run) && bomb_waits(&run) {
            waits = Some(k);
            break;
        }
    }
    println!("thrown south; a bomb waits {waits:?} steps on");
    assert!(
        !run.vm.removed(run.placement(CASTLE_WALL)),
        "the castle wall stands"
    );
    assert!(waits.is_some(), "a new bomb on the spawner");
    assert!(stops.is_empty(), "{stops:#?}");
}

/// Before the troll house's back-room wall, and the hat box behind it.
const BEFORE_BACK_ROOM_WALL: Vec3 = Vec3::new(387.18, -302.13, 719.0);
const HAT_BOX: &str = "HatBox_Pickup(2)";

/// openspec AS.3203: a bomb thrown at the back-room wall opens it, and the
/// hat box behind it is reached; the way back out of the house is the door's.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_back_room_wall_to_the_hat_box() {
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    let mut legs = into_the_troll_house();
    legs.extend([
        Leg::reach(
            "before the back-room wall",
            Place::At(BEFORE_BACK_ROOM_WALL),
            1500,
        ),
        Leg::custom("the bomb at the back-room wall", "throw back", 800),
        Leg::new(
            "to the hat box",
            Goal::Reach {
                to: Place::thing(HAT_BOX),
                within: Some(2.0),
            },
            900,
        ),
    ]);
    driven(
        &mut run,
        &mut stops,
        "drive_lists::level_206s_back_room_wall_to_the_hat_box",
        &legs,
    );
    assert!(
        run.vm.removed(run.placement(BACK_ROOM_WALL)),
        "wall (3) off"
    );
    assert!(
        !run.vm.removed(run.placement(CASTLE_WALL)),
        "the castle wall stands"
    );
    // The way out: back past the bombs to the door's exit box.
    driven(
        &mut run,
        &mut stops,
        "drive_lists::level_206s_back_room_wall_to_the_hat_box",
        &[
            Leg::new(
                "back to the bombs",
                Goal::Reach {
                    to: Place::thing(BOMBS),
                    within: Some(3.0),
                },
                1500,
            ),
            Leg::custom("out of the house", "out", 900),
        ],
    );
    assert!(
        run.hero().pivot.y > 0.0,
        "out of the house: {}",
        run.hero().pivot
    );
    assert!(off_list_clean(&run));
    assert!(stops.is_empty(), "{stops:#?}");
}

/// He faces the castle wall and taps `action` every 10 steps: done when
/// the wall is off, unmet after `most` steps.
fn blows_at_the_wall(run: &mut Run, stops: &mut Vec<String>, action: usize, most: u32) -> Outcome {
    let wall = run.at(CASTLE_WALL);
    for _ in 0..10 {
        toward(run, stops, wall, [false; 4]);
    }
    for k in 0..most {
        let mut actions = [false; 4];
        actions[action] = k % 10 == 0;
        step(run, stops, Stick::new(0.0, 0.0), actions);
        if run.vm.removed(run.placement(CASTLE_WALL)) {
            println!("the castle wall opened {k} steps into his blows");
            return reached();
        }
    }
    Outcome::Unmet {
        cond: "the castle wall stands his blows".into(),
    }
}

/// The opening, the first-wall scene, then straight to the castle wall.
fn to_the_castle_wall() -> Vec<Leg> {
    let mut legs: Vec<Leg> = into_the_troll_house().into_iter().take(3).collect();
    legs.push(Leg::reach(
        "before the castle wall",
        Place::At(BEFORE_CASTLE_WALL),
        1500,
    ));
    legs
}

/// openspec AS.3194: Eruptor's attacks, tapped 60 times at the castle
/// wall, leave it standing; a small figure's way through is a bomb.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_castle_wall_stands_a_small_figures_blows() {
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    driven(
        &mut run,
        &mut stops,
        "drive_lists::level_206s_castle_wall_stands_a_small_figures_blows",
        &to_the_castle_wall(),
    );
    for action in [0, 1, 2] {
        let out = blows_at_the_wall(&mut run, &mut stops, action, 600);
        assert!(
            matches!(out, Outcome::Unmet { .. }),
            "action {action}: {out:?}"
        );
    }
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.3194, AS.3195: a Giant (Crusher) from the start opens the
/// castle wall with his attack, no bomb, then takes the rest of the way:
/// the gap's foes, the pit and Setup_002, both pads (a Giant rides them),
/// Cali, the plunger and past the dynamite wall. Nothing off the list.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_giant_way_to_the_dynamite_wall_driven() {
    let mut stops = Vec::new();
    let with = Setup {
        character: Some(CRUSHER),
        ..setup()
    };
    let mut run = joined_206_with(&mut stops, with);
    let mut legs = to_the_castle_wall();
    legs.push(Leg::custom(
        "a Giant's blows at the castle wall",
        "blows",
        800,
    ));
    legs.extend(way_from("the gap's foes"));
    let named = Named {
        list: "206 a Giant's way",
        suite: "giants_level_206",
        test: "drive_lists::level_206s_giant_way_to_the_dynamite_wall_driven",
        seed: stream_seed(None),
    };
    let report = play(
        &mut run,
        &mut stops,
        &named,
        &legs,
        policy_206(),
        &mut |piece, run, stops| match piece {
            "blows" => blows_at_the_wall(run, stops, 0, 800),
            other => pieces(other, run, stops, false),
        },
    );
    assert_passed(&report, &named, &run);
    assert!(bombs(&run).is_empty() || !carrying(&run), "no bomb carried");
    for gone in [CASTLE_WALL, SETUP_002, PAD_ACTIVATOR, DYNAMITE_WALL] {
        assert!(run.vm.removed(run.placement(gone)), "{gone} off");
    }
    assert!(run.hero().pivot.x > -300.0, "past the dynamite wall");
    assert!(
        off_list_clean(&run),
        "{:#?}",
        guacamole::off_list::lines(&run.vm, LEVEL)
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// In the pit, on its floor under the plateau.
fn in_the_pit(run: &Run) -> bool {
    run.hero().pivot.y < 18.5 && flat(run.hero().pivot, PIT) < 20.0
}

/// openspec AS.3195: in the pit while Setup_002 goes on, its pad throws
/// nobody (the fight's end is the way out); won, the same pad throws him up.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_pit_pad_waits_on_the_fight() {
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    driven(
        &mut run,
        &mut stops,
        "drive_lists::level_206s_pit_pad_waits_on_the_fight",
        &way_until("Setup_002"),
    );
    assert!(in_the_pit(&run), "in the pit: {}", run.hero().pivot);
    let early = ride(&mut run, &mut stops, PIT_PAD, LEDGE);
    println!("the pad with the fight on: {early:?}");
    assert!(matches!(early, Outcome::Unmet { .. }), "{early:?}");
    // The bout after the 900 steps on the pad, fed: the pad's waking is
    // what's under test, not his health.
    assert!(in_the_pit(&run), "still in the pit: {}", run.hero().pivot);
    assert!(
        !run.vm.removed(run.placement(SETUP_002)),
        "the fight still on"
    );
    driven_with(
        &mut run,
        &mut stops,
        "drive_lists::level_206s_pit_pad_waits_on_the_fight",
        &way_from("Setup_002")[..4],
        Policy {
            health: guac_drive::Health::Fed {
                under: 0.3,
                to: 1.0,
                most: 30,
            },
            ..policy_206()
        },
    );
    assert!(!in_the_pit(&run), "up out of the pit: {}", run.hero().pivot);
    assert!(stops.is_empty(), "{stops:#?}");
}

/// The chimney's smoke stack on the roof, and the furnace room's exit box.
const SMOKE_STACK: Vec3 = Vec3::new(-334.1, 31.0, -267.2);
const FURNACE_EXIT: Vec3 = Vec3::new(363.6, -297.7, 573.1);

/// openspec AS.3195: after the fight, from the chimney's roof: down the
/// smoke stack into the furnace, its five fire Chompies beaten, out of it
/// into the pit, a walk on each of eight headings there (he stays in the
/// pit, on its floor), then up both pads again and on past the dynamite
/// wall.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_pit_after_the_fight_by_the_smoke_stack() {
    let test = "drive_lists::level_206s_pit_after_the_fight_by_the_smoke_stack";
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    driven(&mut run, &mut stops, test, &way_until("down to Cali"));
    let mut furnace = false;
    for _ in 0..900u32 {
        if run.hero().pivot.y < -250.0 {
            furnace = true;
            break;
        }
        toward(&mut run, &mut stops, SMOKE_STACK, [false; 4]);
    }
    assert!(furnace, "down the smoke stack: {}", run.hero().pivot);
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    println!("in the furnace at {}", run.hero().pivot);
    driven(
        &mut run,
        &mut stops,
        test,
        &[Leg::new(
            "the furnace's Chompies",
            Goal::EndGroup {
                set: None,
                members: guacamole::level_206::FURNACE_FOES
                    .placements
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect(),
                except: Vec::new(),
                until: None,
                home: None,
            },
            6000,
        )],
    );
    for _ in 0..900u32 {
        if run.hero().pivot.y > 0.0 {
            break;
        }
        toward(&mut run, &mut stops, FURNACE_EXIT, [false; 4]);
    }
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(in_the_pit(&run), "out into the pit: {}", run.hero().pivot);
    let mut lowest = f32::MAX;
    for heading in 0..8 {
        let h = (heading as f32 * 45.0).to_radians();
        let far = run.hero().pivot + Vec3::new(h.sin() * 30.0, 0.0, h.cos() * 30.0);
        let pad = run.at(PIT_PAD);
        for _ in 0..150 {
            // The pad, awake since the fight's end, throws him out: turned
            // back short of it.
            if flat(run.hero().pivot, pad) < 5.0 {
                break;
            }
            toward(&mut run, &mut stops, far, [false; 4]);
            lowest = lowest.min(run.hero().pivot.y);
        }
        assert!(in_the_pit(&run), "heading {heading}: {}", run.hero().pivot);
        for _ in 0..150 {
            toward(&mut run, &mut stops, PIT, [false; 4]);
            lowest = lowest.min(run.hero().pivot.y);
        }
    }
    println!("eight headings in the pit, lowest y {lowest:.2}");
    assert!(lowest > 14.0, "{lowest}");
    driven(&mut run, &mut stops, test, &way_from("up the pit's pad"));
    assert!(run.hero().pivot.x > -300.0, "past the dynamite wall");
    assert!(
        off_list_clean(&run),
        "{:#?}",
        guacamole::off_list::lines(&run.vm, LEVEL)
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// A level-1 small figure in Eruptor's place: Cynder (as 210's bouts).
const CYNDER: Character = Character {
    archive: "character/032_cynder.bld",
    load_file: "032_Cynder",
    toy: 32,
};

/// The three streams each kid fights Setup_002 on.
const BOUT_STREAMS: [u32; 3] = [5489, 7, 1031];

/// The mash kid's steps in each half of his bout before it's called held.
const MASH_CAP: u32 = 8000;

/// How one kid's Setup_002 came out.
#[derive(Debug)]
struct Bout {
    seed: u32,
    won: bool,
    died: bool,
    /// His health as the castle wall falls, and when the bout ended.
    start: Option<f32>,
    left: Option<f32>,
    steps: u32,
}

/// Setup_002's foes standing.
fn foes_up(run: &Run) -> usize {
    guacamole::level_206::WAY_2
        .placements
        .iter()
        .filter(|n| !run.vm.removed(run.placement(n)))
        .count()
}

/// The gap's foes standing (the two trolls and the Chompies the wall's fall
/// sends at its gap).
fn gap_foes_up(run: &Run) -> usize {
    foes_up(run)
        - [
            "Enemy_TrollExp_Lobber_S2(1)",
            "Enemy_TrollExp_Lobber_S2(2)",
            "Enemy_TrollExp_Lobber_S2(9)",
            "Enemy_Troll_Near(23)",
            "Enemy_Troll_Near(24)",
        ]
        .iter()
        .filter(|n| !run.vm.removed(run.placement(n)))
        .count()
}

/// openspec AS.3195: a kid's Setup_002, unfed, from the castle wall's fall
/// (the bomb's way there driven, on Eruptor; `character` put on just after).
/// A driven kid is the driver's legs (the gap's foes, into the pit, the
/// fight); a mash-only kid stands at the gap mashing South two steps in four
/// until the gap's foes are gone, is walked down into the pit (the one step
/// the fight needs of him) and mashes there. Ends on the last foe gone (won)
/// or his health out (died).
fn setup_002_bout(character: Option<Character>, mash: bool, seed: u32, test: &'static str) -> Bout {
    let mut stops = Vec::new();
    let with = Setup {
        spare: character,
        stream: Some(seed),
        ..setup()
    };
    let mut run = joined_206_with(&mut stops, with);
    let named = Named {
        list: "206 to Setup_002",
        suite: "giants_level_206",
        test,
        seed,
    };
    let to_wall = way_until("the gap's foes");
    let report = play(
        &mut run,
        &mut stops,
        &named,
        &to_wall,
        policy_206(),
        &mut |piece, run, stops| pieces(piece, run, stops, false),
    );
    assert_passed(&report, &named, &run);
    if character.is_some() {
        run.swap_to().unwrap_or_else(|h| panic!("{h}"));
        for _ in 0..60 {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    let start = run.health();
    let dead = |run: &Run| run.health().is_none_or(|h| h <= 0.0);
    let mut steps = 0u32;
    if mash {
        let mut mash_until =
            |run: &mut Run, stops: &mut Vec<String>, done: &dyn Fn(&Run) -> bool| {
                for k in 0..MASH_CAP {
                    if dead(run) || done(run) {
                        return;
                    }
                    step(
                        run,
                        stops,
                        Stick::new(0.0, 0.0),
                        [k % 4 < 2, false, false, false],
                    );
                    steps += 1;
                }
            };
        mash_until(&mut run, &mut stops, &|run| gap_foes_up(run) == 0);
        println!(
            "{test} {seed}: at the gap to step {}, health {:?}, gap foes up {}, all up {}",
            run.steps,
            run.health(),
            gap_foes_up(&run),
            foes_up(&run)
        );
        if !dead(&run) && gap_foes_up(&run) == 0 {
            let down = into_the_pit(&mut run, &mut stops);
            assert!(matches!(down, Outcome::Reached { .. }), "{down:?}");
            mash_until(&mut run, &mut stops, &|run| foes_up(run) == 0);
        }
    } else {
        let report = play(
            &mut run,
            &mut stops,
            &named,
            &way_from("the gap's foes")[..3],
            policy_206(),
            &mut |piece, run, stops| pieces(piece, run, stops, false),
        );
        for leg in ["the gap's foes", "into the pit", "Setup_002"] {
            if let Some(l) = report.leg(leg) {
                println!(
                    "{test} {seed} {leg}: {:?}, fought {}",
                    l.outcome,
                    l.fought.len()
                );
                steps += l.steps;
            }
        }
    }
    let died = dead(&run);
    let won = !died && foes_up(&run) == 0;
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
/// or (a mash kid only) held at the mash's cap with foes up.
fn setup_002_kids(character: Option<Character>, mash: bool, test: &'static str) {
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
            b.won || b.died || mash,
            "a driven bout neither won nor died: {b:?}"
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
fn level_206s_setup_002_eruptor_driven() {
    setup_002_kids(
        None,
        false,
        "drive_lists::level_206s_setup_002_eruptor_driven",
    );
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_setup_002_eruptor_mashing() {
    setup_002_kids(
        None,
        true,
        "drive_lists::level_206s_setup_002_eruptor_mashing",
    );
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_setup_002_small_figure_driven() {
    setup_002_kids(
        Some(CYNDER),
        false,
        "drive_lists::level_206s_setup_002_small_figure_driven",
    );
}

/// openspec AS.3196: Cali's scene and the plunger's skipped by △: the way
/// past the dynamite wall is the same, the walk down to her shorter than
/// with her scene watched.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_dynamite_wall_scenes_skipped() {
    let test = "drive_lists::level_206s_dynamite_wall_scenes_skipped";
    let named = |seed| Named {
        list: "206 to the dynamite wall",
        suite: "giants_level_206",
        test,
        seed,
    };
    let mut lengths = Vec::new();
    for skip in [false, true] {
        let mut stops = Vec::new();
        let mut run = joined_206(&mut stops);
        let n = named(stream_seed(None));
        let report = play(
            &mut run,
            &mut stops,
            &n,
            &way_until("east past the dynamite wall"),
            policy_206(),
            &mut |piece, run, stops| pieces(piece, run, stops, skip),
        );
        assert_passed(&report, &n, &run);
        assert!(run.vm.removed(run.placement(DYNAMITE_WALL)), "the wall off");
        assert!(stops.is_empty(), "{stops:#?}");
        let cali = report.leg("down to Cali").expect("its leg").steps;
        let plunger = report.leg("the plunger").expect("its leg").steps;
        println!("skip {skip}: down to Cali {cali} steps, the plunger {plunger}");
        lengths.push(cali + plunger);
    }
    assert!(lengths[1] < lengths[0], "{lengths:?}");
}

/// openspec AS.3421: with the castle wall standing the pit is out of reach.
/// Its own trigger doesn't start the fight (`Setup_002_Controller` waits on
/// the wall's removal first, its foes idle on the ledges), so a kid in the
/// pit before the wall falls would meet a pad that never wakes: from the
/// start he walks at the pit from 16 points 25 m round it, jumping, and
/// never gets under the plateau or nearer than the wall, which stands.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_pit_out_of_reach_while_the_castle_wall_stands() {
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    driven(
        &mut run,
        &mut stops,
        "drive_lists::level_206s_pit_out_of_reach_while_the_castle_wall_stands",
        &to_the_castle_wall()[..3],
    );
    let home = run.hero().pivot;
    let (mut lowest, mut nearest) = (f32::MAX, f32::MAX);
    for i in 0..16 {
        run.put(home, 0.0);
        for _ in 0..20 {
            still(&mut run, &mut stops, [false; 4]);
        }
        let a = (i as f32 * 22.5).to_radians();
        let via = PIT + Vec3::new(a.sin() * 25.0, 7.0, a.cos() * 25.0);
        for _ in 0..500 {
            toward(&mut run, &mut stops, via, [false; 4]);
        }
        for _ in 0..500 {
            let jump = run.steps.is_multiple_of(30);
            toward(&mut run, &mut stops, PIT, [false, false, jump, false]);
            lowest = lowest.min(run.hero().pivot.y);
            nearest = nearest.min(flat(run.hero().pivot, PIT));
        }
    }
    println!("16 ways at the pit: lowest y {lowest:.2}, nearest {nearest:.1} m");
    assert!(lowest > 21.0, "under the plateau: {lowest}");
    assert!(nearest > 15.0, "at the pit: {nearest}");
    assert!(
        !run.vm.removed(run.placement(CASTLE_WALL)),
        "the wall stands"
    );
    assert_eq!(
        run.vm.behaviour(run.placement(SETUP_002)),
        Some("check for trigger"),
        "Setup_002 still waits on the wall"
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.3421: beaten in the pit with the fight on (his health set to
/// 0), the foes stay in reach of the pit, the next figure put down comes in
/// where he fell and wins it, and the pad wakes and throws him out.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_pit_beaten_then_a_second_figure_wins_it() {
    let test = "drive_lists::level_206s_pit_beaten_then_a_second_figure_wins_it";
    let mut stops = Vec::new();
    let with = Setup {
        spare: Some(CYNDER),
        ..setup()
    };
    let mut run = joined_206_with(&mut stops, with);
    driven(&mut run, &mut stops, test, &way_until("Setup_002"));
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(in_the_pit(&run), "in the pit: {}", run.hero().pivot);
    assert!(!run.vm.removed(run.placement(SETUP_002)), "the fight on");
    set_health(&mut run, 0.0);
    for _ in 0..400 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(!run.vm.removed(run.placement(SETUP_002)), "still on");
    let fell = run.hero().pivot;
    run.swap_to().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    println!(
        "in at {} from {fell}, health {:?}",
        run.hero().pivot,
        run.health()
    );
    assert!(in_the_pit(&run), "in where he fell: {}", run.hero().pivot);
    driven_with(
        &mut run,
        &mut stops,
        test,
        &way_from("Setup_002")[..3],
        Policy {
            health: guac_drive::Health::Fed {
                under: 0.3,
                to: 1.0,
                most: 30,
            },
            ..policy_206()
        },
    );
    assert!(!in_the_pit(&run), "up out of the pit: {}", run.hero().pivot);
    assert!(stops.is_empty(), "{stops:#?}");
}

/// The Giant's statue by the troll house's door, and where he stands to lift it.
const STATUE: &str = "Titan_CarriableObject_Statue_v1_(1)";

/// openspec AS.3297: Crusher lifts the statue (△ tapped at its prompt, then
/// mashed), carries it to the castle wall and throws it: the wall opens and
/// Setup_002 wakes; then a small figure swapped in where he stands takes
/// the rest of the way, the gap's foes to past the dynamite wall.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_giant_throws_the_statue_at_the_castle_wall() {
    let test = "drive_lists::level_206s_giant_throws_the_statue_at_the_castle_wall";
    let mut stops = Vec::new();
    let with = Setup {
        character: Some(CRUSHER),
        spare: Some(CYNDER),
        ..setup()
    };
    let mut run = joined_206_with(&mut stops, with);
    driven(&mut run, &mut stops, test, &to_the_castle_wall());
    let behaviour = |run: &Run| {
        run.vm
            .behaviour(run.placement(STATUE))
            .unwrap_or("-")
            .to_owned()
    };
    let mut seen: Vec<String> = Vec::new();
    for k in 0..1800u32 {
        let b = behaviour(&run);
        if seen.last() != Some(&b) {
            seen.push(b.clone());
        }
        if b == "carrying" {
            break;
        }
        let me = run.hero().pivot;
        let at = run.at(STATUE);
        run.bench.view = (at.x - me.x).atan2(at.z - me.z).to_degrees();
        run.bench.hold_view = true;
        let push = if flat(me, at) > 3.0 { 1.0 } else { 0.0 };
        let press = if b == "wait for button press" {
            k % 30 == 0
        } else {
            k % 8 < 4
        };
        step(
            &mut run,
            &mut stops,
            Stick::new(0.0, push),
            [false, false, false, press],
        );
    }
    let wall = run.at(CASTLE_WALL);
    let mut opened = None;
    for k in 0..1500u32 {
        let b = behaviour(&run);
        if seen.last() != Some(&b) {
            seen.push(b.clone());
        }
        if run.vm.removed(run.placement(CASTLE_WALL)) {
            opened = Some(run.steps);
            break;
        }
        let me = run.hero().pivot;
        run.bench.view = (wall.x - me.x).atan2(wall.z - me.z).to_degrees();
        run.bench.hold_view = true;
        let near = flat(me, wall) <= 6.0;
        let push = if near { 0.0 } else { 1.0 };
        step(
            &mut run,
            &mut stops,
            Stick::new(0.0, push),
            [false, false, false, near && k % 8 < 4],
        );
    }
    run.bench.hold_view = false;
    println!("the statue: {seen:?}; the wall opened at {opened:?}");
    assert!(seen.iter().any(|b| b == "carrying"), "lifted: {seen:?}");
    assert!(
        seen.iter().any(|b| b == "object thrown"),
        "thrown: {seen:?}"
    );
    assert!(opened.is_some(), "the castle wall opened: {seen:?}");
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert_ne!(
        run.vm.behaviour(run.placement(SETUP_002)),
        Some("check for trigger"),
        "Setup_002 woken"
    );
    run.swap_to().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    driven_with(
        &mut run,
        &mut stops,
        test,
        &way_from("the gap's foes"),
        Policy {
            health: guac_drive::Health::Fed {
                under: 0.3,
                to: 1.0,
                most: 30,
            },
            ..policy_206()
        },
    );
    assert!(run.hero().pivot.x > -300.0, "past the dynamite wall");
    assert!(
        off_list_clean(&run),
        "{:#?}",
        guacamole::off_list::lines(&run.vm, LEVEL)
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// Setup_003's controller past the dynamite wall.
const SETUP_003: &str = "Setup_003_Controller";

/// Setup_003's foes, by name.
pub fn setup_003_foes() -> Vec<String> {
    guacamole::level_206::WAY_3
        .placements
        .iter()
        .map(|s| (*s).to_owned())
        .collect()
}

/// Past the dynamite wall: Setup_003's trigger, its scenes and its foes
/// beaten, the controller off.
pub fn the_third_fight() -> Vec<Leg> {
    vec![Leg::new(
        "Setup_003",
        Goal::EndGroup {
            set: None,
            members: setup_003_foes(),
            except: Vec::new(),
            until: Some(Cond::removed(SETUP_003)),
            home: None,
        },
        20000,
    )]
}

/// openspec AS.3295: level 206 from its start through Setup_003 on the test
/// driver. The seed is the run's stream (`GUAC_TEST_STREAM`, else 5489). At
/// the end every foe of it is beaten and its controller off, nothing reached
/// off the list and nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_third_fight_driven() {
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    let mut legs = into_the_troll_house();
    legs.extend(to_the_dynamite_wall());
    legs.extend(the_third_fight());
    driven(
        &mut run,
        &mut stops,
        "drive_lists::level_206s_third_fight_driven",
        &legs,
    );
    for foe in guacamole::level_206::WAY_3.placements {
        assert!(run.vm.removed(run.placement(foe)), "{foe} beaten");
    }
    assert!(run.vm.removed(run.placement(SETUP_003)), "its set off");
    assert!(
        off_list_clean(&run),
        "{:#?}",
        guacamole::off_list::lines(&run.vm, LEVEL)
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// One scene seen on a run: its name, the steps it started and ended, and
/// where the riveter Troll and the Chompy machine stood as it ended.
#[derive(Debug)]
struct Seen {
    name: String,
    from: u32,
    to: u32,
    /// Whether the foe's card came up while it held.
    card: bool,
    after: Vec<(String, Option<Vec3>)>,
    /// The same 100 steps on.
    later: Vec<(String, Option<Vec3>)>,
}

/// The two foes the scenes past the dynamite wall move.
const REVEALED: [&str; 2] = ["Enemy_Troll_BFG(1)", "Enemy_ChompyBot9000(1)"];

/// Where `name` stands, while it isn't taken off.
fn standing_at(run: &Run, name: &str) -> Option<Vec3> {
    let (h, _) = run.placed(name);
    if run.vm.removed(run.placement(name)) {
        return None;
    }
    run.world.actor(h).map(|a| a.position)
}

/// The whole way through Setup_003 on the run's stream, each scene from
/// the dynamite wall on watched, or skipped by △ tapped every 20 steps
/// while it holds when `skip`. Returns the run and each scene seen past
/// the dynamite wall.
fn third_fight_scenes(stops: &mut Vec<String>, skip: bool, test: &'static str) -> (Run, Vec<Seen>) {
    let mut run = joined_206(stops);
    let mut legs = into_the_troll_house();
    legs.extend(to_the_dynamite_wall());
    let past = legs.len();
    legs.extend(the_third_fight());
    let named = Named {
        list: "206 through Setup_003",
        suite: "giants_level_206",
        test,
        seed: stream_seed(None),
    };
    let mut seen: Vec<Seen> = Vec::new();
    let mut open: Option<(String, u32, bool)> = None;
    let mut wall_off = false;
    let report = play_with(
        &mut run,
        stops,
        &named,
        &legs,
        policy_206(),
        &mut |piece, run, stops| pieces(piece, run, stops, false),
        &mut |run, _| {
            wall_off |= run.vm.removed(run.placement(DYNAMITE_WALL))
                && flat(run.hero().pivot, SETUP_003_TRIGGER) < 40.0;
            let now = cutscene_name(run);
            if let Some((name, from, card)) = open.take() {
                let card =
                    card || guacamole::announcements::enemy_card(&run.vm, &run.world).is_some();
                if now.as_deref() == Some(name.as_str()) {
                    open = Some((name, from, card));
                } else {
                    let after = REVEALED
                        .iter()
                        .map(|f| ((*f).to_owned(), standing_at(run, f)))
                        .collect();
                    seen.push(Seen {
                        name,
                        from,
                        to: run.steps,
                        card,
                        after,
                        later: Vec::new(),
                    });
                }
            }
            for s in seen.iter_mut() {
                if run.steps == s.to + 100 {
                    s.later = REVEALED
                        .iter()
                        .map(|f| ((*f).to_owned(), standing_at(run, f)))
                        .collect();
                }
            }
            if open.is_none()
                && wall_off
                && let Some(n) = now
            {
                open = Some((n, run.steps, false));
            }
            if skip && open.is_some() && run.steps % 20 == 10 {
                run.bench.pads[0].actions[3] = true;
            }
        },
    );
    assert!(past > 0);
    assert_passed(&report, &named, &run);
    (run, seen)
}

/// openspec AS.3295: Setup_003's two reveals past the dynamite wall,
/// watched: the riveter Troll's as the trigger is reached, then the Chompy
/// machine's once the trolls and Chompies are gone; both foes beaten after
/// and the controller off. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_third_fight_scenes_watched() {
    let mut stops = Vec::new();
    let (run, seen) = third_fight_scenes(
        &mut stops,
        false,
        "drive_lists::level_206s_third_fight_scenes_watched",
    );
    for s in &seen {
        println!(
            "{} {}..{} ({} steps, card {}) {:?} then {:?}",
            s.name,
            s.from,
            s.to,
            s.to - s.from,
            s.card,
            s.after,
            s.later
        );
        assert!(s.to - s.from > 150, "{} watched whole", s.name);
    }
    let names: Vec<&str> = seen.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["206_IGC_Troll_BFG", "206_IGC_Chompy_Bot"]);
    assert!(run.vm.removed(run.placement(SETUP_003)), "its set off");
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.3295: the same two reveals skipped by △: each ends sooner
/// than watched, the fight goes on to its end the same.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_third_fight_scenes_skipped() {
    let mut stops = Vec::new();
    let (run, seen) = third_fight_scenes(
        &mut stops,
        true,
        "drive_lists::level_206s_third_fight_scenes_skipped",
    );
    for s in &seen {
        println!(
            "{} {}..{} ({} steps, card {}) {:?} then {:?}",
            s.name,
            s.from,
            s.to,
            s.to - s.from,
            s.card,
            s.after,
            s.later
        );
        assert!(s.to - s.from < 120, "{} skipped", s.name);
    }
    let names: Vec<&str> = seen.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["206_IGC_Troll_BFG", "206_IGC_Chompy_Bot"]);
    assert!(run.vm.removed(run.placement(SETUP_003)), "its set off");
    assert!(stops.is_empty(), "{stops:#?}");
}

/// Setup_003's foes standing.
fn third_foes_up(run: &Run) -> usize {
    guacamole::level_206::WAY_3
        .placements
        .iter()
        .filter(|n| !run.vm.removed(run.placement(n)))
        .count()
}

/// openspec AS.3295: a kid's Setup_003, unfed, from its trigger past the
/// dynamite wall (the way there driven on Eruptor, `character` put on just
/// after). A driven kid is the driver's leg; a mash-only kid stands at the
/// trigger mashing South two steps in four. Ends won (the controller off),
/// died (his health out) or, a mash kid only, held at the cap.
fn setup_003_bout(character: Option<Character>, mash: bool, seed: u32, test: &'static str) -> Bout {
    let mut stops = Vec::new();
    let with = Setup {
        spare: character,
        stream: Some(seed),
        ..setup()
    };
    let mut run = joined_206_with(&mut stops, with);
    let named = Named {
        list: "206 to Setup_003",
        suite: "giants_level_206",
        test,
        seed,
    };
    let mut legs = into_the_troll_house();
    legs.extend(to_the_dynamite_wall());
    let report = play(
        &mut run,
        &mut stops,
        &named,
        &legs,
        policy_206(),
        &mut |piece, run, stops| pieces(piece, run, stops, false),
    );
    assert_passed(&report, &named, &run);
    if character.is_some() {
        run.swap_to().unwrap_or_else(|h| panic!("{h}"));
        for _ in 0..60 {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    let start = run.health();
    let dead = |run: &Run| run.health().is_none_or(|h| h <= 0.0);
    let over = |run: &Run| run.vm.removed(run.placement(SETUP_003));
    let mut steps = 0u32;
    if mash {
        for k in 0..2 * MASH_CAP {
            if dead(&run) || over(&run) {
                break;
            }
            step(
                &mut run,
                &mut stops,
                Stick::new(0.0, 0.0),
                [k % 4 < 2, false, false, false],
            );
            steps += 1;
        }
    } else {
        let report = play(
            &mut run,
            &mut stops,
            &named,
            &the_third_fight(),
            policy_206(),
            &mut |piece, run, stops| pieces(piece, run, stops, false),
        );
        if let Some(l) = report.leg("Setup_003") {
            println!("{test} {seed}: {:?}, fought {}", l.outcome, l.fought.len());
            steps += l.steps;
        }
    }
    let died = dead(&run);
    let won = !died && over(&run);
    for f in guacamole::level_206::WAY_3.placements {
        if !run.vm.removed(run.placement(f)) {
            println!(
                "{test} {seed}: up {f} at {:?} in {:?}",
                standing_at(&run, f),
                run.vm.behaviour(run.placement(f))
            );
        }
    }
    println!(
        "{test} {seed}: foes up {}, the controller in {:?}, him at {}",
        third_foes_up(&run),
        run.vm.behaviour(run.placement(SETUP_003)),
        run.hero().pivot
    );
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

/// One kind of kid's Setup_003 on every stream, printed, each ending won,
/// dead or (a mash kid only) held at the mash's cap with foes up.
fn setup_003_kids(character: Option<Character>, mash: bool, test: &'static str) {
    let bouts: Vec<Bout> = BOUT_STREAMS
        .iter()
        .map(|&seed| setup_003_bout(character, mash, seed, test))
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
            b.won || b.died || mash,
            "a driven bout neither won nor died: {b:?}"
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
fn level_206s_setup_003_eruptor_driven() {
    setup_003_kids(
        None,
        false,
        "drive_lists::level_206s_setup_003_eruptor_driven",
    );
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_setup_003_eruptor_mashing() {
    setup_003_kids(
        None,
        true,
        "drive_lists::level_206s_setup_003_eruptor_mashing",
    );
}

#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_setup_003_small_figure_driven() {
    setup_003_kids(
        Some(CYNDER),
        false,
        "drive_lists::level_206s_setup_003_small_figure_driven",
    );
}

/// openspec AS.3295: beaten in Setup_003 with its first trolls on him (his
/// health set to 0 once they're in battle), the fight stays on; the next
/// figure put down comes in where he fell, meets the foes still up and
/// wins it fed, the controller off.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_third_fight_beaten_then_a_second_figure_wins_it() {
    let test = "drive_lists::level_206s_third_fight_beaten_then_a_second_figure_wins_it";
    let mut stops = Vec::new();
    let with = Setup {
        spare: Some(CYNDER),
        ..setup()
    };
    let mut run = joined_206_with(&mut stops, with);
    let mut legs = into_the_troll_house();
    legs.extend(to_the_dynamite_wall());
    driven(&mut run, &mut stops, test, &legs);
    let mut battle = None;
    for _ in 0..2000 {
        still(&mut run, &mut stops, [false; 4]);
        if run.vm.behaviour(run.placement("Enemy_Troll_Near(20)")) == Some("battle") {
            battle = Some(run.steps);
            break;
        }
    }
    assert!(battle.is_some(), "the first trolls in battle");
    let up = third_foes_up(&run);
    set_health(&mut run, 0.0);
    for _ in 0..400 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let fell = run.hero().pivot;
    let held = run
        .vm
        .behaviour(run.placement(SETUP_003))
        .map(str::to_owned);
    assert!(!run.vm.removed(run.placement(SETUP_003)), "the fight on");
    run.swap_to().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    println!(
        "beaten at step {battle:?} with {up} up; the controller in {held:?}; in at {} from {fell}, health {:?}, {} up",
        run.hero().pivot,
        run.health(),
        third_foes_up(&run)
    );
    assert!(
        flat(run.hero().pivot, fell) < 5.0,
        "in where he fell: {}",
        run.hero().pivot
    );
    assert_eq!(third_foes_up(&run), up, "the same foes up");
    driven_with(
        &mut run,
        &mut stops,
        test,
        &the_third_fight(),
        Policy {
            health: guac_drive::Health::Fed {
                under: 0.3,
                to: 1.0,
                most: 30,
            },
            ..policy_206()
        },
    );
    assert!(run.vm.removed(run.placement(SETUP_003)), "its set off");
    assert!(stops.is_empty(), "{stops:#?}");
}

/// The first lock, by the island past Setup_003.
const FIRST_LOCK: &str = "Lock_Template_first";

/// openspec AS.3296: past Setup_003 on a run that plays lock puzzles (as a
/// `played-lock-puzzles` build does, with the locks that build lists): the
/// Chompy machine beaten, Cali marks the locks live and plays her scene;
/// the first lock, walked up to and talked to by △, puts up its own board
/// (`LockPuzzle_00_1st`), which its fewest turns posted as a pad posts them
/// win; the lock reads the win and bursts. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_first_lock_played_past_the_third_fight() {
    let test = "drive_lists::level_206s_first_lock_played_past_the_third_fight";
    let locks: &'static [&'static str] = Box::leak(
        guacamole::lock_puzzle::listed(LEVEL)
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    assert_eq!(locks, [FIRST_LOCK]);
    let mut stops = Vec::new();
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL,
        Setup {
            placements: locks,
            ..setup()
        },
    );
    run.world.lock_puzzles.play();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let mut legs = into_the_troll_house();
    legs.extend(to_the_dynamite_wall());
    legs.extend(the_third_fight());
    driven(&mut run, &mut stops, test, &legs);
    // Cali's turn: the locks live, her scene, the hand back.
    let inactive = |run: &Run| {
        let g = run.vm.program().global_named("Puzzle_Locks_Inactive")?;
        run.vm.global_peek(g).map(|v| run.vm.value(v))
    };
    assert_eq!(inactive(&run), Some(Value::Int(1)), "inactive till now");
    let mut scenes: Vec<(u32, String)> = Vec::new();
    let from = run.steps;
    while run.steps < from + 3000 {
        still(&mut run, &mut stops, [false; 4]);
        if let Some(n) = cutscene_name(&run)
            && scenes.last().map(|(_, s)| s) != Some(&n)
        {
            scenes.push((run.steps, n));
        }
        if inactive(&run) == Some(Value::Int(0))
            && cutscene_name(&run).is_none()
            && !guacamole::anchors::scene_holds(&run.vm)
            && run.steps > from + 60
        {
            break;
        }
    }
    println!(
        "after the machine: scenes {scenes:?}, live at step {}",
        run.steps
    );
    assert_eq!(inactive(&run), Some(Value::Int(0)), "the locks live");
    assert_eq!(scenes.len(), 1, "Cali's scene over the fields: {scenes:?}");
    // Up to the lock: its pedestal stands solid, about 2.7 m off is as
    // near as he gets.
    let lock_at = run.at(FIRST_LOCK);
    for _ in 0..1500u32 {
        if flat(run.hero().pivot, lock_at) < 3.0 {
            break;
        }
        toward(&mut run, &mut stops, lock_at, [false; 4]);
    }
    let near = flat(run.hero().pivot, lock_at);
    println!("by the lock {near:.2} m off at {}", run.hero().pivot);
    // Talked to: △ and the bottom face in turn every 20 steps till the
    // board is up.
    let lock = run.placed(FIRST_LOCK).0;
    let mut up = None;
    for k in 0..900u32 {
        run.bench.view = (lock_at.x - run.hero().pivot.x)
            .atan2(lock_at.z - run.hero().pivot.z)
            .to_degrees();
        run.bench.hold_view = true;
        let press = match k % 40 {
            0 => [false, false, false, true],
            20 => [true, false, false, false],
            _ => [false; 4],
        };
        step(&mut run, &mut stops, Stick::new(0.0, 0.0), press);
        if run
            .world
            .lock_puzzles
            .live
            .as_ref()
            .is_some_and(|l| l.puzzle.is_some() && l.lock == Some(lock))
        {
            up = Some(run.steps);
            break;
        }
    }
    run.bench.hold_view = false;
    assert!(up.is_some(), "its board up, {near:.2} m off");
    let (name, way) = {
        let live = run.world.lock_puzzles.live.as_ref().unwrap();
        let way = live
            .puzzle
            .as_ref()
            .unwrap()
            .solve()
            .expect("the board wins");
        (live.name.clone(), way)
    };
    println!(
        "its board {name:?} up at {up:?}, won in {} turns: {way:?}",
        way.len()
    );
    assert_eq!(name.as_deref(), Some("LockPuzzle_00_1st"), "its own board");
    for t in &way {
        let x = if *t == guacamole::lock_rules::Turn::Right {
            1.0
        } else {
            -1.0
        };
        for _ in 0..8 {
            step(&mut run, &mut stops, Stick::new(x, 0.0), [false; 4]);
        }
        for _ in 0..8 {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    let gone = |run: &Run| -> Vec<String> {
        run.files
            .placed
            .iter()
            .filter(|p| p.obj.unit == super::common::LEVEL)
            .filter(|p| {
                run.handles
                    .get(&p.obj)
                    .and_then(|h| run.vm.placement_of(*h))
                    .is_some_and(|id| run.vm.removed(id))
            })
            .map(|p| p.name.clone())
            .collect()
    };
    let before = gone(&run);
    let mut burst = None;
    for _ in 0..900u32 {
        still(&mut run, &mut stops, [false; 4]);
        if run.vm.removed(run.placement(FIRST_LOCK)) {
            burst = Some(run.steps);
            break;
        }
    }
    for _ in 0..240u32 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let after: Vec<String> = gone(&run)
        .into_iter()
        .filter(|n| !before.contains(n))
        .collect();
    println!("taken off with the lock: {after:?}");
    println!(
        "ends {:?}, the lock burst at {burst:?}",
        run.world.lock_puzzles.ends
    );
    assert_eq!(
        run.world.lock_puzzles.ends.last(),
        Some(&guacamole::lock_puzzle::WON)
    );
    assert!(burst.is_some(), "the lock burst");
    assert!(stops.is_empty(), "{stops:#?}");
}

/// The bomb's countdown numbers standing: its timer clones (`BombTImer.ai`),
/// each a count's numeral.
fn bomb_timers(run: &Run) -> usize {
    run.world
        .clones()
        .into_iter()
        .filter(|h| run.world.name(*h) == "Bomb_Timer")
        .filter(|h| run.world.actor(*h).is_some_and(|a| !a.removed))
        .count()
}

/// openspec AS.3300: the bomb's countdown numeral left where the bomb
/// burst is its timer's own fade. Each count past the first clones a timer
/// at the bomb that follows it and fades its numeral out over 2 s, then
/// takes itself off; thrown at the castle wall, the bomb bursts on it before
/// its count runs out, and the timers it left stop where it burst, fading.
/// So one stands as the wall falls, and the last is gone within 2 s (120
/// steps) and a hair.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_bomb_numerals_fade_out_after_the_burst() {
    let test = "drive_lists::level_206s_bomb_numerals_fade_out_after_the_burst";
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    driven(&mut run, &mut stops, test, &way_until("the gap's foes"));
    assert!(run.vm.removed(run.placement(CASTLE_WALL)), "the wall down");
    let fell = run.steps;
    let at_fall = bomb_timers(&run);
    let mut gone = None;
    for _ in 0..300u32 {
        still(&mut run, &mut stops, [false; 4]);
        if bomb_timers(&run) == 0 {
            gone = Some(run.steps - fell);
            break;
        }
    }
    println!("{at_fall} numerals as the wall fell at step {fell}, the last gone {gone:?} steps on");
    assert!(at_fall > 0, "a numeral stands as the wall falls");
    assert!(gone.is_some_and(|g| g <= 125), "faded out: {gone:?}");
    assert!(stops.is_empty(), "{stops:#?}");
}

/// Openspec AS.3510's census against its one known case: 206 driven to
/// Setup_003's trigger (stream 5489 unless `GUAC_TEST_STREAM`), then a kid
/// standing still 4,000 steps with every creature watched by
/// `common::stuck::StuckFoes`. The riveter goes `shootgun` and holds it with
/// no clip on him (his charge clip refused while its copy played); the
/// census names him and no one else. A set-down stand at the trigger
/// (`giants_stuck_foes`) never wakes this fight, so this is where the
/// census is shown to see a stuck foe. AS.3510's fix empties the list.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_riveter_held_at_the_third_fight_is_named_by_the_census() {
    let mut stops = Vec::new();
    let seed = stream_seed(None);
    let mut run = joined_206_with(
        &mut stops,
        Setup {
            stream: Some(seed),
            ..setup()
        },
    );
    let named = Named {
        list: "206 to Setup_003",
        suite: "giants_level_206",
        test: "drive_lists::level_206s_riveter_held_at_the_third_fight_is_named_by_the_census",
        seed,
    };
    let mut legs = into_the_troll_house();
    legs.extend(to_the_dynamite_wall());
    let report = play(
        &mut run,
        &mut stops,
        &named,
        &legs,
        policy_206(),
        &mut |piece, run, stops| pieces(piece, run, stops, false),
    );
    assert_passed(&report, &named, &run);
    let mut foes = super::common::stuck::StuckFoes::default();
    let from = run.steps;
    for _ in 0..4000 {
        step(&mut run, &mut stops, Stick::new(0.0, 0.0), [false; 4]);
        foes.record(&run);
    }
    let stuck = foes.lines();
    println!(
        "stood {from}..{} at {}: stuck {stuck:#?}, never a clip {:#?}",
        run.steps,
        run.hero().pivot,
        foes.silent_lines()
    );
    assert!(
        flat(run.hero().pivot, SETUP_003_TRIGGER) < 5.0,
        "he stood at the trigger"
    );
    if seed == 5489 {
        assert_eq!(stuck.len(), 1, "{stuck:#?}");
        assert!(
            stuck[0].starts_with("Enemy_Troll_BFG(1) ") && stuck[0].contains("`shootgun`"),
            "{stuck:#?}"
        );
    }
    assert!(stops.is_empty(), "{stops:#?}");
}
