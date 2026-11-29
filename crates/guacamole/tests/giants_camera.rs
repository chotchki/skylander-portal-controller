//! AG.28's verify, headless on the dump and the oracle's recordings
//! (`#[ignore]`d: `GUAC_GIANTS_DUMP` and `GUAC_CAPTURE_DIR` from the process
//! env, else `.env.dev`). Run with `cargo test --profile disc -p guacamole --test
//! giants_camera -- --ignored --nocapture --test-threads 1`.
//!
//! The camera is the original's scripts on the VM, strict, with the level's
//! props standing. The recordings drive it as AG.17 drove its chain: the
//! hero's pivot and the frame's step are the recording's own, one game frame
//! a record (his controller is left out: the pivot is set where the next
//! record has it, after the scripts' step), and the VM's tick is that step.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::*;
use guac_motion::camera::CameraDef;
use guac_motion::seam::Vec3;
use guac_oracle::recording::{Frame, Recording};
use guac_script::{Halt, Mode, Value};
use guacamole::scripts;

const AG13: &str = "ag13-camera-1792480351";
const MAGIC: &str = "follow.33be0364";
const TARGET: &str = "follow.33bf25d8";
const FOLLOW_7: &str = "follow.33bd1f40";
const AG40: [(&str, &str); 6] = [
    ("ag40-cross-1792512907", "g40_letgo-W-00"),
    ("ag40-cross-1792512907", "g40_letgo-W-01"),
    ("ag40-cross3-1792513842", "g40_full3-W-00"),
    ("ag40-cross3-1792513842", "g40_full3-W-01"),
    ("ag40-cross3-1792513842", "g40_half4-W-00"),
    ("ag40-cross3-1792513842", "g40_half4-W-01"),
];

// ---- the recordings (as guac-motion's tests/oracle reads them) ----

fn replay_dirs(run: &str) -> Vec<(String, PathBuf)> {
    let root = env_or_dotenv("GUAC_CAPTURE_DIR").expect("set GUAC_CAPTURE_DIR");
    let run_dir = PathBuf::from(root).join("BLUS30968").join(run);
    assert!(run_dir.is_dir(), "no {}", run_dir.display());
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&run_dir).unwrap().flatten() {
        let label = entry.file_name().to_string_lossy().into_owned();
        if entry.path().join("recording.json").is_file() {
            out.push((label, entry.path()));
            continue;
        }
        let Ok(replays) = std::fs::read_dir(entry.path()) else {
            continue;
        };
        for replay in replays.flatten() {
            if replay.path().join("recording.json").is_file() {
                let name = format!("{label}/{}", replay.file_name().to_string_lossy());
                out.push((name, replay.path()));
            }
        }
    }
    out.sort();
    assert!(!out.is_empty(), "no recordings under {}", run_dir.display());
    out
}

fn frames(dir: &Path) -> Vec<Frame> {
    let text = std::fs::read_to_string(dir.join("recording.json")).unwrap();
    let recording: Recording = serde_json::from_str(&text).unwrap();
    recording.frames().to_vec()
}

fn followers(dir: &Path, frames: &[Frame]) -> BTreeMap<String, Vec<Vec3>> {
    let text = std::fs::read_to_string(dir.join("watch.json")).unwrap();
    let watch: serde_json::Value = serde_json::from_str(&text).unwrap();
    let list = &watch["watch"]["list"];
    let ranges: Vec<(u64, u64)> = list["ranges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["addr"].as_u64().unwrap(), r["len"].as_u64().unwrap()))
        .collect();
    let mut at = Vec::new();
    let mut offset = 0;
    for &(_, len) in &ranges {
        at.push(offset);
        offset += len;
    }
    let mut fields = BTreeMap::new();
    for f in list["fields"].as_array().unwrap() {
        let name = f["name"].as_str().unwrap();
        if !name.starts_with("follow.") {
            continue;
        }
        let addr = f["addr"].as_u64().unwrap();
        let (i, (start, _)) = ranges
            .iter()
            .enumerate()
            .find(|(_, (a, l))| *a <= addr && addr + 12 <= a + l)
            .expect("a follower inside a watched range");
        fields.insert(name.to_owned(), (i, (at[i] + addr - start) as usize));
    }
    let records = watch["records"].as_array().unwrap();
    assert_eq!(records.len(), frames.len(), "{}", dir.display());
    let mut out: BTreeMap<String, Vec<Vec3>> =
        fields.keys().map(|k| (k.clone(), Vec::new())).collect();
    for (r, f) in records.iter().zip(frames) {
        assert_eq!(r["flip"].as_u64(), Some(f.flip));
        let missing = r["missing"].as_u64().unwrap_or(0);
        let hex = r["payload"].as_str().unwrap();
        for (name, &(range, off)) in &fields {
            let v = if missing & (1 << range) != 0 {
                Vec3::splat(f32::NAN)
            } else {
                let word = |k: usize| {
                    let s = &hex[(off + 4 * k) * 2..(off + 4 * k + 4) * 2];
                    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
                };
                Vec3::new(word(0), word(1), word(2))
            };
            out.get_mut(name).unwrap().push(v);
        }
    }
    out
}

fn pivot(f: &Frame) -> Vec3 {
    Vec3::from(f.hero.position)
}
fn eye(f: &Frame) -> Vec3 {
    Vec3::from(f.camera.expect("the watch held the camera").position)
}
fn far(f: &Frame) -> f32 {
    f.camera.expect("the watch held the camera").far_clip
}
fn consecutive_from(frames: &[Frame], k: usize) -> bool {
    frames[k + 1].game_frame == frames[k].game_frame.wrapping_add(1)
}
fn quantile(v: &mut [f32], q: f32) -> f32 {
    if v.is_empty() {
        return f32::NAN;
    }
    v.sort_by(f32::total_cmp);
    v[((v.len() - 1) as f32 * q).round() as usize]
}
fn turn(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

// ---- the VM's camera ----

fn global(run: &mut Run, name: &str) -> Value {
    let g = run.vm.program().global_named(name).expect(name);
    let v = run.vm.global(g).expect(name);
    run.vm.value(v)
}

fn field(run: &Run, v: Value, name: &str) -> Option<Value> {
    run.vm.field(v, name).map(|f| run.vm.value(f))
}

fn path(run: &Run, mut v: Value, names: &[&str]) -> Option<Value> {
    for n in names {
        v = field(run, v, n)?;
    }
    Some(v)
}

fn actor_at(run: &Run, v: Option<Value>) -> Option<(guac_script::Handle, Vec3)> {
    let Some(Value::Entity(h)) = v else {
        return None;
    };
    run.world.actor(h).map(|a| (h, a.position))
}

/// The follower camera `id` keeps its look-from and look-at points on.
fn follower(run: &mut Run, id: i64) -> Option<(guac_script::Handle, Vec3)> {
    let cc = global(run, "camera control data");
    let infos = field(run, cc, "cam infos")?;
    let all = run.vm.set(infos)?.to_vec();
    for e in all {
        let e = run.vm.value(e);
        let cid = path(run, e, &["cam def", "id"]).and_then(|v| v.as_f32());
        if cid == Some(id as f32) {
            return actor_at(run, field(run, e, "camera"));
        }
    }
    None
}

/// The player's camera target.
fn cam_target(run: &Run) -> Option<(guac_script::Handle, Vec3)> {
    let pm = scripts::portal_manager_placement(&run.vm, &run.world)?;
    let players = run.vm.local(pm, "player data").map(|v| run.vm.value(v))?;
    let p0 = run.vm.value(*run.vm.set(players)?.first()?);
    actor_at(run, path(run, p0, &["cam control data", "cam target"]))
}

/// One step as `Run::step` makes it, the hero moved by the recording: his
/// pivot is where the next record has it after the scripts' step, with the
/// velocity (m/s) the move gives over `step`; the tick is `step` long.
fn tick(run: &mut Run, step: f32, next: Vec3, facing: f32) -> Result<(), Halt> {
    run.vm.set_tick_seconds(step);
    let pads = run.bench.pads;
    run.world.read_pads(pads);
    run.vm.set_activity(&run.world.activity(&mut run.bench));
    let joined = run.minion.is_some();
    let player_loop = run.player_loop.clone();
    let mut stopped = Vec::new();
    let r = run.with_host(|vm, host| {
        player_loop.frame_with(vm, host, joined, &mut stopped, &mut |_, _, _| Ok(()))
    });
    run.world.end_step();
    scripts::add_scripted(&mut run.vm, &mut run.world);
    run.bench.stand_props(&run.world);
    let report = r?;
    assert!(stopped.is_empty() && report.stopped.is_empty());
    let hero = run.bench.heroes.get_mut(&HERO).unwrap();
    hero.velocity = (next - hero.pivot) / step;
    hero.pivot = next;
    hero.facing = facing;
    run.world.advance(step, &mut run.bench);
    run.steps += 1;
    run.pose_hands();
    run.bench.place_bodies(&run.world);
    Ok(())
}

fn fresh() -> Run {
    let (mut run, _found) = joined_with(
        Mode::Strict,
        Setup {
            props: true,
            ..Setup::default()
        },
    );
    run.bench.hold_view = false;
    run
}

fn set_hero(run: &mut Run, f: &Frame) {
    let hero = run.bench.heroes.get_mut(&HERO).unwrap();
    hero.pivot = pivot(f);
    hero.facing = f.hero.rotation[1];
    hero.walk.velocity = Vec3::ZERO;
    hero.velocity = Vec3::ZERO;
    let (at, facing) = (hero.pivot, hero.facing);
    // His actor stands where his controller does, as the step's end leaves
    // it: what the camera's points are attached to.
    run.world.place(HERO, at, facing);
}

fn place(run: &mut Run, h: guac_script::Handle, at: Vec3) {
    assert!(run.world.place(h, at, 0.0), "no actor {h}");
}

// ---- (1) the definition ----

/// gameplay-camera's The camera starts behind the hero, off the scripts:
/// camera 0's definition read out of the VM's structures (55 ft, 32°, 195°,
/// aimed 9 ft up, FOV 68, far clip 800), the viewport where it puts the
/// eye, and the 35 cameras and 20 transition planes the definition's
/// STARTUP made.
#[test]
#[ignore = "reads the Giants dump"]
fn camera_0_off_the_definition() {
    let mut run = fresh();
    let load = load();
    let cc = global(&mut run, "camera control data");
    let defs = field(&run, cc, "camera definitions").unwrap();
    let planes = field(&run, cc, "transition planes").unwrap();
    let (n_defs, n_planes) = (
        run.vm.set(defs).unwrap().len(),
        run.vm.set(planes).unwrap().len(),
    );
    let ids: Vec<i64> = run
        .vm
        .set(defs)
        .unwrap()
        .to_vec()
        .into_iter()
        .map(|d| {
            let d = run.vm.value(d);
            field(&run, d, "id").and_then(|v| v.as_f32()).unwrap() as i64
        })
        .collect();
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    let d0 = run.vm.value(run.vm.set(defs).unwrap()[0]);
    let num = |names: &[&str]| path(&run, d0, names).and_then(|v| v.as_f32()).unwrap();
    let dist = num(&["look from distance offset"]);
    let pitch = num(&["look from pitch offset"]);
    let heading = num(&["look from heading offset"]);
    let at = num(&["look at distance offset"]);
    let fov = num(&["default data", "fov"]);
    let far_clip = num(&["far clip"]);
    println!("[{load}]");
    println!(
        "camera definitions {n_defs} ({} distinct ids), transition planes {n_planes}",
        sorted.len()
    );
    println!(
        "camera 0 (id {}): {dist} ft at {pitch} deg, look-from heading {heading}, aimed {at} ft up, fov {fov}, far clip {far_clip}",
        ids[0]
    );
    assert_eq!((n_defs, n_planes), (35, 20));
    assert_eq!(sorted.len(), 35);
    assert_eq!(
        (ids[0], dist, pitch, heading, at, fov, far_clip),
        (0, 55.0, 32.0, 195.0, 9.0, 68.0, 800.0)
    );

    // The eye the definition gives off the follow point (the point the
    // scripts keep the look-from target on).
    let (_, magic) = follower(&mut run, 0).expect("camera 0's follower");
    let ft = 0.3048_f64;
    let (sh, ch) = f64::from(heading).to_radians().sin_cos();
    let (sp, cp) = f64::from(pitch).to_radians().sin_cos();
    let out = Vec3::new(
        (f64::from(dist) * ft * cp * sh) as f32,
        (f64::from(dist) * ft * sp) as f32,
        (f64::from(dist) * ft * cp * ch) as f32,
    );
    let want = magic + out;
    let aim = magic + Vec3::Y * (f64::from(at) * ft) as f32;
    let v = *run.world.viewport();
    let look = aim - want;
    let want_facing = look.x.atan2(look.z).to_degrees();
    let want_tilt = look.y.atan2(look.x.hypot(look.z)).to_degrees();
    let miss = (v.eye - want).length();
    let hero = run.hero().pivot;
    println!(
        "viewport (source {:?}): eye {:?}; the definition's eye off the follow point {:?} is {:?}: {miss:.3e} m",
        v.source, v.eye, magic, want
    );
    println!(
        "facing {:.6} (definition {:.6}, off {:.3e} deg), tilt {:.6} (definition {:.6}, off {:.3e} deg), fov {} far clip {}",
        v.angles.facing,
        want_facing,
        turn(v.angles.facing, want_facing),
        v.angles.tilt,
        want_tilt,
        (v.angles.tilt - want_tilt).abs(),
        v.fov,
        v.far_clip
    );
    println!(
        "eye less his pivot {:?} (AG.13's recording: (-3.679540, 8.883592, -13.732210)), the follow point {:.3e} m off his pivot",
        v.eye - hero,
        (magic - hero).length()
    );
    assert_eq!(v.source, guacamole::viewport::Source::Scripts);
    assert!(miss < 1e-4, "{miss}");
    assert!(turn(v.angles.facing, want_facing) < 1e-3);
    assert!((v.angles.tilt - want_tilt).abs() < 1e-3);
    assert_eq!((v.fov, v.far_clip), (68.0, 800.0));
}

// ---- (2) the recordings ----

struct Rec {
    name: String,
    frames: Vec<Frame>,
    magic: Vec<Vec3>,
    target: Vec<Vec3>,
    f7: Option<Vec<Vec3>>,
}

fn rec(name: String, dir: &Path) -> Rec {
    let frames = frames(dir);
    let mut f = followers(dir, &frames);
    Rec {
        name,
        magic: f.remove(MAGIC).unwrap(),
        target: f.remove(TARGET).unwrap(),
        f7: f.remove(FOLLOW_7),
        frames,
    }
}

#[derive(Default)]
struct Gaps {
    /// The follower, the target and the eye, m, per record.
    magic: Vec<f32>,
    target: Vec<f32>,
    eye: Vec<f32>,
    angle: Vec<f32>,
    far: Vec<f32>,
    /// The records driven.
    steps: usize,
    /// Per record after step k: the VM's eye, far clip and camera 0's
    /// follow point (NaN with none).
    eyes: Vec<Vec3>,
    fars: Vec<f32>,
    magics: Vec<Vec3>,
}

/// The recording through the VM's camera from the recorded rest at F0, the
/// target fed (`fed`: set where the recording has it after each step, as
/// AG.17 fed its chain) or the scripts' own. Stops where a record isn't the
/// next game frame; `camera_0_only` also where the far clip leaves 800.
fn drive(run: &mut Run, r: &Rec, fed: bool, camera_0_only: bool) -> Gaps {
    drive_with(run, r, fed, camera_0_only, &mut |_, _, _| {})
}

/// Where [`drive_with`]'s hook is called: before step k (record k to k + 1)
/// or after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Before,
    After,
}

/// [`drive`] with `hook` called around each step k.
fn drive_with(
    run: &mut Run,
    r: &Rec,
    fed: bool,
    camera_0_only: bool,
    hook: &mut dyn FnMut(Phase, usize, &mut Run),
) -> Gaps {
    let f = &r.frames;
    set_hero(run, &f[0]);
    let (mh, _) = follower(run, 0).unwrap();
    place(run, mh, r.magic[0]);
    let (th, _) = cam_target(run).unwrap();
    place(run, th, r.target[0]);
    let mut g = Gaps::default();
    // The viewport as the scripts leave it before the first step is the
    // rest one: the first record's eye against the definition.
    for k in 0..f.len() - 1 {
        if !consecutive_from(f, k) || (camera_0_only && far(&f[k + 1]) != 800.0) {
            break;
        }
        let step = f[k].clock.step();
        hook(Phase::Before, k, run);
        if let Err(h) = tick(run, step, pivot(&f[k + 1]), f[k + 1].hero.rotation[1]) {
            panic!("{}: step {k}: {h}", r.name);
        }
        hook(Phase::After, k, run);
        if fed {
            let (th, _) = cam_target(run).unwrap();
            place(run, th, r.target[k + 1]);
        }
        let next = &f[k + 1];
        let c = next.camera.unwrap();
        let v = *run.world.viewport();
        g.steps += 1;
        g.eyes.push(v.eye);
        g.fars.push(v.far_clip);
        let m = follower(run, 0).map(|m| m.1);
        g.magics.push(m.unwrap_or(Vec3::NAN));
        if let Some(m) = m {
            g.magic.push((m - r.magic[k + 1]).length());
        }
        if let Some((_, t)) = cam_target(run) {
            g.target.push((t - r.target[k + 1]).length());
        }
        g.eye.push((v.eye - eye(next)).length());
        g.angle
            .push(turn(v.angles.facing, c.rotation[1]).max((v.angles.tilt - c.rotation[0]).abs()));
        g.far.push((v.far_clip - far(next)).abs());
    }
    g
}

fn walks() -> Vec<Rec> {
    replay_dirs(AG13)
        .into_iter()
        .map(|(n, d)| rec(n, &d))
        .collect()
}

/// Camera 0 at rest: each of AG.13's eight recordings from F0 until his
/// pivot first moves, the VM's follower and target put where the recording
/// has them at F0 and the target fed: the eye and the view's angles against
/// the recorded ones, record by record.
#[test]
#[ignore = "reads the Giants dump and the recordings"]
fn camera_0_at_rest_against_ag13() {
    let mut worst = 0.0f32;
    let mut angles = 0.0f32;
    let mut n = 0;
    let load = load();
    for r in walks() {
        let rest = (0..r.frames.len())
            .find(|&k| (pivot(&r.frames[k]) - pivot(&r.frames[0])).length() > 1e-6)
            .unwrap()
            - 1;
        let mut run = fresh();
        let g = drive(&mut run, &r, true, true);
        let e = g.eye[..rest].iter().cloned().fold(0.0, f32::max);
        let a = g.angle[..rest].iter().cloned().fold(0.0, f32::max);
        println!(
            "{}: {rest} records at rest, eye within {e:.3e} m, the view's angles within {a:.2e} deg",
            r.name
        );
        worst = worst.max(e);
        angles = angles.max(a);
        n += rest;
    }
    println!(
        "[{load}] 8 recordings, {n} records at rest: eye within {worst:.3e} m, angles within {angles:.2e} deg"
    );
    // AG.17's rest: the eye within 5.16e-5 m, the stored angles 4.63e-4 deg off.
    assert!(worst < 5.16e-5 && angles < 5e-4, "{worst} {angles}");
}

/// The follow point on AG.13's eight walks with the target fed, and the
/// eye on camera 0's offset from it, on camera 0 (up to the switch).
#[test]
#[ignore = "reads the Giants dump and the recordings"]
fn the_follow_point_on_ag13s_walks_fed_the_recorded_target() {
    let def = CameraDef::LEVEL_213_START;
    let load = load();
    let (mut steps, mut worst_m, mut worst_e) = (0, 0.0f32, 0.0f32);
    for r in walks() {
        let mut run = fresh();
        let g = drive(&mut run, &r, true, true);
        // The eye on camera 0's offset from the VM's own follow point is
        // the scripts' law; the recorded eye less the recorded point is
        // AG.17's. The eye against the recorded eye, outside the shake:
        // records whose recorded eye sits on camera 0's offset from the
        // recorded point.
        let calm = |k: usize| (def.view(r.magic[k]).eye - eye(&r.frames[k])).length() < 1e-3;
        let first_shaken = (0..r.frames.len())
            .find(|&k| far(&r.frames[k]) == 800.0 && !calm(k))
            .unwrap_or(usize::MAX);
        let mut e = Vec::new();
        for (i, miss) in g.eye.iter().enumerate() {
            if i + 1 + 30 < first_shaken {
                e.push(*miss);
            }
        }
        let mut m = g.magic.clone();
        let (wm, we) = (quantile(&mut m, 1.0), quantile(&mut e, 1.0));
        println!(
            "{}: {} steps, follow point within {wm:.2e} m, eye within {we:.2e} m before the shake ({} records), whole-run eye {:.2e} m (shake included)",
            r.name,
            g.steps,
            e.len(),
            g.eye.iter().cloned().fold(0.0, f32::max)
        );
        steps += g.steps;
        worst_m = worst_m.max(wm);
        worst_e = worst_e.max(we);
    }
    println!(
        "[{load}] AG.13's 8 walks: {steps} steps on camera 0, the follow point within {worst_m:.2e} m (AG.17: 7.63e-6), the eye within {worst_e:.2e} m before the shake (AG.17: 1.03e-5 on the offset)"
    );
    // AG.17's: the follow point 7.63e-6 m, the eye 1.03e-5 m.
    assert!(worst_m < 7.63e-6, "{worst_m}");
    assert!(worst_e < 1.1e-5, "{worst_e}");
}

/// The whole camera on its own scripts on AG.13's eight walks: the target
/// (AG.17's hypothesis missed it by 1.37-2.64 cm on the level walks and
/// 2.49-2.89 cm up the corridor), the follow point and the eye.
#[test]
#[ignore = "reads the Giants dump and the recordings"]
fn the_cameras_own_target_on_ag13s_walks() {
    let load = load();
    let mut level = [0.0f32; 3];
    let mut corridor = [0.0f32; 3];
    for r in walks() {
        let mut run = fresh();
        let g = drive(&mut run, &r, false, true);
        // The eye outside the rock slide's shake, as AG.17 set it apart.
        let def = CameraDef::LEVEL_213_START;
        let first_shaken = (0..r.frames.len())
            .find(|&k| {
                far(&r.frames[k]) == 800.0
                    && (def.view(r.magic[k]).eye - eye(&r.frames[k])).length() >= 1e-3
            })
            .unwrap_or(usize::MAX);
        let calm_eye: Vec<f32> = g
            .eye
            .iter()
            .enumerate()
            .filter(|(i, _)| i + 1 + 30 < first_shaken)
            .map(|(_, e)| *e)
            .collect();
        let (mut t, mut m, mut e) = (g.target.clone(), g.magic.clone(), calm_eye);
        let worst = [
            quantile(&mut t, 1.0),
            quantile(&mut m, 1.0),
            quantile(&mut e, 1.0),
        ];
        println!(
            "{} ({} steps): target within {:.4} m (median {:.4}), follow point {:.4} m, eye {:.4} m (median {:.4})",
            r.name,
            g.steps,
            worst[0],
            quantile(&mut t, 0.5),
            worst[1],
            worst[2],
            quantile(&mut e, 0.5)
        );
        let into = if r.name.contains("corridor") {
            &mut corridor
        } else {
            &mut level
        };
        for (a, b) in into.iter_mut().zip(worst) {
            *a = a.max(b);
        }
    }
    println!(
        "[{load}] level walks: target {:.4} m, follow point {:.4} m, eye {:.4} m; corridor walks (up to the switch): {:.4}, {:.4}, {:.4} m",
        level[0], level[1], level[2], corridor[0], corridor[1], corridor[2]
    );
    // The scripts' own camera target against AG.17's hypothesis' bounds
    // (2.64 and 2.89 cm for the target, 0.92 and 0.90 cm for the follow
    // point and the eye): not worse.
    assert!(
        level[0] < 0.03 && level[1] < 0.01 && level[2] < 0.01,
        "{level:?}"
    );
    assert!(corridor[0] < 0.03 && corridor[1] < 0.01, "{corridor:?}");
}

/// The share of the way a far clip (ft) is from 800 to 1,000.
fn share(far: f32) -> f32 {
    (far - 800.0) / 200.0
}

/// The 40/20/40 trapezoid on game time: the share `t` seconds into a switch
/// of length `len`, speeding up evenly over its first 40 %, steady for 20 %
/// and slowing over the last 40 %.
fn trapezoid(t: f32, len: f32) -> f32 {
    let u = (t / len).clamp(0.0, 1.0);
    // Speed s on [0, .4] rising linearly to v, v on [.4, .6], falling to 0 on
    // [.6, 1]: the area is v * (0.2 + 0.4) = 1.
    let v = 1.0 / 0.6;
    if u < 0.4 {
        v * u * u / (2.0 * 0.4)
    } else if u < 0.6 {
        v * (0.2 + (u - 0.4))
    } else {
        1.0 - v * (1.0 - u) * (1.0 - u) / (2.0 * 0.4)
    }
}

/// The best start of a `len`-long trapezoid for `shares` at `times`: the
/// start and the worst miss.
fn best_curve(times: &[f32], shares: &[f32], len: f32) -> (f32, f32) {
    let miss = |t0: f32| {
        times
            .iter()
            .zip(shares)
            .map(|(t, s)| (trapezoid(t - t0, len) - s).abs())
            .fold(0.0f32, f32::max)
    };
    let mut lo = times[0];
    let mut hi = *times.last().unwrap();
    // Coarse grid then repeated narrowing.
    let mut best = (lo, miss(lo));
    let n = 4000;
    for i in 0..=n {
        let t0 = lo + (hi - lo) * i as f32 / n as f32;
        let m = miss(t0);
        if m < best.1 {
            best = (t0, m);
        }
    }
    let mut width = (hi - lo) / n as f32 * 2.0;
    for _ in 0..40 {
        lo = best.0 - width;
        hi = best.0 + width;
        for i in 0..=200 {
            let t0 = lo + (hi - lo) * i as f32 / 200.0;
            let m = miss(t0);
            if m < best.1 {
                best = (t0, m);
            }
        }
        width /= 3.0;
    }
    best
}

/// `Game - Shake Cam`'s wave along its axis from record `start`, on the
/// steps `dt` (`dt[k]` the step from record k to k + 1): five keys of 0.2 s
/// of game time, each sliding from where the last one left the value to its
/// own `keys` entry and held there the tick its time runs out, the next key
/// starting on the tick after with none of that step's overshoot carried.
/// Read off AG.13's recorded waves (the review, 2026-10-24: their key ends
/// fall on 12 or 13 records as the steps' jitter has it, and the VM's the
/// same). A key also ends the tick its keyframer's `slide value` (slid from
/// 1 to 0 over the same 0.2 s) compares equal to 0, within the scripts'
/// 1e-4 (script-runtime's comparisons): 2e-5 s short of its time, the next
/// key starts from where this one's slide stood (AG.177: one VM wave of
/// twelve met that tick, no recorded one has).
fn keyframed(dt: &[f32], start: usize, keys: &[f32; 5], n: usize) -> Vec<f32> {
    let mut out = vec![0.0f32];
    let (mut i, mut elapsed, mut from) = (0usize, 0.0f32, 0.0f32);
    for j in start + 1..start + n {
        if i >= keys.len() {
            out.push(0.0);
            continue;
        }
        elapsed += dt[j - 1] * 100.0 / 100.0;
        let done = elapsed + 1e-6 >= 0.2;
        let value = if done {
            keys[i]
        } else {
            from + (keys[i] - from) * elapsed / 0.2
        };
        out.push(value);
        let slide = if done { 0.0 } else { 1.0 - elapsed / 0.2 };
        if done || slide <= 1e-4 {
            from = value;
            i += 1;
            elapsed = 0.0;
        }
    }
    out
}

/// The records before `end` where a wave starts along the axis (ft): at
/// rest or cut to nothing, then moving off.
fn wave_starts(along: &[f32], end: usize) -> Vec<usize> {
    (0..end.saturating_sub(1))
        .filter(|&k| along[k].abs() < 1e-4 && along[k + 1].abs() > 0.05)
        .collect()
}

/// A whole wave's five key values (ft along the axis) from `start`: its
/// extremes in turn, then nothing.
fn wave_keys(along: &[f32], start: usize) -> Option<[f32; 5]> {
    let mut keys = [0.0f32; 5];
    let mut j = start + 1;
    for key in keys.iter_mut().take(4) {
        while j + 1 < along.len() && (along[j + 1] - along[j]) * (along[j] - along[j - 1]) > 0.0 {
            j += 1;
        }
        *key = along[j];
        j += 1;
    }
    (j < along.len()).then_some(keys)
}

/// The sliding rocks' switch on AG.13's two corridor walks: the VM's far
/// clip record by record against the recorded one, and each's own best
/// 40/20/40 curve on game time (the recorded steps summed), plus the shake.
#[test]
#[ignore = "reads the Giants dump and the recordings"]
fn the_sliding_rocks_switch_on_ag13s_corridor_walks() {
    let load = load();
    let def = CameraDef::LEVEL_213_START;
    for r in walks().into_iter().filter(|r| r.name.contains("corridor")) {
        let mut run = fresh();
        let g = drive(&mut run, &r, false, false);
        println!(
            "{}: {} steps driven of {}",
            r.name,
            g.steps,
            r.frames.len() - 1
        );
        // Game time at each record, the steps summed.
        let mut t = vec![0.0f32];
        for f in &r.frames[..g.steps] {
            t.push(t.last().unwrap() + f.clock.step());
        }
        let ours: Vec<f32> = std::iter::once(share(800.0))
            .chain(g.fars.iter().map(|&f| share(f)))
            .collect();
        let theirs: Vec<f32> = r.frames[..=g.steps].iter().map(|f| share(far(f))).collect();
        let first_theirs = theirs.iter().position(|&s| s > 0.0);
        let first_ours = ours.iter().position(|&s| s > 0.0);
        let last_theirs = theirs.iter().position(|&s| s >= 1.0);
        let last_ours = ours.iter().position(|&s| s >= 1.0);
        println!(
            "  share leaves 0 at record {first_theirs:?} (VM {first_ours:?}); reaches 1 at {last_theirs:?} (VM {last_ours:?})"
        );
        let (a, b) = (
            first_theirs.unwrap().saturating_sub(5),
            (last_theirs.unwrap() + 5).min(theirs.len()),
        );
        let diff = (a..b)
            .map(|k| (ours[k] - theirs[k]).abs())
            .fold(0.0f32, f32::max);
        println!(
            "  record by record over {a}..{b}: the VM's share off the recording's by at most {diff:.3e}"
        );
        assert_eq!((first_theirs, last_theirs), (first_ours, last_ours));
        assert!(diff < 4e-7, "{diff}");
        let (t0r, mr) = best_curve(&t[a..b], &theirs[a..b], 2.0);
        let (t0o, mo) = best_curve(&t[a..b], &ours[a..b], 2.0);
        println!(
            "  best 2.000 s trapezoid on game time: recording starts {t0r:.4} s (miss {mr:.2e}), VM starts {t0o:.4} s (miss {mo:.2e}); starts differ by {:.4} s",
            (t0o - t0r).abs()
        );
        assert!(
            mr < 3.5e-7 && mo < 3.5e-7 && (t0o - t0r).abs() < 1e-3,
            "{mr} {mo} {t0r} {t0o}"
        );
        // The shake: the eye less camera 0's offset from the follow point.
        let offs = |eyes: &dyn Fn(usize) -> Vec3, magics: &dyn Fn(usize) -> Vec3, k: usize| {
            eyes(k) - def.view(magics(k)).eye
        };
        // The VM's follow point each record, off the same run.
        let vm_magic: Vec<Vec3> = std::iter::once(r.magic[0])
            .chain(g.magics.iter().copied())
            .collect();
        let vm_eyes: Vec<Vec3> = std::iter::once(eye(&r.frames[0]))
            .chain(g.eyes.iter().copied())
            .collect();
        let rec_shake: Vec<Vec3> = (0..=g.steps)
            .map(|k| offs(&|k| eye(&r.frames[k]), &|k| r.magic[k], k))
            .collect();
        let vm_shake: Vec<Vec3> = (0..=g.steps)
            .map(|k| offs(&|k| vm_eyes[k], &|k| vm_magic[k], k))
            .collect();
        let switch_at = first_theirs.unwrap();
        let axis = Vec3::new(-0.818, 0.411, 0.403).normalize();
        for (what, s) in [("recorded", &rec_shake), ("VM", &vm_shake)] {
            let w: Vec<(usize, f32)> = (0..switch_at).map(|k| (k, s[k].length())).collect();
            let first = w.iter().find(|(_, l)| *l > 1e-3).map(|x| x.0);
            let last = w.iter().rev().find(|(_, l)| *l > 1e-3).map(|x| x.0);
            let peak = w
                .iter()
                .cloned()
                .fold((0, 0.0f32), |a, b| if b.1 > a.1 { b } else { a });
            // Half-periods: the game time between the shake's sign changes
            // along the axis, over the records it is over 1 cm.
            let along: Vec<f32> = (0..switch_at).map(|k| s[k].dot(axis)).collect();
            let mut changes = Vec::new();
            for k in 1..switch_at {
                if along[k - 1].abs() > 1e-2
                    && along[k].abs() > 1e-2
                    && along[k - 1] * along[k] < 0.0
                {
                    changes.push(t[k]);
                }
            }
            let halves: Vec<f32> = changes.windows(2).map(|c| c[1] - c[0]).collect();
            println!(
                "  shake ({what}) before the switch: first record over 1 mm {first:?}, last {last:?}, peak {:.3} m at record {}; along (-0.818, 0.411, 0.403) {} sign changes, half-periods {:.3}-{:.3} s; the part of the peak off that axis {:.3} m",
                peak.1,
                peak.0,
                changes.len(),
                halves.iter().cloned().fold(f32::INFINITY, f32::min),
                halves.iter().cloned().fold(0.0, f32::max),
                (s[peak.0] - axis * s[peak.0].dot(axis)).length()
            );
        }
        // The waves' law and the eye outside them: the three waves' test
        // (AG.177).
        // The peak of the shake, as a vector (ft): the law, whatever the
        // rocks' random starts do to when.
        let peak_of = |s: &[Vec3]| {
            (0..switch_at).map(|k| s[k]).fold(Vec3::ZERO, |m, v| {
                if v.length() > m.length() { v } else { m }
            }) / 0.3048
        };
        let (pr, pv) = (peak_of(&rec_shake), peak_of(&vm_shake));
        println!(
            "  peak shake vector (ft): recording {pr:?}, VM {pv:?}, off by {:.2e} ft",
            (pr - pv).length()
        );
        assert!((pr - pv).length() < 1e-3, "{pr:?} {pv:?}");
        println!("[{load}]");
    }
}

// ---- (2) AG.40's crossings ----

/// The player's three camera points: the intent point, the velocity point
/// and the camera target.
fn target_points(run: &Run) -> Vec<guac_script::Handle> {
    let pm = scripts::portal_manager_placement(&run.vm, &run.world).unwrap();
    let players = run
        .vm
        .local(pm, "player data")
        .map(|v| run.vm.value(v))
        .unwrap();
    let p0 = run.vm.value(run.vm.set(players).unwrap()[0]);
    ["intent target", "velocity target", "cam target"]
        .into_iter()
        .filter_map(|n| match path(run, p0, &["cam control data", n]) {
            Some(Value::Entity(h)) => Some(h),
            _ => None,
        })
        .collect()
}

/// A run at AG.40's hop C: AG.13's corridor walk driven through the rock
/// slide's switch (camera 7 current, its follow point made), then the hero
/// set down where AG.40's recording has him with camera 7's follow point
/// and the player's camera points where it has them.
fn at_hop_c(corridor: &Rec, cross: &Rec) -> Run {
    let mut run = fresh();
    let g = drive(&mut run, corridor, false, false);
    assert_eq!(g.steps, corridor.frames.len() - 1);
    let f7 = cross
        .f7
        .as_ref()
        .expect("camera 7's follow point on the watch");
    set_hero(&mut run, &cross.frames[0]);
    // Standing there a while, so what the scripts remember of his last
    // place is this one.
    for _ in 0..60 {
        let at = pivot(&cross.frames[0]);
        tick(&mut run, 1.0 / 60.0, at, cross.frames[0].hero.rotation[1]).unwrap();
    }
    let (h7, _) = follower(&mut run, 7).expect("camera 7's follower");
    place(&mut run, h7, f7[0]);
    for h in target_points(&run) {
        place(&mut run, h, cross.target[0]);
        // Its intent, velocity and target points are all on the recorded
        // one (AG.17's rest).
        assert!(run.world.rest_remembered(h, cross.target[0]) >= 3);
    }
    run
}

/// One crossing's gaps: `fed` the recorded camera target after each step.
struct Crossing {
    far: f32,
    eye: f32,
    angle: f32,
    f7: f32,
    f7_in_use: f32,
    target: Vec<f32>,
    eyes: Vec<f32>,
    shaken_to: usize,
}

fn cross(run: &mut Run, r: &Rec, fed: bool) -> Crossing {
    let f = &r.frames;
    let f7 = r.f7.as_ref().unwrap();
    // Camera 7 in front of `Transition 7-1`: 57 ft at 28 deg facing
    // `Look_At_Target_0`, aimed 6 ft up (AG.17's reading, AG.40).
    let front = CameraDef {
        id: 7,
        distance: 57.0,
        pitch: 28.0,
        look_from: guac_motion::camera::LookFrom::Facing(Vec3::new(
            11.758146, 53.861694, -39.363586,
        )),
        look_at: 6.0,
        fov_y: guac_motion::camera::FOV_Y,
        far_clip: 1000.0,
    };
    // The eruptions' shake: records wholly camera 7's whose eye is off its
    // offset from the watched follow point.
    let shaken: Vec<usize> = (0..f.len())
        .filter(|&k| far(&f[k]) == 1000.0 && (front.view(f7[k]).eye - eye(&f[k])).length() > 1e-3)
        .collect();
    let calm_from = shaken.last().map_or(0, |&k| k + 1);
    let mut c = Crossing {
        far: 0.0,
        eye: 0.0,
        angle: 0.0,
        f7: 0.0,
        f7_in_use: 0.0,
        target: Vec::new(),
        eyes: Vec::new(),
        shaken_to: calm_from,
    };
    let (h7, _) = follower(run, 7).unwrap();
    for k in 0..f.len() - 1 {
        if !consecutive_from(f, k) {
            break;
        }
        let step = f[k].clock.step();
        if let Err(h) = tick(run, step, pivot(&f[k + 1]), f[k + 1].hero.rotation[1]) {
            panic!("{}: step {k}: {h}", r.name);
        }
        if fed {
            for h in target_points(run).into_iter().rev().take(1) {
                place(run, h, r.target[k + 1]);
            }
        }
        let next = &f[k + 1];
        let v = *run.world.viewport();
        c.far = c.far.max((v.far_clip - far(next)).abs());
        if let Some((_, t)) = cam_target(run) {
            c.target.push((t - r.target[k + 1]).length());
        }
        let m7 = run.world.actor(h7).map_or(Vec3::NAN, |a| a.position);
        let miss7 = (m7 - f7[k + 1]).length();
        c.f7 = c.f7.max(miss7);
        if far(next) > 800.0 + 1e-3 && far(next) <= 1000.0 && (1000.0 - far(next)) / 200.0 < 1.0 {
            c.f7_in_use = c.f7_in_use.max(miss7);
        }
        if k + 1 >= calm_from {
            let cr = next.camera.unwrap();
            let miss = (v.eye - eye(next)).length();
            c.eye = c.eye.max(miss);
            c.eyes.push(miss);
            c.angle = c
                .angle
                .max(turn(v.angles.facing, cr.rotation[1]))
                .max((v.angles.tilt - cr.rotation[0]).abs());
        }
    }
    c
}

fn crossings() -> Vec<Rec> {
    AG40.iter()
        .map(|(run, replay)| {
            let dir = replay_dirs(run)
                .into_iter()
                .find(|(name, _)| name == replay)
                .unwrap_or_else(|| panic!("{run}/{replay}"))
                .1;
            rec(format!("{run}/{replay}"), &dir)
        })
        .collect()
}

/// AG.40's 12 crossings through `Transition 7-1` on the VM's camera, from
/// hop C: the target fed (AG.17's law-alone rows: far clip within 6.1e-5 ft,
/// eye within 1.44e-4 m, angles 9.2e-5 deg, camera 7's follow point 4.3e-6
/// m) and the scripts' own target (AG.17's hypothesis: eye 0.093-0.445 m,
/// target 0.42-0.59 m).
#[test]
#[ignore = "reads the Giants dump and the recordings"]
fn ag40s_crossings_through_the_plane() {
    let load = load();
    let corridor = walks()
        .into_iter()
        .find(|r| r.name.contains("corridor-W-00"))
        .unwrap();
    let mut worst = [0.0f32; 5];
    let mut own = [0.0f32; 3];
    for r in crossings() {
        let mut run = at_hop_c(&corridor, &r);
        let c = cross(&mut run, &r, true);
        println!(
            "{} (fed): shaken to record {}; far clip within {:.2e} ft, eye within {:.2e} m ({} records), angles {:.2e} deg, camera 7's follow point within {:.2e} m (while the view is not wholly camera 1's {:.2e} m)",
            r.name,
            c.shaken_to,
            c.far,
            c.eye,
            c.eyes.len(),
            c.angle,
            c.f7,
            c.f7_in_use
        );
        for (w, v) in worst
            .iter_mut()
            .zip([c.far, c.eye, c.angle, c.f7, c.f7_in_use])
        {
            *w = w.max(v);
        }
        let mut run = at_hop_c(&corridor, &r);
        let mut c = cross(&mut run, &r, false);
        let (mut t, mut e) = (c.target.clone(), c.eyes.clone());
        let row = [quantile(&mut e, 1.0), quantile(&mut t, 1.0), c.f7];
        println!(
            "{} (own target): eye within {:.4} m (median {:.4}), target within {:.4} m (median {:.4}), far clip within {:.2e} ft, camera 7's follow point {:.4} m",
            r.name,
            row[0],
            quantile(&mut e, 0.5),
            row[1],
            quantile(&mut t, 0.5),
            c.far,
            row[2]
        );
        c.target.clear();
        for (w, v) in own.iter_mut().zip(row) {
            *w = w.max(v);
        }
    }
    println!(
        "[{load}] AG.40's 12 crossings, target fed: far clip {:.2e} ft, eye {:.2e} m, angles {:.2e} deg, camera 7's follow point {:.2e} m ({:.2e} m while in use); the scripts' own target: eye {:.4} m, target {:.4} m, camera 7's follow point {:.4} m",
        worst[0], worst[1], worst[2], worst[3], worst[4], own[0], own[1], own[2]
    );
    // AG.17's: far clip 6.1e-5 ft, eye 1.44e-4 m, angles 9.2e-5 deg, camera
    // 7's follow point 4.3e-6 m; the hypothesis' own-target eye 0.093-0.445 m
    // and target 0.42-0.59 m.
    assert!(
        worst[0] <= 6.2e-5 && worst[1] < 1.44e-4 && worst[2] < 9.2e-5,
        "{worst:?}"
    );
    assert!(worst[3] < 4.3e-6 && worst[4] < 4.3e-6, "{worst:?}");
    assert!(own[0] < 0.093 && own[1] < 0.42, "{own:?}");
}

// ---- (3) the rock slide's draws off the oracle's generator (AG.176) ----

/// A wave starts this many records after the record its rock's `Start
/// Fall` first shows at: the shake's first key moves the eye from the next
/// step on, so `wave_starts` (still at k, moving at k + 1) reads it two on
/// (AG.176's walks: all six of their waves before the switch).
const WAVE_AFTER_FALL: usize = 2;

/// AG.176's corridor walks: AG.13's script, state and figure under set W
/// again, with the generator's `_mti` and first word on every record (AH.5)
/// and the rock slide's placements and the goats on O5's list too
/// (`places.json`: each one's wake state, behaviour, clock and named
/// numbers), so a rock's `Timer` (its clock plus its `random(1)`) is read the
/// frame it's drawn.
const AG176: &str = "ag176-rocks-1792925213";
/// The rock slide's rocks: the two the activator opens and the one the
/// jumping goats open (AG.177).
const ROCKS: [&str; 3] = ["Sliding_Rock", "Sliding_Rock(1)", "Sliding_Rock(5)"];

/// The bytes of watch field `name` in each record of a replay's
/// `watch.json`, none where its range wasn't readable.
fn watched(dir: &Path, name: &str) -> Vec<Option<Vec<u8>>> {
    let text = std::fs::read_to_string(dir.join("watch.json")).unwrap();
    let watch: serde_json::Value = serde_json::from_str(&text).unwrap();
    let list = &watch["watch"]["list"];
    let ranges: Vec<(u64, u64)> = list["ranges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["addr"].as_u64().unwrap(), r["len"].as_u64().unwrap()))
        .collect();
    let field = list["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == name)
        .unwrap_or_else(|| panic!("no {name} on {}'s list", dir.display()));
    let (addr, len) = (
        field["addr"].as_u64().unwrap(),
        field["len"].as_u64().unwrap(),
    );
    let i = ranges
        .iter()
        .position(|&(a, l)| a <= addr && addr + len <= a + l)
        .unwrap();
    let off: u64 = ranges[..i].iter().map(|r| r.1).sum::<u64>() + addr - ranges[i].0;
    watch["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let missing = r["missing"].as_u64().unwrap_or(0);
            (missing & (1 << i) == 0).then(|| {
                let hex = r["payload"].as_str().unwrap();
                (0..len)
                    .map(|b| {
                        let at = 2 * (off + b) as usize;
                        u8::from_str_radix(&hex[at..at + 2], 16).unwrap()
                    })
                    .collect()
            })
        })
        .collect()
}

/// The generator at F0 (the replay's `peek-00000.json`) and the numbers it
/// had drawn since F0 at each record (AH.6's count off the `mt` field).
fn draws_at(dir: &Path) -> (guac_oracle::rng::Mt19937, Vec<u64>) {
    use guac_oracle::fight::draws::{MtWords, draws_since};
    let text = std::fs::read_to_string(dir.join("peek-00000.json")).unwrap();
    let peek: serde_json::Value = serde_json::from_str(&text).unwrap();
    let words: Vec<u32> = peek["mt"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_u64().unwrap() as u32)
        .collect();
    let f0 = guac_oracle::rng::Mt19937::from_parts(peek["mti"].as_u64().unwrap() as u32, &words)
        .unwrap();
    let be = |b: &[u8]| u32::from_be_bytes(b.try_into().unwrap());
    let mt: Vec<(u32, MtWords)> = watched(dir, "mt")
        .into_iter()
        .enumerate()
        .map(|(k, b)| {
            let b = b.expect("every record holds the generator's words");
            (
                k as u32,
                MtWords {
                    mti: be(&b[..4]),
                    word0: be(&b[4..8]),
                },
            )
        })
        .collect();
    let counts = draws_since(&f0, &mt, 64).unwrap();
    (f0, counts.into_iter().map(|(_, n)| n).collect())
}

/// The state `n` draws past `f0`, as the VM's generator takes it.
fn generator_at(f0: &guac_oracle::rng::Mt19937, n: u64) -> guac_script::Generator {
    let mut g = f0.clone();
    g.advance(n);
    guac_script::Generator::from_state(g.mti(), g.words()).unwrap()
}

/// One place in one record of `places.json`.
#[derive(Debug, Clone)]
struct PlaceRow {
    behaviour: Option<String>,
    clock: f32,
    timer: Option<Value>,
}

/// Each place's rows, record by record.
fn place_rows(dir: &Path) -> BTreeMap<String, Vec<PlaceRow>> {
    let text = std::fs::read_to_string(dir.join("places.json")).unwrap();
    let p: serde_json::Value = serde_json::from_str(&text).unwrap();
    let names: BTreeMap<String, String> = p["behaviours"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
        .collect();
    let mut out: BTreeMap<String, Vec<PlaceRow>> = BTreeMap::new();
    for rec in p["records"].as_array().unwrap() {
        for place in rec[1].as_array().unwrap() {
            let number = |v: &serde_json::Value| match (v.get("Float"), v.get("Int")) {
                (Some(f), _) => Some(Value::Float(f.as_f64().unwrap() as f32)),
                (_, Some(i)) => Some(Value::Int(i.as_i64().unwrap() as i32)),
                _ => None,
            };
            out.entry(place["name"].as_str().unwrap().to_owned())
                .or_default()
                .push(PlaceRow {
                    behaviour: names
                        .get(&place["behaviour"].as_u64().unwrap().to_string())
                        .cloned(),
                    clock: place["active_seconds"].as_f64().unwrap() as f32,
                    timer: place["variables"].get("Timer").and_then(number),
                });
        }
    }
    out
}

/// A rock's wait as it was drawn: the frame that drew it (k: from record k
/// to k + 1), how many numbers that frame drew before it, the roll, and the
/// record its `Start Fall` first shows at.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Drawn {
    frame: usize,
    before: u64,
    roll: f32,
    falls: usize,
}

/// The roll among `words` (in draw order) whose `random(1)` added to `clock`
/// in single precision is `timer`, by its place: `Falling_Rocks.ai`'s
/// `Timer = system.script timer + random(1)`. None when none is, or more
/// than one.
fn roll_among(words: &[u32], clocks: &[f32], timer: f32) -> Option<(u64, f32)> {
    let mut hits = Vec::new();
    for (j, &w) in words.iter().enumerate() {
        let Some(Value::Float(roll)) = guac_script::random_literal(Value::Float(1.0), w) else {
            continue;
        };
        if clocks.iter().any(|&c| c + roll == timer) {
            hits.push((j as u64, roll));
        }
    }
    (hits.len() == 1).then(|| hits[0])
}

/// Each rock's draw in the original, off its rows and the stream: the frame
/// its Timer turned from the integer it starts as to a float in, the word in
/// that frame's draws whose roll makes it.
fn oracle_draws(dir: &Path) -> (BTreeMap<String, Drawn>, guac_oracle::rng::Mt19937, Vec<u64>) {
    let (f0, draws) = draws_at(dir);
    let rows = place_rows(dir);
    let mut out = BTreeMap::new();
    for rock in ROCKS {
        let r = &rows[rock];
        let Some(k) = (0..r.len() - 1).find(|&k| {
            matches!(r[k].timer, Some(Value::Int(_)))
                && matches!(r[k + 1].timer, Some(Value::Float(_)))
                && r[k + 1].behaviour.as_deref() == Some("Delay")
        }) else {
            continue;
        };
        let Some(Value::Float(timer)) = r[k + 1].timer else {
            unreachable!()
        };
        let mut g = f0.clone();
        g.advance(draws[k]);
        let words: Vec<u32> = (draws[k]..draws[k + 1]).map(|_| g.next_u32()).collect();
        let (before, roll) = roll_among(&words, &[r[k].clock, r[k + 1].clock], timer)
            .unwrap_or_else(|| panic!("{}: no one draw makes {rock}'s Timer", dir.display()));
        let falls = (k..r.len())
            .find(|&j| r[j].behaviour.as_deref() == Some("Start Fall"))
            .expect("the rock falls");
        out.insert(
            rock.to_owned(),
            Drawn {
                frame: k,
                before,
                roll,
                falls,
            },
        );
    }
    (out, f0, draws)
}

/// The VM's rocks along a recording (the target fed), the generator set to
/// each of `seeds`' states before its step: each rock's draw as [`Drawn`] (its
/// `before` the VM's own draws before it in that step) and the steps' draws
/// counted; with the run's gaps.
fn vm_draws(
    r: &Rec,
    seeds: &[(usize, guac_script::Generator)],
) -> (BTreeMap<String, Drawn>, Vec<u64>, Gaps) {
    let (found, counts, g, _) = vm_draws_shaking(r, seeds);
    (found, counts, g)
}

/// [`vm_draws`] with `camera control data`'s `shake x` after each step (ft,
/// along the view's across: the keyframer's own output).
fn vm_draws_shaking(
    r: &Rec,
    seeds: &[(usize, guac_script::Generator)],
) -> (BTreeMap<String, Drawn>, Vec<u64>, Gaps, Vec<f32>) {
    let mut run = fresh();
    let ids: Vec<(String, guac_script::PlacementId)> = ROCKS
        .iter()
        .filter_map(|&n| {
            let p = run.files.placed.iter().find(|p| p.name == n)?;
            let h = run.handles.get(&p.obj)?;
            Some((n.to_owned(), run.vm.placement_of(*h)?))
        })
        .collect();
    let mut found: BTreeMap<String, Drawn> = BTreeMap::new();
    let mut counts = Vec::new();
    let mut shake_x = vec![0.0f32];
    // The generator and each rock's behaviour and clock before the step.
    type Before = (guac_script::Generator, Vec<(Option<String>, f32)>);
    let mut before: Option<Before> = None;
    let g = drive_with(&mut run, r, true, false, &mut |phase, k, run| match phase {
        Phase::Before => {
            if let Some((_, s)) = seeds.iter().find(|(at, _)| *at == k) {
                run.generator = s.clone();
            }
            let rows = ids
                .iter()
                .map(|(_, id)| {
                    (
                        run.vm.behaviour(*id).map(str::to_owned),
                        run.vm.active_seconds(*id).unwrap_or(f32::NAN),
                    )
                })
                .collect();
            before = Some((run.generator.clone(), rows));
        }
        Phase::After => {
            let (mut g0, rows) = before.take().unwrap();
            let mut words = Vec::new();
            while g0 != run.generator {
                assert!(words.len() < 100_000, "step {k}: the generator ran away");
                words.push(g0.next_u32());
            }
            counts.push(words.len() as u64);
            let cc = global(run, "camera control data");
            shake_x.push(
                field(run, cc, "shake x")
                    .and_then(|v| v.as_f32())
                    .unwrap_or(f32::NAN),
            );
            for ((name, id), (was, clock)) in ids.iter().zip(rows) {
                let now = run.vm.behaviour(*id).map(str::to_owned);
                // The VM names a behaviour lowercased.
                let is = |b: &Option<String>, name: &str| {
                    b.as_deref().is_some_and(|b| b.eq_ignore_ascii_case(name))
                };
                if is(&was, "Waiting")
                    && is(&now, "Delay")
                    && let Some(Value::Float(timer)) = run.vm.local(*id, "Timer")
                {
                    let after = run.vm.active_seconds(*id).unwrap_or(f32::NAN);
                    let (j, roll) = roll_among(&words, &[clock, after], timer)
                        .unwrap_or_else(|| panic!("step {k}: no one draw makes {name}'s Timer"));
                    found.insert(
                        name.clone(),
                        Drawn {
                            frame: k,
                            before: j,
                            roll,
                            falls: usize::MAX,
                        },
                    );
                }
                if is(&now, "Start Fall")
                    && let Some(d) = found.get_mut(name)
                    && d.falls == usize::MAX
                {
                    d.falls = k + 1;
                }
            }
        }
    });
    (found, counts, g, shake_x)
}

/// The shake along its axis (ft) record by record: the eye less camera 0's
/// offset from the follow point.
fn shake_along(eyes: &[Vec3], magics: &[Vec3]) -> Vec<f32> {
    let def = CameraDef::LEVEL_213_START;
    let axis = Vec3::new(-0.818, 0.411, 0.403).normalize();
    eyes.iter()
        .zip(magics)
        .map(|(&e, &m)| (e - def.view(m).eye).dot(axis) / 0.3048)
        .collect()
}

/// AG.176: the rock slide's waves off the oracle's own draws. On AG.176's
/// two corridor walks the original's rocks are found drawing their waits
/// (each Timer is its clock plus one word's `random(1)` among its frame's
/// draws). The VM's generator set to the original's state at the start of
/// the frame the first two drew in (`Generator::from_state`) draws what its
/// own scripts draw ahead of the rocks there first, which isn't what the
/// original drew (the coins' sparkles: AG.215), so it's set that many
/// numbers earlier still: then its rocks draw the original's two words, in
/// the original's order, and their waves start where the recording's do.
/// The third rock, set off the same way at the goat's jump (AG.177), starts
/// its wave within its draw's second of the recording's: the goats' walk is
/// AH's route line's.
#[test]
#[ignore = "reads the Giants dump and AG.176's recordings"]
fn the_rock_slides_waves_off_the_oracles_draws() {
    let load = load();
    let pair = ["Sliding_Rock", "Sliding_Rock(1)"];
    let third = "Sliding_Rock(5)";
    let mut worst_start = 0usize;
    let mut worst_third = 0usize;
    for (name, dir) in replay_dirs(AG176) {
        let r = rec(name.clone(), &dir);
        let (oracle, f0, draws) = oracle_draws(&dir);
        let first = pair.map(|n| oracle[n]);
        assert_eq!(
            first[0].frame, first[1].frame,
            "{name}: one frame draws both"
        );
        let frame = first[0].frame;
        println!(
            "{name}: the original's rocks draw in the frame from record {frame}, which drew {} numbers: {}",
            draws[frame + 1] - draws[frame],
            ROCKS
                .iter()
                .filter_map(|n| oracle.get(*n).map(|d| (n, d)))
                .map(|(n, d)| format!(
                    "{n} after {} of that frame's draws (frame {}, roll {}, falls at record {})",
                    d.before, d.frame, d.roll, d.falls
                ))
                .collect::<Vec<_>>()
                .join("; ")
        );
        let rec_starts: Vec<usize> = ROCKS.map(|n| oracle[n].falls + WAVE_AFTER_FALL).to_vec();
        let describe = |vm: &BTreeMap<String, Drawn>| {
            ROCKS
                .iter()
                .map(|n| match vm.get(*n) {
                    Some(d) => format!(
                        "{n} in step {} after {} of its draws there, roll {} ({}), falls at record {} (recording {})",
                        d.frame,
                        d.before,
                        d.roll,
                        if d.roll == oracle[*n].roll { "the original's" } else { "not the original's" },
                        d.falls,
                        oracle[*n].falls
                    ),
                    None => format!("{n}: no draw"),
                })
                .collect::<Vec<_>>()
                .join("; ")
        };
        // (1) At the frame's start.
        let (vm, counts, _) = vm_draws(&r, &[(frame, generator_at(&f0, draws[frame]))]);
        println!(
            "  the VM seeded at the frame's start, the original's state {} draws past F0: {}; numbers drawn per step, VM / original: {}",
            draws[frame],
            describe(&vm),
            (frame.saturating_sub(3)..(frame + 3).min(counts.len()))
                .map(|k| format!("{k}: {} / {}", counts[k], draws[k + 1] - draws[k]))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let got = pair.map(|n| vm[n]);
        // The rocks draw in the step the original's frame drew them, in the
        // original's order, one right after the other.
        assert!(got.iter().all(|d| d.frame == frame), "{name}: {got:?}");
        assert_eq!(
            got[1].before - got[0].before,
            first[1].before - first[0].before
        );
        let ahead = got[0].before;
        // (2) On the rocks' words: what the VM draws ahead of them less.
        let seed = draws[frame] + first[0].before - ahead;
        let mut seeds = vec![(frame, generator_at(&f0, seed))];
        let (vm, _, _) = vm_draws(&r, &seeds);
        let got = pair.map(|n| vm[n]);
        assert_eq!(got[0].before, ahead);
        for (g, o) in got.iter().zip(&first) {
            assert_eq!((g.roll, g.falls), (o.roll, o.falls), "{name}");
        }
        // (3) The third rock on its own word too, where the VM's goat
        // opens it.
        let (o5, v5) = (oracle[third], vm[third]);
        seeds.push((
            v5.frame,
            generator_at(&f0, draws[o5.frame] + o5.before - v5.before),
        ));
        let (vm, _, g) = vm_draws(&r, &seeds);
        let mut eyes = vec![eye(&r.frames[0])];
        eyes.extend(g.eyes.iter().copied());
        let mut magics = vec![r.magic[0]];
        magics.extend(g.magics.iter().copied());
        let switch_at = r.frames.iter().position(|f| far(f) > 800.0).unwrap();
        let vm_starts = wave_starts(&shake_along(&eyes, &magics), switch_at + 1);
        println!(
            "  the VM on the rocks' words, the original's state {seed} draws past F0 at step {frame} and {} at step {}: {}; waves start at records {vm_starts:?} (recording {rec_starts:?})",
            draws[o5.frame] + o5.before - v5.before,
            v5.frame,
            describe(&vm)
        );
        assert_eq!(vm[third].roll, o5.roll, "{name}: the third rock's roll");
        let vm_falls = ROCKS.map(|n| vm[n].falls + WAVE_AFTER_FALL);
        // The recording's own waves start two records after its rocks fall.
        let rec_along = shake_along(&r.frames.iter().map(eye).collect::<Vec<_>>(), &r.magic);
        let seen = wave_starts(&rec_along, switch_at + 1);
        let before_switch: Vec<usize> = {
            let mut v: Vec<usize> = rec_starts
                .iter()
                .copied()
                .filter(|&k| k < switch_at)
                .collect();
            v.sort_unstable();
            v
        };
        assert_eq!(
            seen, before_switch,
            "{name}: the recording's waves against its rocks' falls"
        );
        let mut sorted_rec = rec_starts.clone();
        sorted_rec.sort_unstable();
        let mut sorted_vm = vm_falls.to_vec();
        sorted_vm.sort_unstable();
        for i in 0..2 {
            let d = vm_starts[i].abs_diff(sorted_rec[i]);
            worst_start = worst_start.max(d);
            assert!(
                d <= 1,
                "{name}: wave {i}: VM {vm_starts:?}, recording {sorted_rec:?}"
            );
            assert_eq!(
                sorted_vm[i], vm_starts[i],
                "{name}: a wave two records after its fall"
            );
        }
        // The third: its fall two records before its wave, within its
        // draw's second of the recording's.
        let d = (vm[third].falls + WAVE_AFTER_FALL).abs_diff(oracle[third].falls + WAVE_AFTER_FALL);
        worst_third = worst_third.max(d);
        assert!(d <= 60, "{name}: the third wave {d} records off");
    }
    println!(
        "[{load}] the first two waves' starts off the original's draws within {worst_start} record(s) of the recordings', the third's within {worst_third}"
    );
}

/// Where a wave started at record `start` has run its five keys, on the
/// steps `dt` (`dt[k]` the step from record k to k + 1): the keyframer's
/// law ([`keyframed`]), each key 0.2 s of game time, the next from the tick
/// after.
fn wave_end(dt: &[f32], start: usize) -> usize {
    let (mut keys, mut elapsed) = (0, 0.0f32);
    let mut j = start + 1;
    while keys < 5 && j <= dt.len() {
        elapsed += dt[j - 1] * 100.0 / 100.0;
        if elapsed + 1e-6 >= 0.2 {
            keys += 1;
            elapsed = 0.0;
        }
        j += 1;
    }
    j
}

/// AG.13's two corridor walks and AG.176's two, each with its replay dir.
fn corridor_walks() -> Vec<(Rec, PathBuf)> {
    replay_dirs(AG13)
        .into_iter()
        .filter(|(n, _)| n.contains("corridor"))
        .chain(replay_dirs(AG176))
        .map(|(n, d)| (rec(n, &d), d))
        .collect()
}

/// AG.177: the rock slide's three waves on the VM, the goats on its
/// listing. On AG.13's and AG.176's corridor walks (the target fed, the
/// VM's own draws) all three rocks fall and each shakes the camera; every
/// wave the keyframer starts follows its law on its own steps from its
/// start to the next: the recording's on its eye along the shake's axis
/// (its rocks' falls two records on where `places.json` holds them, AG.176's;
/// where its eye moves off camera 0's offset otherwise, AG.13's, a third
/// starting with the switch read there too), the VM's on `shake x` itself
/// (a rock's call inside a wave that has reached the new wave's peak leaves
/// that axis running, `Game - Shake Cam`'s rule, where `shake y` may start
/// again: the eye's direction turns, so its axis reads neither); and on
/// every record outside every wave, either side's, the VM's eye is on the
/// recorded one to 5e-5 m.
#[test]
#[ignore = "reads the Giants dump and the recordings"]
fn the_rock_slides_three_waves_on_the_corridor_walks() {
    let load = load();
    let walks = corridor_walks();
    let mut runs = Vec::new();
    for (r, dir) in &walks {
        let (vm, _, g, shake_x) = vm_draws_shaking(r, &[]);
        let switch_at = r.frames.iter().position(|f| far(f) > 800.0).unwrap();
        let mut vm_falls: Vec<usize> = ROCKS
            .iter()
            .filter_map(|n| vm.get(*n))
            .map(|d| d.falls)
            .collect();
        vm_falls.sort_unstable();
        assert_eq!(vm_falls.len(), 3, "{}: the VM's rocks {vm:?}", r.name);
        let rec_starts: Vec<usize> = if dir.join("places.json").is_file() {
            let rows = place_rows(dir);
            let mut v: Vec<usize> = ROCKS
                .iter()
                .filter_map(|n| {
                    rows[*n]
                        .iter()
                        .position(|row| row.behaviour.as_deref() == Some("Start Fall"))
                })
                .map(|k| k + WAVE_AFTER_FALL)
                .collect();
            v.sort_unstable();
            v
        } else {
            let rec_along = shake_along(&r.frames.iter().map(eye).collect::<Vec<_>>(), &r.magic);
            wave_starts(&rec_along, switch_at + 1)
        };
        runs.push((vm_falls, rec_starts, shake_x, g, switch_at));
    }
    // The keys: the recording's first whole wave on its eye (a second or
    // more to the next), the VM's first whole wave on `shake x`.
    let whole = |starts: &[usize], series: &[f32], until: usize| {
        starts
            .iter()
            .enumerate()
            .filter(|&(i, &k)| starts.get(i + 1).copied().unwrap_or(until) >= k + 60)
            .find_map(|(_, &k)| wave_keys(&series[..until], k))
    };
    let mut eye_keys = None;
    let mut x_keys = None;
    let x_starts = |x: &[f32]| -> Vec<usize> {
        (0..x.len() - 1)
            .filter(|&k| x[k].abs() < 1e-4 || (x[k + 1] - x[k]).abs() > 0.5)
            .filter(|&k| {
                x[k + 1].abs() > 1e-3 && (x[k].abs() < 1e-4 || x[k + 1].abs() < x[k].abs())
            })
            .filter(|&k| x[k].abs() < 1e-4)
            .collect()
    };
    for ((r, _), (_, rec_starts, shake_x, _, switch_at)) in walks.iter().zip(&runs) {
        let rec_along = shake_along(&r.frames.iter().map(eye).collect::<Vec<_>>(), &r.magic);
        if eye_keys.is_none() {
            eye_keys = whole(rec_starts, &rec_along, *switch_at);
        }
        if x_keys.is_none() {
            x_keys = whole(&x_starts(shake_x), shake_x, *switch_at);
        }
    }
    let (eye_keys, x_keys) = (
        eye_keys.expect("a whole recorded wave"),
        x_keys.expect("a whole VM wave"),
    );
    let mut worst_law = 0.0f32;
    let (mut worst_eye, mut outside, mut inside) = (0.0f32, 0usize, 0usize);
    for ((r, _), (vm_falls, rec_starts, shake_x, g, switch_at)) in walks.iter().zip(&runs) {
        let dt: Vec<f32> = r.frames[..g.steps].iter().map(|f| f.clock.step()).collect();
        let rec_along = shake_along(&r.frames.iter().map(eye).collect::<Vec<_>>(), &r.magic);
        let vm_starts = x_starts(shake_x);
        let mut laws = Vec::new();
        for (what, starts, series, keys, until) in [
            ("recorded", rec_starts, &rec_along, &eye_keys, *switch_at),
            ("VM", &vm_starts, shake_x, &x_keys, shake_x.len()),
        ] {
            for (i, &k) in starts.iter().enumerate().filter(|(_, k)| **k < until) {
                // The next wave's call cuts this one to nothing the step
                // after its rock's fall shows, a record before it starts.
                let end = starts
                    .get(i + 1)
                    .map_or(until, |&n| n + 1 - WAVE_AFTER_FALL)
                    .min(until);
                let law = keyframed(&dt, k, keys, end - k);
                let miss = (k..end)
                    .map(|j| (law[j - k] - series[j]).abs())
                    .fold(0.0f32, f32::max);
                worst_law = worst_law.max(miss);
                laws.push(format!("{what} {k}..{end}: {miss:.1e}"));
            }
        }
        // Each VM rock's fall starts an `x` wave two records on, or its
        // call (the step after the fall shows) comes inside one at the new
        // wave's peak and leaves it running, or the next rock falls a record
        // or two later and its call restarts the axis before this one's wave
        // has first moved (`Game - Shake Cam` restarts an axis below 2.5
        // times the magnitude), so the wave is the later fall's. The first
        // came with AH.195's order, which changed every draw of the VM's own
        // from the first step on: on AG.13's `W-01` the activator's two rocks
        // fell at records 411 and 412, the wave from 414; the second with
        // AR.16's music rolls, which moved the draws again: 412 and 414, the
        // wave from 416 (openspec AR.26).
        for &f in vm_falls {
            let k = f + WAVE_AFTER_FALL;
            assert!(
                vm_starts.contains(&k)
                    || shake_x[f + 1].abs() + 1e-4 >= x_keys[0]
                    || (1..=WAVE_AFTER_FALL)
                        .any(|g| vm_falls.contains(&(f + g)) && vm_starts.contains(&(k + g))),
                "{}: the fall at {f} (falls {vm_falls:?}): x starts {vm_starts:?}",
                r.name
            );
        }
        // The eye, fed the recorded target, outside every wave.
        let windows: Vec<(usize, usize)> = vm_falls
            .iter()
            .map(|&f| f + WAVE_AFTER_FALL)
            .chain(rec_starts.iter().copied())
            .map(|k| (k, wave_end(&dt, k)))
            .collect();
        // A wave the next cuts runs on into the next's window, so the windows
        // join up to the last one's end.
        let inside_any = |k: usize| windows.iter().any(|&(a, b)| (a..b).contains(&k));
        let mut worst = (0.0f32, 0usize);
        for (i, &miss) in g.eye.iter().enumerate() {
            let k = i + 1;
            if inside_any(k) {
                inside += 1;
                continue;
            }
            outside += 1;
            if miss > worst.0 {
                worst = (miss, k);
            }
        }
        worst_eye = worst_eye.max(worst.0);
        println!(
            "{}: the VM's rocks fall at {vm_falls:?}, its x waves start at {vm_starts:?}; the recording's waves at {rec_starts:?} (the switch from record {switch_at}); the keyframer's misses (ft): {}; outside the waves the eye within {:.2e} m (worst at record {}) over {} records",
            r.name,
            laws.join("; "),
            worst.0,
            worst.1,
            g.eye.len()
        );
        assert_eq!(rec_starts.len(), 3, "{}: the recording's waves", r.name);
    }
    println!(
        "[{load}] keys: the eye's {eye_keys:?}, x's {x_keys:?}; every wave to {worst_law:.1e} ft of the law; outside the waves ({outside} records; {inside} inside) the eye within {worst_eye:.2e} m"
    );
    assert!(worst_law < 1e-4, "{worst_law}");
    assert!(worst_eye < 5e-5, "{worst_eye}");
}

// ---- (6) the level's placements in the scheduler's order (AH.195) ----

/// AH.195's one oracle read: `oracle goto --sched` from AF.8's fresh state
/// (AH.59's way), its scheduler's lists at F0.
const AH195: &str = "ah195-sched-1792963062/corridor";

/// Group `g`'s actors' names at F0 of AH.195's read, in its order (1 the
/// scheduler's awake placements, 3 those taken off: AH.59).
fn read_group(g: usize) -> Vec<String> {
    let root = env_or_dotenv("GUAC_CAPTURE_DIR").expect("set GUAC_CAPTURE_DIR");
    let file = PathBuf::from(root)
        .join("BLUS30968")
        .join(AH195)
        .join("sched-f0.json");
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["groups"][g][0]
        .as_array()
        .expect("the group's actors")
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_owned())
        .collect()
}

/// The longest run of `a` that is also in `b`'s order (both hold each name
/// once): what keeps its place; the rest moved.
fn kept_in_order(a: &[String], b: &[String]) -> Vec<String> {
    let (n, m) = (a.len(), b.len());
    let mut t = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i][j] = if a[i] == b[j] {
                t[i + 1][j + 1] + 1
            } else {
                t[i + 1][j].max(t[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        if a[i] == b[j] {
            out.push(a[i].clone());
            (i, j) = (i + 1, j + 1);
        } else if t[i + 1][j] >= t[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// AH.195: the VM's awake placements of level 213 against the original
/// scheduler's at AF.8's fresh state (AH.195's read), placement by
/// placement, the run joined at the spawn (`fresh`); placements of the level
/// only (a name the file's running placements hold once). The read holds
/// 86 of the level's among its 165 awake, the VM 66: 54 in both, 51 of them
/// in the same order. The three that moved got their places in the
/// original before the state, which a run from the level's start doesn't
/// have: `Propellar_Prop`, whose range the intro's script takes to 0 at its
/// STARTUP and puts back at its SHUTDOWN, `Sliding_Rock(5)`, which the
/// goats' STARTUP resets (`Goat_Jumping_Pit.ai` and `Goat_Running.ai`, op 2),
/// sending it round behind them (AH.80's reset, AH.209), and
/// `Norticus_First_Encounter(1)` (260 ft), woken 0.68 s before the state,
/// where the run measures the hero's 255 ft from it from its first step.
/// Only the read's: placements with no script, which the activity rule
/// wakes in the world and the VM doesn't hold, and `Chest(1)`, asleep here
/// for a save this run doesn't make. Only the VM's: placements off
/// the whitelist, inert here, whose own STARTUP took them off there (the
/// read's group 3), the quarry's three chains, listed since AU.33 and waiting
/// to die, and `Eon_1_Move_along_path`, listed since AR.29 and waiting for
/// the hero's touch, which the original's took before the state with him
/// standing at the spawn (AR.37).
#[test]
#[ignore = "reads the Giants dump and AH.195's read"]
fn the_levels_placements_tick_as_the_scheduler_holds_them_at_the_fresh_state() {
    let load = load();
    let run = fresh();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for p in run.files.placed.iter().filter(|p| p.obj.unit == LEVEL) {
        if p.activity_state == 4 {
            *counts.entry(p.name.as_str()).or_default() += 1;
        }
    }
    let level = |n: &str| counts.get(n) == Some(&1);
    let placed = |n: &str| {
        run.files
            .placed
            .iter()
            .find(|p| p.obj.unit == LEVEL && p.name == n)
            .unwrap()
    };
    let awake = read_group(1);
    let read: Vec<String> = awake.iter().filter(|n| level(n)).cloned().collect();
    let vm: Vec<String> = run
        .vm
        .tick_order()
        .into_iter()
        .map(|(_, n)| n)
        .filter(|n| level(n))
        .filter(|n| {
            let id = run.vm.placement_of(run.handles[&placed(n).obj]).unwrap();
            !run.vm.asleep(id) && !run.vm.removed(id)
        })
        .collect();
    let shared: Vec<String> = vm.iter().filter(|n| read.contains(n)).cloned().collect();
    let read_shared: Vec<String> = read.iter().filter(|n| vm.contains(n)).cloned().collect();
    let kept = kept_in_order(&read_shared, &shared);
    let moved: Vec<&str> = read_shared
        .iter()
        .filter(|n| !kept.contains(n))
        .map(String::as_str)
        .collect();
    let only_read: Vec<&String> = read.iter().filter(|n| !vm.contains(n)).collect();
    let only_vm: Vec<&String> = vm.iter().filter(|n| !read.contains(n)).collect();
    let at = |list: &[String], n: &str| list.iter().position(|x| x == n);
    println!(
        "[{load}] the level's awake placements at the fresh state: the read's {} (of its {} awake), the VM's {}; {} in both, {} of them in the same order; moved {moved:?}",
        read.len(),
        awake.len(),
        vm.len(),
        shared.len(),
        kept.len(),
    );
    println!("only the read's ({}): {only_read:?}", only_read.len());
    println!("only the VM's ({}): {only_vm:?}", only_vm.len());
    for n in [
        "Sheep_1",
        "Sheep_3",
        "Sliding_Rock",
        "Sliding_Rock(1)",
        "Sliding_Rock(5)",
        "Propellar_Prop",
        "Norticus_First_Encounter(1)",
    ] {
        println!(
            "{n}: the read's {:?}th, the VM's {:?}th of the shared",
            at(&read_shared, n),
            at(&shared, n)
        );
    }
    println!("the read's shared order: {read_shared:?}");
    println!("the VM's shared order: {shared:?}");
    // The VM's 66 (69 before AT.44): `213_UI_Controller`, inert and awake
    // until AT.44 listed it, now shows the title and takes itself off, as
    // AF.8's fresh state holds it (AG.7: taken off), in neither list; so
    // since AS.133 does `_FoodInit`; and `Chest(1)`, on the listing since
    // AU.39, sleeps until a run's save is in (`treasure::waits_for_the_save`),
    // which this run has none of, so it's the read's alone. 62 since AS.153
    // listed the elemental surfaces' definitions and the legendary
    // treasure's: `DefineAirSurface`, `DefineDeathSurface`,
    // `Define_LifeSurface` and `_Def_Eagle_Paint`, awake and inert before,
    // now take themselves off at their STARTUP, as the read has them gone.
    assert_eq!((awake.len(), read.len(), vm.len()), (165, 86, 62));
    assert_eq!((shared.len(), kept.len()), (54, 51));
    assert_eq!(
        moved,
        [
            "Propellar_Prop",
            "Sliding_Rock(5)",
            "Norticus_First_Encounter(1)"
        ]
    );
    for n in only_read.iter().filter(|n| n.as_str() != "Chest(1)") {
        assert!(placed(n).script.is_none(), "{n} has a script");
    }
    let taken_off = read_group(3);
    for n in &only_vm {
        let h = run.handles[&placed(n).obj];
        assert!(taken_off.contains(n), "{n} isn't taken off in the read");
        if *n == "Eon_1_Move_along_path" {
            // On the TV's listing since AR.29, it waits for the hero's touch,
            // which a hero standing at the spawn doesn't give here and does
            // in the original (AR.37).
            let id = run.vm.placement_of(h).unwrap();
            assert_eq!(run.vm.behaviour(id), Some("wait"), "{n}");
            continue;
        }
        if n.starts_with("Chain ") {
            // The quarry's chains, listed since AU.33: awake here, off there.
            let id = run.vm.placement_of(h).unwrap();
            assert_eq!(run.vm.behaviour(id), Some("wait to die"), "{n}");
            continue;
        }
        assert!(run.vm.inert().contains(&h), "{n} isn't inert");
    }
    // The goats' rock still ticks ahead of them here: AH.209's.
    assert!(at(&read_shared, "Sheep_1") < at(&read_shared, "Sliding_Rock(5)"));
    assert!(at(&shared, "Sliding_Rock(5)") < at(&shared, "Sheep_1"));
}

// ---- (5) level 205's camera switches (openspec AS.301) ----

/// Each camera the scripts have in use and where its definition puts the
/// eye off its own follow point: `look from distance offset` feet at `look
/// from pitch offset`, on the side of the follow point away from the
/// placement its look-from heading is relative to. Each as its id, that
/// placement's name and the eye.
fn cameras_in_use(run: &Run) -> Vec<(f32, String, Vec3)> {
    let g = run
        .vm
        .program()
        .global_named("camera control data")
        .unwrap();
    let cc = run.vm.value(run.vm.global_peek(g).unwrap());
    let num = |v: Value, k: &str| field(run, v, k).and_then(|x| x.as_f32()).unwrap();
    let infos = field(run, cc, "active cam infos").unwrap();
    let mut out = Vec::new();
    for e in run.vm.set(infos).unwrap().to_vec() {
        let e = run.vm.value(e);
        let def = field(run, e, "cam def").unwrap();
        let (_, follow) = actor_at(run, field(run, e, "camera")).unwrap();
        let Some(Value::Entity(from)) = field(run, def, "look from heading relative from") else {
            panic!("camera {} looks from no placement", num(def, "id"));
        };
        let placement = run.world.actor(from).unwrap().position;
        let (dist, pitch) = (
            num(def, "look from distance offset") * 0.3048,
            num(def, "look from pitch offset").to_radians(),
        );
        let away = Vec3::new(follow.x - placement.x, 0.0, follow.z - placement.z).normalize();
        let eye = follow + away * dist * pitch.cos() + Vec3::Y * dist * pitch.sin();
        out.push((num(def, "id"), run.world.name(from), eye));
    }
    out
}

/// The placement the current transition plane is, by name.
fn current_plane(run: &Run) -> Option<String> {
    let g = run
        .vm
        .program()
        .global_named("camera control data")
        .unwrap();
    let cc = run.vm.value(run.vm.global_peek(g).unwrap());
    let plane = field(run, cc, "current transition plane")?;
    match field(run, plane, "trigger actor")? {
        Value::Entity(h) => Some(run.world.name(h)),
        _ => None,
    }
}

/// openspec AS.301: level 205's camera switches, as its definition
/// (`_LevelDef_205.ai`) makes them. Each `CameraSwitch_A-B` placement is the
/// box of a transition plane between cameras A and B, and camera N looks
/// from beyond its follow point as seen from `Look_at_Target_N`. Put at the
/// wagon (where a driven run found him behind a cart) and in two more
/// switches' boxes and let rest, the hero has that switch's plane current,
/// its two cameras in use, each off its own look-at placement, and the
/// view's eye on the line between the eyes their definitions give, 14 m
/// and more from him. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_camera_switches_name_its_cameras() {
    println!("load at start: {}", load());
    let mut stops: Vec<String> = Vec::new();
    let (mut run, _) = run_on_level(
        Mode::Play,
        "level_205_piratecards",
        Setup {
            interface: true,
            props: true,
            sounds: true,
            ..Setup::default()
        },
    );
    let still = |run: &mut Run, skip: bool, stops: &mut Vec<String>| {
        run.bench.pads[0] = guacamole::script_engine::Pad {
            stick: guac_motion::stick::Stick::new(0.0, 0.0),
            actions: [false, false, false, skip],
            connected: true,
        };
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    };
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    // Its intro skipped by △, as a player skips it.
    for k in 0..3000u32 {
        still(&mut run, k > 120 && k % 20 == 10, &mut stops);
        if k > 400 && !guacamole::anchors::scene_holds(&run.vm) && cutscene_name(&run).is_none() {
            break;
        }
    }
    for (at, switch, ids) in [
        (
            Vec3::new(128.9, 14.9, 251.0),
            "CameraSwitch_0-0.5",
            [0.0, 0.5],
        ),
        (
            Vec3::new(104.2, 14.8, 257.6),
            "CameraSwitch_0.5-1",
            [0.5, 1.0],
        ),
        (Vec3::new(95.2, 15.3, 266.3), "CameraSwitch_1-2", [1.0, 2.0]),
    ] {
        run.put(at, 270.0);
        for _ in 0..240 {
            still(&mut run, false, &mut stops);
        }
        let hero = run.hero().pivot;
        let view = *run.world.viewport();
        let cams = cameras_in_use(&run);
        let (a, b) = (cams[0].2, cams[cams.len() - 1].2);
        let ab = b - a;
        let t = ((view.eye - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
        let miss = (a + ab * t).distance(view.eye);
        let back = Vec3::new(view.eye.x - hero.x, 0.0, view.eye.z - hero.z).length();
        println!(
            "{switch}: him {hero}, plane {:?}, cameras {:?}, eye {} ({back:.1} m back, {miss:.1e} m off the line)",
            current_plane(&run),
            cams.iter().map(|c| (c.0, c.1.as_str())).collect::<Vec<_>>(),
            view.eye
        );
        assert_eq!(view.source, guacamole::viewport::Source::Scripts);
        assert_eq!(current_plane(&run).as_deref(), Some(switch));
        let got: Vec<f32> = cams.iter().map(|c| c.0).collect();
        assert_eq!(got, ids, "{switch}");
        for (id, from, _) in &cams {
            assert_eq!(*from, format!("Look_at_Target_{id}"), "camera {id}");
        }
        assert!(miss < 0.01, "{switch}: {miss}");
        assert!(back > 14.0, "{switch}: {back}");
    }
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1137: level 205's ramp east of the dock (the hero walked up
/// from (59.4, 77.5) to (57.3, 70.8) and back, twice) eases its camera every
/// step: no step moves the scripts' eye more than 1 m or turns its look more
/// than 5 degrees, and no plane whose switch is asleep is ever current. With
/// an asleep switch's box answered as awake, `CameraSwitch_5.2-5.1` (no
/// activation range) took the camera 22.7 m and 66 degrees in one step at
/// the crest. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_ramp_camera_eases_past_an_asleep_switch() {
    println!("load at start: {}", load());
    let mut stops: Vec<String> = Vec::new();
    let (mut run, _) = run_on_level(
        Mode::Play,
        "level_205_piratecards",
        Setup {
            interface: true,
            props: true,
            sounds: true,
            ..Setup::default()
        },
    );
    let step = |run: &mut Run, push: f32, skip: bool, stops: &mut Vec<String>| {
        run.bench.pads[0] = guacamole::script_engine::Pad {
            stick: guac_motion::stick::Stick::new(0.0, push),
            actions: [false, false, false, skip],
            connected: true,
        };
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    };
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    // Its intro skipped by △, as a player skips it.
    for k in 0..3000u32 {
        step(&mut run, 0.0, k > 120 && k % 20 == 10, &mut stops);
        if k > 400 && !guacamole::anchors::scene_holds(&run.vm) && cutscene_name(&run).is_none() {
            break;
        }
    }
    let (foot, top) = ((59.4f32, 77.5f32), (57.3f32, 70.8f32));
    run.put(Vec3::new(foot.0, 24.6, foot.1), 180.0);
    for _ in 0..240 {
        step(&mut run, 0.0, false, &mut stops);
    }
    let asleep = |run: &Run, name: &str| {
        let (h, _) = run.placed(name);
        !run.world.actor(h).unwrap().active
    };
    assert!(asleep(&run, "CameraSwitch_5.2-5.1"), "the switch woke");
    let (mut most_jump, mut most_turn, mut walked) = (0.0f32, 0.0f32, 0u32);
    let mut prev: Option<(Vec3, Vec3)> = None;
    let mut planes = std::collections::BTreeSet::new();
    for (tx, tz) in [top, foot, top, foot] {
        for _ in 0..900u32 {
            let h = run.hero().pivot;
            if (tx - h.x).hypot(tz - h.z) < 0.8 {
                break;
            }
            run.bench.view = (tx - h.x).atan2(tz - h.z).to_degrees();
            step(&mut run, 1.0, false, &mut stops);
            walked += 1;
            let vp = *run.world.viewport();
            let (eye, fwd) = (vp.eye, vp.forward());
            if let Some((e, f)) = prev {
                most_jump = most_jump.max(e.distance(eye));
                most_turn = most_turn.max(f.dot(fwd).clamp(-1.0, 1.0).acos().to_degrees());
            }
            prev = Some((eye, fwd));
            if let Some(p) = current_plane(&run) {
                assert!(
                    !asleep(&run, &p),
                    "{p} is asleep and current at step {}",
                    run.steps
                );
                planes.insert(p);
            }
        }
        let h = run.hero().pivot;
        assert!(
            (tx - h.x).hypot(tz - h.z) < 0.8,
            "short of ({tx}, {tz}) at {h}"
        );
    }
    println!(
        "{walked} steps up and down the ramp: the eye moved at most {most_jump:.3} m and turned {most_turn:.2} deg a step; planes {planes:?}"
    );
    assert!(most_jump < 1.0, "the eye jumped {most_jump} m");
    assert!(most_turn < 5.0, "the look turned {most_turn} deg");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.1136: level 205's camera by Setup_003's fight, as play hands
/// it on. Set down in `CameraSwitch_6-6.1`'s box and walked west out of it
/// (camera 6.1 left in use, the camera `CameraSwitch_6.1-6.8` blends from
/// on its north face), then to the spot chotchki stood at, through
/// (-16.4, 126.5) four times and 1 m either side of that face eight times:
/// no step moves the scripts' eye more than 1 m or turns its look more than
/// 5 degrees, the cameras in use are only 6.1 and 6.8 there, and no asleep
/// switch is ever current. With an asleep switch's box answered as awake,
/// `CameraSwitch_6.3-6.4` (no activation range) takes the camera on the way
/// in. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_205s_camera_by_the_yard_fight_hands_on_across_its_switch() {
    println!("load at start: {}", load());
    let mut stops: Vec<String> = Vec::new();
    let (mut run, _) = run_on_level(
        Mode::Play,
        "level_205_piratecards",
        Setup {
            interface: true,
            props: true,
            sounds: true,
            ..Setup::default()
        },
    );
    let step = |run: &mut Run, push: f32, skip: bool, stops: &mut Vec<String>| {
        run.bench.pads[0] = guacamole::script_engine::Pad {
            stick: guac_motion::stick::Stick::new(0.0, push),
            actions: [false, false, false, skip],
            connected: true,
        };
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    };
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    for k in 0..3000u32 {
        step(&mut run, 0.0, k > 120 && k % 20 == 10, &mut stops);
        if k > 400 && !guacamole::anchors::scene_holds(&run.vm) && cutscene_name(&run).is_none() {
            break;
        }
    }
    run.put(Vec3::new(0.0, 21.6, 131.0), 270.0);
    for _ in 0..120 {
        step(&mut run, 0.0, false, &mut stops);
    }
    let asleep = |run: &Run, name: &str| {
        let (h, _) = run.placed(name);
        !run.world.actor(h).unwrap().active
    };
    assert_eq!(current_plane(&run).as_deref(), Some("CameraSwitch_6-6.1"));
    assert!(asleep(&run, "CameraSwitch_6.3-6.4"), "the switch woke");
    // The switch's north face along its length axis (heading 25), where his
    // solid first touches it: 6.8 m out from its middle.
    let (mid, _) = run.placed("CameraSwitch_6.1-6.8");
    let mid = run.world.actor(mid).unwrap().position;
    let n = Vec3::new(25f32.to_radians().sin(), 0.0, 25f32.to_radians().cos());
    let through = Vec3::new(-16.4, 0.0, 126.5);
    let face = through + n * (6.8 - (through - mid).with_y(0.0).dot(n));
    let (inside, outside) = (face - n, face + n);
    let mut legs: Vec<(f32, f32, &str)> = vec![(-12.8, 132.1, "to the spot")];
    for _ in 0..2 {
        legs.push((-19.0, 123.6, "through"));
        legs.push((-13.0, 130.0, "through"));
    }
    for _ in 0..4 {
        legs.push((inside.x, inside.z, "1 m in"));
        legs.push((outside.x, outside.z, "1 m out"));
    }
    let (mut most_jump, mut most_turn, mut walked) = (0.0f32, 0.0f32, 0u32);
    let (mut toggles, mut sets) = (0u32, 0u32);
    let mut prev: Option<(Vec3, Vec3)> = None;
    let mut last: Option<(Option<String>, Vec<u32>)> = None;
    for (tx, tz, what) in legs {
        let close = if what.starts_with("1 m") { 0.2 } else { 0.6 };
        for _ in 0..900u32 {
            let h = run.hero().pivot;
            if (tx - h.x).hypot(tz - h.z) < close {
                break;
            }
            run.bench.view = (tx - h.x).atan2(tz - h.z).to_degrees();
            step(&mut run, 1.0, false, &mut stops);
            walked += 1;
            let vp = *run.world.viewport();
            let (eye, fwd) = (vp.eye, vp.forward());
            if let Some((e, f)) = prev {
                let (jump, turn) = (
                    e.distance(eye),
                    f.dot(fwd).clamp(-1.0, 1.0).acos().to_degrees(),
                );
                assert!(
                    jump < 1.0 && turn < 5.0,
                    "step {} ({what}), him {}: the eye jumped {jump} m and turned {turn} deg, plane {:?}, cameras {:?}",
                    run.steps,
                    run.hero().pivot,
                    current_plane(&run),
                    cameras_in_use(&run).iter().map(|c| c.0).collect::<Vec<_>>()
                );
                most_jump = most_jump.max(jump);
                most_turn = most_turn.max(turn);
            }
            prev = Some((eye, fwd));
            let plane = current_plane(&run);
            if let Some(p) = &plane {
                assert!(
                    !asleep(&run, p),
                    "{p} is asleep and current at step {}",
                    run.steps
                );
            }
            let ids: Vec<u32> = cameras_in_use(&run)
                .iter()
                .map(|c| (c.0 * 10.0).round() as u32)
                .collect();
            if what != "to the spot" {
                assert!(
                    ids.iter().all(|i| *i == 61 || *i == 68),
                    "step {} ({what}): cameras {ids:?}",
                    run.steps
                );
            }
            if let Some((lp, li)) = &last {
                toggles += u32::from(*lp != plane);
                sets += u32::from(*li != ids);
            }
            last = Some((plane, ids));
        }
        let h = run.hero().pivot;
        assert!(
            (tx - h.x).hypot(tz - h.z) < close,
            "short of ({tx}, {tz}) ({what}) at {h}"
        );
    }
    println!(
        "{walked} steps by the yard: the eye moved at most {most_jump:.3} m and turned {most_turn:.2} deg a step; the current plane changed {toggles} times, the cameras in use {sets} times"
    );
    assert!(toggles >= 8, "the face crossed {toggles} times");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}
