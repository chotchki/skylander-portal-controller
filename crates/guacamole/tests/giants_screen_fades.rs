//! The cutscenes' screen fades (openspec AS.1251, AS.1280), headless with
//! guacamole's host on the TV's listing: every built level's intro and
//! every hub stage's, played and skipped while a fade covers the screen,
//! and chapter 1's outro, read each step as the TV reads its fade
//! (`guacamole::screen_fade`). Ignored by default; they read
//! `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_screen_fades -- --ignored --nocapture`

use guac_script::Mode;

mod common;

use common::*;

/// The intros a run reaches by joining a hero: the TV's listing's
/// (chapter 1's own `213_Intro_IGC` isn't run on the TV, which opens it on
/// its movie).
fn intros() -> Vec<(&'static str, &'static str, &'static [&'static str])> {
    guacamole::scripts::INTROS
        .iter()
        .map(|&(l, p)| (l, p, &[][..]))
        .collect()
}

/// Whether `level`'s intro opens on a fade of its own. Level 209's opening
/// has none: it cuts in under the level's title, so the hold's black stands
/// its cap over the scene's first second (openspec AS.1849). It still has to
/// leave the screen clear once it's over.
fn opens_on_a_fade(level: &str) -> bool {
    level != guacamole::level_209::LEVEL
}

/// Every grey square the interface model holds showing over 0 alpha, by
/// colour and priority: the fade's sprite and the nine other scripts' that
/// share its template.
fn grey_squares(run: &Run) -> Vec<([u8; 4], f32)> {
    let Some(keeper) = run.world.interface() else {
        return Vec::new();
    };
    let model = keeper.model();
    (0..model.len() as u32)
        .map(|i| model.sprite(guac_interface::sprite::SpriteId(i)))
        .filter(|s| s.name.contains("GraySquare"))
        .filter(|s| s.state == guac_interface::sprite::State::Awake)
        .filter(|s| s.properties & guac_interface::sprite::props::VISIBLE != 0 && s.color[3] > 0)
        .map(|s| (s.color, s.priority))
        .collect()
}

/// The steps a run gets to see its intro's cutscene through.
const CAP: u32 = 6000;
/// The steps read past the scene's end.
const AFTER: u32 = 120;

/// What one intro's run left: its trace, the step its cutscene began and
/// ended, the step it was skipped at, and the fade on its last step.
struct Played {
    trace: FadeTrace,
    began: Option<u32>,
    ended: Option<u32>,
    skipped: Option<u32>,
    last: Option<[u8; 4]>,
}

/// `level`'s intro played from the hero's join to its cutscene's end and
/// `AFTER` steps on; with `skip_at` Some(n), skipped (the original's own
/// skip, as a press runs it) on the first step of its n-th span of a fade
/// over half that a cutscene is up for.
fn play(
    level: &str,
    intro: &str,
    scripts: &'static [&'static str],
    skip_at: Option<usize>,
) -> Played {
    let setup = Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
        static_nodes: true,
        lightning: true,
        scripts,
        ..Setup::default()
    };
    let (mut run, _) = run_on_level(Mode::Play, level, setup);
    let id = run.placement(intro);
    for _ in 0..2 {
        run.step_play().unwrap();
    }
    run.join().unwrap_or_else(|h| panic!("{level}: {h}"));
    let joined = run.steps;
    let mut trace = FadeTrace::default();
    let (mut began, mut skipped) = (None, None);
    let mut covering = false;
    let mut covers = 0;
    let mut stops = Vec::new();
    let ended = loop {
        assert!(
            run.steps < joined + CAP,
            "{level}: the intro's cutscene isn't over by step {}: {}",
            run.steps,
            trace.summary()
        );
        stops.extend(run.step_play().unwrap());
        trace.read(&run);
        let scene = scene_of(&run).is_some();
        if scene && began.is_none() {
            began = Some(run.steps);
        }
        let a = guacamole::screen_fade::screen_fade(&run.vm, &run.world).map_or(0, |c| c[3]);
        let now = scene && a >= 128;
        if now && !covering {
            covers += 1;
            if skipped.is_none() && skip_at == Some(covers) {
                run.world.skip_cutscenes = true;
                skipped = Some(run.steps);
            }
        }
        covering = now;
        // Over: no scene up and none holding him, its placement off (or,
        // where it stays on, 200 steps past its start).
        if let Some(b) = began
            && !scene
            && !guacamole::anchors::scene_holds(&run.vm)
            && (run.vm.removed(id) || run.steps > b + 200)
        {
            break Some(run.steps);
        }
    };
    let grey_at_end = grey_squares(&run);
    for _ in 0..AFTER {
        stops.extend(run.step_play().unwrap());
        trace.read(&run);
    }
    println!(
        "{level}: grey squares showing as its scene ended {grey_at_end:?}, {AFTER} steps on {:?}",
        grey_squares(&run)
    );
    assert!(
        stops.is_empty(),
        "{level}: {:#?}",
        stops.iter().map(ToString::to_string).collect::<Vec<_>>()
    );
    Played {
        last: guacamole::screen_fade::screen_fade(&run.vm, &run.world),
        trace,
        began,
        ended,
        skipped,
    }
}

/// openspec AS.1280: every built level's intro and every hub stage's,
/// played through from the hero's join, leaves no fade over the screen
/// once its cutscene is over, and none shows while no cutscene is up; the
/// intros open on a fade (the original's cut from black).
#[test]
#[ignore = "reads the Giants dump"]
fn every_intro_played_leaves_the_screen_clear() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut faults = Vec::new();
    for (level, intro, scripts) in intros() {
        let p = play(level, intro, scripts, None);
        println!(
            "{level} {intro}: scene {:?}-{:?}; {}; last {:?}",
            p.began,
            p.ended,
            p.trace.summary(),
            p.last
        );
        if p.last.is_some() || !p.trace.loose.is_empty() {
            faults.push(format!("{level}: {}", p.trace.summary()));
        }
        if p.trace.spans.is_empty() && opens_on_a_fade(level) {
            faults.push(format!("{level}: no fade at all"));
        }
    }
    println!(
        "{:.1} s; load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
    assert!(faults.is_empty(), "{faults:#?}");
}

/// openspec AS.1280: every intro skipped on the first step a fade covers
/// half the screen or more, and the hub stages' again at their second
/// cover where they have one (a cut's fade to black mid-scene), leaves no
/// fade once the skipped cutscene is over.
#[test]
#[ignore = "reads the Giants dump"]
fn every_intro_skipped_under_a_fade_leaves_the_screen_clear() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut faults = Vec::new();
    for (level, intro, scripts) in intros().into_iter().filter(|i| opens_on_a_fade(i.0)) {
        let again = level.starts_with("level_hub");
        for at in [1].into_iter().chain(again.then_some(2)) {
            let p = play(level, intro, scripts, Some(at));
            println!(
                "{level} {intro} skipped at cover {at} (step {:?}): scene {:?}-{:?}; {}; last {:?}",
                p.skipped,
                p.began,
                p.ended,
                p.trace.summary(),
                p.last
            );
            if p.skipped.is_none() && at == 1 {
                faults.push(format!("{level}: no cover to skip at"));
            }
            if p.last.is_some() || !p.trace.loose.is_empty() {
                faults.push(format!("{level} at {at}: {}", p.trace.summary()));
            }
        }
    }
    println!(
        "{:.1} s; load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
    assert!(faults.is_empty(), "{faults:#?}");
}

/// openspec AS.1300: every intro the TV holds for its hero opens on black
/// from the level's start: each step from its hold through its release to
/// its scene's first fade, the TV's cover (`guacamole::screen_fade::cover`,
/// as `cutscene_fade` draws it) is the intro's opening black, so no step
/// shows the bare level; that first fade is the scripts' own, well inside
/// the cap; and once it's up the opening never covers again.
#[test]
#[ignore = "reads the Giants dump"]
fn every_held_intro_opens_on_black_from_the_levels_start() {
    use guacamole::screen_fade::{INTRO_OPENS, IntroOpening, OPENING_CAP, cover, screen_fade};
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut faults = Vec::new();
    for (level, intro, scripts) in intros().into_iter().filter(|i| opens_on_a_fade(i.0)) {
        let setup = Setup {
            interface: true,
            props: true,
            sounds: true,
            posed_rigs: true,
            static_nodes: true,
            lightning: true,
            scripts,
            ..Setup::default()
        };
        let (mut run, _) = run_on_level(Mode::Play, level, setup);
        let mut opening = IntroOpening::default();
        let mut bare = Vec::new();
        let read = |run: &Run, opening: &mut IntroOpening, bare: &mut Vec<u32>| {
            let fade = screen_fade(&run.vm, &run.world);
            opening.step(run.world.intro_waiting(), fade);
            let drawn = cover(fade, opening.covers(), true);
            if drawn.is_none_or(|c| c[3] < INTRO_OPENS[3]) {
                bare.push(run.steps);
            }
        };
        assert!(run.world.intro_waiting(), "{level}: {intro} isn't held");
        for _ in 0..2 {
            run.step_play().unwrap();
            read(&run, &mut opening, &mut bare);
        }
        run.join().unwrap_or_else(|h| panic!("{level}: {h}"));
        let joined = run.steps;
        let first = loop {
            run.step_play().unwrap();
            if let Some(c) = screen_fade(&run.vm, &run.world) {
                read(&run, &mut opening, &mut bare);
                break (run.steps, c);
            }
            read(&run, &mut opening, &mut bare);
            if run.steps > joined + OPENING_CAP {
                break (u32::MAX, [0; 4]);
            }
        };
        let mut again = Vec::new();
        for _ in 0..240 {
            run.step_play().unwrap();
            let fade = screen_fade(&run.vm, &run.world);
            opening.step(run.world.intro_waiting(), fade);
            if opening.covers() {
                again.push(run.steps);
            }
        }
        println!(
            "{level} {intro}: joined at {joined}, its first fade {:?} at {}, bare steps {bare:?}, covered again {}",
            first.1,
            first.0,
            again.len()
        );
        if !bare.is_empty() {
            faults.push(format!("{level}: the bare level at steps {bare:?}"));
        }
        if first.0 == u32::MAX || first.1 != INTRO_OPENS {
            faults.push(format!("{level}: no opening black of its own: {first:?}"));
        }
        if !again.is_empty() {
            faults.push(format!("{level}: covered again at {} steps", again.len()));
        }
    }
    println!(
        "{:.1} s; load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
    assert!(faults.is_empty(), "{faults:#?}");
}
