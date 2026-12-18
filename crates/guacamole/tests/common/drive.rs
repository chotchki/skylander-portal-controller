//! The test driver on the bench (openspec AV.22): `guac_drive`'s sight over
//! a headless [`Run`], and [`play`], which steps a list to its end and
//! returns its report. The pad goes in as the walks put theirs: the view
//! turned to the driver's world heading and the stick pushed straight up
//! it. A step that panics (the death census, a script's assert) ends the
//! leg under way, diagnosed by the driver with the panic's text. A lobber's
//! sticky bomb stuck on him is shaken off by the top face mashed, as a kid
//! answers its prompt ([`super::shaking`], openspec AS.2390).
//!
//! The driver never puts, sets or skips: a list's start, if it isn't the
//! level's own, is the test's, said in the test.

use std::panic::{AssertUnwindSafe, catch_unwind};

use guac_drive::{
    Driver, Fit, HeroNow, Leg, Life, Outcome, Policy, Report, Scene, Sight, Step, Thing,
};
use guac_motion::seam::{BodyId, PhysicsSeam, Vec3};
use guac_motion::stick::Stick;
use guac_script::Value;
use guacamole::script_engine::{Engine, Pad};

use super::{HERO_BODY, LEVEL, Run, cutscene_name, load, wider_than_eruptor};

/// A run as the driver sees it, with the stops the test has gathered.
pub struct RunSight<'a> {
    pub run: &'a Run,
    pub stops: &'a [String],
}

impl RunSight<'_> {
    /// A placement's handle by its level name, else a walked creature's by
    /// its name (the lowest handle). A placed template no script runs (210's
    /// fight foes' `Enemy_Chompy`, standing off the map) gives way to its
    /// clones walking under its name, the lowest still in first, so a group
    /// of clones under one name is gone only once every one is (openspec
    /// AS.2850).
    fn handle(&self, name: &str) -> Option<u64> {
        let run = self.run;
        let clone = || {
            let named: Vec<u64> = run
                .world
                .creatures()
                .into_iter()
                .filter(|h| run.world.name(*h) == name)
                .collect();
            let gone = |h: &u64| {
                run.world.actor(*h).is_none_or(|a| a.removed)
                    || run.vm.placement_of(*h).is_some_and(|i| run.vm.removed(i))
            };
            named
                .iter()
                .copied()
                .filter(|h| !gone(h))
                .min()
                .or_else(|| named.iter().copied().min())
        };
        if let Some(p) = run
            .files
            .placed
            .iter()
            .find(|p| p.name == name && p.obj.unit == LEVEL)
        {
            let h = run.handles.get(&p.obj).copied();
            if h.is_some_and(|h| run.vm.placement_of(h).is_none()) {
                return clone().or(h);
            }
            return h;
        }
        clone()
    }
}

/// What a swapper placement stands in for: the live actor its script keeps
/// as `current spawn` (210's `Chompy_Swapper`s and `Tree_Rex_Swapper`s,
/// `SpawnSwapper.ai`'s houses). The swapper is a placeholder with no body
/// and no health; the creature it made wanders off its spot, so a fight
/// aimed at the swapper swung at nothing (openspec AV.442: 210's first
/// Chompies, the driver stood on `Chompy_Swapper(27)`'s spot while its
/// Chompy idled 4.6 m away). `None` once that actor is gone.
fn held_spawn(run: &Run, h: u64) -> Option<u64> {
    let id = run.vm.placement_of(h)?;
    let Value::Entity(e) = run.vm.value(run.vm.local(id, "current spawn")?) else {
        return None;
    };
    let gone = run.world.actor(e).is_none_or(|a| a.removed)
        || run.vm.placement_of(e).is_some_and(|i| run.vm.removed(i));
    (e != h && !gone).then_some(e)
}

/// A creature's or the hero's health as its scripts hold it.
fn hp_of(run: &Run, id: guac_script::PlacementId) -> Option<f32> {
    let vm = &run.vm;
    let d = vm.local(id, "description").map(|v| vm.value(v))?;
    let c = vm.field(d, "creature info").map(|v| vm.value(v))?;
    match vm.field(c, "hp").map(|v| vm.value(v))? {
        Value::Float(f) => Some(f),
        Value::Int(i) => Some(i as f32),
        _ => None,
    }
}

impl Sight for RunSight<'_> {
    fn step(&self) -> u32 {
        self.run.steps
    }

    fn hero(&self) -> Option<HeroNow> {
        let h = self.run.bench.heroes.get(&self.run.hero)?;
        Some(HeroNow {
            pivot: h.pivot,
            health: self.run.health(),
        })
    }

    fn seam(&self) -> &dyn PhysicsSeam {
        &self.run.bench.world
    }

    fn exclude(&self) -> Vec<BodyId> {
        vec![HERO_BODY]
    }

    /// His solid, as `way_to` fits a hero wider than Eruptor (a Giant):
    /// lifted the 0.7 m step the flood lets him take.
    fn fit(&self) -> Option<Fit> {
        if wider_than_eruptor(self.run) <= 0.0 {
            return None;
        }
        let h = self.run.bench.heroes.get(&self.run.hero)?;
        let solid = *h.solid();
        Some(Fit {
            shape: solid.shape,
            centre: solid.centre,
            rotation: solid.rotation,
            lift: 0.7,
        })
    }

    fn thing(&self, name: &str) -> Option<Thing> {
        let run = self.run;
        let h = self.handle(name)?;
        let h = held_spawn(run, h).unwrap_or(h);
        let actor = run.world.actor(h);
        let id = run.vm.placement_of(h);
        // A level placement whose script the run's listing leaves off is
        // added inert (openspec AV.1): in the world, never ticked.
        let unlisted = run
            .files
            .placed
            .iter()
            .find(|p| p.name == name && p.obj.unit == LEVEL)
            .and_then(|p| p.script.as_deref())
            .is_some_and(|sc| !run.vm.config().whitelist.lists(name, sc));
        let life = match (actor, id) {
            (Some(a), _) if a.removed => Life::Gone,
            (Some(_), _) if unlisted => Life::Inert,
            (_, Some(i)) if run.vm.removed(i) => Life::Gone,
            (_, Some(i)) if run.vm.asleep(i) => Life::Asleep,
            (Some(_), Some(_)) => Life::Awake,
            (Some(_), None) => Life::Inert,
            (None, _) => Life::Gone,
        };
        let behaviour = id
            .filter(|_| life != Life::Gone)
            .and_then(|i| run.vm.behaviour(i))
            .unwrap_or("")
            .to_ascii_lowercase();
        let hp = id
            .filter(|_| life != Life::Gone)
            .and_then(|i| hp_of(run, i));
        let body = run.bench.body(h);
        // A prop's box (a push block's) as the seam holds it.
        let half = run.bench.props.as_ref().and_then(|p| {
            let object = p.object_of(h)?;
            match p.holds.get(&object)?.collider {
                guac_motion::seam::Collider::Convex(guac_motion::seam::Shape::Box {
                    half_extents,
                    margin,
                }) => Some(half_extents + Vec3::splat(margin)),
                _ => None,
            }
        });
        Some(Thing {
            handle: h,
            at: actor.map_or(Vec3::ZERO, |a| a.position),
            life,
            behaviour,
            hp,
            body,
            half,
        })
    }

    fn group(&self, set: &str) -> Option<Vec<String>> {
        let run = self.run;
        let g = run.vm.program().global_named(set)?;
        let v = run.vm.global_peek(g)?;
        let v = run.vm.value(v);
        let members = run.vm.set(v)?.to_vec();
        Some(
            members
                .into_iter()
                .filter_map(|m| match m {
                    Value::Entity(h) => Some(run.world.name(h)),
                    _ => None,
                })
                .collect(),
        )
    }

    fn local(&self, name: &str, var: &str) -> Option<i32> {
        let run = self.run;
        let id = run.vm.placement_of(self.handle(name)?)?;
        match run.vm.value(run.vm.local(id, var)?) {
            Value::Int(i) => Some(i),
            _ => None,
        }
    }

    fn scene(&self) -> Scene {
        if let Some(n) = cutscene_name(self.run) {
            return Scene::Cutscene(n);
        }
        if guacamole::anchors::scene_holds(&self.run.vm) {
            return Scene::Held;
        }
        Scene::Play
    }

    fn body_name(&self, body: BodyId) -> String {
        if let Some(h) = self.run.bench.actor_of(body) {
            return self.run.world.name(h);
        }
        if body.0 >= guacamole::level_scene::LEVEL_BODIES && body.0 < HERO_BODY.0 {
            return format!("the level's mesh ({})", body.0);
        }
        format!("body {}", body.0)
    }

    fn stops(&self) -> usize {
        self.stops.len()
    }

    fn stop(&self, i: usize) -> String {
        self.stops.get(i).cloned().unwrap_or_default()
    }
}

/// His health set as his scripts hold it (the policy's food).
pub fn set_health(run: &mut Run, hp: f32) {
    let Some(m) = run.minion else {
        return;
    };
    let vm = &mut run.vm;
    let Some(d) = vm.local(m, "description").map(|v| vm.value(v)) else {
        return;
    };
    let Some(c) = vm.field(d, "creature info").map(|v| vm.value(v)) else {
        return;
    };
    vm.set_field(c, "hp", Value::Float(hp));
}

/// Who a list is, for its first line and every failure: the list's name,
/// the seed its run's stream started from, and the one line that reruns it.
pub struct Named<'a> {
    pub list: &'a str,
    pub suite: &'a str,
    pub test: &'a str,
    pub seed: u32,
}

impl Named<'_> {
    pub fn line(&self, run: &Run) -> String {
        format!(
            "drive {} seed {} hero {}; rerun: GUAC_TEST_STREAM={} cargo test -p guacamole --profile disc --test {} -- --ignored --exact {} --nocapture",
            self.list, self.seed, run.load_file, self.seed, self.suite, self.test
        )
    }
}

fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<String>()
        .cloned()
        .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_else(|| "a panic".to_owned())
}

/// The list played on `run` to its end: each step the driver's pad, its
/// food, its custom pieces (`custom` by name, returning the leg's outcome;
/// a panic in one, or a step past its leg's cap, is the leg's unmet). Prints the list's first line, each
/// leg as it ends and the report; returns the report.
pub fn play(
    run: &mut Run,
    stops: &mut Vec<String>,
    named: &Named<'_>,
    legs: &[Leg],
    policy: Policy,
    custom: &mut dyn FnMut(&str, &mut Run, &mut Vec<String>) -> Outcome,
) -> Report {
    play_with(run, stops, named, legs, policy, custom, &mut |_, _| {})
}

/// [`play`] with `before` run before every step the driver plays: what the
/// TV's own screens do for a kid that a level's old walks did in their
/// scene steps (205: a prompt answered yes, the card house stood in).
pub fn play_with(
    run: &mut Run,
    stops: &mut Vec<String>,
    named: &Named<'_>,
    legs: &[Leg],
    policy: Policy,
    custom: &mut dyn FnMut(&str, &mut Run, &mut Vec<String>) -> Outcome,
    before: &mut dyn FnMut(&mut Run, &mut Vec<String>),
) -> Report {
    println!("{} (load {})", named.line(run), load());
    let mut driver = Driver::new(legs, policy);
    let mut ended = 0;
    let started = std::time::Instant::now();
    // With GUAC_DRIVE_TRACE=n, his place, the leg and the pad every n steps.
    let trace: Option<u32> = std::env::var("GUAC_DRIVE_TRACE")
        .ok()
        .and_then(|v| v.parse().ok());
    // With GUAC_DRIVE_WATCH=<name>, that thing's place and state on each
    // trace line too.
    let watch = std::env::var("GUAC_DRIVE_WATCH").ok();
    loop {
        let step = driver.step(&RunSight { run, stops });
        match step {
            Step::Play(pad) => {
                if trace.is_some_and(|n| run.steps.is_multiple_of(n.max(1))) {
                    let me = run.bench.heroes.get(&run.hero).map(|h| h.pivot);
                    let watched = watch.as_deref().and_then(|n| {
                        let t = RunSight { run, stops }.thing(n)?;
                        Some(format!(" {n} {:?} {:?} {}", t.at, t.life, t.behaviour))
                    });
                    println!(
                        "  trace {} {:?} at {me:?} health {:?} {:?}: {pad:?}{}",
                        run.steps,
                        driver.leg_name(),
                        run.health(),
                        RunSight { run, stops }.scene(),
                        watched.unwrap_or_default()
                    );
                }
                if let Some(h) = pad.heading {
                    run.bench.view = h;
                    run.bench.hold_view = true;
                }
                run.bench.pads[0] = Pad {
                    stick: Stick::new(0.0, if pad.heading.is_some() { pad.push } else { 0.0 }),
                    // A stuck bomb shaken off as a kid does (AS.2390).
                    actions: super::shaking(run, pad.actions),
                    connected: true,
                };
                match catch_unwind(AssertUnwindSafe(|| {
                    before(run, stops);
                    run.step_play()
                })) {
                    Ok(Ok(halts)) => stops.extend(halts.iter().map(ToString::to_string)),
                    Ok(Err(h)) => stops.push(h.to_string()),
                    Err(p) => {
                        let note = panic_text(p.as_ref());
                        driver.fail_step(&RunSight { run, stops }, note);
                    }
                }
            }
            Step::Feed(hp) => set_health(run, hp),
            Step::Custom(piece) => {
                run.piece_cap = driver.leg_cap().map(|cap| (piece, run.steps + cap));
                let o = catch_unwind(AssertUnwindSafe(|| custom(piece, run, stops)));
                run.piece_cap = None;
                let o = match o {
                    Ok(o) => o,
                    Err(p) => Outcome::Unmet {
                        cond: format!("{piece}: {}", panic_text(p.as_ref())),
                    },
                };
                driver.custom_done(&RunSight { run, stops }, o);
            }
            Step::Done => break,
        }
        let legs = &driver.report().legs;
        for l in &legs[ended..] {
            println!(
                "  leg {:<36} {} (step {} +{}, fed {}, fought {})",
                l.name,
                l.outcome,
                l.from,
                l.steps,
                l.fed,
                l.fought.len()
            );
        }
        ended = legs.len();
    }
    for l in &driver.report().legs[ended..] {
        println!(
            "  leg {:<36} {} (step {} +{}, fed {}, fought {})",
            l.name,
            l.outcome,
            l.from,
            l.steps,
            l.fed,
            l.fought.len()
        );
    }
    let report = driver.report().clone();
    println!(
        "{}\n{report}  {} steps in {:.1} s (load {})",
        named.line(run),
        run.steps,
        started.elapsed().as_secs_f32(),
        load()
    );
    report
}

/// The report's first failed leg as a panic's text, with the rerun line.
pub fn assert_passed(report: &Report, named: &Named<'_>, run: &Run) {
    if let Some(l) = report.failure() {
        panic!(
            "leg `{}` {}: {}\n{report}{}",
            l.name,
            l.outcome.class(),
            l.outcome,
            named.line(run)
        );
    }
}
