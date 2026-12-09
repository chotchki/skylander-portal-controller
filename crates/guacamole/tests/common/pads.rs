//! Jump pads met one by one, found by their script (openspec AS.2480, 208's
//! test of AS.2466 for every played level): each pad a level places awake
//! is walked over along its own facing, the stick held on as a kid rides
//! one, and must throw him up and land him on ground he walks on from.

use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guacamole::script_engine::Pad;

use super::{LEVEL, Run};

fn step(run: &mut Run, stops: &mut Vec<String>, stick: Stick) {
    run.bench.pads[0] = Pad {
        stick,
        actions: [false; 4],
        connected: true,
    };
    stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
}

fn flat(a: Vec3, b: Vec3) -> f32 {
    Vec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

/// The level's own placements running `script` (by its path's end) that
/// stand awake: placed active with a range, so a hero near wakes them.
pub fn placed_running(run: &Run, script: &str) -> Vec<String> {
    let mut names: Vec<String> = run
        .files
        .placed
        .iter()
        .filter(|p| p.obj.unit == LEVEL)
        .filter(|p| p.activity_state == 4 && p.range > 0.0)
        .filter(|p| p.script.as_deref().is_some_and(|s| s.ends_with(script)))
        .map(|p| p.name.clone())
        .collect();
    names.sort();
    names
}

/// Whether a stick held 40 steps on one of eight headings moves him a metre
/// from where he stands, supported: ground he can walk on from. He's put
/// back where he stood after each heading.
pub fn walks_from(run: &mut Run, stops: &mut Vec<String>) -> bool {
    let at = run.hero().pivot;
    let c = Stick::new(0.0, 0.0);
    for k in 0..8 {
        run.put(at, 0.0);
        for _ in 0..5 {
            step(run, stops, c);
        }
        for _ in 0..40 {
            run.bench.view = k as f32 * 45.0;
            run.bench.hold_view = true;
            step(run, stops, Stick::new(0.0, 1.0));
        }
        run.bench.hold_view = false;
        if flat(at, run.hero().pivot) > 1.0 && run.hero().footing.supported {
            run.put(at, 0.0);
            return true;
        }
    }
    run.put(at, 0.0);
    false
}

/// One pad met by [`throw_each`]: what its script made of its id and where it threw him.
#[derive(Debug, Clone)]
pub struct Throw {
    pub pad: String,
    pub at: Vec3,
    pub facing: f32,
    /// Its script's angle and speed, as it made them of its id.
    pub angle: Option<f32>,
    pub speed: Option<f32>,
    /// The step he left it, his top over it, where he landed.
    pub thrown: Option<u32>,
    pub top: f32,
    pub landed: Option<Vec3>,
    pub walks: bool,
    /// Whether it threw him only once set down on it (no throw walking at
    /// it from behind), and the farthest he flew from it, flat.
    pub from_on: bool,
    pub far: f32,
}

impl Throw {
    /// Its line for the box's note.
    pub fn line(&self) -> String {
        format!(
            "{} at {} facing {:.0}, angle {:?} speed {:?}: thrown {:?}{}, top {:.1} m over it, {:.1} m out at most, landed {:?} ({:.1} m off, {:.1} m up), walks on {}",
            self.pad,
            self.at,
            self.facing,
            self.angle,
            self.speed,
            self.thrown,
            if self.from_on {
                " (set down on it)"
            } else {
                ""
            },
            self.top - self.at.y,
            self.far,
            self.landed,
            self.landed.map_or(0.0, |l| flat(l, self.at)),
            self.landed.map_or(0.0, |l| l.y - self.at.y),
            self.walks
        )
    }
}

/// Each of `pads` standing awake met as a kid meets one (one a script holds
/// asleep is printed as parked and left): set down 2.5 m behind it on its
/// facing with `full` health, the stick held along its facing until he's
/// thrown and lands (600 steps, then 600 more set down on it if it hadn't
/// thrown him), then eight headings from where he landed. Asserted per pad:
/// thrown, up more than 3 m, landed, and walking on from there; one under 80
/// degrees that lands him back by it is printed. Each pad's line printed.
pub fn throw_each(
    run: &mut Run,
    stops: &mut Vec<String>,
    pads: &[String],
    full: i32,
) -> Vec<Throw> {
    let mut out = Vec::new();
    for pad in pads {
        let (h, _) = run.placed(pad);
        let (at, f) = {
            let a = run.world.actor(h).unwrap();
            (a.position, a.angles.facing)
        };
        let fwd = Vec3::new(f.to_radians().sin(), 0.0, f.to_radians().cos());
        run.put(at - fwd * 2.5 + Vec3::new(0.0, 0.5, 0.0), f);
        if let Some(m) = run.minion {
            guacamole::scripts::set_health(&mut run.vm, m, full);
        }
        for _ in 0..10 {
            step(run, stops, Stick::new(0.0, 0.0));
        }
        // A pad a script holds asleep (a scene's or an area's set parks it,
        // range 0, till it wakes it) isn't standing awake: named, not met.
        // Parked means a script took it off (removed) or took its range away;
        // one with its range and him beside it that stays asleep is the wake
        // rule broken, not a parked pad.
        let id = run.placement(pad);
        if run.vm.asleep(id) {
            let a = run.world.actor(h).unwrap();
            let (removed, range, buffer) = (a.removed, a.range, a.buffer);
            println!(
                "{pad} at {at}: parked (asleep with him beside it; removed {removed}, range {range}, buffer {buffer})"
            );
            assert!(
                removed || range <= 0.0,
                "{pad}: asleep beside him with its range {range}"
            );
            continue;
        }
        let (mut thrown, mut top, mut landed) = (None, f32::MIN, None);
        let (mut from_on, mut far) = (false, 0.0f32);
        // From behind it along its facing; with no throw by then, set down on
        // it (a pad on a ledge's lip has no floor behind it).
        for k in 0..1200u32 {
            if k == 600 && thrown.is_none() {
                run.put(at + Vec3::new(0.0, 0.5, 0.0), f);
                top = f32::MIN;
                from_on = true;
            }
            let me = run.hero().pivot;
            top = top.max(me.y);
            if thrown.is_none() && me.y > at.y + 1.0 && !run.hero().footing.supported {
                thrown = Some(run.steps);
            }
            if thrown.is_some() {
                far = far.max(flat(me, at));
            }
            if let Some(t) = thrown
                && run.steps > t + 10
                && run.hero().footing.supported
            {
                landed = Some(me);
                break;
            }
            run.bench.view = f;
            run.bench.hold_view = true;
            step(run, stops, Stick::new(0.0, 1.0));
        }
        run.bench.hold_view = false;
        let walks = landed.is_some() && walks_from(run, stops);
        let id = run.placement(pad);
        let t = Throw {
            pad: pad.clone(),
            at,
            facing: f,
            angle: run.vm.local(id, "jump_angle").and_then(|v| v.as_f32()),
            speed: run.vm.local(id, "jump_magnitude").and_then(|v| v.as_f32()),
            thrown,
            top,
            landed,
            walks,
            from_on,
            far,
        };
        println!("{}", t.line());
        assert!(t.thrown.is_some(), "{pad} threw him");
        assert!(t.top > at.y + 3.0, "{pad} up: {}", t.top - at.y);
        let l = t.landed.unwrap_or_else(|| panic!("{pad}: never landed"));
        if t.angle.unwrap_or(90.0) < 80.0 && flat(l, at) <= 3.0 {
            println!(
                "{pad}: landed back by it ({:.1} m), the stick held",
                flat(l, at)
            );
        }
        assert!(t.walks, "{pad}: lands where he can walk on, {l}");
        out.push(t);
    }
    out
}
