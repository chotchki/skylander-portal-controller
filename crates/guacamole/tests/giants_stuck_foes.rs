//! Foes stuck on nothing, standing (openspec AS.3510's census on the landed
//! levels): each landed level started on the TV's listing, his hero joined,
//! stood still [`STAND`] steps at its start and set down by each of its
//! fight triggers (a placement `Setup_<n>..._Trigger...`) and stood there
//! as long, every creature watched by [`common::stuck::StuckFoes`]: awake,
//! alive, one behaviour held past its bound with no clip on it. The
//! driven fights print the same count with their reports
//! (`common::drive::play_with`). Level 210 stands only short of its east
//! gate (its start and Setup_001's trigger). Ignored by default; it reads
//! `GUAC_GIANTS_DUMP` (process env, else `.env.dev`), the stream from
//! `GUAC_TEST_STREAM` (else the TV's), `GUAC_STAND_STEPS` over [`STAND`],
//! `GUAC_STUCK_AT` (trigger names, comma-separated) to stand only there
//! past the start and `GUAC_STUCK_TRACE` to follow one creature:
//!
//! `cargo test -p guacamole --profile disc --test giants_stuck_foes -- --ignored --nocapture --test-threads=4`

use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::Mode;
use guacamole::script_engine::Pad;

mod common;

use common::stuck::StuckFoes;
use common::*;

/// Steps stood at each place: 2 minutes of the game's clock.
const STAND: u32 = 7200;

fn stand_steps() -> u32 {
    std::env::var("GUAC_STAND_STEPS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(STAND)
}

fn setup() -> Setup {
    Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
        static_nodes: true,
        ..Setup::default()
    }
}

/// A fight's trigger by its name: a setup's, not a scene's or a door's.
fn is_fight_trigger(name: &str) -> bool {
    name.starts_with("Setup_") && name.contains("Trigger")
}

/// How far off the place he may stand and count as standing there, m.
const NEAR: f32 = 20.0;

/// The most set-downs a stand makes: the first, and one each time an
/// opening, a fall or a respawn carries him off the place.
const PUTS: u32 = 6;

/// What one stand did.
struct Stand {
    place: String,
    stuck: Vec<String>,
    silent: Vec<String>,
    stops: Vec<String>,
    /// Steps he stood within [`NEAR`] of the place, of the steps run.
    near: u32,
    steps: u32,
    puts: u32,
}

/// What stood at one place on `level`. A level's opening or a respawn can
/// carry him off the place he was set down at (206's opening does, from
/// any trigger, back to its landing): he is set down again, up to
/// [`PUTS`] times, and the stand runs until he has stood [`stand_steps`]
/// steps there or twice that in all.
fn stand_at(level: &str, place: Option<&str>) -> Stand {
    let (mut run, _) = run_on_level(Mode::Play, level, setup());
    let mut stops = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    if level == "level_214_tutotial_2" {
        stops.extend(skip_214s_intro(&mut run).iter().map(ToString::to_string));
    }
    if level == "level_206" {
        stops.extend(skip_an_opening(&mut run));
    }
    let target = place.map(|name| run.at(name) + Vec3::new(0.0, 1.0, 0.0));
    let mut puts = 0u32;
    if let Some(at) = target {
        run.put(at, 0.0);
        puts += 1;
    }
    let mut foes = StuckFoes::default();
    let trace = std::env::var("GUAC_STUCK_TRACE").ok();
    let (mut near, mut steps) = (0u32, 0u32);
    while near < stand_steps() && steps < 2 * stand_steps() {
        steps += 1;
        run.bench.pads[0] = Pad {
            stick: Stick::new(0.0, 0.0),
            actions: [false; 4],
            connected: true,
        };
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run.step_play())) {
            Ok(Ok(h)) => stops.extend(h.iter().map(ToString::to_string)),
            Ok(Err(h)) => {
                stops.push(h.to_string());
                break;
            }
            // A death census's or a script's assert: the stand ends there.
            Err(_) => {
                stops.push(format!("step {}: a panic", run.steps));
                break;
            }
        }
        foes.record(&run);
        match target {
            Some(at) if run.hero().pivot.distance(at) > NEAR => {
                if puts < PUTS {
                    run.put(at, 0.0);
                    puts += 1;
                }
            }
            _ => near += 1,
        }
        if let Some(name) = &trace
            && run.steps.is_multiple_of(60)
        {
            trace_one(&run, name);
        }
    }
    Stand {
        place: place.unwrap_or("the start").to_owned(),
        stuck: foes.lines(),
        silent: foes.silent_lines(),
        stops,
        near,
        steps,
        puts,
    }
}

/// A kid's skip through a level's opening (206's holds him at its landing
/// until it ends, so a set-down under it is carried back there): the skip
/// pressed every 10 steps while a cutscene plays, until none has for 60
/// steps.
fn skip_an_opening(run: &mut Run) -> Vec<String> {
    let mut stops = Vec::new();
    let mut quiet = 0u32;
    for k in 0..3000u32 {
        let up = cutscene_name(run).is_some();
        quiet = if up { 0 } else { quiet + 1 };
        if quiet >= 60 && k > 120 {
            return stops;
        }
        run.bench.pads[0] = Pad {
            stick: Stick::new(0.0, 0.0),
            actions: [false, false, false, up && k % 10 == 0],
            connected: true,
        };
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    panic!("the opening still up at step {}", run.steps);
}

/// With `GUAC_STUCK_TRACE=<creature>`, its behaviour, combat state, clips
/// and place against his, every 60 steps of a stand.
fn trace_one(run: &Run, name: &str) {
    for h in run.world.creatures() {
        if run.world.name(h) != name {
            continue;
        }
        let Some(a) = run.world.actor(h) else {
            continue;
        };
        let id = run.vm.placement_of(h);
        let clips: Vec<String> = run
            .world
            .sequences()
            .iter()
            .filter(|s| s.actor == h && s.plays())
            .map(|s| {
                let clip = run.world.sequence_clip_name(s).unwrap_or("?");
                format!("{clip} {:.2}/{:.2}", s.time, s.length)
            })
            .collect();
        println!(
            "  trace {} {name}: {:?} state {:?} awake {} at {} he {} ({:.1} m) clips {clips:?}",
            run.steps,
            id.and_then(|i| run.vm.behaviour(i)),
            state_of(run, h),
            a.active,
            a.position,
            run.hero().pivot,
            (a.position - run.hero().pivot).length()
        );
    }
}

fn census(level: &str, only: Option<&[&str]>) -> Vec<String> {
    let started = std::time::Instant::now();
    println!("{level}: load at start {}", load());
    let triggers: Vec<String> = {
        let (run, _) = run_on_level(Mode::Play, level, setup());
        let mut t: Vec<String> = run
            .files
            .placed
            .iter()
            .filter(|p| p.obj.unit == LEVEL && is_fight_trigger(&p.name))
            .map(|p| p.name.clone())
            .filter(|n| only.is_none_or(|o| o.contains(&n.as_str())))
            .filter(|n| {
                std::env::var("GUAC_STUCK_AT").map_or(true, |at| at.split(',').any(|a| a == n))
            })
            .collect();
        t.sort();
        t.dedup();
        t
    };
    let mut all = Vec::new();
    let mut off = Vec::new();
    for place in std::iter::once(None).chain(triggers.iter().map(|t| Some(t.as_str()))) {
        let st = stand_at(level, place);
        let name = &st.place;
        println!(
            "  {level} at {name}: {} stuck, {} stops, stood there {} of {} steps, set down {} times",
            st.stuck.len(),
            st.stops.len(),
            st.near,
            st.steps,
            st.puts
        );
        for s in &st.stuck {
            println!("    STUCK {s}");
        }
        for s in &st.silent {
            println!("    SILENT {s}");
        }
        // A stand that isn't where it says proves nothing about the foes
        // there.
        if st.near < stand_steps() {
            off.push(format!("{level} at {name}: stood {} of {}", st.near, stand_steps()));
        }
        all.extend(st.stuck.iter().map(|s| format!("{level} at {name}: {s}")));
    }
    assert!(off.is_empty(), "stands not held at their place: {off:#?}");
    println!(
        "{level}: {} places, {} stuck, {:.1} s, load at end {}",
        triggers.len() + 1,
        all.len(),
        started.elapsed().as_secs_f64(),
        load()
    );
    all
}

/// Stuck foes read and filed: the level, the creature and the box.
const FILED: [(&str, &str, &str); 1] = [
    // At a kid standing by Setup_004's triggers he runs in, goes `battle`
    // at (-17.0, 33.0, -1.3), 39 m off, and holds there with no clip and no
    // combat state; the driven fight brings him (AS.3601).
    (
        "level_205_piratecards",
        "Enemy_Biclops_Heavy_S2(1) ",
        "AS.3601",
    ),
];

macro_rules! stands {
    ($($name:ident: $level:expr, $only:expr;)*) => {$(
        #[test]
        #[ignore = "reads the Giants dump"]
        fn $name() {
            let stuck: Vec<String> = census($level, $only)
                .into_iter()
                .filter(|s| !FILED.iter().any(|(level, who, _)| s.starts_with(level) && s.contains(who)))
                .collect();
            assert!(stuck.is_empty(), "{stuck:#?}");
        }
    )*};
}

stands! {
    level_213_stands_with_no_foe_stuck: "level_213_tutotial", None;
    level_214_stands_with_no_foe_stuck: "level_214_tutotial_2", None;
    level_201_stands_with_no_foe_stuck: "level_201", None;
    level_205_stands_with_no_foe_stuck: "level_205_piratecards", None;
    level_208_stands_with_no_foe_stuck: "level_208_ice", None;
    level_209_stands_with_no_foe_stuck: "level_209_giantrobot", None;
    level_206_to_its_third_fight_stands_with_no_foe_stuck: "level_206", Some(&["Setup_003_Trigger(1)"]);
    level_210_to_its_east_gate_stands_with_no_foe_stuck: "level_210_thevillage", Some(&["Setup_001_Trigger(1)"]);
}
