//! Level 210 on the dump (openspec AS.2846-2850, AS.2854): the opening
//! played and skipped, a figure lifted and swapped during it, the first
//! post's swap, and the driven way from the start through Setup_001 to the
//! terrace its jump pad throws him onto, with the quit's save there; the
//! east gate's two keys and the card gate before the second (AS.2856).

use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::{Mode, Value};
use guac_server::saves::SaveValues;
use guacamole::script_engine::Pad;
use guacamole::story_save::{self, Session};

mod common;
#[path = "drive_lists/level_210.rs"]
mod drive_lists;

use common::cards;
use common::*;

const LEVEL: &str = guacamole::level_210::LEVEL;
const INTRO: &str = "210_Intro_IGC";
const POST: &str = "Cutscene_WorldSwapper";
const TRIGGER: &str = "Setup_001_Trigger(1)";
const SETUP_001: &str = "Setup_001_Controller";
const ATTACK: &str = "Town Attack CS";
const EXIT: &str = "Westminster Exit";
const PAD: &str = "PvP_JumpPad_VIllage_Activate";
/// The terrace's west side, 13 m on from where the pad sets him down.
const TERRACE_WEST: Vec3 = Vec3::new(29.4, -9.6, -226.3);
/// The level's start marker (`_LevelInit`), where the opening hands over.
const START: Vec3 = Vec3::new(63.732, -12.731, -108.652);
const HOST: &str = "01HOSTPROFILE";
/// The east gate, a key door of two locks (its id 2).
const EAST_GATE: &str = "Door_Template_Skylanders_2(1)";
/// House Left_3's card player, whose won game the card gate's watcher reads.
const CARD_PLAYER: &str = "CardGame_Template(1)";
const GATE_WATCHER: &str = "GateWatcher";
/// The room's spike gate before the room key, its open set the watcher.
const CARD_GATE: &str = "Spike_Gate_Wooden_Template(1)";
/// Setup_002's controller and the fire Chompy's reveal, placement and scene.
const SETUP_002: &str = "Setup_002_Controller";
const REVEAL: &str = "IGC_Fire_Chompy";
const REVEAL_SCENE: &str = "IGC_Fire_Chompy_Reveal_210";
/// The fences the square's post's flat world spawns across the terrace key.
const FENCE: &str = "Fence Spawner_Template";

/// What one game at the card gate came to: its first and last steps and
/// the board's last behaviour (`won`, `lost`, or the pick a quit left).
#[derive(Debug, Clone)]
struct CardGame {
    start: u32,
    end: u32,
    last: Option<String>,
}

/// A sitting at the card gate's player ([`card_gate_sitting`]): the step
/// his question came, the hand select's offer, each game, the scenes seen.
#[derive(Debug, Default)]
struct Sitting {
    asked: Option<u32>,
    offer: Option<guacamole::card_game::HandOffer>,
    games: Vec<CardGame>,
    scenes: Vec<(u32, String)>,
}

impl Sitting {
    fn won(&self) -> bool {
        self.games
            .last()
            .is_some_and(|g| g.last.as_deref() == Some(cards::WON))
    }
}

/// The pirate's loot behaviours, each passed on the accept as a kid does.
const LOOT_WAITS: [&str; 3] = [
    "wait for loot to be awarded",
    "wait for 2d sprites to be ready",
    "wait for loot theatrics",
];

/// A strong player's games at the card gate, a loss's replay played again
/// on the next seed, till one is won (the sitting ends at the win): `seed`
/// and the five after it.
fn strong_till_won(seed: u32) -> Vec<(Option<cards::Policy>, u32)> {
    (0..6)
        .map(|i| (Some(cards::Policy::Strong), seed.wrapping_add(i)))
        .collect()
}

/// The card gate's player's games on `run` (openspec AS.2945), the hero
/// within his talk's reach in house Left_3's room, the run playing the card
/// game (`CardStreams::play_games`): 205's card driver's start
/// (`giants_level_205`'s `pirates_games`) on this player. His talk pressed,
/// his question answered yes as the TV's modal answers it once it has been
/// up 30 steps, the hand select's recommended hand taken after a 360-step
/// look, each of `plans` a game (a quit through the board's own confirm at
/// the first pick when its policy is none, else played by it to the board's
/// report, accepted), seeded as its board starts, his loot's reports passed
/// on the accept and the hero put back after it. `each` runs every step.
/// Over 240 steps after the last game's end, or once 12,000 steps pass with
/// no game ending.
fn card_gate_sitting(
    run: &mut Run,
    stops: &mut Vec<String>,
    plans: &[(Option<cards::Policy>, u32)],
    each: &mut dyn FnMut(&mut Run),
) -> Sitting {
    let pirate = run.placement(CARD_PLAYER);
    run.world.card_streams.play_games();
    run.world.card_streams.answer_hands_on_screen();
    let mut s = Sitting::default();
    let mut player = cards::Player::new(cards::Policy::Naive);
    let (mut was, mut last_board, mut quit_sent) = (None::<String>, None::<String>, false);
    let (mut offered, mut up) = (None::<u32>, 0u32);
    let (mut last_end, mut ended_at, mut finished) = (run.steps, None::<u32>, false);
    while run.steps - last_end < 12_000 {
        let on = s.games.iter().position(|g| g.end == 0);
        let plan = plans.get(on.unwrap_or(s.games.len())).copied();
        if let Some(o) = guacamole::card_game::hand_offer(&run.vm) {
            s.offer.get_or_insert(o);
            if run.steps >= *offered.get_or_insert(run.steps) + 360 {
                let played = run
                    .with_host(|vm, host| {
                        guacamole::card_game::play_hand(
                            vm,
                            host,
                            &guacamole::card_game::HandChoice::Recommended,
                        )
                    })
                    .unwrap_or_else(|h| panic!("the hand select's answer: {h}"));
                assert!(played, "the hand select answered");
                offered = None;
            }
        }
        let behaviour = run.vm.behaviour(pirate).unwrap_or("-").to_owned();
        if cards::board(run).is_some() {
            player.policy = plan.and_then(|p| p.0).unwrap_or(cards::Policy::Naive);
            run.bench.pads[0] = player.pad(run);
            stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        } else if LOOT_WAITS.contains(&behaviour.as_str()) {
            let press = run.steps % 20 < 2;
            still(run, stops, [press, false, false, false]);
        } else if guacamole::prompt::up(&run.vm, &run.world).is_some() {
            s.asked.get_or_insert(run.steps);
            up = answer_after(run, up, 30);
            still(run, stops, [false; 4]);
        } else if let Some(cs) = cutscene_name(run) {
            if s.scenes.last().is_none_or(|(_, n)| *n != cs) {
                s.scenes.push((run.steps, cs));
            }
            still(run, stops, [false; 4]);
        } else {
            let press = plan.is_some() && ended_at.is_none() && run.steps % 20 < 2;
            still(run, stops, [false, false, false, press]);
        }
        cards::hero_back(run);
        each(run);
        let now = cards::board(run);
        if let Some(i) = on {
            let replay =
                was.as_deref() == Some(cards::LOST) && now.as_deref() == Some(cards::GAME_START);
            if (was.is_some() && now.is_none()) || replay {
                s.games[i].end = run.steps;
                s.games[i].last.clone_from(&last_board);
                last_end = run.steps;
                ended_at = Some(run.steps);
            }
        }
        if now.as_deref() == Some(cards::GAME_START)
            && was.as_deref() != now.as_deref()
            && let Some(&(_, seed)) = plans.get(s.games.len())
        {
            cards::seed(run, seed);
            s.games.push(CardGame {
                start: run.steps,
                end: 0,
                last: None,
            });
            quit_sent = false;
            ended_at = None;
        }
        if s.games.last().is_some_and(|g| g.end == 0)
            && plans[s.games.len() - 1].0.is_none()
            && now.as_deref() == Some(cards::PICK_STONE)
            && !quit_sent
        {
            quit_sent = run
                .with_host(guacamole::card_game::quit)
                .unwrap_or_else(|h| panic!("the quit: {h}"));
        }
        if now.is_some() {
            last_board.clone_from(&now);
        }
        // A quit or a win ends what a sitting can play: no replay follows.
        if was.is_some() && now.is_none() && last_board.as_deref() != Some(cards::LOST) {
            finished = true;
        }
        was = now;
        if (finished || s.games.len() == plans.len())
            && s.games.iter().all(|g| g.end > 0)
            && ended_at.is_some_and(|e| run.steps > e + 240)
            && !LOOT_WAITS.contains(&run.vm.behaviour(pirate).unwrap_or("-"))
            // His game's scene over and the hero put back after it: a quit's
            // scene can outlast the 240 steps.
            && cutscene_name(run).is_none()
            && !run.minion.is_some_and(|m| run.vm.removed(m))
        {
            break;
        }
    }
    println!(
        "the card gate's sitting: asked at {:?}, offered {:?}, games {:?}, scenes {:?}",
        s.asked, s.offer, s.games, s.scenes
    );
    s
}

fn setup() -> Setup {
    Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
        static_nodes: true,
        lightning: true,
        ..Setup::default()
    }
}

fn step(run: &mut Run, stops: &mut Vec<String>, stick: Stick, actions: [bool; 4]) {
    run.bench.pads[0] = Pad {
        stick,
        actions,
        connected: true,
    };
    stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
}

fn still(run: &mut Run, stops: &mut Vec<String>, actions: [bool; 4]) {
    step(run, stops, Stick::new(0.0, 0.0), actions);
}

fn joined_210(stops: &mut Vec<String>) -> Run {
    let (mut run, _) = run_on_level(Mode::Play, LEVEL, setup());
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    run
}

fn global(run: &Run, name: &str) -> Option<Value> {
    let g = run.vm.program().global_named(name)?;
    run.vm.global_peek(g).map(|v| run.vm.value(v))
}

fn intro_over(run: &Run) -> bool {
    run.vm.removed(run.placement(INTRO))
        && cutscene_name(run).is_none()
        && !guacamole::anchors::scene_holds(&run.vm)
}

fn on_the_terrace(run: &Run) -> bool {
    let h = run.hero();
    h.pivot.y > -10.5 && h.pivot.x < 44.0 && h.footing.supported
}

/// A question up `asked` steps answered yes as the TV's modal answers it
/// once a kid has read it for `after`; the count to carry.
fn answer_after(run: &mut Run, asked: u32, after: u32) -> u32 {
    let Some(p) = guacamole::prompt::up(&run.vm, &run.world) else {
        return 0;
    };
    if asked + 1 < after {
        return asked + 1;
    }
    assert!(
        run.with_host(|vm, host| guacamole::prompt::answer(vm, host, &p, true))
            .unwrap_or_else(|h| panic!("the answer: {h}"))
    );
    0
}

/// The HUD back, him on the ground, and a full stick walks him 3 m or more.
fn walks_on(run: &mut Run, stops: &mut Vec<String>) {
    for _ in 0..120 {
        still(run, stops, [false; 4]);
    }
    assert!(
        !guacamole::scripts::player_hud_hidden(&run.vm),
        "the HUD back"
    );
    assert!(run.hero().footing.supported, "on the ground");
    let at = run.hero().pivot;
    for _ in 0..300 {
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    let moved = run.hero().pivot.distance(at);
    println!("walked {moved:.2} m from {at}");
    assert!(moved > 3.0, "{moved}");
}

/// What the opening came to: its scenes' cast, how long he hung in them,
/// the step it ended.
struct Opening {
    cast: Vec<String>,
    hung: u32,
    ended: Option<u32>,
}

/// The opening stepped to its end, △ tapped every 20 steps from step 130
/// when `skip`; `during` run on each step first.
fn opening(
    run: &mut Run,
    stops: &mut Vec<String>,
    skip: bool,
    during: &mut dyn FnMut(&mut Run, &mut Vec<String>),
) -> Opening {
    let mut o = Opening {
        cast: Vec::new(),
        hung: 0,
        ended: None,
    };
    for k in 0..6000u32 {
        during(run, stops);
        still(
            run,
            stops,
            [false, false, false, skip && k > 130 && k % 20 == 10],
        );
        o.hung += u32::from(run.hero().hung);
        for a in scene_actors(run).into_iter().flatten() {
            if !o.cast.contains(&a) {
                o.cast.push(a);
            }
        }
        if k > 200 && intro_over(run) {
            o.ended = Some(run.steps);
            break;
        }
    }
    println!(
        "cast {:?}, hung {} steps, over at {:?}: {}",
        o.cast,
        o.hung,
        o.ended,
        run.hero().pivot
    );
    o
}

/// openspec AS.2846: the opening (`210_Intro_IGC`, on `scripts::INTROS`)
/// played to its end: the pod lands Flynn and Cali beside him, the world
/// flat (`Global_World_State` 1), and it hands him over by the level's
/// start on his feet with the HUD back; Flynn and Cali stay at their start
/// places. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_opening_plays_to_its_end_and_hands_him_over() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_210(&mut stops);
    let o = opening(&mut run, &mut stops, false, &mut |_, _| {});
    let ended = o.ended.expect("it ends");
    assert!(ended > 1500, "played, not skipped: {ended}");
    for who in ["Flynn_NPC", "Cali_NPC", "210_Intro_Lander"] {
        assert!(o.cast.iter().any(|a| a == who), "{who} in its scenes");
    }
    assert!(o.hung > 500, "held in its scenes: {}", o.hung);
    assert_eq!(global(&run, "Global_World_State"), Some(Value::Int(1)));
    let at = run.hero().pivot;
    assert!(at.distance(START) < 6.0, "by the start: {at}");
    for who in ["Flynn_Start", "Cali_Start"] {
        assert!(!run.vm.removed(run.placement(who)), "{who} stays");
    }
    walks_on(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.2846: the opening skipped by △ hands him over as its end
/// does, the world flat. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_opening_skipped_by_triangle_hands_him_over() {
    let mut stops = Vec::new();
    let mut run = joined_210(&mut stops);
    let o = opening(&mut run, &mut stops, true, &mut |_, _| {});
    let ended = o.ended.expect("it ends");
    assert!(ended < 600, "skipped: {ended}");
    assert_eq!(global(&run, "Global_World_State"), Some(Value::Int(1)));
    let at = run.hero().pivot;
    assert!(at.distance(START) < 6.0, "by the start: {at}");
    walks_on(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.2846: his figure lifted off the portal 600 steps into the
/// opening and put back 2 s later, then swapped for another 500 steps on:
/// the opening plays on to its end and hands the swapped hero over on his
/// feet. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_figure_lifted_and_swapped_during_the_opening_is_handed_over() {
    let mut stops = Vec::new();
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL,
        Setup {
            spare: Some(HEX),
            ..setup()
        },
    );
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let first = run.hero;
    let mut k = 0u32;
    let o = opening(&mut run, &mut stops, false, &mut |run, _| {
        k += 1;
        match k {
            600 => run.deactivate().map(drop).unwrap_or_else(|h| panic!("{h}")),
            720 => run.join().unwrap_or_else(|h| panic!("{h}")),
            1220 => run.swap_to().unwrap_or_else(|h| panic!("{h}")),
            _ => {}
        }
    });
    assert!(k > 1220, "the swap made before its end: {k}");
    assert!(o.ended.is_some(), "it ends");
    assert_ne!(run.hero, first, "the swapped hero");
    let at = run.hero().pivot;
    assert!(at.distance(START) < 8.0, "by the start: {at}");
    walks_on(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.2849: past the opening (skipped), the first post talked to
/// from 3.4 m: its question answered yes plays its scene, which swaps the
/// world real (`Global_World_State` 0, `First_Transition_Done` 1), tells the
/// village's manager and takes the post off. △ held through the scene
/// doesn't cut it short (the scene's own `skippable` is 0). Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_first_post_swaps_the_world_real() {
    let mut lengths = Vec::new();
    for skip in [false, true] {
        let mut stops = Vec::new();
        let mut run = joined_210(&mut stops);
        let o = opening(&mut run, &mut stops, true, &mut |_, _| {});
        assert!(o.ended.is_some(), "the opening ends");
        run.put(Vec3::new(80.8, -15.5, -149.0), 180.0);
        let (mut asked, mut began, mut ended) = (0, None, None);
        for k in 0..2400u32 {
            asked = answer_after(&mut run, asked, 90);
            let up = cutscene_name(&run).is_some();
            let tri = if began.is_some() {
                skip && k % 20 == 10
            } else {
                !up && k % 20 == 10
            };
            still(&mut run, &mut stops, [false, false, false, tri]);
            if began.is_none() && cutscene_name(&run).is_some() {
                began = Some(run.steps);
            }
            if began.is_some()
                && run.vm.removed(run.placement(POST))
                && !guacamole::anchors::scene_holds(&run.vm)
                && cutscene_name(&run).is_none()
            {
                ended = Some(run.steps);
                break;
            }
        }
        let (b, e) = (began.expect("its scene"), ended.expect("its end"));
        println!("skip {skip}: the post's scene {b}..{e}");
        lengths.push(e - b);
        assert_eq!(global(&run, "Global_World_State"), Some(Value::Int(0)));
        assert_eq!(global(&run, "First_Transition_Done"), Some(Value::Int(1)));
        walks_on(&mut run, &mut stops);
        assert!(stops.is_empty(), "{stops:#?}");
    }
    assert!(
        lengths[1] + 30 >= lengths[0],
        "△ didn't shorten it: {lengths:?}"
    );
}

/// The first stretch's eight houses (seven on the street, one on the
/// terrace), in the order a kid passes them.
/// Joined, the opening played and the first post's swap answered yes, the
/// world real and no scene holding him.
fn past_the_first_post(stops: &mut Vec<String>) -> Run {
    let mut run = joined_210(stops);
    let o = opening(&mut run, stops, true, &mut |_, _| {});
    assert!(o.ended.is_some(), "the opening ends");
    run.put(Vec3::new(80.8, -15.5, -149.0), 180.0);
    let mut asked = 0;
    for k in 0..2400u32 {
        asked = answer_after(&mut run, asked, 90);
        let tri =
            k % 20 == 10 && cutscene_name(&run).is_none() && !run.vm.removed(run.placement(POST));
        still(&mut run, stops, [false, false, false, tri]);
        if run.vm.removed(run.placement(POST))
            && cutscene_name(&run).is_none()
            && !guacamole::anchors::scene_holds(&run.vm)
        {
            break;
        }
    }
    assert_eq!(global(&run, "Global_World_State"), Some(Value::Int(0)));
    run
}

const HOUSES: [&str; 8] = [
    "Interior_controller_First_Village_Left_1",
    "Interior_controller_First_Village_Left_2",
    "Interior_controller_First_Village_Left_3",
    "Interior_controller_First_Village_right_1",
    "Interior_controller_First_Village_right_2",
    "Interior_controller_First_Village_right_3",
    "Interior_controller_First_Village_End",
    "Interior_controller_Far_back_on_hill",
];

/// openspec AS.2848: past the first post's swap, each of the first
/// stretch's eight houses set down in its door's box takes him into its
/// room (y under -250) and a full stick back to the door's side takes him
/// out again (y over -100), the HUD up. Each room's people, furniture,
/// shopkeeper and music watcher run listed. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_houses_take_him_in_and_out() {
    let mut stops = Vec::new();
    let mut run = past_the_first_post(&mut stops);
    for house in HOUSES {
        let door = run.at(house);
        run.put(door, 0.0);
        let mut inside = false;
        for _ in 0..300 {
            still(&mut run, &mut stops, [false; 4]);
            if run.hero().pivot.y < -250.0 {
                inside = true;
                break;
            }
        }
        assert!(inside, "{house}: into its room from {door}");
        for _ in 0..200 {
            still(&mut run, &mut stops, [false; 4]);
        }
        let mut out = false;
        for _ in 0..300 {
            run.bench.view = 45.0;
            run.bench.hold_view = true;
            step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
            if run.hero().pivot.y > -100.0 {
                out = true;
                break;
            }
        }
        assert!(out, "{house}: back out, at {}", run.hero().pivot);
        for _ in 0..200 {
            still(&mut run, &mut stops, [false; 4]);
        }
        assert!(
            !guacamole::scripts::player_hud_hidden(&run.vm),
            "{house}: the HUD up"
        );
        println!("{house}: in and out by {}", run.hero().pivot);
    }
    assert!(stops.is_empty(), "{stops:#?}");
}

/// The run [`drive_lists`] plays: as [`joined_210`], with the host's story
/// session served from the first step and a stored save loaded at its
/// start holding the six story adventures before 210 done, as a save past
/// 209 holds them. The stored save is a first run's quit save with those
/// six adventures' `level flags` set.
fn saved_run(stops: &mut Vec<String>) -> (Run, Session) {
    saved_run_with(setup(), stops)
}

/// [`saved_run`] on `with` in [`setup`]'s place: another figure or another
/// stream of draws (openspec AS.2947's kids).
fn saved_run_with(with: Setup, stops: &mut Vec<String>) -> (Run, Session) {
    let (layout, mut values) = {
        let (mut run, mut session) = served_run_with(with, Session::new(Some(HOST.into())), stops);
        let (layout, values) = quit_save(&mut run, &mut session);
        (layout, values)
    };
    let flags = values.params.get_mut("level flags").expect("level flags");
    for (i, a) in values.adventures.iter().enumerate() {
        if BEFORE_210.iter().any(|p| a.starts_with(p)) {
            flags[i] |= 1;
        }
    }
    let mut session = Session::new(Some(HOST.into()));
    session.stored = Some((layout, values));
    let (run, session) = served_run_with(with, session, stops);
    assert_eq!(session.report.start.as_deref(), Some("stored"));
    (run, session)
}

/// The six story adventures before 210, by their titles' prefixes.
const BEFORE_210: [&str; 6] = [
    "Level_213_",
    "Level_214_",
    "Level_201_",
    "Level_205_",
    "Level_208_",
    "Level_209_",
];

/// 210 started with `session` served from its first step, joined.
fn served_run_with(with: Setup, mut session: Session, stops: &mut Vec<String>) -> (Run, Session) {
    let (mut run, _) = run_on_level(Mode::Play, LEVEL, with);
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        serve(&mut run, &mut session);
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..30 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        serve(&mut run, &mut session);
    }
    (run, session)
}

/// The story session served one step, its writes kept at once.
fn serve(run: &mut Run, session: &mut Session) {
    let mut spawn = guacamole::scripts::headless_spawner(1 << 50);
    let mut engine = guacamole::script_engine::NoEngine;
    let mut host = guacamole::scripts::WorldHost {
        world: &mut run.world,
        engine: &mut engine,
        generator: &mut run.generator,
        spawn: &mut spawn,
    };
    story_save::serve(&mut run.vm, &mut host, session, LEVEL).unwrap_or_else(|h| panic!("{h}"));
    if session.take_write().is_some() {
        session.written(&mut run.world.save, Ok(()));
    }
}

/// The phone's quit where he stands: the pause menu's save off the run, and
/// its layout.
fn quit_save(run: &mut Run, session: &mut Session) -> (String, SaveValues) {
    let mut spawn = guacamole::scripts::headless_spawner(1 << 50);
    let mut engine = guacamole::script_engine::NoEngine;
    let mut host = guacamole::scripts::WorldHost {
        world: &mut run.world,
        engine: &mut engine,
        generator: &mut run.generator,
        spawn: &mut spawn,
    };
    assert!(
        story_save::quit_save_run(&mut run.vm, &mut host, session),
        "the quit's save"
    );
    let (who, layout, values) = session.take_write().expect("the quit's save");
    assert_eq!(who, HOST);
    (layout, values)
}

/// The titles of the adventures `values` hold done, in the save's order.
fn done_titles(values: &SaveValues) -> Vec<&str> {
    values
        .adventures
        .iter()
        .filter(|a| story_save::done(values, a))
        .map(String::as_str)
        .collect()
}

/// openspec AS.2854: the quit's save made during the opening, with six
/// adventures done, resumes at hub stage 1 (210 not done), where Flynn
/// offers 210. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_quit_during_the_opening_resumes_at_the_hub() {
    let mut stops = Vec::new();
    let (mut run, mut session) = saved_run(&mut stops);
    for _ in 0..600 {
        still(&mut run, &mut stops, [false; 4]);
        serve(&mut run, &mut session);
    }
    assert!(cutscene_name(&run).is_some(), "in the opening");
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
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.2856: house Left_3's card player, listed, offers his game to
/// a talk beside him; in a build without `played-card-games` the yes is told
/// the game quit, he waits for a player again, nothing won, the watcher and
/// the card gate before the room key stay, and a full stick walks him on.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_card_gate_stays_shut_on_a_quit_game() {
    let mut stops = Vec::new();
    let mut run = past_the_first_post(&mut stops);
    let door = run.at("Interior_controller_First_Village_Left_3");
    run.put(door, 0.0);
    for _ in 0..300 {
        still(&mut run, &mut stops, [false; 4]);
        if run.hero().pivot.y < -250.0 {
            break;
        }
    }
    assert!(run.hero().pivot.y < -250.0, "in the room");
    let player = run.placement(CARD_PLAYER);
    let at = run.at(CARD_PLAYER);
    run.put(Vec3::new(at.x + 2.0, at.y, at.z), 270.0);
    let win = |run: &Run| run.vm.local(player, "win val").map(|v| run.vm.value(v));
    let (mut asked, mut up, mut quit) = (None, 0, None);
    for k in 0..3000u32 {
        still(
            &mut run,
            &mut stops,
            [false, false, false, asked.is_none() && k % 20 < 2],
        );
        if asked.is_none() && guacamole::prompt::up(&run.vm, &run.world).is_some() {
            asked = Some(k);
        }
        up = answer_after(&mut run, up, 30);
        if win(&run) == Some(Value::Int(-2)) {
            quit = Some(k);
            break;
        }
    }
    println!("asked at {asked:?}, told quit at {quit:?}");
    assert!(asked.is_some(), "his question up");
    assert!(quit.is_some(), "the yes told the game quit");
    for _ in 0..400 {
        still(&mut run, &mut stops, [false; 4]);
        up = answer_after(&mut run, up, 30);
    }
    assert_eq!(run.vm.behaviour(player), Some("wait for player"));
    assert_ne!(win(&run), Some(Value::Int(1)), "nothing won");
    assert!(
        !run.vm.removed(run.placement(GATE_WATCHER)),
        "the watcher stays"
    );
    assert_eq!(
        run.vm.behaviour(run.placement(CARD_GATE)),
        Some("wait to be opened")
    );
    let from = run.hero().pivot;
    for _ in 0..200 {
        run.bench.view = 90.0;
        run.bench.hold_view = true;
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    let moved = run.hero().pivot.distance(from);
    println!("walked {moved:.2} m after the quit");
    assert!(moved > 3.0, "{moved}");
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.2856, AS.2945: the card gate's game played and won (a strong
/// player, the replay played again after a loss), the watcher removes itself
/// and the spike gate before the room key lowers; the room
/// key, walked to, follows him past it, out of the house and onto the
/// street.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_room_key_comes_out_of_the_house_with_him() {
    let mut stops = Vec::new();
    let mut run = past_the_first_post(&mut stops);
    let door = run.at("Interior_controller_First_Village_Left_3");
    run.put(door, 0.0);
    for _ in 0..300 {
        still(&mut run, &mut stops, [false; 4]);
        if run.hero().pivot.y < -250.0 {
            break;
        }
    }
    for _ in 0..200 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let entry = run.hero().pivot;
    assert!(entry.y < -250.0, "in the room");
    let at = run.at(CARD_PLAYER);
    run.put(Vec3::new(at.x + 2.0, at.y, at.z), 270.0);
    let sitting = card_gate_sitting(&mut run, &mut stops, &strong_till_won(5489), &mut |_| {});
    assert!(sitting.won(), "{:?}", sitting.games);
    for _ in 0..200 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let gate = run.vm.behaviour(run.placement(CARD_GATE));
    let gone = run.vm.removed(run.placement(GATE_WATCHER));
    println!("watcher gone {gone}, the card gate {gate:?}");
    assert!(gone, "the watcher gone");
    assert!(
        gate.is_some_and(|b| b.starts_with("spikes in down")),
        "{gate:?}"
    );
    let room_keys = |run: &Run| {
        run.world
            .clones()
            .into_iter()
            .filter(|h| !run.world.removed(*h) && run.world.name(*h) == "Key Pickup")
            .filter_map(|h| run.world.actor(h).map(|a| (h, a.position)))
            .collect::<Vec<_>>()
    };
    let (key, at) = room_keys(&run)
        .into_iter()
        .find(|(_, p)| p.y < -250.0)
        .expect("the room key");
    let walk = |run: &mut Run, stops: &mut Vec<String>, to: Vec3| {
        for _ in 0..600 {
            let from = run.hero().pivot;
            run.bench.view = (to.x - from.x).atan2(to.z - from.z).to_degrees();
            run.bench.hold_view = true;
            step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
            if run.hero().pivot.distance(to) < 1.5 {
                return true;
            }
        }
        false
    };
    run.put(Vec3::new(372.0, -300.2, 220.5), 270.0);
    assert!(
        walk(&mut run, &mut stops, Vec3::new(at.x, -300.2, at.z)),
        "below the room key from past the gate"
    );
    assert!(
        walk(&mut run, &mut stops, Vec3::new(372.0, -300.2, 220.5)),
        "back past the gate"
    );
    run.put(entry, 45.0);
    let mut out = false;
    for _ in 0..300 {
        run.bench.view = 45.0;
        run.bench.hold_view = true;
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
        if run.hero().pivot.y > -100.0 {
            out = true;
            break;
        }
    }
    for _ in 0..200 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let with_him = run.world.actor(key).map(|a| (a.position, a.removed));
    println!(
        "out {out} at {}, the room key {with_him:?}",
        run.hero().pivot
    );
    assert!(out, "out of the house");
    let (p, removed) = with_him.expect("the key");
    assert!(!removed, "the key kept");
    assert!(p.distance(run.hero().pivot) < 12.0, "the key with him: {p}");
    assert!(stops.is_empty(), "{stops:#?}");
}

/// Past the first post, set down in house Left_3's door's box and into the
/// card gate's room, then 2 m east of its player facing him.
fn by_the_card_player(stops: &mut Vec<String>) -> Run {
    let mut run = past_the_first_post(stops);
    let door = run.at("Interior_controller_First_Village_Left_3");
    run.put(door, 0.0);
    for _ in 0..500 {
        still(&mut run, stops, [false; 4]);
    }
    assert!(run.hero().pivot.y < -250.0, "in the room");
    let at = run.at(CARD_PLAYER);
    run.put(Vec3::new(at.x + 2.0, at.y, at.z), 270.0);
    run
}

/// His talk pressed every 20 steps from where he stands until the card
/// gate's player's question is up, at most `cap` steps; the step it came.
fn ask_the_card_player(run: &mut Run, stops: &mut Vec<String>, cap: u32) -> Option<u32> {
    for k in 0..cap {
        if guacamole::prompt::up(&run.vm, &run.world).is_some() {
            return Some(k);
        }
        let talk = cutscene_name(run).is_none() && k % 20 < 2;
        still(run, stops, [false, false, false, talk]);
    }
    None
}

/// openspec AS.2945: a kid with no stone collected (205's card house is off
/// its way) is dealt the tutorial: the hand select offers it in tutorial mode
/// with an empty collection and a recommended hand the scripts fill. A
/// naive player (the stone and square the cursor rests on) loses it, and a
/// loss's replay starts at once; quit through the board's own confirm at
/// the replay's first pick, the quit's scene plays, the hero is put back
/// with the HUD up and walks on, nothing is won, the watcher and the spike
/// gate stay, and his talk asks again. That second sitting played by a
/// strong player is won and the spike gate lowers. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_card_gate_lost_quit_asked_again_and_won() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = by_the_card_player(&mut stops);
    let player = run.placement(CARD_PLAYER);
    let lost = card_gate_sitting(
        &mut run,
        &mut stops,
        &[(Some(cards::Policy::Naive), 5489), (None, 5490)],
        &mut |_| {},
    );
    let offer = lost.offer.clone().expect("the hand select's offer");
    assert!(offer.tutorial, "a kid with no stones dealt the tutorial");
    assert!(offer.collection.is_empty(), "{offer:?}");
    assert_eq!(offer.recommended.len(), 5, "{offer:?}");
    assert_eq!(lost.games.len(), 2, "{:?}", lost.games);
    assert_eq!(lost.games[0].last.as_deref(), Some(cards::LOST));
    assert_eq!(lost.games[1].last.as_deref(), Some(cards::PICK_STONE));
    assert_eq!(lost.games[0].end, lost.games[1].start, "the replay at once");
    let win = |run: &Run| run.vm.local(player, "win val").map(|v| run.vm.value(v));
    assert_ne!(win(&run), Some(Value::Int(1)), "nothing won");
    for _ in 0..300 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert_eq!(run.vm.behaviour(player), Some("wait for player"));
    assert!(
        !run.vm.removed(run.placement(GATE_WATCHER)),
        "the watcher stays"
    );
    assert_eq!(
        run.vm.behaviour(run.placement(CARD_GATE)),
        Some("wait to be opened")
    );
    assert!(
        !guacamole::scripts::player_hud_hidden(&run.vm),
        "the HUD back"
    );
    let back = run.hero().pivot;
    for _ in 0..200 {
        run.bench.view = 90.0;
        run.bench.hold_view = true;
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    let moved = run.hero().pivot.distance(back);
    println!("walked {moved:.2} m after the quit");
    assert!(moved > 3.0, "{moved}");
    run.put(back, 270.0);
    let again = ask_the_card_player(&mut run, &mut stops, 1200);
    println!("asked again {again:?} steps after the walk back");
    assert!(again.is_some(), "his talk asks again after a quit");
    let won = card_gate_sitting(&mut run, &mut stops, &strong_till_won(5489), &mut |_| {});
    assert!(won.won(), "{:?}", won.games);
    for _ in 0..200 {
        still(&mut run, &mut stops, [false; 4]);
    }
    assert!(
        run.vm.removed(run.placement(GATE_WATCHER)),
        "the watcher gone"
    );
    let gate = run.vm.behaviour(run.placement(CARD_GATE));
    assert!(
        gate.is_some_and(|b| b.starts_with("spikes in down")),
        "{gate:?}"
    );
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.2945: a kid holding the starter stones a won game at 205's
/// card house collects is dealt from them: the hand select's collection is
/// those stones and its recommended hand five of them, and a strong player
/// wins the card gate's game, which lowers the spike gate. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_210s_card_gate_deals_a_kid_with_stones_from_his_collection() {
    let mut stops = Vec::new();
    let mut run = by_the_card_player(&mut stops);
    let given = run
        .with_host(guacamole::card_game::give_starter_stones)
        .unwrap_or_else(|h| panic!("the starter stones: {h}"));
    assert!(given, "the starter stones given");
    let s = card_gate_sitting(&mut run, &mut stops, &strong_till_won(5489), &mut |_| {});
    let offer = s.offer.clone().expect("the hand select's offer");
    assert_eq!(offer.collection, guacamole::card_game::STARTER_STONES);
    assert_eq!(offer.recommended.len(), 5, "{offer:?}");
    assert!(
        offer
            .recommended
            .iter()
            .all(|c| offer.collection.contains(c)),
        "{offer:?}"
    );
    assert!(s.won(), "{:?}", s.games);
    for _ in 0..200 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let gate = run.vm.behaviour(run.placement(CARD_GATE));
    assert!(
        gate.is_some_and(|b| b.starts_with("spikes in down")),
        "{gate:?}"
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.2955: the TV's install of 210 and the bench's agree on every
/// scripted placement of the level's file. The TV's is its own link off the
/// extract (`level_scripts::load`, every fighter, walker and screen linked
/// before the level) and its own listing (`scripts::tv_config`, a build that
/// plays the locks, with the interface); the bench's is `run_on_level`'s.
/// Each installed fresh, the rows (`placement_states::rows`: held, asleep or
/// awake from the load, a template) differ nowhere. The level's script part
/// is extracted into `GUAC_EXTRACT_DIR`'s dump folder first when it isn't
/// there yet, as the TV's first pick of the level does.
#[test]
#[ignore = "reads the Giants dump and GUAC_EXTRACT_DIR"]
fn level_210s_tv_install_and_the_benchs_agree() {
    use guacamole::placement_states::{diff, rows};
    use guacamole::scripts;
    let dump_dir = dump();
    let base = std::path::PathBuf::from(
        std::env::var("GUAC_EXTRACT_DIR").expect("GUAC_EXTRACT_DIR, the extract the TV reads"),
    );
    let root = guac_extract::ExtractRoot::checked(base).unwrap();
    let mut opened =
        guac_extract::open(&dump_dir, &root, guac_extract::known::KNOWN_DUMPS, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    if !dir.join(guac_extract::levels::script_path(LEVEL)).is_file() {
        let st = guac_extract::stages::extract_level(
            &mut opened.dir,
            LEVEL,
            guac_extract::intros::IrFormat::Ron,
            &|_| {},
        )
        .unwrap();
        assert!(st.failed.is_empty(), "{:?}", st.failed);
    }
    let fresh = |program: std::sync::Arc<guac_script::Program>,
                 files: &guacamole::scripts::Files,
                 order: &[u16],
                 config: guac_script::Config,
                 level: u16| {
        let mut handles = std::collections::HashMap::new();
        for (i, p) in files.placed.iter().enumerate() {
            handles.insert(p.obj, 0x1000 + i as u64);
        }
        let objects = std::array::from_fn(|i| 0x0100_0000 + i as u64);
        let vm = scripts::init_chain(program, files, &handles, order, config);
        let world = scripts::ScriptWorld::new(files, &handles, objects);
        rows(&vm, &world, level)
    };
    // Each scripted placement of the named units its whitelist lists, as
    // `unit-name/placement#n`: the files the scripts join later (the card
    // game's streams, the hero's) read here, since none of them is on the VM
    // at the install.
    let listing =
        |w: &guac_script::Whitelist, files: &guacamole::scripts::Files, units: &[(String, u16)]| {
            let mut out = std::collections::BTreeSet::new();
            for (name, unit) in units {
                let mut seen = std::collections::HashMap::<&str, u32>::new();
                let mut placed: Vec<_> = files
                    .placed
                    .iter()
                    .filter(|p| p.obj.unit == *unit)
                    .collect();
                placed.sort_by_key(|p| p.obj);
                for p in placed {
                    let Some(script) = p.script.as_deref() else {
                        continue;
                    };
                    let n = seen.entry(p.name.as_str()).or_default();
                    *n += 1;
                    if w.lists(&p.name, script) {
                        out.insert(format!("{name}/{}#{n}", p.name));
                    }
                }
            }
            out
        };
    let tv_rows = {
        let linked = guacamole::level_scripts::load(&dir, LEVEL).expect("the TV's link");
        let level = *linked.order.last().unwrap();
        let program = std::sync::Arc::new(linked.program);
        let config = scripts::tv_config(
            &program,
            &linked.placements,
            Some(level),
            LEVEL,
            &linked.streams,
            &linked.card_streams.unit_list(),
            &linked.walkers,
            true,
        );
        let config = guacamole::interface_host::with_interface(config);
        let eruptor = linked
            .fighters
            .iter()
            .find(|(f, _)| f.to_ascii_lowercase().contains("eruptor"))
            .map(|(_, u)| *u)
            .expect("Eruptor's file");
        let units: Vec<(String, u16)> = [("level".to_owned(), level), ("hero".to_owned(), eruptor)]
            .into_iter()
            .chain(
                linked
                    .card_streams
                    .units
                    .iter()
                    .map(|(a, u)| ((*a).to_owned(), *u)),
            )
            .collect();
        let listed = listing(&config.whitelist, &linked.placements, &units);
        (
            fresh(program, &linked.placements, &linked.order, config, level),
            listed,
        )
    };
    let bench_rows = {
        let (run, _) = run_on_level(Mode::Play, LEVEL, setup());
        let units: Vec<(String, u16)> = [
            ("level".to_owned(), common::LEVEL),
            ("hero".to_owned(), ERUPTOR),
        ]
        .into_iter()
        .chain(
            run.world
                .card_streams
                .units
                .iter()
                .map(|(a, u)| ((*a).to_owned(), *u)),
        )
        .collect();
        let listed = listing(&run.vm.config().whitelist, &run.files, &units);
        (
            fresh(
                run.vm.program_arc(),
                &run.files,
                &ORDER,
                run.vm.config().clone(),
                common::LEVEL,
            ),
            listed,
        )
    };
    let ((tv_rows, tv_listed), (bench_rows, bench_listed)) = (tv_rows, bench_rows);
    let listed_differ: Vec<_> = tv_listed.symmetric_difference(&bench_listed).collect();
    for l in &listed_differ {
        let side = if tv_listed.contains(*l) {
            "TV"
        } else {
            "bench"
        };
        println!("listed on the {side} alone: {l}");
    }
    println!(
        "{} placements listed on the TV, {} on the bench, {} on one alone",
        tv_listed.len(),
        bench_listed.len(),
        listed_differ.len()
    );
    assert!(
        listed_differ.is_empty(),
        "{} listed on one side alone",
        listed_differ.len()
    );
    let differ = diff(&tv_rows, &bench_rows);
    for (name, tv, bench) in &differ {
        println!("{name}: tv {tv:?} bench {bench:?}");
    }
    println!(
        "{} rows on the TV, {} on the bench, {} differ",
        tv_rows.len(),
        bench_rows.len(),
        differ.len()
    );
    assert!(tv_rows.len() > 900, "the level's rows: {}", tv_rows.len());
    assert!(differ.is_empty(), "{} rows differ", differ.len());
}
