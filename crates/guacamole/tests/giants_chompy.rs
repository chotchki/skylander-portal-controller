//! AH.18's disc tests: chapter 1's first fight on the VM over level 213 with
//! guacamole's host, headless: the init chain (AH.16), Eruptor joined
//! (AH.17), then the four Chompies Setup_001 wakes, its controller, Norticus
//! as far as the encounter reaches him, the level's enemy system and
//! `global.bld`'s mover update every step, each managed placement woken and
//! put to sleep by the activity rule from the hero's pivot, the creatures
//! moved by guac-motion's controller on the parry side of the seam over the
//! level's own collision, the hero and the creatures bodies in it. Ignored
//! by default; they read `GUAC_GIANTS_DUMP` (process env, else `.env.dev`)
//! and, for the comparisons, AH.10's recordings under `GUAC_CAPTURE_DIR`:
//!
//! `cargo test -p guacamole --profile disc --test giants_chompy -- --ignored --nocapture --test-threads=1`
//!
//! AH.19's are the hurt and kill chain's: bites pushing him by his
//! resistance and his hurt reaction, a turned-away bite, a Lava Lob's kill,
//! a stunned Chompy hit again (a lob staging and the disc's own `Combat -
//! Hurt Creature` on a schedule), a bite in his eruption and the chain's
//! rolls over 1,000 calls a case. AH.60's throws AH.10's lob at F0 + 90
//! into each of its 20 `fight` drives' recorded scenes and holds the aim,
//! the speed, the burst and who it beats to the oracle's.
//!
//! Dev aids, not checks: `AH18_LIVE_TABLE=<aj-vm's live member table>`
//! answers every member the registry doesn't hold with a value cell of its
//! registered type and prints which the run reached; in a fight,
//! `AH19_TRACE=<steps from F0>` with `AH19_TRACE_OUT=<file outside the
//! tree>` writes that step's ops as script and position, and `AH19_BALLS`
//! prints what flies from F0 + 85 to F0 + 150; in AH.60's, `AH60_DRIVES=
//! <names>` runs those drives alone and `AH60_BURST` prints the four
//! around each burst; `AR17_TRACE=<words>` (with `AR17_FROM=<steps from
//! F0>`, 0) prints each step's ops in the scripts whose path holds one, a
//! run of them as its first and last with the definition it's in.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Instant;

use guac_extract::levels;
use guac_formats::igz::Igz;
use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::members::{
    CAMERA, COMBAT, CREATURES, FIGURE, HERO as HERO_MEMBERS, INIT_CHAIN, LOOP,
    ROUTE as ROUTE_MEMBERS, WALKERS,
};
use guac_script::{
    Generator, MemberId, Mode, Obj, PlacementId, Stall, StallDetector, StallLimit, Value,
    random_literal,
};
use guacamole::anchors::{ANCHOR_B, FIRST_ALERT, OPENING, ROUTE};
use guacamole::player_loop::called;
use guacamole::script_engine::{FEET_PER_METRE, Pad};
use guacamole::scripts::{self, FIRST_FIGHT};

mod common;

use common::*;

/// A development probe: the encounter's placements and the route's
/// triggers where the files put them, then the route as AH.8 walked it
/// (Setup_001's trigger, 122 steps later the Norticus trigger, then down to
/// within 7 ft of `Enemy_Chompy(1)`), `AH18_STEPS` steps after it, the
/// behaviours each step they change; with `AH18_LIVE_TABLE` the members
/// reached that nothing registers.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; a probe"]
fn probe_the_route() {
    println!("load before: {}", load());
    let started = Instant::now();
    let (mut run, found) = joined(Mode::Strict);
    for name in FIRST_FIGHT {
        let p = run.files.placed.iter().find(|p| p.name == name).unwrap();
        println!(
            "{name}: model {:?}, palette {:?}",
            p.model,
            run.world.palette(p.obj).map(|l| l
                .iter()
                .enumerate()
                .filter(|x| *x.1 > 0.0)
                .map(|(i, x)| format!("{i}:{x:.3}"))
                .collect::<Vec<_>>())
        );
    }
    let names = [
        "Setup_001_Trigger",
        "Setup_001_Controller",
        "Activate_Norticus and Chompies",
        "Enemy_Chompy(1)",
        "Enemy_Chompy(2)",
        "Enemy_Chompy(3)",
        "Enemy_Chompy(4)",
        "1.NPC_Norticus_First_Encounter",
        "EnemySystem_",
    ];
    for n in names {
        let (h, at) = run.placed(n);
        let a = run.world.actor(h).unwrap();
        println!(
            "{n}: at {at:?}, range {} buffer {}, run {:?}",
            a.range,
            a.buffer,
            run.vm.placement_of(h)
        );
    }
    let steps: u32 = std::env::var("AH18_STEPS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(600);
    let watched: Vec<(String, PlacementId)> = names
        .iter()
        .filter_map(|n| {
            let (h, _) = run.placed(n);
            run.vm.placement_of(h).map(|id| ((*n).to_owned(), id))
        })
        .collect();
    let mut last: HashMap<String, (Option<String>, bool)> = HashMap::new();
    let mut result = Ok(());
    for k in 0..steps {
        if let Some((_, at, facing)) = ROUTE.iter().find(|r| r.0 == k) {
            run.put(Vec3::from_array(*at), *facing);
        }
        if k == ROUTE[4].0 {
            for (name, at, facing) in ANCHOR_B {
                run.set_at(name, Vec3::from_array(at), facing);
            }
        }
        // AH.8's opening from anchor B: the stick toward `Enemy_Chompy(2)`
        // for 10 steps, then let go.
        if k == OPENING {
            let to = run.at("Enemy_Chompy(2)") - run.hero().pivot;
            run.bench.view = guacamole::script_engine::heading_of(to);
        }
        run.bench.pads[0] = if (OPENING..OPENING + 10).contains(&k) {
            stick(Stick::new(0.0, 1.0))
        } else {
            stick(Stick::CENTRED)
        };
        // AH.10's `fight`: a lob (South) at F0 + 90 and an eruption (West)
        // at F0 + 160, each held 6 steps, his face toward Chompy(2).
        if std::env::var("AH18_FIGHT").is_ok() {
            if k == OPENING + 89 || k == OPENING + 159 {
                let to = run.at("Enemy_Chompy(2)") - run.hero().pivot;
                run.hero_mut().facing = guacamole::script_engine::heading_of(to).rem_euclid(360.0);
            }
            if (OPENING + 90..OPENING + 96).contains(&k) {
                run.bench.pads[0].actions[0] = true;
            }
            if (OPENING + 160..OPENING + 166).contains(&k) {
                run.bench.pads[0].actions[1] = true;
            }
            // The fourth, once it's come at him: an eruption every 2 s
            // from F0 + 700.
            if k >= OPENING + 700 && (k - OPENING - 700) % 120 < 6 {
                run.bench.pads[0].actions[1] = true;
            }
        }
        let calls_at = std::env::var("AH18_CALLS")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            == Some(k);
        let before = run.vm.calls().clone();
        let tracing = std::env::var("AH18_TRACE")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            == Some(k);
        if tracing {
            run.vm.trace(Some(400_000));
        }
        if let Err(h) = run.step() {
            result = Err(h);
            break;
        }
        if calls_at {
            let program = run.vm.program_arc();
            let mut called: Vec<(String, u64)> = run
                .vm
                .calls()
                .iter()
                .filter_map(|(d, n)| {
                    let was = before.get(d).copied().unwrap_or(0);
                    (*n > was).then(|| (program.defs[*d as usize].display.clone(), n - was))
                })
                .collect();
            called.sort();
            println!("step {k} called: {called:?}");
        }
        if tracing {
            let script = std::env::var("AH18_TRACE_SCRIPT").unwrap_or_default();
            let program = run.vm.program_arc();
            let mut seen = Vec::new();
            for (sid, pos) in run.vm.traced() {
                let name = &program.scripts[sid as usize].name;
                if name.contains(&script) {
                    seen.push(pos);
                }
            }
            println!("step {k} traced {script}: {seen:?}");
        }
        for i in 1..=4 {
            let n = format!("Enemy_Chompy({i})");
            let (h, _) = run.placed(&n);
            let Some(id) = run.vm.placement_of(h) else {
                continue;
            };
            let att = run
                .vm
                .local(id, "description")
                .map(|d| run.vm.value(d))
                .and_then(|d| run.vm.field(d, "attention parameters"))
                .map(|a| run.vm.value(a));
            let read = |f: &str| {
                att.and_then(|a| run.vm.field(a, f))
                    .map(|v| run.vm.value(v))
            };
            let now = format!(
                "alerted {:?} target {:?} communicator {:?} notice {:?} radius {:?} comm {:?}",
                read("alerted"),
                read("alerted target"),
                read("communicator"),
                read("notice player radius"),
                read("attention radius"),
                read("attention communication radius"),
            );
            let key = format!("att{i}");
            if last.get(&key).map(|v| v.0.clone()) != Some(Some(now.clone())) {
                println!("step {k}: {n} {now}");
                last.insert(key, (Some(now), false));
            }
        }
        if (358..=362).contains(&k) {
            let hp = run.hero().pivot;
            let d: Vec<String> = (1..=4)
                .map(|i| {
                    let p = run.at(&format!("Enemy_Chompy({i})"));
                    format!("({i}) {:?} {:.2} ft", p, (p - hp).length() * FEET_PER_METRE)
                })
                .collect();
            println!("step {k}: hero {hp:?}; {d:?}");
            for i in 1..=4 {
                let (h, _) = run.placed(&format!("Enemy_Chompy({i})"));
                let got = run.with_host(|_, host| {
                    guac_script::Host::get(
                        host,
                        &guac_script::Access {
                            placement: 0,
                            receiver: Some(Value::Entity(h)),
                            member: MemberId::named("positionmeasurement", "distance"),
                            other_point: Some(Value::Entity(HERO)),
                            via: None,
                            op: None,
                        },
                    )
                });
                println!("  host distance ({i}) {got:?}");
            }
        }
        let hp = run.health();
        if last.get("hp").map(|v| v.0.clone()) != Some(Some(format!("{hp:?}"))) {
            println!("step {k}: hero health {hp:?} at {:?}", run.hero().pivot);
            last.insert("hp".to_owned(), (Some(format!("{hp:?}")), false));
        }
        for (n, id) in &watched {
            let now = (run.vm.behaviour(*id).map(str::to_owned), run.vm.asleep(*id));
            if last.get(n) != Some(&now) {
                println!("step {k}: {n} {:?} asleep {}", now.0, now.1);
                last.insert(n.clone(), now);
            }
        }
    }
    println!(
        "hero at {:?}; {} steps, {} ops, {:.2?}",
        run.hero().pivot,
        run.steps,
        run.vm.executed(),
        started.elapsed()
    );
    for n in &names[3..7] {
        let (h, _) = run.placed(n);
        let obj = run
            .files
            .placed
            .iter()
            .find(|p| run.handles[&p.obj] == h)
            .unwrap()
            .obj;
        let program = run.vm.program_arc();
        let tags: Vec<String> = program
            .tags
            .get(&obj)
            .map(|t| {
                t.iter()
                    .map(|t| {
                        format!(
                            "{} {:?}",
                            program.sym(t.name),
                            t.value.map(|o| &program.operands[o as usize])
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        println!("{n} {obj:?} tags {tags:?}");
        let sid = program.script_named("S2_Enemy_Chompy.ai").unwrap();
        let declared: Vec<String> = program.scripts[sid as usize]
            .declared
            .iter()
            .map(|(k, d)| format!("{}:{:?}", program.sym(*k), d))
            .filter(|s| {
                s.contains("range")
                    || s.contains("radius")
                    || s.contains("oil")
                    || s.contains("purple")
            })
            .collect();
        println!("  declared {declared:?}");
        let id = run.placement(n);
        println!(
            "{n}: notice {:?}, communicate {:?}, listen {:?}",
            run.vm.local(id, "notice player range"),
            run.vm.local(id, "communicate range"),
            run.vm.local(id, "listen range")
        );
    }
    for n in &names[3..8] {
        let (h, at) = run.placed(n);
        let a = run.world.actor(h).unwrap();
        println!(
            "{n}: now at {:?} (file {at:?}), facing {}, velocity {:?}, solid {:?}",
            a.position,
            a.angles.facing,
            a.velocity,
            a.havok()
        );
    }
    println!("woken off the whitelist: {:?}", run.world.woken);
    if let Some(g) = run.vm.program().global_named("Minions") {
        let v = run.vm.global(g);
        let set = v.and_then(|v| run.vm.set(v).map(<[Value]>::to_vec));
        println!("G:Minions {v:?} = {set:?}");
    }
    report(&run, &found);
    println!("load after: {}", load());
    if let Err(h) = result {
        panic!("{h}");
    }
}

#[allow(dead_code)]
fn feet(d: f32) -> f32 {
    d * FEET_PER_METRE
}

fn stick(s: Stick) -> Pad {
    Pad {
        stick: s,
        connected: true,
        ..Pad::default()
    }
}

/// What a headless fight does past anchor B, by steps from AH.8's opening
/// (AH.10's F0: the stick toward `Enemy_Chompy(2)` 10 steps).
#[derive(Debug, Clone, Copy, Default)]
struct Script {
    /// South (a lob) for 6 steps from this step, his face toward
    /// `Enemy_Chompy(2)`.
    lob: Option<u32>,
    /// West (an eruption) for 6 steps from this step.
    erupt: Option<u32>,
    /// West again every 120 steps from this step (for the fourth).
    erupt_every: Option<u32>,
    /// The level's props in the seam by AG.25's rule, each by its actor
    /// (AG.60): the spike gate's solid holds Norticus until it lowers
    /// (openspec AH.56).
    props: bool,
    /// The sounds part over the dump, each start of a sound playing it on
    /// the game clock (openspec AR.9, `common::Setup::sounds`).
    sounds: bool,
    /// AH.10's `stun` staging (openspec AH.19): the four's health and full
    /// health set to 100 at F0, then South down a step and up a step 90
    /// times from F0 + 120.
    stun: bool,
    /// The four's health and full health set to 100 at F0 and nothing
    /// else (AH.10's `erupt_bit`).
    stun_health: bool,
    /// AH.11's pokes (openspec AH.19): his critical chance (`total crit`)
    /// and his armour set at F0.
    crit: Option<i32>,
    armour: Option<i32>,
    /// The save's experience multiplier set at F0 (openspec AH.20: the
    /// oracle's save reads 1.1, AH.4; a fresh save and guacamole 1).
    xp_multiplier: Option<f32>,
    /// His health set at F0 (openspec AH.20: AH.11's `defeat2` set it to 40
    /// or 60 for a bite or few to beat him).
    hero_health: Option<i32>,
    /// AH.10's drive (`ah10-main-1792553632/<drive>`) whose scene the lob
    /// is thrown into (openspec AH.60): him at the release record's pivot
    /// and facing from F0 + 85, the four where each record has them, mid
    /// stride, from F0 + 85 to [`PINNED_TO`], his idle at the oracle's time
    /// at the release.
    pinned: Option<&'static str>,
    /// His figure taken off the portal at each of these steps and an
    /// Eruptor put back on (openspec AH.105): the deactivate path, then the
    /// join with his figure's values as his words held them under the tag
    /// serial given (the same figure's again, or another's), its request
    /// that step.
    swaps: &'static [(u32, u32)],
    /// The session's generator seeded with this at F0, as the TV's dev
    /// entry seeds it when asked (openspec AH.25): another roll of the same
    /// fight.
    seed: Option<u32>,
    /// Steps past the opening's start.
    steps: u32,
    /// The interface's model held, as the TV's run holds it (openspec AT.9,
    /// `common::Setup::interface`).
    interface: bool,
    /// Called after each step from F0 - 1 with the run and the step from
    /// F0 (openspec AT.44, AR.17: what a scene's dialogue does each step).
    each: Option<fn(&mut Run, i64)>,
    /// The stick held from F0 + 10, where he otherwise stands (openspec
    /// AS.196: whether a bite holds him).
    walk: Option<[f32; 2]>,
    /// Who joins in Eruptor's place (openspec AS.196: a Giant's bites).
    character: Option<Character>,
}

/// The last step [`Script::pinned`] sets the four at.
const PINNED_TO: i64 = 145;

/// A Chompy as one step leaves it.
#[derive(Debug, Clone)]
struct ChompySnap {
    beh: Option<String>,
    pos: Vec3,
    facing: f32,
    /// `$description.$attention parameters.$alerted`: 2 when it saw him.
    alerted: i32,
    /// Who called it: none, or the Chompy whose call it was.
    communicator: Value,
    /// `$stateMachine.$state tracking.$state` and `.$substate`.
    state: i32,
    substate: i32,
    /// `$description.$creature info.$invulnerable`.
    invulnerable: i32,
    gone: bool,
    /// The hurt chain's numbers on it (openspec AH.19).
    hurt: Hurt,
    /// `$description.$creature info.$hp`.
    health: f32,
    /// Across the ground, m/s.
    speed: f32,
    /// How many its lunge has bitten (`actors hit`).
    bitten: usize,
    /// Its seconds of ticks (`system.script timer`).
    timer: f32,
}

/// What the hurt chain keeps on a creature's description (openspec AH.19,
/// the oracle harness's chain paths): its knockback's timer (the game time
/// it ends), resistance and last strength, its hurt reaction's mode (1 while
/// it runs) and the hurt state.
#[derive(Debug, Clone, Copy, Default)]
struct Hurt {
    knock_timer: f32,
    resist: f32,
    strength: f32,
    mode: i32,
    mode_timer: f32,
    state: i32,
    /// `$creature info.$invulnerable`.
    invulnerable: i32,
}

#[derive(Debug, Clone)]
struct Snap {
    /// Steps from the opening's start (AH.10's F0).
    k: i64,
    hero: Vec3,
    hero_facing: f32,
    /// The lob in flight (AH.60): the first `009_LavaProjectile` flying,
    /// its place and velocity (ft/s).
    ball: Option<(Vec3, Vec3)>,
    health: f32,
    /// His walk across the ground, m/s, and the hurt chain's numbers on him.
    hero_speed: f32,
    hero_hurt: Hurt,
    /// `combat control data`'s game timer: the clock a knockback's timer
    /// counts on.
    game_timer: f32,
    /// His player's `enemies defeated`.
    defeated: i32,
    /// His minion taken off (openspec AH.20: a defeated hero leaving).
    hero_gone: bool,
    chompies: Vec<ChompySnap>,
    norticus: (Option<String>, Vec3, bool),
    controller: Option<String>,
    /// Whom `combat control data`'s `creature descriptions` names, and
    /// `Minions_Loaded`'s members, by name (openspec AH.200).
    sets: CreatureSets,
    /// [`WATCHER`]'s behaviour and whether it's asleep (openspec AR.22).
    watcher: (Option<String>, bool),
    /// The music controller's `current music source file` (AR.22).
    music: Option<Obj>,
    /// The music tracks playing (`mu_*`), each with its sequence's rate.
    tracks: Vec<(String, f32)>,
    /// A hit's knock his (openspec AS.1562, guac-motion `Hero::knock`).
    knocked: bool,
}

/// The first fight's combat music watcher (`snd_combat_watcher_213.ai`, its
/// `my.id` 1): its SHUTDOWN plays the victory stinger (openspec AR.22).
const WATCHER: &str = "combat watcher 1 (first_chompies)";

/// [`Snap::sets`]: each description's `creature` and each member of
/// `Minions_Loaded`, by placement name, in set order.
#[derive(Debug, Clone, Default, PartialEq)]
struct CreatureSets {
    descriptions: Vec<String>,
    minions_loaded: Vec<String>,
}

const CHOMPIES: [&str; 4] = [
    "Enemy_Chompy(1)",
    "Enemy_Chompy(2)",
    "Enemy_Chompy(3)",
    "Enemy_Chompy(4)",
];
const NORTICUS: &str = "1.NPC_Norticus_First_Encounter";

/// The creatures spec's warning rule, by Chompy (AH.10): the notice a
/// Chompy sees him within, ft between middles, and the call a seer alerts
/// the others within.
const NOTICE_FT: [f32; 4] = [30.0, 30.0, 30.0, 35.0];
const CALL_FT: [f32; 4] = [20.0, 20.0, 20.0, 60.0];

fn int_of(run: &Run, v: Option<Value>) -> i32 {
    match v.map(|v| run.vm.value(v)) {
        Some(Value::Int(i)) => i,
        Some(Value::Float(f)) => f as i32,
        _ => 0,
    }
}

/// A struct field path off a placement's local, each step's value read.
fn path(run: &Run, id: PlacementId, local: &str, fields: &[&str]) -> Option<Value> {
    let mut v = run.vm.local(id, local).map(|v| run.vm.value(v))?;
    for f in fields {
        v = run.vm.field(v, f).map(|x| run.vm.value(x))?;
    }
    Some(v)
}

impl Run {
    /// The first player's joined data's `minion description` (his total
    /// critical chance, armour and the rest his description sums).
    fn minion_description(&mut self) -> Value {
        let g = self
            .vm
            .program()
            .global_named("portal control data")
            .unwrap();
        let pcd = self.vm.global(g).map(|v| self.vm.value(v)).unwrap();
        let joined = self
            .vm
            .field(pcd, "player joined data")
            .map(|v| self.vm.value(v))
            .unwrap();
        let first = self.vm.set(joined).unwrap()[0];
        let first = self.vm.value(first);
        self.vm
            .field(first, "minion description")
            .map(|v| self.vm.value(v))
            .unwrap()
    }

    /// `combat control data`'s game timer.
    fn game_timer(&self) -> f32 {
        let Some(g) = self.vm.program().global_named("combat control data") else {
            return 0.0;
        };
        let Some(c) = self.vm.global_peek(g) else {
            return 0.0;
        };
        self.vm
            .field(c, "game timer")
            .and_then(|v| self.vm.value(v).as_f32())
            .unwrap_or(0.0)
    }

    /// The hurt chain's numbers on a placement's `description`.
    fn hurt(&self, id: PlacementId) -> Hurt {
        let f = |fields: &[&str]| {
            path(self, id, "description", fields)
                .and_then(|v| v.as_f32())
                .unwrap_or(0.0)
        };
        Hurt {
            knock_timer: f(&["knockback timer"]),
            resist: f(&["state tracking", "knockback current resist"]),
            strength: f(&["state tracking", "knockback last knock strength"]),
            mode: f(&["state tracking", "mode"]) as i32,
            mode_timer: f(&["state tracking", "mode timer"]),
            state: f(&["state"]) as i32,
            invulnerable: f(&["creature info", "invulnerable"]) as i32,
        }
    }

    fn snap(&self, k: i64) -> Snap {
        let chompies = CHOMPIES
            .iter()
            .map(|n| {
                let (h, _) = self.placed(n);
                let id = self.vm.placement_of(h).unwrap();
                let a = self.world.actor(h).unwrap();
                ChompySnap {
                    beh: self.vm.behaviour(id).map(str::to_owned),
                    pos: a.position,
                    facing: a.angles.facing,
                    alerted: int_of(
                        self,
                        path(
                            self,
                            id,
                            "description",
                            &["attention parameters", "alerted"],
                        ),
                    ),
                    communicator: path(
                        self,
                        id,
                        "description",
                        &["attention parameters", "communicator"],
                    )
                    .unwrap_or(Value::Null),
                    state: int_of(
                        self,
                        path(self, id, "stateMachine", &["state tracking", "state"]),
                    ),
                    substate: int_of(
                        self,
                        path(self, id, "stateMachine", &["state tracking", "substate"]),
                    ),
                    invulnerable: int_of(
                        self,
                        path(self, id, "description", &["creature info", "invulnerable"]),
                    ),
                    gone: self.vm.removed(id),
                    hurt: self.hurt(id),
                    health: path(self, id, "description", &["creature info", "hp"])
                        .and_then(|v| v.as_f32())
                        .unwrap_or(0.0),
                    speed: Vec3::new(a.velocity.x, 0.0, a.velocity.z).length() / FEET_PER_METRE,
                    bitten: self
                        .vm
                        .local(id, "actors hit")
                        .and_then(|v| self.vm.set(self.vm.value(v)).map(<[Value]>::len))
                        .unwrap_or(0),
                    timer: self.vm.active_seconds(id).unwrap_or(0.0),
                }
            })
            .collect();
        let (nh, _) = self.placed(NORTICUS);
        let nid = self.vm.placement_of(nh).unwrap();
        let ctl = self.placement("Setup_001_Controller");
        let ball = self.world.clones().into_iter().find_map(|h| {
            let a = self.world.actor(h)?;
            (a.launched && !a.removed && self.world.name(h) == "009_LavaProjectile")
                .then_some((a.position, a.velocity))
        });
        Snap {
            k,
            hero: self.hero().pivot,
            hero_facing: self.hero().facing,
            knocked: self.hero().knock.is_some(),
            ball,
            health: self.health().unwrap_or(0.0),
            hero_speed: {
                let v = self.hero().walk.velocity;
                Vec3::new(v.x, 0.0, v.z).length() / FEET_PER_METRE
            },
            hero_hurt: self.minion.map(|m| self.hurt(m)).unwrap_or_default(),
            game_timer: self.game_timer(),
            defeated: self
                .minion
                .and_then(|m| {
                    path(
                        self,
                        m,
                        "my Minion Description",
                        &[
                            "player joined data",
                            "player stat tracking",
                            "enemies defeated",
                        ],
                    )
                })
                .and_then(|v| v.as_f32())
                .unwrap_or(0.0) as i32,
            hero_gone: self.minion.is_some_and(|m| self.vm.removed(m)),
            chompies,
            norticus: (
                self.vm.behaviour(nid).map(str::to_owned),
                self.world.actor(nh).unwrap().position,
                self.vm.removed(nid),
            ),
            controller: self.vm.behaviour(ctl).map(str::to_owned),
            sets: self.creature_sets(),
            watcher: {
                let id = self.placement(WATCHER);
                (self.vm.behaviour(id).map(str::to_owned), self.vm.asleep(id))
            },
            music: guacamole::player_loop::Places::of(&self.vm, &self.world)
                .music
                .and_then(|m| self.vm.local(m, "music data"))
                .and_then(|d| self.vm.field(self.vm.value(d), "current music source file"))
                .and_then(|v| match self.vm.value(v) {
                    Value::Object(o) => Some(o),
                    _ => None,
                }),
            tracks: self
                .world
                .plays()
                .iter()
                .filter_map(|p| {
                    let name = p.name.as_deref().filter(|n| n.starts_with("mu_"))?;
                    let rate = self.world.sequences()[p.sequence as usize].rate;
                    Some((name.to_owned(), rate))
                })
                .collect(),
        }
    }

    /// [`CreatureSets`] as the run holds them now.
    fn creature_sets(&self) -> CreatureSets {
        let named = |v: Value| match self.vm.value(v) {
            Value::Entity(h) => self.world.name(h),
            other => format!("{other:?}"),
        };
        let members = |v: Option<Value>| -> Vec<Value> {
            v.map(|v| self.vm.value(v))
                .and_then(|s| self.vm.set(s).map(<[Value]>::to_vec))
                .unwrap_or_default()
        };
        let global = |name: &str| {
            let g = self.vm.program().global_named(name)?;
            self.vm.global_peek(g).map(|v| self.vm.value(v))
        };
        let descriptions = members(
            global("combat control data").and_then(|c| self.vm.field(c, "creature descriptions")),
        )
        .into_iter()
        .map(|d| {
            self.vm
                .field(self.vm.value(d), "creature")
                .map_or_else(|| "none".to_owned(), named)
        })
        .collect();
        let minions_loaded = members(global("Minions_Loaded"))
            .into_iter()
            .map(named)
            .collect();
        CreatureSets {
            descriptions,
            minions_loaded,
        }
    }
}

/// The run along AH.8's route to anchor B (the creatures where anchor B has
/// them), then `script` from the opening, strict: a snap each step from the
/// opening on, and the run.
fn fight(script: Script) -> (Run, Vec<Snap>) {
    let (run, snaps, _) = fight_swapping(script);
    (run, snaps)
}

/// [`fight`], with what each of [`Script::swaps`]' deactivations took off
/// and the creature sets right after it, before the next figure's join.
fn fight_swapping(script: Script) -> (Run, Vec<Snap>, Vec<(scripts::Deactivated, CreatureSets)>) {
    let mut swapped = Vec::new();
    let pin = script.pinned.map(ah10_drive);
    let (mut run, _) = joined_with(
        Mode::Strict,
        Setup {
            props: script.props,
            sounds: script.sounds,
            interface: script.interface,
            character: script.character,
            ..Setup::default()
        },
    );
    let mut snaps = Vec::new();
    let end = OPENING + script.steps;
    for k in 0..end {
        if k == ROUTE[4].0 {
            // The route waits for the pit's intro to end before anchor B, as
            // AH.8's walked there only after it, when the sounds voice it
            // (openspec AR.17).
            let mut waited = 0;
            while guacamole::anchors::route_waits(
                Some(k),
                ROUTE[4].0,
                run.world.holds_sounds_of(LEVEL) && guacamole::anchors::scene_holds(&run.vm),
                waited,
            ) {
                run.bench.pads[0] = stick(Stick::CENTRED);
                run.step()
                    .unwrap_or_else(|h| panic!("waiting on the scene {waited}: {h}"));
                waited += 1;
            }
            if waited > 0 {
                println!("the route waited {waited} steps for the scene to end");
            }
        }
        if let Some((_, at, facing)) = ROUTE.iter().find(|r| r.0 == k) {
            run.put(Vec3::from_array(*at), *facing);
        }
        if k == ROUTE[4].0 {
            for (name, at, facing) in ANCHOR_B {
                run.set_at(name, Vec3::from_array(at), facing);
            }
        }
        if k == OPENING {
            // F0 is anchor B's state: the creatures where it has them and
            // the combat manager's 0.25 s check in its phase.
            for (name, at, facing) in ANCHOR_B {
                run.set_at(name, Vec3::from_array(at), facing);
            }
            run.alert_in(FIRST_ALERT);
            if let Some(seed) = script.seed {
                run.generator = Generator::seeded(seed);
            }
            let m = run.minion.unwrap();
            if let Some(crit) = script.crit {
                let d = run.minion_description();
                assert!(run.vm.set_field(d, "total crit", Value::Int(crit)));
            }
            if let Some(hp) = script.hero_health {
                assert!(scripts::set_health(&mut run.vm, m, hp));
            }
            if let Some(mult) = script.xp_multiplier {
                let g = run
                    .vm
                    .program()
                    .global_named("combat control data")
                    .unwrap();
                let c = run.vm.global(g).map(|v| run.vm.value(v)).unwrap();
                assert!(
                    run.vm
                        .set_field(c, "accolade xp multiplier", Value::Float(mult))
                );
            }
            if let Some(armour) = script.armour {
                let c = path(&run, m, "description", &["creature info"]).unwrap();
                assert!(run.vm.set_field(c, "armor", Value::Int(armour)));
            }
            if script.stun || script.stun_health {
                for n in CHOMPIES {
                    let id = run.placement(n);
                    let d = run
                        .vm
                        .local(id, "description")
                        .map(|v| run.vm.value(v))
                        .unwrap();
                    let c = run
                        .vm
                        .field(d, "creature info")
                        .map(|v| run.vm.value(v))
                        .unwrap();
                    assert!(run.vm.set_field(c, "hp", Value::Int(100)));
                    let cp = run
                        .vm
                        .field(c, "character parameters")
                        .map(|v| run.vm.value(v))
                        .unwrap();
                    assert!(run.vm.set_field(cp, "hp max", Value::Int(100)));
                }
            }
            let to = run.at("Enemy_Chompy(2)") - run.hero().pivot;
            run.bench.view = guacamole::script_engine::heading_of(to);
        }
        let f = k as i64 - OPENING as i64;
        let mut pad = match script.walk {
            _ if (0..10).contains(&f) => stick(Stick::new(0.0, 1.0)),
            Some([x, y]) if f >= 10 => stick(Stick::new(x, y)),
            _ => stick(Stick::CENTRED),
        };
        let at = |s: Option<u32>| s.is_some_and(|s| (s as i64..s as i64 + 6).contains(&f));
        if let Some(p) = &pin {
            p.pin(&mut run, f);
        }
        if script.lob.is_some_and(|s| f == s as i64 - 1) && pin.is_none() {
            let to = run.at("Enemy_Chompy(2)") - run.hero().pivot;
            run.hero_mut().facing = guacamole::script_engine::heading_of(to).rem_euclid(360.0);
        }
        pad.actions[0] =
            at(script.lob) || script.stun && (120..300).contains(&f) && (f - 120) % 2 == 0;
        pad.actions[1] = at(script.erupt)
            || script
                .erupt_every
                .is_some_and(|s| f >= s as i64 && (f - s as i64) % 120 < 6);
        if let Some([x, y]) = STICK.with(std::cell::Cell::get) {
            pad.stick = Stick::new(x, y);
        }
        run.bench.pads[0] = pad;
        // A dev aid: `AH19_BALLS` prints what flies each step from F0 + 85
        // to F0 + 150 and where the Chompies stand.
        if std::env::var("AH19_BALLS").is_ok() && (85..150).contains(&f) {
            let flying: Vec<String> = run
                .world
                .clones()
                .into_iter()
                .filter_map(|h| {
                    let a = run.world.actor(h)?;
                    (a.launched && !a.removed)
                        .then(|| format!("{} {:.3}", run.world.name(h), a.position))
                })
                .collect();
            let chompies: Vec<String> = CHOMPIES
                .iter()
                .map(|n| format!("{n} {:.3}", run.at(n)))
                .collect();
            println!(
                "F0 + {f}: flying {flying:?}; hero {:.3}; {chompies:?}",
                run.hero().pivot
            );
        }
        // A dev aid: `AH19_TRACE=<steps from F0>` writes that step's ops,
        // each as script and position, to `AH19_TRACE_OUT`.
        let traced = std::env::var("AH19_TRACE")
            .ok()
            .and_then(|t| t.parse::<i64>().ok())
            == Some(f);
        if traced {
            run.vm.trace(Some(2_000_000));
        }
        // A dev aid: `AR17_TRACE=<words>` (comma-separated, case ignored)
        // prints, each step from F0, the ops run in a script whose source
        // path holds one, a run of consecutive ops as its first and last.
        let ar17: Vec<String> = std::env::var("AR17_TRACE")
            .map(|w| w.split(',').map(str::to_ascii_lowercase).collect())
            .unwrap_or_default();
        let ar17_from: i64 = std::env::var("AR17_FROM")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if !ar17.is_empty() && f >= ar17_from {
            run.vm.trace(Some(4_000_000));
        }
        if let Some(&(_, serial)) = script.swaps.iter().find(|s| f == s.0 as i64) {
            // Off and on again: the deactivate path, then the join, whose
            // request step is this one.
            let values = run.figure_values().expect("his figure's words");
            let gone = run
                .deactivate()
                .unwrap_or_else(|h| panic!("the deactivation at {k}: {h}"));
            swapped.push((gone, run.creature_sets()));
            let tag = guacamole::figure::Tag {
                serial,
                ..eruptor_tag(values)
            };
            run.join_tag(tag)
                .unwrap_or_else(|h| panic!("the join again at {k}: {h}"));
        } else {
            run.step().unwrap_or_else(|h| panic!("step {k}: {h}"));
        }
        if traced {
            let program = run.vm.program_arc();
            let ops = run.vm.traced();
            run.vm.trace(None);
            let text: String = ops
                .iter()
                .map(|(s, at)| {
                    let script = &program.scripts[*s as usize];
                    let op = script.ops[*at as usize];
                    format!(
                        "{} {at} op#{op} {}\n",
                        script.name,
                        describe_op(&program, op)
                    )
                })
                .collect();
            let out = std::env::var("AH19_TRACE_OUT").expect("AH19_TRACE_OUT");
            std::fs::write(out, text).unwrap();
        }
        if !ar17.is_empty() && f >= ar17_from {
            let program = run.vm.program_arc();
            let ops = run.vm.traced();
            run.vm.trace(None);
            let mut runs: Vec<(u32, u32, u32)> = Vec::new();
            for (s, at) in ops {
                let low = program.scripts[s as usize].name.to_ascii_lowercase();
                if !ar17.iter().any(|w| !w.is_empty() && low.contains(w)) {
                    continue;
                }
                match runs.last_mut() {
                    Some(r) if r.0 == s && r.2 + 1 == at => r.2 = at,
                    _ => runs.push((s, at, at)),
                }
            }
            let defs: HashMap<guac_script::OpId, &str> = program
                .defs
                .iter()
                .map(|d| (d.op, d.display.as_str()))
                .collect();
            for (s, a, b) in runs {
                let script = &program.scripts[s as usize];
                let name = script.name.rsplit('/').next().unwrap_or(&script.name);
                let def = (0..=a as usize)
                    .rev()
                    .find_map(|i| defs.get(&script.ops[i]))
                    .copied()
                    .unwrap_or("-");
                println!(
                    "F0 + {f}: {name} #{a}-#{b} in '{def}': {}",
                    describe_op(&program, script.ops[b as usize])
                );
            }
        }
        if f >= -1 {
            snaps.push(run.snap(f));
            if let Some(each) = script.each {
                each(&mut run, f);
            }
        }
        // A dev aid: `AH200_SETS=<from>-<to>` (steps from F0) prints each
        // Chompy's behaviour, alert and whom it's alerted on, and whose
        // creature infos `combat control data`'s `players` holds (openspec
        // AH.200: what a removed minion's SHUTDOWN takes out of them).
        let window = std::env::var("AH200_SETS").ok().and_then(|r| {
            let (a, b) = r.split_once('-')?;
            Some(a.parse::<i64>().ok()?..=b.parse::<i64>().ok()?)
        });
        if window.is_some_and(|w| w.contains(&f)) {
            let named = |v: Option<Value>| match v {
                Some(Value::Entity(h)) => format!("{}@{h:#x}", run.world.name(h)),
                other => format!("{other:?}"),
            };
            let chompies: Vec<String> = CHOMPIES
                .iter()
                .map(|n| {
                    let id = run.placement(n);
                    let at = |fields: &[&str]| path(&run, id, "description", fields);
                    format!(
                        "{n} {:?} alerted {:?} on {}",
                        run.vm.behaviour(id),
                        at(&["attention parameters", "alerted"]),
                        named(at(&["attention parameters", "alerted target"]))
                    )
                })
                .collect();
            let players: Vec<String> = run
                .vm
                .program()
                .global_named("combat control data")
                .and_then(|g| run.vm.global_peek(g))
                .map(|c| run.vm.value(c))
                .and_then(|c| run.vm.field(c, "players"))
                .map(|s| run.vm.value(s))
                .and_then(|s| run.vm.set(s).map(<[Value]>::to_vec))
                .unwrap_or_default()
                .into_iter()
                .map(|i| {
                    named(
                        run.vm
                            .field(run.vm.value(i), "creature")
                            .map(|v| run.vm.value(v)),
                    )
                })
                .collect();
            println!("F0 + {f}: {chompies:?}; players {players:?}");
        }
    }
    (run, snaps, swapped)
}

/// A JSON triple as a vector.
fn vec3(v: &serde_json::Value) -> Vec3 {
    let c = |i: usize| v[i].as_f64().unwrap() as f32;
    Vec3::new(c(0), c(1), c(2))
}

/// A record's items of `kind`.
fn items<'a>(
    r: &'a serde_json::Value,
    kind: &'a str,
) -> impl Iterator<Item = &'a serde_json::Value> {
    r["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(move |i| i["kind"] == kind)
}

/// An AH.10 drive read back (openspec AH.60): its records by frame from
/// F0 (a record the state a frame starts from), the release record (the
/// one before the lob's first) and his idle's time there.
struct Ah10Drive {
    name: String,
    records: BTreeMap<i64, serde_json::Value>,
    release: i64,
    idle: f64,
}

fn ah10_drive(drive: &str) -> Ah10Drive {
    let root = env_or_dotenv("GUAC_CAPTURE_DIR").expect("GUAC_CAPTURE_DIR: AH.10's recordings");
    let dir = Path::new(&root)
        .join("BLUS30968/ah10-main-1792553632")
        .join(drive);
    let json = |n: &str| -> serde_json::Value {
        let p = dir.join(n);
        serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())),
        )
        .unwrap()
    };
    let list = json("chain-records.json");
    let f0 = list[0]["game_frame"].as_i64().unwrap();
    let records: BTreeMap<i64, serde_json::Value> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["game_frame"].as_i64().unwrap() - f0, r.clone()))
        .collect();
    let release = records
        .iter()
        .find(|(_, r)| items(r, "lava_ball").next().is_some())
        .map(|(k, _)| k - 1)
        .expect("a lob");
    let names = json("chain.json")["resolved"]["clip_names"].clone();
    let idle = json("recording.json")
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["game_frame"].as_i64() == Some(f0 + release))
        .and_then(|r| {
            r["clips"].as_array()?.iter().find_map(|c| {
                let n = names[c["id"].as_i64()?.to_string()].as_str()?;
                n.ends_with("Eruptor_Idle.ma")
                    .then(|| c["period"].as_f64().unwrap() - c["remaining"].as_f64().unwrap())
            })
        })
        .expect("his idle at the release");
    Ah10Drive {
        name: drive.to_owned(),
        records,
        release,
        idle,
    }
}

impl Ah10Drive {
    /// [`Script::pinned`]'s scene before step `f` from F0. The oracle reads
    /// the pad a frame later (AH.7), so our step `f` is its frame `f + 1`,
    /// which starts from record `f + 1`.
    fn pin(&self, run: &mut Run, f: i64) {
        if f == 85 {
            let h = items(&self.records[&self.release], "hero").next().unwrap();
            let facing = h["body"]["rotation"][1].as_f64().unwrap() as f32;
            run.put(vec3(&h["body"]["position"]), facing);
        }
        if f == self.release - 2 {
            // The pose the release reads is the one the step before leaves.
            run.idle0 = self.idle - f64::from(run.steps + 1) / 60.0;
        }
        if (85..=PINNED_TO).contains(&f) {
            for c in items(&self.records[&(f + 1)], "chompy") {
                let name = c["placement"].as_str().unwrap();
                let (h, _) = run.placed(name);
                let b = &c["body"];
                let facing = b["rotation"][1].as_f64().unwrap() as f32;
                let v = vec3(&b["velocity"]) * FEET_PER_METRE;
                assert!(
                    run.world.place_moving(h, vec3(&b["position"]), facing, v),
                    "{name}"
                );
            }
        }
    }

    /// The lob as the oracle threw it: his facing the release left (the
    /// ball's first record), the ball's first record from his pivot at the
    /// release and its velocity (ft/s), its last record in flight and its
    /// burst across from his pivot (m) with their records, and the Chompies
    /// it beat (health lost by 3 records after the burst).
    fn lob(&self) -> OracleLob {
        let first = self.release + 1;
        let pivot =
            vec3(&items(&self.records[&self.release], "hero").next().unwrap()["body"]["position"]);
        let facing = items(&self.records[&first], "hero").next().unwrap()["body"]["rotation"][1]
            .as_f64()
            .unwrap() as f32;
        let ball = items(&self.records[&first], "lava_ball").next().unwrap();
        let addr = ball["address"].as_i64();
        let flight: Vec<(i64, Vec3)> = self
            .records
            .range(first..)
            .map_while(|(k, r)| {
                items(r, "lava_ball")
                    .find(|b| b["address"].as_i64() == addr)
                    .map(|b| (*k, vec3(&b["body"]["position"])))
            })
            .collect();
        let across = |p: Vec3| Vec3::new(p.x - pivot.x, 0.0, p.z - pivot.z).length();
        let health = |k: i64| -> BTreeMap<String, f64> {
            items(&self.records[&k], "chompy")
                .map(|c| {
                    (
                        c["placement"].as_str().unwrap().to_owned(),
                        c["vars"]["health"].as_f64().unwrap(),
                    )
                })
                .collect()
        };
        let (burst_at, burst) = *flight.last().unwrap();
        let (last_at, last) = flight[flight.len() - 2];
        let (before, after) = (health(first), health(burst_at + 3));
        OracleLob {
            facing,
            first: vec3(&ball["body"]["position"]) - pivot,
            velocity: vec3(&ball["body"]["velocity"]) * FEET_PER_METRE,
            last: (last_at, across(last)),
            burst: (burst_at, across(burst)),
            beaten: before
                .iter()
                .filter(|(n, h)| after.get(*n).is_none_or(|a| a < h))
                .map(|(n, _)| n.clone())
                .collect(),
        }
    }
}

#[derive(Debug)]
struct OracleLob {
    facing: f32,
    first: Vec3,
    velocity: Vec3,
    last: (i64, f32),
    burst: (i64, f32),
    beaten: Vec<String>,
}

/// An op as the trace dev aid prints it: its class, and the names it
/// carries (a parameter's or variable's, a definition's, a behaviour's, the
/// names along an operand's path).
fn describe_op(program: &guac_script::Program, op: guac_script::OpId) -> String {
    use guac_script::Ins;
    fn path(program: &guac_script::Program, o: Option<guac_script::OperandId>) -> String {
        use guac_script::{Elem, Ins, Operand};
        let Some(o) = o else { return String::new() };
        match &program.operands[o as usize] {
            Operand::Path {
                elems,
                literal,
                other,
                ..
            } => {
                let names: Vec<String> = elems
                    .iter()
                    .map(|e| match e {
                        Elem::Op(op) => match &program.ops[*op as usize] {
                            Ins::Parameter(p) => program.sym(p.name).to_owned(),
                            Ins::Variable { name, .. } => program.sym(*name).to_owned(),
                            other => {
                                format!("{:?}", program.op_info[*op as usize].class)
                                    + &format!("{}", matches!(other, Ins::Define(_)) as u8)
                            }
                        },
                        Elem::Named(a, b) => format!("{}.{}", program.sym(*a), program.sym(*b)),
                        Elem::Member(m) => format!("{m:?}"),
                        other => format!("{other:?}"),
                    })
                    .collect();
                let other =
                    other.map_or(String::new(), |o| format!(" @{}", path(program, Some(o))));
                format!(
                    "[{}{}{other}]",
                    names.join("/"),
                    literal.map_or(String::new(), |l| format!(" ={l:?}"))
                )
            }
            Operand::Expr { a, op, b } => {
                format!("({} {op:?} {})", path(program, *a), path(program, *b))
            }
        }
    }
    let path = |o: Option<guac_script::OperandId>| path(program, o);
    let class = program.op_info[op as usize].class;
    match &program.ops[op as usize] {
        Ins::Parameter(p) => format!(
            "{class:?} {} of {}",
            program.sym(p.name),
            p.def
                .map_or(String::new(), |d| program.defs[d as usize].display.clone())
        ),
        Ins::Define(d) => format!("{class:?} {}", program.defs[*d as usize].display),
        Ins::Behaviour { name } => format!("{class:?} {}", program.sym(*name)),
        Ins::Variable { name, .. } => format!("{class:?} {}", program.sym(*name)),
        Ins::CheckValue { lhs, relation, rhs } => {
            format!("{class:?} {} {relation} {}", path(*lhs), path(*rhs))
        }
        Ins::SetValue { lhs, rhs } => format!("{class:?} {} = {}", path(*lhs), path(*rhs)),
        Ins::CheckReference {
            lhs, relation, rhs, ..
        } => {
            format!("{class:?} {} {relation} {}", path(*lhs), path(*rhs))
        }
        Ins::SetReference { lhs, rhs, .. } => format!("{class:?} {} = {}", path(*lhs), path(*rhs)),
        Ins::LoopValue { rhs } => format!("{class:?} {}", path(*rhs)),
        Ins::FindVariable {
            name,
            filter,
            owner,
            index,
            ..
        } => format!(
            "{class:?} {} filter {filter} of {} [{}]",
            program.sym(*name),
            path(*owner),
            path(*index)
        ),
        _ => format!("{class:?}"),
    }
}

/// A nip under way: its first step, the middles then (ft), each state's
/// first step, the lunge's top speed (ft/s).
type NipSoFar = (i64, f32, Vec<(i32, i64)>, f32);

fn ft(d: f32) -> f32 {
    d * FEET_PER_METRE
}

/// Each run of steps one Chompy spends in a behaviour: its name, the step
/// it entered and the step it left (`None` while it's still in it).
fn stays(snaps: &[Snap], c: usize) -> Vec<(Option<String>, i64, Option<i64>)> {
    let mut out: Vec<(Option<String>, i64, Option<i64>)> = Vec::new();
    for s in snaps {
        let b = if s.chompies[c].gone {
            Some("(gone)".to_owned())
        } else {
            s.chompies[c].beh.clone()
        };
        match out.last_mut() {
            Some(last) if last.0 == b => {}
            _ => {
                if let Some(last) = out.last_mut() {
                    last.2 = Some(s.k);
                }
                out.push((b, s.k, None));
            }
        }
    }
    out
}

/// The 7 ft rule (creatures' Down into the pit and Watching from above):
/// the controller waits while the hero stands on the scaffold at the pit's
/// rim, 26 ft above `Enemy_Chompy(1)`, and the encounter starts the step he
/// lands on the floor: the Chompies' invulnerability off, then its
/// triumph's wait. Nothing off the whitelist woken on the way: the spike
/// gate the Norticus trigger wakes and the intro cutscene the controller
/// does run since AH.28 (`scripts::ROUTE_SCRIPTS`), the gate waiting to be
/// opened and the intro playing as the hero lands.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn the_four_wake_on_the_7_ft_rule_from_the_floor_not_the_rim() {
    println!("load before: {}", load());
    let started = Instant::now();
    let (mut run, _) = joined(Mode::Strict);
    let mut log: Vec<(u32, Option<String>, Vec<i32>)> = Vec::new();
    for k in 0..360 {
        if let Some((_, at, facing)) = ROUTE.iter().find(|r| r.0 == k) {
            run.put(Vec3::from_array(*at), *facing);
        }
        run.step().unwrap_or_else(|h| panic!("step {k}: {h}"));
        let s = run.snap(k as i64);
        let inv: Vec<i32> = s.chompies.iter().map(|c| c.invulnerable).collect();
        if log
            .last()
            .is_none_or(|l| (&l.1, &l.2) != (&s.controller, &inv))
        {
            println!(
                "step {k}: controller {:?}, invulnerable {inv:?}",
                s.controller
            );
            log.push((k, s.controller, inv));
        }
    }
    // Woken at the trigger (the Chompies' ranges set), bullying Norticus,
    // then waiting for a minion within 7 ft.
    let waiting = log
        .iter()
        .find(|l| l.1.as_deref() == Some("wait for minion"))
        .expect("it waits");
    assert!(waiting.0 < 10, "{log:?}");
    assert_eq!(waiting.2, vec![1; 4], "invulnerable while it waits");
    // On the scaffold (steps 180-299) nothing changes; landed (300) it
    // starts.
    let intro = log
        .iter()
        .find(|l| l.1.as_deref() == Some("chompy - intro"))
        .expect("the 7 ft rule");
    assert_eq!(intro.0, ROUTE[3].0, "the step he lands");
    let rim = ROUTE[2].1[1] - run.at("Enemy_Chompy(1)").y;
    println!(
        "the rim {:.1} ft above Enemy_Chompy(1); the intro at step {}",
        ft(rim),
        intro.0
    );
    assert!(ft(rim) > 7.0);
    let after = log.iter().find(|l| l.0 > intro.0).expect("on");
    assert_eq!(after.2, vec![0; 4], "invulnerability off: {log:?}");
    let woken: Vec<(&str, &str)> = run
        .world
        .woken
        .iter()
        .map(|w| (w.name.as_str(), w.by.as_str()))
        .collect();
    println!("woken off the whitelist: {woken:?}");
    assert!(woken.is_empty());
    let behaviour = |name: &str| run.vm.behaviour(run.placement(name)).map(str::to_owned);
    assert_eq!(
        behaviour("Spike_Gate_Wooden_Template(1)").as_deref(),
        Some("wait to be opened")
    );
    assert_eq!(
        behaviour("Eon_4_help_Norticus").as_deref(),
        Some("undead chompy - cutscene out"),
        "the intro playing"
    );
    println!("{:.2?}; load after: {}", started.elapsed(), load());
}

/// A swap mid-fight (openspec AH.105, the deactivate path; combat's A
/// hero's health): standing still from anchor B with his health set to 200
/// at F0, a lob at F0 + 90 toward `Enemy_Chompy(2)`, his figure taken off
/// the portal at F0 + 100 with the ball in flight and put back on (the
/// join's request that step, its activation the next), then at F0 + 400
/// another Eruptor (another tag serial) put on in his place the same way.
/// Across the first: the ball goes with him (the original's macro takes his
/// projectile off before the stream's unloading does), his minion, his
/// helper and his file's placements go, the new minion ticks first, the
/// four run on (health and timer carrying on, none started over, each one
/// alerted on him alerted still) with Setup_001's controller and Norticus
/// as they were, and he comes back at the 200 his figure's stored data in
/// the portal manager kept (AH.11's `swap2`: 200 off and on, 200 of 290);
/// the other Eruptor comes in at his full 290.
///
/// One not alerted before (`Enemy_Chompy(4)`, asleep for want of AH.140's
/// idle wander; AH.10's four are all alerted by F0 + 25) takes the join's
/// alert by the creatures spec's warning rule, since the activation adds
/// his minion to the targets (`Combat - Add/Remove to Targets Set`), which
/// calls `Combat - Alert Enemies` at him as the combat manager's 0.25 s
/// check does (AH.10's first alert: (2)'s call reaching (4) at 19.5-19.7
/// ft; AH.11's `swap2`, none within notice, left all four idle across both
/// swaps; the call at the join itself, not the next check, is the macro's
/// reading, AH.135's for the oracle). Whether (4) is called rests on where
/// the generator's draws leave the four at F0 + 100: on AG.60's (its start
/// scripts draw from it), (1) sees him 28.1 ft off and calls (4) 19.2 ft
/// from it; before AG.60, (1) stood 30.6 ft off, called by (2), and the
/// seers 26.6 and 23.7 ft from (4); a join alerting every sleeper alike
/// passes on this roll too, so the rule's other half (a sleeper out of
/// every call left asleep) is
/// [`a_join_wakes_only_whom_the_warning_rule_reaches`]'s.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn a_swap_mid_fight_leaves_the_four_running() {
    println!("load before: {}", load());
    let started = Instant::now();
    let (run, snaps, gone) = fight_swapping(Script {
        lob: Some(90),
        hero_health: Some(200),
        swaps: &[(100, 1), (400, 2)],
        steps: 600,
        ..Script::default()
    });
    println!("{} snaps in {:.2?}", snaps.len(), started.elapsed());
    let at = |k: i64| snaps.iter().find(|s| s.k == k).unwrap();
    let names = |hs: &[u64]| hs.iter().map(|&h| run.world.name(h)).collect::<Vec<_>>();
    let (first, off) = &gone[0];
    println!(
        "taken off at F0 + 100: his minion {}, {} of his file's placements {:?}, clones {:?}",
        first.minion,
        first.placements.len(),
        names(&first.placements),
        names(&first.clones)
    );
    assert!(first.minion, "his minion ran");
    assert!(first.clones.contains(&HERO), "his minion went");
    // AH.200: his minion's SHUTDOWN ran at the take-off, as the original's
    // runs (AH.200's read across AH.11's `swap2`: Eruptor's description and
    // `Minions_Loaded`'s entry gone once he's off, one back at the next
    // join): the sets hold his before, none of his at the take-off, the
    // next Eruptor's after his join, the four Chompies' throughout.
    let minions = |s: &CreatureSets| {
        let d = s
            .descriptions
            .iter()
            .filter(|n| *n == "009_Eruptor")
            .count();
        (d, s.minions_loaded.clone())
    };
    let chompies = |s: &CreatureSets| {
        s.descriptions
            .iter()
            .filter(|n| n.starts_with("Enemy_Chompy"))
            .count()
    };
    for (label, s) in [
        ("F0 + 99", &at(99).sets),
        ("the take-off", off),
        ("F0 + 101", &at(101).sets),
        ("F0 + 399", &at(399).sets),
        ("the second take-off", &gone[1].1),
        ("F0 + 401", &at(401).sets),
    ] {
        println!(
            "{label}: creature descriptions {:?}; Minions_Loaded {:?}",
            s.descriptions, s.minions_loaded
        );
    }
    let him = vec!["009_Eruptor".to_owned()];
    assert_eq!(minions(&at(99).sets), (1, him.clone()), "his, in");
    assert_eq!(minions(off), (0, vec![]), "none of his at the take-off");
    assert_eq!(minions(&at(101).sets), (1, him.clone()), "the next one's");
    assert_eq!(minions(&gone[1].1), (0, vec![]), "nor at the second");
    assert_eq!(minions(&at(401).sets), (1, him), "the third one's");
    for s in [&at(99).sets, off, &at(101).sets] {
        assert_eq!(chompies(s), 4, "{s:?}");
    }
    // His attack collider goes by his own SHUTDOWN (AH.200: `009_Eruptor.ai`'s
    // `remove $primary attack collider`, after `Minion - Shutdown`), before
    // the stream's unloading lists what's left of his.
    let colliders: Vec<u64> = run
        .world
        .clones()
        .into_iter()
        .filter(|&h| run.world.name(h) == "009_LavaCollider")
        .collect();
    let on = colliders.iter().filter(|&&h| !run.world.removed(h)).count();
    assert_eq!(
        (colliders.len(), on),
        (3, 1),
        "one a minion, the two taken off with theirs"
    );
    assert!(
        !names(&first.clones).contains(&"009_LavaCollider".to_owned()),
        "his SHUTDOWN's, not the unloading's"
    );
    assert!(names(&first.placements).contains(&"009_Eruptor_Tuning Actor".to_owned()));
    // The ball in flight at the swap: gone with him, taken off by the
    // original's macro (the projectile manager's removal), not left to the
    // stream's.
    let balls: Vec<u64> = run
        .world
        .clones()
        .into_iter()
        .filter(|&h| run.world.name(h) == "009_LavaProjectile")
        .collect();
    assert_eq!(balls.len(), 1, "one throw");
    assert!(at(99).ball.is_some(), "in flight");
    assert!(at(100).ball.is_none() && run.world.removed(balls[0]));
    assert!(!first.clones.contains(&balls[0]), "the macro's removal");
    // The new minion ticks first, the one activator.
    let order = run.vm.tick_order();
    println!("tick order head: {:?}", &order[..3]);
    assert_eq!(order[0], (true, "009_Eruptor".to_owned()));
    assert_eq!(order.iter().filter(|(a, _)| *a).count(), 1);
    // The four, Setup_001's controller and Norticus across it: the step
    // before the take-off, the join (F0 + 100, after his activation) and
    // the first step his new minion ticked in.
    let (before, join, after) = (at(99), at(100), at(101));
    let (called, left) = the_join_warns_by_the_rule(&run, before, join, after);
    println!("the join alerted {called} not alerted before and left {left}");
    for (c, n) in CHOMPIES.iter().enumerate() {
        let (b, a) = (&before.chompies[c], &after.chompies[c]);
        println!(
            "{n}: {:?} -> {:?}, alerted {} -> {}, hp {} -> {}, timer {:.4} -> {:.4} s",
            b.beh, a.beh, b.alerted, a.alerted, b.health, a.health, b.timer, a.timer
        );
        if b.alerted > 0 {
            assert_eq!(a.alerted, b.alerted, "{n}: alerted on him, alerted still");
        }
        assert_eq!(a.health, b.health, "{n}");
        assert_eq!(a.invulnerable, b.invulnerable, "{n}");
        assert!(
            (a.timer - b.timer - 2.0 / 60.0).abs() < 1e-4,
            "{n}: its timer on"
        );
        assert!(!a.gone, "{n}");
    }
    assert_eq!(
        after.controller, before.controller,
        "Setup_001's controller"
    );
    assert_eq!(after.norticus.0, before.norticus.0, "Norticus");
    // What the four did with him gone and back, by behaviour from the lob.
    for (c, n) in CHOMPIES.iter().enumerate() {
        let st: Vec<_> = stays(&snaps, c)
            .into_iter()
            .filter(|s| s.2.is_none_or(|end| end >= 90) && s.1 <= 300)
            .collect();
        println!("{n} F0 + 90..300: {st:?}");
    }
    // His health: 200 at F0, as he left at F0 + 100 and back with him.
    assert_eq!(at(99).health, 200.0);
    assert_eq!(at(101).health, 200.0, "his figure's stored data kept it");
    // Another Eruptor in his place at F0 + 400 (bitten meanwhile): his own
    // stored data, full.
    assert!(at(399).health < 200.0, "bitten since");
    assert_eq!(at(401).health, 290.0, "another figure comes in full");
    println!(
        "his health: {} at F0 + 99, {} at F0 + 101, {} at F0 + 399, {} at F0 + 401",
        at(99).health,
        at(101).health,
        at(399).health,
        at(401).health
    );
    println!("load after: {}", load());
}

/// The middles of a Chompy and the hero: each pivot 3 ft up (both 3 ft
/// spheres as authored, AH.10's middles).
fn middles(c: Vec3, hero: Vec3) -> f32 {
    ft((c - hero).length())
}

/// The creatures spec's warning rule at a join, held to `before` (the step
/// before the take-off), `join` (the join's step, after his activation) and
/// `after` (the next): those within their notice of him see him (alerted,
/// no caller), and one not alerted before is alerted at the join exactly
/// when it sees him or a seer stands within that seer's call, the caller
/// its communicator, and stays so the next step. Returns how many not
/// alerted before the join alerted, and how many it left.
fn the_join_warns_by_the_rule(
    run: &Run,
    before: &Snap,
    join: &Snap,
    after: &Snap,
) -> (usize, usize) {
    let seen: Vec<bool> = (0..4)
        .map(|c| middles(join.chompies[c].pos, join.hero) <= NOTICE_FT[c])
        .collect();
    let seers: Vec<usize> = (0..4)
        .filter(|&s| {
            seen[s] && join.chompies[s].alerted > 0 && join.chompies[s].communicator == Value::Null
        })
        .collect();
    println!(
        "at the join: {:?} ft from him, seen by {:?}",
        join.chompies
            .iter()
            .map(|c| middles(c.pos, join.hero))
            .collect::<Vec<_>>(),
        seers.iter().map(|&s| CHOMPIES[s]).collect::<Vec<_>>()
    );
    assert!(!seers.is_empty(), "the replacement seen at his join");
    let (mut called, mut left) = (0, 0);
    for (c, n) in CHOMPIES.iter().enumerate() {
        if before.chompies[c].alerted > 0 {
            continue;
        }
        let j = &join.chompies[c];
        let callers: Vec<usize> = seers
            .iter()
            .copied()
            .filter(|&s| s != c && ft((join.chompies[s].pos - j.pos).length()) <= CALL_FT[s])
            .collect();
        println!(
            "{n}, not alerted before: {:.2} ft from him, from the seers {:?} ft; alerted {} at the join (communicator {:?})",
            middles(j.pos, join.hero),
            seers
                .iter()
                .map(|&s| (CHOMPIES[s], ft((join.chompies[s].pos - j.pos).length())))
                .collect::<Vec<_>>(),
            j.alerted,
            j.communicator
        );
        assert_eq!(
            j.alerted > 0,
            seen[c] || !callers.is_empty(),
            "{n}: the join's alert by the warning rule"
        );
        if !seen[c] && !callers.is_empty() {
            let by: Vec<Value> = callers
                .iter()
                .map(|&s| Value::Entity(run.placed(CHOMPIES[s]).0))
                .collect();
            assert!(by.contains(&j.communicator), "{n}: called by {by:?}");
        }
        assert_eq!(
            after.chompies[c].alerted, j.alerted,
            "{n}: as the join left it"
        );
        if j.alerted > 0 {
            called += 1;
        } else {
            left += 1;
        }
    }
    (called, left)
}

/// [`a_swap_mid_fight_leaves_the_four_running`]'s swap made before the
/// first alert, so the join's warning rule is held both ways (openspec
/// AH.28: since the pit's intro runs on the way, `Enemy_Chompy(4)` wanders
/// toward (2) from F0 and is called with the rest at F0 + 23, as AH.10's
/// four are, so a join at F0 + 100 finds none asleep on any of 24 seeds).
/// The opening takes him within (2)'s 30 ft at F0 + 8, (2) alone seeing
/// him; joined at F0 + 9, (4) stands just past (2)'s 20 ft call (20.7 ft)
/// and sleeps on while (1) and (3) are called; joined at F0 + 14 it has
/// wandered inside it (19.4 ft) and is called. The generator's seed moves none of it
/// before F0 + 23 (24 seeds, 2026-10-25).
const JOINS: [&[(u32, u32)]; 2] = [&[(9, 1)], &[(14, 1)]];

#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn a_join_wakes_only_whom_the_warning_rule_reaches() {
    println!("load before: {}", load());
    let started = Instant::now();
    let (mut called, mut left) = (0, 0);
    for swaps in JOINS {
        let join = swaps[0].0;
        let (run, snaps, _) = fight_swapping(Script {
            hero_health: Some(200),
            swaps,
            steps: join + 2,
            ..Script::default()
        });
        let at = |k: i64| snaps.iter().find(|s| s.k == k).unwrap();
        let j = i64::from(join);
        let (c, l) = the_join_warns_by_the_rule(&run, at(j - 1), at(j), at(j + 1));
        println!("joined at F0 + {join}: the join alerted {c} not alerted before and left {l}");
        (called, left) = (called + c, left + l);
    }
    assert!(
        called > 0 && left > 0,
        "the joins reach both halves of the rule (called {called}, left {left})"
    );
    println!("{:.2?}; load after: {}", started.elapsed(), load());
}

/// openspec AS.448: a Chompy's idle walks as AH.10 recorded it. In
/// `ah10-main`'s `still-00`, `Enemy_Chompy(2)` stands at its place to F0 +
/// 12, then each frame of its idle turns 3 degrees and speeds up along its
/// facing (its `turn to` and its `move from` itself), 178 to 214 degrees,
/// until it's alerted at F0 + 24. Ours, a step ahead as the snaps count,
/// each step within 1 cm and 0.5 degrees of the record; before it the Chompy
/// stood on, its move from itself answered as done (2.0's rule).
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP and AH.10's recordings; run on the Mac"]
fn a_chompys_idle_turns_and_runs_as_ah10_recorded() {
    println!("load before: {}", load());
    let started = Instant::now();
    let root = env_or_dotenv("GUAC_CAPTURE_DIR").expect("GUAC_CAPTURE_DIR: AH.10's recordings");
    let path = Path::new(&root).join("BLUS30968/ah10-main-1792553632/still-00/chain-records.json");
    let list: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("still-00's records")).unwrap();
    let f0 = list[0]["game_frame"].as_i64().unwrap();
    let records: BTreeMap<i64, &serde_json::Value> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["game_frame"].as_i64().unwrap() - f0, r))
        .collect();
    let theirs = |k: i64| -> (Vec3, f32) {
        let r = records[&k];
        let c = items(r, "chompy")
            .find(|i| i["placement"] == CHOMPIES[1])
            .expect("Enemy_Chompy(2) in the record");
        let p = &c["body"]["position"];
        let f = |i: usize| p[i].as_f64().unwrap() as f32;
        (
            Vec3::new(f(0), f(1), f(2)),
            c["body"]["rotation"][1].as_f64().unwrap() as f32,
        )
    };
    let (_, snaps) = fight(Script {
        steps: 30,
        ..Script::default()
    });
    let mut walked = 0;
    for k in 0..=24i64 {
        let ours = snaps.iter().find(|s| s.k == k - 1).expect("a snap");
        let c = &ours.chompies[1];
        let (at, facing) = theirs(k);
        let off = (c.pos - at).length();
        let turned = (c.facing - facing + 180.0).rem_euclid(360.0) - 180.0;
        println!(
            "F0 + {k}: ours {:?} {:.1}, theirs {at:?} {facing:.1}: {off:.4} m, {turned:.2} deg",
            c.pos, c.facing
        );
        assert!(
            off < 0.01 && turned.abs() < 0.5,
            "F0 + {k}: {off} m, {turned} deg"
        );
        if k > 0 && (at - theirs(k - 1).0).length() > 1e-3 {
            walked += 1;
        }
    }
    assert!(walked >= 10, "its idle walks: {walked} frames");
    println!("{:.2?}; load after: {}", started.elapsed(), load());
}

/// What a standing-still fight from anchor B makes of AH.10's numbers
/// (`ah10-main`'s `still`: the opening, then nothing to F0 + 900): the
/// wake, the calls, each Chompy's sequence, the nips and the bites. Every
/// number the box names, printed and held to AH.10's.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn standing_still_they_wake_close_in_and_bite_as_ah10_recorded() {
    println!("load before: {}", load());
    let started = Instant::now();
    let (_, snaps) = fight(Script {
        steps: 900,
        ..Script::default()
    });
    println!("{} snaps in {:.2?}", snaps.len(), started.elapsed());
    // The wake: within 30 ft of `Enemy_Chompy(2)`, alerted at the next
    // 0.25 s check (AH.10: 14-15 frames on, seen at 27.6-28.4 ft).
    let within = snaps
        .iter()
        .find(|s| middles(s.chompies[1].pos, s.hero) <= 30.0)
        .expect("he comes within 30 ft")
        .k;
    let alert = snaps
        .iter()
        .find(|s| s.chompies.iter().any(|c| c.alerted > 0))
        .expect("an alert");
    let seers: Vec<usize> = (0..4)
        .filter(|&c| {
            alert.chompies[c].alerted == 2 && alert.chompies[c].communicator == Value::Null
        })
        .collect();
    println!(
        "within 30 ft of Enemy_Chompy(2) at F0 + {within}; alerted at F0 + {} ({} frames on), seen by {:?} at {:?} ft",
        alert.k,
        alert.k - within,
        seers.iter().map(|&c| CHOMPIES[c]).collect::<Vec<_>>(),
        seers
            .iter()
            .map(|&c| middles(alert.chompies[c].pos, alert.hero))
            .collect::<Vec<_>>()
    );
    assert!(
        (14..=15).contains(&(alert.k - within)),
        "the next 0.25 s check"
    );
    for &c in &seers {
        let d = middles(alert.chompies[c].pos, alert.hero);
        assert!(d <= NOTICE_FT[c], "{} at {d}", CHOMPIES[c]);
    }
    // The calls: those within 20 ft of a seer among the first three (60 of
    // the fourth) are called, the rest aren't.
    for (c, ch) in alert.chompies.iter().enumerate() {
        let caller = seers
            .iter()
            .map(|&s| (s, ft((alert.chompies[s].pos - ch.pos).length())))
            .filter(|&(s, _)| s != c)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((s, d)) = caller {
            let reach = CALL_FT[s];
            println!(
                "{} {} ft from {}: alerted {} (communicator {:?})",
                CHOMPIES[c], d, CHOMPIES[s], ch.alerted, ch.communicator
            );
            if !seers.contains(&c) {
                assert_eq!(ch.alerted > 0, d <= reach, "{}", CHOMPIES[c]);
            }
        }
    }
    // Each one's sequence.
    let mut notice = Vec::new();
    let mut waits = Vec::new();
    let mut nips = Vec::new();
    // Each nip's entry: the middles then (ft) and whether it walked in (it
    // moved over the step before, the hero still).
    let mut entries: Vec<(f32, bool)> = Vec::new();
    let mut top_speed = 0.0f32;
    let mut top_turn = 0.0f32;
    for (c, name) in CHOMPIES.iter().enumerate() {
        let st = stays(&snaps, c);
        println!(
            "{}: {:?}",
            name,
            st.iter()
                .map(|s| (s.0.clone(), s.1, s.2))
                .collect::<Vec<_>>()
        );
        // The alerted state's wait (substate 1) and notice (substate 2 to
        // 'battle').
        let mut in_wait = None;
        let mut in_notice = None;
        for w in snaps.windows(2) {
            let (a, b) = (&w[0].chompies[c], &w[1].chompies[c]);
            if b.beh.as_deref() == Some("alerted") {
                if a.beh.as_deref() != Some("alerted") {
                    in_wait = Some(w[1].k);
                }
                if a.substate < 2 && b.substate >= 2 {
                    if let Some(s) = in_wait.take() {
                        waits.push((w[1].k - s) as f32 / 60.0);
                    }
                    in_notice = Some(w[1].k);
                }
            }
            if a.beh.as_deref() == Some("alerted")
                && b.beh.as_deref() == Some("battle")
                && let Some(s) = in_notice.take()
            {
                notice.push((w[1].k - s) as f32 / 60.0);
            }
            if b.beh.as_deref() == Some("battle") && a.beh.as_deref() == Some("battle") {
                let across = Vec3::new(b.pos.x - a.pos.x, 0.0, b.pos.z - a.pos.z);
                let speed = ft(across.length()) * 60.0;
                top_speed = top_speed.max(speed);
                let turn = ((b.facing - a.facing + 180.0).rem_euclid(360.0) - 180.0).abs();
                top_turn = top_turn.max(turn);
            }
        }
        // Its nips: entry distance, steps by state tracking, end.
        let mut cur: Option<NipSoFar> = None;
        for w in snaps.windows(2) {
            let (a, b) = (&w[0].chompies[c], &w[1].chompies[c]);
            if b.beh.as_deref() == Some("attack - nip") && a.beh.as_deref() != Some("attack - nip")
            {
                cur = Some((w[1].k, middles(b.pos, w[1].hero), Vec::new(), 0.0));
                let across = Vec3::new(b.pos.x - a.pos.x, 0.0, b.pos.z - a.pos.z);
                let still = (w[1].hero - w[0].hero).length() < 1e-4;
                entries.push((
                    middles(b.pos, w[1].hero),
                    still && ft(across.length()) * 60.0 > 5.0,
                ));
            }
            if let Some((_, _, steps, lunge)) = cur.as_mut() {
                if b.beh.as_deref() == Some("attack - nip") {
                    if steps.last().is_none_or(|l| l.0 != b.state) {
                        steps.push((b.state, w[1].k));
                    }
                    // Across the ground, as AH.10's reader measures it
                    // (`motion10.py`: x and z). That hides the drop in a
                    // lunge's first step AH.136 asks about, there with
                    // AG.60's draws and without: Chompy(3)'s first nip drops
                    // 7.05 cm with AG.60's start scripts off (AH.136's run at
                    // e2b71a43, 36.40 ft/s in space, 33.65 across), 6.83 cm
                    // with them.
                    if b.state == 3 {
                        let d = ft(Vec3::new(b.pos.x - a.pos.x, 0.0, b.pos.z - a.pos.z).length())
                            * 60.0;
                        *lunge = lunge.max(d);
                    }
                } else {
                    let (start, dist, steps, lunge) = cur.take().unwrap();
                    nips.push((c, start, w[1].k, dist, steps, lunge));
                }
            }
        }
    }
    println!("alerted waits {waits:?} s; notices {notice:?} s");
    println!("battle: top speed {top_speed:.2} ft/s, top turn {top_turn:.2} deg a frame");
    for n in &nips {
        println!(
            "{} nip F0+{}..F0+{}: entered at {:.2} ft between middles; steps {:?}; lunge top {:.1} ft/s",
            CHOMPIES[n.0], n.1, n.2, n.3, n.4, n.5
        );
    }
    assert!(
        !waits.is_empty() && waits.iter().all(|w| (0.0..=0.51).contains(w)),
        "{waits:?}"
    );
    // AH.10's notice is 0.748-0.769 s, 45-46 frames: its clip (0.767 s)
    // less the two frames a script sees it over early (AH.55).
    assert!(
        !notice.is_empty() && notice.iter().all(|n| (0.748..=0.769).contains(n)),
        "{notice:?}"
    );
    assert!(top_speed <= 20.0 + 0.05 && top_speed > 15.0, "{top_speed}");
    assert!((11.9..=12.0 + 1e-3).contains(&top_turn), "{top_turn}");
    assert!(!nips.is_empty());
    // Walking in, a nip starts at AH.10's 13.9-15.5 ft between middles (the
    // review's reading of the 20 `still` drives, 102 entries). Since the
    // pit's intro runs on the way (AH.28) (4) is called with the rest at the
    // first alert, as AH.10's is, and (2)'s second nip enters at 15.85 ft,
    // 0.35 ft past AH.10's: the band takes it, a note on AH.28.
    let walked: Vec<f32> = entries.iter().filter(|e| e.1).map(|e| e.0).collect();
    println!("nips entered walking in at {walked:?} ft");
    assert!(
        !walked.is_empty() && walked.iter().all(|d| (13.9..=15.9).contains(d)),
        "{walked:?}"
    );
    // The lunge's top speed, AH.10's 33.7-34.2 ft/s (35 set, slowed by the
    // velocity model).
    let lunge = nips.iter().map(|n| n.5).fold(0.0f32, f32::max);
    assert!((33.0..=34.2).contains(&lunge), "lunge top {lunge}");
    // A nip's steps: 1 windup, 2 hold, 3 lunge, 10 recovery, each counted
    // to the step the next starts (AH.10's recordings by the review's
    // reading: 18-19 frames, 18-19, up to 0.419 s at 34 ft/s, 32-33 frames
    // to the nip's last frame, 0.530-0.561 s; AH.10's note's recovery,
    // 0.548-0.578 s, counts to 'battle', a frame more). A lunge that bites
    // nothing runs its script's 0.4 s timer out: the first tick its clock
    // reaches it, 24 steps here; AH.10's ten still drives' 165 unbitten
    // lunges took 24 records (104) or 25 (61), 0.398-0.4185 s on the
    // oracle's frame times (AH.59: its 0.418 is a frame there, not the
    // order's).
    let mut unbitten = 0;
    for n in &nips {
        let steps = &n.4;
        let dur = |s: i32| {
            let i = steps.iter().position(|x| x.0 == s)?;
            let end = steps.get(i + 1).map_or(n.2, |x| x.1);
            Some((end - steps[i].1) as f32 / 60.0)
        };
        let (w, h, l, r) = (dur(1), dur(2), dur(3), dur(10));
        println!("  windup {w:?} hold {h:?} lunge {l:?} recovery {r:?}");
        // AH.10's windup 0.298-0.319 s, 18-19 frames: its clip (1/3 s)
        // less the two frames a script sees it over early (AH.55); its hold
        // the same, a timer.
        if let Some(w) = w {
            assert!((0.298..=0.319).contains(&w), "windup {w}");
        }
        if let Some(h) = h {
            assert!((0.298..=0.321).contains(&h), "hold {h}");
        }
        if let Some(l) = l {
            let bit = snaps
                .iter()
                .any(|s| s.k >= n.1 && s.k < n.2 && s.chompies[n.0].bitten > 0);
            if bit {
                assert!(l < 0.4 + 1e-6, "a bite ends it: lunge {l}");
            } else {
                unbitten += 1;
                assert!((l - 0.4).abs() < 1e-6, "its timer out: lunge {l}");
            }
        }
        // The recovery waits out its clip (slot 25, 0.567 s) less its last
        // two frames (AH.55): AH.10's 32-33 frames, 0.530-0.561 s.
        if let Some(r) = r {
            assert!((0.530..=0.561).contains(&r), "recovery {r}");
        }
    }
    assert!(unbitten > 0, "a lunge that bit nothing");
    // The next windup 2 s or more after a nip ends.
    for (c, name) in CHOMPIES.iter().enumerate() {
        let mine: Vec<_> = nips.iter().filter(|n| n.0 == c).collect();
        for w in mine.windows(2) {
            let gap = (w[1].1 - w[0].2) as f32 / 60.0;
            println!("  {name} next windup {gap:.3} s after");
            assert!(gap >= 1.99, "{gap}");
        }
    }
    // Bites: each a hurt of 11 to 14; what standing still to F0 + 900 cost.
    let mut bites = Vec::new();
    for w in snaps.windows(2) {
        let lost = w[0].health - w[1].health;
        if lost > 0.0 {
            bites.push((w[1].k, lost));
        }
    }
    let cost = snaps[0].health - snaps.last().unwrap().health;
    println!("bites {bites:?}; standing still to F0 + 900 cost {cost}");
    // AH.10: standing still to F0 + 900 cost 73-104 over its 20 drives,
    // four Chompies at him in each; 50 in `still_p1` (the opening a flip
    // late, four) and 89 in `still_p2` (two late, three). Three come at him
    // here (anchor B's wander for (2) isn't set), and since AH.19 a bite's
    // push carries him the original's 3 m clear, so it costs what three
    // make of it: 4-8 bites of 11-14, so 44 at the least (four here since
    // AH.55's clip ends, 49) and the 22 drives' 104 at the most.
    assert!(!bites.is_empty(), "no bite landed");
    assert!((4..=8).contains(&bites.len()), "{bites:?}");
    assert!((44.0..=104.0).contains(&cost), "{cost}");
    let (limits, read) = ah10_limits();
    assert_eq!(read, 40);
    let stalled = stalls(&snaps, &limits);
    println!("stalls against AH.10's {read} drives: {stalled:?}");
    assert!(stalled.is_empty());
    // A bite takes 11-14, two in one step 22-28 (AH.10's 26 and 25).
    assert!(
        bites
            .iter()
            .all(|b| (11.0..=14.0).contains(&b.1) || (22.0..=28.0).contains(&b.1)),
        "{bites:?}"
    );
    println!("load after: {}", load());
}

/// AT.9: on the interface's model, the standing-still fight's bites each
/// put a number up by him (`Combat - Spawn Damage Number` clones
/// `Generic_Text`) that its own scripts take off again: by F0 + 900 every
/// text clone made after the join taken off and none left awake, every
/// member on the model, nothing asked of what holds no sprite. The join is
/// the run's own (seeded, so the same sprites as a join alone makes).
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn a_bites_number_goes_with_its_bite_on_the_interfaces_model() {
    println!("load before: {}", load());
    let setup = Setup {
        interface: true,
        ..Setup::default()
    };
    let (joined, _) = joined_with(Mode::Strict, setup);
    let at_join = joined.world.interface().unwrap().model().len();
    let (run, snaps) = fight(Script {
        steps: 900,
        interface: true,
        ..Script::default()
    });
    let drops: Vec<(i64, f32)> = snaps
        .windows(2)
        .filter(|w| w[0].health > w[1].health)
        .map(|w| (w[1].k, w[0].health - w[1].health))
        .collect();
    let bites = drops.len();
    println!("his health's drops (step, lost): {drops:?}");
    let k = run.world.interface().expect("the run holds the model");
    assert!(k.strays().is_empty(), "strays: {:?}", k.strays());
    assert!(k.unknown().is_empty(), "unknown: {:?}", k.unknown());
    let m = k.model();
    let numbers = |ids: &[guac_interface::SpriteId]| {
        ids.iter()
            .filter(|&&id| {
                let s = m.sprite(id);
                id.0 as usize >= at_join
                    && s.name == "Generic_Text"
                    && s.cloned_from != guac_interface::sprite::Source::None
            })
            .count()
    };
    let (awake, gone) = (numbers(m.active()), numbers(m.removed()));
    println!(
        "{bites} bites; numbers made after the join: {gone} taken off, {awake} awake; {} sprites at the join, {} at the end, {} instances awake; load after: {}",
        at_join,
        m.len(),
        k.instances().len(),
        load()
    );
    assert!(bites > 0, "no bite landed");
    assert!(gone > 0, "no bite's number made");
    assert_eq!(awake, 0, "a bite's number left over");
}

/// AH.10's limits for the stall detector: over its recordings
/// (`ah10-main-1792553632`'s 20 `still` and 20 `fight` drives), each stay
/// of a Chompy's or Norticus' in one behaviour with a change on both
/// sides, its behaviour's longest by the names each drive's `chain.json`
/// resolves, a frame and a half over (whole frames, and a roll's top);
/// and how many
/// drives it read.
fn ah10_limits() -> (Vec<StallLimit>, usize) {
    ah10_limits_from(&["ah10-main-1792553632"], |_| true)
}

/// [`ah10_limits`] over the drives in AH.10's capture folders `folders`
/// that `keep` takes, by name (AH.19: the stun and eruption stagings give
/// a stunned Chompy's 'disabled').
fn ah10_limits_from(folders: &[&str], keep: impl Fn(&str) -> bool) -> (Vec<StallLimit>, usize) {
    let root = env_or_dotenv("GUAC_CAPTURE_DIR").expect("GUAC_CAPTURE_DIR: AH.10's recordings");
    let mut dirs: Vec<PathBuf> = Vec::new();
    for f in folders {
        let main = Path::new(&root).join("BLUS30968").join(f);
        dirs.extend(
            std::fs::read_dir(&main)
                .unwrap_or_else(|e| panic!("{}: {e}", main.display()))
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.join("chain-records.json").is_file())
                .filter(|p| keep(&p.file_name().unwrap().to_string_lossy())),
        );
    }
    dirs.sort();
    let json = |p: PathBuf| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap()
    };
    let mut longest: BTreeMap<(String, String), i64> = BTreeMap::new();
    for dir in &dirs {
        let chain = json(dir.join("chain.json"));
        let names = &chain["resolved"]["behaviours"];
        let records = json(dir.join("chain-records.json"));
        let mut stays: BTreeMap<String, Vec<(Option<String>, i64)>> = BTreeMap::new();
        for rec in records.as_array().into_iter().flatten() {
            let frame = rec["game_frame"].as_i64().unwrap();
            for it in rec["items"].as_array().into_iter().flatten() {
                if !matches!(it["kind"].as_str(), Some("chompy" | "norticus")) {
                    continue;
                }
                let b = it["behaviour"].as_i64().filter(|&a| a != 0).map(|a| {
                    names[a.to_string()]
                        .as_str()
                        .unwrap_or_else(|| panic!("{}: behaviour {a} unnamed", dir.display()))
                        .to_lowercase()
                });
                let s = stays
                    .entry(it["placement"].as_str().unwrap().to_owned())
                    .or_default();
                if s.last().is_none_or(|l| l.0 != b) {
                    s.push((b, frame));
                }
            }
        }
        for (placement, s) in stays {
            for w in s.windows(2).skip(1) {
                if let Some(b) = &w[0].0 {
                    let e = longest.entry((placement.clone(), b.clone())).or_insert(0);
                    *e = (*e).max(w[1].1 - w[0].1);
                }
            }
        }
    }
    let limits = longest
        .into_iter()
        .map(|((placement, behaviour), frames)| StallLimit {
            placement,
            behaviour,
            // A frame and a half over: whole frames counted, and a stay
            // with a roll in it can run a frame past the drives' longest
            // (AH.20: a Chompy's alert, its wait a roll up to 0.5 s, 76
            // steps against AH.10's longest 75 frames).
            longest_stay: (frames as f32 + 1.5) / 60.0,
        })
        .collect();
    (limits, dirs.len())
}

/// The stall detector over a run's snaps: each Chompy's and Norticus'
/// behaviour each step against AH.10's longest stays.
fn stalls(snaps: &[Snap], limits: &[StallLimit]) -> Vec<Stall> {
    let mut detector = StallDetector::new(limits.iter().cloned());
    let mut out = Vec::new();
    for s in snaps {
        let now = s.k as f32 / 60.0;
        for (c, ch) in s.chompies.iter().enumerate() {
            let b = if ch.gone { None } else { ch.beh.as_deref() };
            out.extend(detector.observe(now, CHOMPIES[c], b));
        }
        let b = if s.norticus.2 {
            None
        } else {
            s.norticus.0.as_deref()
        };
        out.extend(detector.observe(now, NORTICUS, b));
    }
    out
}

/// AH.10's `fight` from anchor B (a lob, South, at F0 + 90 and an
/// eruption, West, at F0 + 160, his face toward `Enemy_Chompy(2)`), an
/// eruption every 2 s from F0 + 700 for the fourth, to the end of
/// Norticus' part, the level's props standing by their actors: each one
/// beaten gone 0.8 s on, Norticus' scene the frame the last is gone with
/// the hero set before him, the controller removed, then the scene ending
/// from his own script (openspec AH.56: the cutscene system's pan held 3 s,
/// its end setting `Cutscene State` back to 0), his camera target taken off
/// with it, the spike gate lowering on its next check of that and Norticus
/// walking through it into the cave mouth in 2 s. Strict throughout, and
/// the stall detector clean against AH.10's drives.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP and AH.10's recordings; run on the Mac"]
fn the_fight_ends_with_norticus_walking_into_the_cave() {
    println!("load before: {}", load());
    let (limits, read) = ah10_limits();
    println!("AH.10's {read} drives: limits {limits:?}");
    assert_eq!(read, 40);
    let started = Instant::now();
    let (run, snaps) = fight(Script {
        lob: Some(90),
        erupt: Some(160),
        erupt_every: Some(700),
        props: true,
        steps: 1450,
        ..Script::default()
    });
    println!("{} snaps in {:.2?}", snaps.len(), started.elapsed());
    let mut last_gone = None;
    for (c, name) in CHOMPIES.iter().enumerate() {
        let st = stays(&snaps, c);
        println!(
            "{}: {:?}",
            name,
            st.iter()
                .map(|s| (s.0.clone(), s.1, s.2))
                .collect::<Vec<_>>()
        );
        let death = st
            .iter()
            .find(|s| s.0.as_deref() == Some("death"))
            .unwrap_or_else(|| panic!("{} beaten", name));
        let gone = death.2.expect("gone");
        println!(
            "  {} beaten at F0 + {}, gone {} steps ({:.3} s) on",
            name,
            death.1,
            gone - death.1,
            (gone - death.1) as f32 / 60.0
        );
        // AH.10: 0.80-0.83 s (48-50 frames).
        assert!((48..=50).contains(&(gone - death.1)), "{}", gone - death.1);
        last_gone = last_gone.max(Some(gone));
    }
    let last_gone = last_gone.unwrap();
    let norticus: Vec<(Option<String>, i64)> = snaps.iter().fold(Vec::new(), |mut v, s| {
        let b = if s.norticus.2 {
            Some("(gone)".to_owned())
        } else {
            s.norticus.0.clone()
        };
        if v.last().is_none_or(|l: &(Option<String>, i64)| l.0 != b) {
            v.push((b, s.k));
        }
        v
    });
    println!("Norticus: {norticus:?}");
    let at = |name: &str| {
        norticus
            .iter()
            .find(|n| n.0.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("Norticus' {name}: {norticus:?}"))
            .1
    };
    let (go, advance, end) = (at("cutscene go"), at("advance with player"), at("end"));
    let controller_gone = snaps
        .iter()
        .find(|s| s.k > 0 && s.controller.is_none())
        .expect("the controller removed")
        .k;
    let snap = |k: i64| snaps.iter().find(|s| s.k == k).unwrap();
    for w in snaps.windows(2) {
        if (w[1].hero - w[0].hero).length() > 1.0 {
            println!(
                "the hero set at F0 + {}: {:?} -> {:?}",
                w[1].k, w[0].hero, w[1].hero
            );
        }
    }
    let hero = snap(go + 1).hero;
    let mouth = snap(end).norticus.1;
    // His walk from 'advance with player' (AH.10: moving 9 frames in,
    // gaining 1.33 ft/s a frame to his velocity's 30 ft/s; 'End' 121 frames
    // in at x 15.80-15.85, z -29.88 to -29.89).
    let walk: Vec<f32> = (advance..end)
        .map(|k| {
            let (a, b) = (snap(k).norticus.1, snap(k + 1).norticus.1);
            ft(Vec3::new(b.x - a.x, 0.0, b.z - a.z).length()) * 60.0
        })
        .collect();
    let first = walk.iter().position(|v| *v > 0.01);
    assert_eq!(first, Some(8), "moving the 9th step in");
    println!(
        "Norticus' walk: moving {first:?} steps in, then {:?} ft/s, top {:.2}",
        first.map(|f| walk[f..(f + 8).min(walk.len())].to_vec()),
        walk.iter().copied().fold(0.0f32, f32::max)
    );
    println!(
        "last gone F0 + {last_gone}; the controller removed F0 + {controller_gone}; 'cutscene go' \
         F0 + {go}, the hero at ({:.3}, {:.3}) a step on; 'advance with player' {} steps on; 'end' {} \
         steps ({:.3} s) after that at ({:.3}, {:.3}); gone {:?}",
        hero.x,
        hero.z,
        advance - go,
        end - advance,
        (end - advance) as f32 / 60.0,
        mouth.x,
        mouth.z,
        norticus
            .iter()
            .find(|n| n.0.as_deref() == Some("(gone)"))
            .map(|n| n.1 - end)
    );
    // AH.10: 'Cutscene Go' the frame the last is gone, the controller
    // removed the next (the tick order the placements woke in); the hero
    // set as the scene's first tick runs, the step after it's current.
    assert_eq!(go, last_gone);
    assert_eq!(controller_gone, last_gone + 1);
    let hero = snap(go + 1).hero;
    assert!(
        (hero.x - 0.94).abs() < 0.01 && (hero.z + 17.65).abs() < 0.01,
        "{hero:?}"
    );
    // The scene's end from his own script: the pan's 3 s hold (AH.10's 300
    // frames also wait on the line's voice, which plays nothing here), then
    // the gate (`lower spikes` on its 0.5 s check of the camera target; AH.10
    // 9-15 frames after advancing).
    assert!((170..=310).contains(&(advance - go)), "{}", advance - go);
    let lower = run
        .vm
        .placement_of(run.placed("Spike_Gate_Wooden_Template(1)").0)
        .and_then(|id| run.vm.behaviour(id))
        .map(str::to_owned);
    println!("the gate at the end: {lower:?}");
    assert_eq!(
        lower.as_deref(),
        Some("spikes in down position - wait to be raised")
    );
    // AH.10: 'End' 121 frames on in all 20 fights, at x 15.80-15.85 and z
    // -29.880 to -29.894; his gone 0.47-0.50 s after it, the slide of his
    // alpha over 0.5 s to 0 (AH.19's slides over time; the review's reader:
    // 27-30 frames).
    assert_eq!(end - advance, 121);
    assert!((15.79..=15.86).contains(&mouth.x), "{mouth:?}");
    assert!((-29.90..=-29.87).contains(&mouth.z), "{mouth:?}");
    let gone = norticus
        .iter()
        .find(|n| n.0.as_deref() == Some("(gone)"))
        .map(|n| n.1 - end)
        .expect("he goes");
    assert!((27..=30).contains(&gone), "{gone}");
    let stalled = stalls(&snaps, &limits);
    println!("stalls: {stalled:?}");
    assert!(stalled.is_empty());
    let woken: Vec<&str> = run.world.woken.iter().map(|w| w.name.as_str()).collect();
    println!("woken off the whitelist: {woken:?}; load after: {}", load());
}

thread_local! {
    /// What a fight's scene lines did ([`norticus_scene`]), step by step.
    static LINES: std::cell::RefCell<Lines> = std::cell::RefCell::new(Lines::default());
}

/// The standing fight to Norticus' scene's end, strict, with the props and
/// the interface's model and, asked, the sounds part (openspec AT.44,
/// AR.17): his states with their first steps from F0, his scene's line on
/// the model and the voices it started, and the sound clock at F0.
struct NorticusScene {
    states: Vec<(Option<String>, i64)>,
    lines: Lines,
    f0_clock: u64,
}

fn norticus_scene(sounds: bool) -> NorticusScene {
    fn each(run: &mut Run, f: i64) {
        LINES.with(|l| l.borrow_mut().record(run));
        if f == 0 {
            F0_CLOCK.with(|c| c.set(run.world.sound_clock()));
        }
    }
    thread_local! {
        static F0_CLOCK: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    LINES.with(|l| *l.borrow_mut() = Lines::default());
    let (_, snaps) = fight(Script {
        lob: Some(90),
        erupt: Some(160),
        erupt_every: Some(700),
        props: true,
        sounds,
        interface: true,
        steps: 1450,
        each: Some(each),
        ..Script::default()
    });
    let states = snaps.iter().fold(Vec::new(), |mut v, s| {
        if v.last()
            .is_none_or(|l: &(Option<String>, i64)| l.0 != s.norticus.0)
        {
            v.push((s.norticus.0.clone(), s.k));
        }
        v
    });
    let mut lines = LINES.with(|l| l.borrow().clone());
    let f0_clock = F0_CLOCK.with(std::cell::Cell::get);
    // The scene's own: the pit's intro's line came before F0.
    lines.boxes.retain(|b| u64::from(b.made) >= f0_clock);
    println!(
        "Norticus {states:?}; boxes from F0 {:?}; voices {:?}; F0 at sound clock {f0_clock}",
        lines.boxes, lines.voices
    );
    NorticusScene {
        states,
        lines,
        f0_clock,
    }
}

impl NorticusScene {
    /// The step from F0 his state `name` begins.
    fn at(&self, name: &str) -> i64 {
        self.states
            .iter()
            .find(|n| n.0.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("Norticus' {name}: {:?}", self.states))
            .1
    }

    /// A step from F0 as the run's step (the sound clock's, the step the
    /// tracker records).
    fn step(&self, f: i64) -> i64 {
        self.f0_clock as i64 + f
    }
}

/// openspec AT.44: Norticus' line in his scene, on the interface's model,
/// its sounds left out. The scene's `Add Dialogue` hands the cutscene a
/// lone string and sound, a set of one each: a dialogue box built as the
/// scene goes, the backdrop on its container, his portrait and the text
/// box holding the line, taken off before he advances. Strict, nothing
/// stopped (the fight panics on a stop).
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn norticus_line_is_a_dialogue_box_on_the_model() {
    println!("load before: {}", load());
    let started = Instant::now();
    let n = norticus_scene(false);
    println!("in {:.1?}; load after: {}", started.elapsed(), load());
    let (go, advance) = (n.at("cutscene go"), n.at("advance with player"));
    let [line] = n.lines.boxes.as_slice() else {
        panic!("one line from F0: {:?}", n.lines.boxes);
    };
    assert_eq!(line.portrait.as_deref(), Some("Norticus"));
    assert!(line.letters > 5, "the line set: {line:?}");
    let made = line.made as i64;
    assert!(
        (n.step(go) - 2..=n.step(go) + 3).contains(&made),
        "made as the scene goes (F0 + {go}): {line:?}"
    );
    let gone = line.gone.expect("taken off") as i64;
    assert!(gone < n.step(advance), "{line:?}");
}

/// openspec AR.17: Norticus' scene with its sounds. The dialogue UI starts
/// his line's voice as his box goes up, on him, and the scene waits on it
/// before he advances: 'cutscene go' to 'advance with player' 298 steps,
/// against AH.10's 300 frames in all 20 fights, where it ran 183 with his
/// line silent.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn norticus_scene_voices_his_line_and_waits_on_it() {
    println!("load before: {}", load());
    let started = Instant::now();
    let n = norticus_scene(true);
    println!("in {:.1?}; load after: {}", started.elapsed(), load());
    let (go, advance) = (n.at("cutscene go"), n.at("advance with player"));
    let line = n
        .lines
        .voices
        .iter()
        .find(|v| v.sound.starts_with("vo_norticus_lvl213_igc03"))
        .unwrap_or_else(|| panic!("his line voiced: {:?}", n.lines.voices));
    assert_eq!(line.actor, NORTICUS);
    let [b] = n.lines.boxes.as_slice() else {
        panic!("one box from F0: {:?}", n.lines.boxes);
    };
    assert!(
        (line.started as i64 - b.made as i64).abs() <= 1,
        "started as his box goes up: {line:?} {b:?}"
    );
    let ended = line.ended.expect("ended") as i64;
    let frames = (line.length * 60.0).round() as i64;
    assert!(
        (ended - line.started as i64 - frames).abs() <= 1,
        "played to its end: {line:?}"
    );
    println!(
        "his line {} on {}, F0 + {} for {:.3} s (built {:.3} s); 'cutscene go' F0 + {go}, \
         'advance with player' {} steps on (AH.10: 300)",
        line.sound,
        line.actor,
        line.started as i64 - n.f0_clock as i64,
        line.length,
        line.built,
        advance - go
    );
    assert!(
        (295..=305).contains(&(advance - go)),
        "AH.10: 300; ours {}",
        advance - go
    );
}

/// The fight above with its sounds (openspec AR.9, AR.12): every start of a
/// sound the book gives audio for plays its recording on the game clock,
/// Eruptor's throws and eruptions and the Chompies' bites among them, and
/// Norticus' scene waits on what it waits on with them playing; what
/// played, on whom and when, and the scene's steps against AH.10's 300.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn the_fight_with_its_sounds_plays_and_norticus_scene_waits_on_them() {
    println!("load before: {}", load());
    let started = Instant::now();
    let (run, snaps) = fight(Script {
        lob: Some(90),
        erupt: Some(160),
        erupt_every: Some(700),
        props: true,
        sounds: true,
        steps: 1450,
        ..Script::default()
    });
    println!("{} snaps in {:.2?}", snaps.len(), started.elapsed());
    let w = &run.world;
    let chompies: Vec<u64> = CHOMPIES.iter().map(|n| run.placed(n).0).collect();
    let mut by_name: BTreeMap<String, (usize, u64, u64)> = BTreeMap::new();
    for e in w.sounds_ended() {
        let n = e.name.clone().unwrap_or_default();
        let r = by_name
            .entry(n)
            .or_insert((0, e.started, e.ended - e.started));
        r.0 += 1;
    }
    println!(
        "sounds started {}, playing at the end {}, ended kept {}, refused kept {}",
        w.sounds_started(),
        w.plays().len(),
        w.sounds_ended().count(),
        w.sounds_refused().count()
    );
    for (n, (count, first, steps)) in &by_name {
        println!("  {n}: {count} ended, the first started at frame {first}, {steps} frames");
    }
    for r in w.sounds_refused() {
        println!("  refused {:?} at {}: {}", r.name, r.at, r.why);
    }
    for p in w.plays() {
        let s = &w.sequences()[p.sequence as usize];
        println!(
            "  playing {:?} on {:#x} from frame {}, {:.2} of {:.2} s",
            p.name, s.actor, p.started, s.time, p.length
        );
    }
    let on = |actors: &[u64]| {
        w.sequences()
            .iter()
            .filter(|s| actors.contains(&s.actor) && s.length > 0.0)
            .filter(|s| matches!(s.template, guac_script::Value::Object(_)))
            .count()
    };
    println!("sound copies on the Chompies {}", on(&chompies));
    let norticus: Vec<(Option<String>, i64)> = snaps.iter().fold(Vec::new(), |mut v, s| {
        if v.last()
            .is_none_or(|l: &(Option<String>, i64)| l.0 != s.norticus.0)
        {
            v.push((s.norticus.0.clone(), s.k));
        }
        v
    });
    let at = |name: &str| {
        norticus
            .iter()
            .find(|n| n.0.as_deref() == Some(name))
            .map(|n| n.1)
    };
    let (go, advance) = (at("cutscene go"), at("advance with player"));
    println!(
        "Norticus: {norticus:?}; 'cutscene go' F0 + {go:?}, 'advance with player' {:?} steps on (AH.10: 300); load after: {}",
        go.zip(advance).map(|(g, a)| a - g),
        load()
    );
    // The members the run reaches with its sounds playing, against AH.34's
    // ceiling as AG.28 raised it (openspec AR.10), and the sounds' among them.
    let reached = run.vm.reached();
    let mut sound_members: Vec<String> = reached
        .iter()
        .map(|m| run.vm.config().members.name(*m))
        .filter(|n| {
            n.starts_with("soundinfo.")
                || n.starts_with("clonedsequence.")
                || n == "actorinfo.playing sounds"
        })
        .collect();
    sound_members.sort();
    println!(
        "members reached {}, the sounds' {sound_members:?}",
        reached.len()
    );
    assert!(w.sounds_started() > 0, "the fight plays sounds");
    assert!(
        reached.len() <= 325,
        "past AG.28's ceiling: {}",
        reached.len()
    );
}

/// openspec AR.22: the first fight's combat watcher hands the music to the
/// victory stinger, as AR.16's oracle reads from anchor B have it
/// (`captures/BLUS30968/ar16-fight-music-*`, every 90 flips: `watching` at
/// F0; still at flip 258, 19.30 s active, inactive by 348 at 19.59 s, so
/// 17 flips on, its behaviour none from then; the music controller's
/// current music the stinger at every read from flip 438 to 888, not at
/// 348). Its `watching` sets `victory` once every enemy it watches is gone,
/// then its own activation range to 0, so the activity rule puts it to
/// sleep and its SHUTDOWN, run by the shutdown queue, asks for
/// `mu_213_combat_stinger_percussion` on the music's beat. Ours: asleep
/// within two steps of the last of the four going, the stinger asked at
/// its shutdown and the current music from 73 to 163 steps on (the
/// oracle's window from its flip 275), still to the run's end.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn the_first_fights_watcher_hands_the_music_to_the_stinger() {
    println!("load before: {}", load());
    let (_, snaps) = fight(Script {
        lob: Some(90),
        erupt: Some(160),
        erupt_every: Some(700),
        props: true,
        sounds: true,
        steps: 1450,
        ..Script::default()
    });
    let (book, stems) = sound_part();
    let named =
        |o: Option<Obj>| o.and_then(|o| book.sound(stems.get(&o.unit)?, o.index)?.name.clone());
    let at = |k: i64| snaps.iter().find(|s| s.k == k).expect("a snap there");
    let first = |f: &dyn Fn(&Snap) -> bool| snaps.iter().find(|s| f(s)).map(|s| s.k);
    const STINGER: &str = "mu_213_combat_stinger_percussion";
    let last_gone = first(&|s| s.chompies.iter().all(|c| c.gone)).expect("the four beaten");
    let asleep = first(&|s| s.watcher.1).expect("the watcher sleeps");
    let asked = first(&|s| s.tracks.iter().any(|t| t.0 == STINGER)).expect("the stinger asked");
    let heard = first(&|s| s.tracks.iter().any(|t| t.0 == STINGER && t.1 > 0.0));
    let current =
        first(&|s| named(s.music).as_deref() == Some(STINGER)).expect("the stinger current");
    println!(
        "the four gone at F0 + {last_gone}; the watcher asleep at {asleep} ({:?}); the stinger asked at {asked}, playing from {heard:?}, current from {current} ({} on); load after: {}",
        at(asleep).watcher.0,
        current - asleep,
        load()
    );
    for k in [0, 400, 900, 1449] {
        println!(
            "  F0 + {k}: watcher {:?}, current {:?}, playing {:?}",
            at(k).watcher,
            named(at(k).music),
            at(k).tracks
        );
    }
    assert_eq!(at(0).watcher, (Some("watching".to_owned()), false));
    assert!(
        (last_gone..=last_gone + 2).contains(&asleep),
        "asleep at {asleep}, the four gone at {last_gone}"
    );
    assert_eq!(at(asleep).watcher.0, None, "its SHUTDOWN ran");
    assert_eq!(asked, asleep, "its SHUTDOWN asks for the stinger");
    assert!(
        (73..=163).contains(&(current - asleep)),
        "the stinger current {} steps on",
        current - asleep
    );
    // Still the stinger to the run's end, at three steps past it (at F0 +
    // 400, 900 and 1,449 while the four went by F0 + 270; since AT.44's
    // route waits out the pit's voiced intro before anchor B, F0 holds
    // anchor B's state, and with the sounds `Enemy_Chompy(4)` misses the
    // call there, AH.140's hazard, the four going later).
    let end = snaps.last().expect("snaps").k;
    for k in [current + 50, (current + end) / 2, end] {
        assert_eq!(at(k).watcher, (None, true), "F0 + {k}");
        assert_eq!(named(at(k).music).as_deref(), Some(STINGER), "F0 + {k}");
    }
}

/// The members the fight reaches from the join to the end of Norticus'
/// part (the run above, 1,930 steps past the join, strict: it halts on any
/// member it asks
/// a value of that isn't modelled): each one asked registered, the rest
/// reached only on a path through nothing; the count against AH.34's
/// ceiling.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn the_members_the_fight_reaches_stay_under_the_ceiling() {
    println!("load before: {}", load());
    let (run, snaps) = fight(Script {
        lob: Some(90),
        erupt: Some(160),
        erupt_every: Some(700),
        steps: 1450,
        ..Script::default()
    });
    assert!(snaps.len() > 600);
    let name = |m: &MemberId| run.vm.config().members.name(*m);
    let registered = |m: &MemberId| {
        INIT_CHAIN
            .iter()
            .chain(HERO_MEMBERS)
            .chain(CREATURES)
            .chain(COMBAT)
            .chain(LOOP)
            .chain(FIGURE)
            .chain(CAMERA)
            .chain(WALKERS)
            .chain(ROUTE_MEMBERS)
            .chain(guac_script::members::LEVEL_UP)
            .chain(guac_script::members::LEVELS)
            .chain(guac_script::members::SOUNDS)
            .chain(guac_script::members::MUSIC)
            .any(|r| MemberId::named(r.namespace, r.name) == *m)
            || guac_script::Builtin::of(*m).is_some()
    };
    let reached = run.vm.reached();
    let asked: Vec<&MemberId> = reached
        .iter()
        .filter(|m| run.vm.uses().contains_key(*m))
        .collect();
    let mut through_nothing: Vec<String> = reached
        .iter()
        .filter(|m| !run.vm.uses().contains_key(*m) && !registered(m))
        .map(name)
        .collect();
    through_nothing.sort();
    let mut theirs: Vec<String> = asked
        .iter()
        .filter(|m| {
            CREATURES
                .iter()
                .any(|r| MemberId::named(r.namespace, r.name) == ***m)
        })
        .map(|m| name(m))
        .collect();
    theirs.sort();
    let past: Vec<String> = asked
        .iter()
        .filter(|m| !registered(m))
        .map(|m| name(m))
        .collect();
    println!(
        "{} steps; members reached {} ({} the VM's own), {} asked a value, {} of them the \
         fight's new rows {theirs:?}; reached only through nothing: {through_nothing:?}",
        run.steps,
        reached.len(),
        reached
            .iter()
            .filter(|m| guac_script::Builtin::of(**m).is_some())
            .count(),
        asked.len(),
        theirs.len()
    );
    // A dev aid: `AH21_MEMBERS_OUT=<file outside the tree>` writes every
    // member reached by name, to set beside another root's.
    if let Ok(out) = std::env::var("AH21_MEMBERS_OUT") {
        let mut all: Vec<String> = reached.iter().map(name).collect();
        all.sort();
        std::fs::write(out, all.join("\n")).unwrap();
    }
    println!("load after: {}", load());
    assert!(past.is_empty(), "{past:?}");
    // AG.28's camera volumes and activator raise AH.34's ceiling by one.
    assert!(
        reached.len() <= 325,
        "past AG.28's ceiling: {}",
        reached.len()
    );
}

/// A development probe: each clip's loop length, frames and frame time on
/// the Chompy's palette (slots 11, 20-25) and Eruptor's (20, 21, 32).
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; a probe"]
fn probe_clip_lengths() {
    let dump = dump();
    let usr = dump.join("PS3_GAME/USRDIR");
    let part: Vec<Vec<u8>> = ARCHIVES
        .iter()
        .map(|(a, _)| guac_extract::scripts::entry(&usr, a).unwrap())
        .collect();
    let igz = Igz::parse(&part[LEVEL as usize]).unwrap();
    let palettes = levels::palettes(&igz, levels::LEVELS[0], identity())
        .unwrap()
        .ir;
    let show = |p: &guac_ir::palette::Palette, slots: &[u16]| {
        for &s in slots {
            if let Some(e) = p.get(s)
                && let guac_ir::palette::SlotEntry::Clip { clip, .. } = &e.entry
            {
                println!(
                    "{} slot {s}: {} duration {} frames {} frame {} ({} x frame = {}, (frames-1) x frame = {})",
                    p.owner,
                    clip.name,
                    clip.duration,
                    clip.frames,
                    clip.frame_duration,
                    clip.frames,
                    clip.frames as f32 * clip.frame_duration,
                    (clip.frames as f32 - 1.0) * clip.frame_duration
                );
            }
        }
    };
    for p in &palettes.palettes {
        if p.owner.contains("ChompyUndead") {
            show(p, &[3, 6, 11, 19, 20, 21, 22, 23, 24, 25]);
        }
    }
    let globals = guac_extract::models::Globals::new(&part[1], &part[0]).unwrap();
    let read =
        guac_extract::models::read(&part[3], "009_Eruptor", identity(), Some(&globals)).unwrap();
    show(&read.palette, &[20, 21, 32]);
}

/// [`Script::pinned`]'s lob thrown into AH.10's `drive`, read as
/// [`Ah10Drive::lob`] reads the oracle's (our step k is its frame k + 1,
/// the state after it its record k + 2).
fn our_lob(drive: &Ah10Drive) -> OracleLob {
    let name: &'static str = Box::leak(drive.name.clone().into_boxed_str());
    let (_, snaps) = fight(Script {
        lob: Some(90),
        pinned: Some(name),
        steps: 170,
        ..Script::default()
    });
    let ours = |record: i64| snaps.iter().find(|s| s.k == record - 2);
    let release = ours(drive.release).expect("the release");
    assert!(
        release.ball.is_none(),
        "{}: a ball before the release",
        drive.name
    );
    let thrown = ours(drive.release + 1).expect("the step after");
    let (first, velocity) = thrown
        .ball
        .unwrap_or_else(|| panic!("{}: no ball after the release", drive.name));
    let flight: Vec<&Snap> = snaps
        .iter()
        .skip_while(|s| s.k < thrown.k)
        .take_while(|s| s.ball.is_some())
        .collect();
    let pivot = release.hero;
    let across = |s: &Snap| {
        let p = s.ball.unwrap().0;
        Vec3::new(p.x - pivot.x, 0.0, p.z - pivot.z).length()
    };
    let (last, burst) = (flight[flight.len() - 2], flight[flight.len() - 1]);
    let after = snaps
        .iter()
        .find(|s| s.k == burst.k + 3)
        .unwrap_or_else(|| panic!("{}: still flying at the run's end", drive.name));
    // A dev aid: `AH60_BURST` prints the four around the burst.
    if std::env::var("AH60_BURST").is_ok() {
        let b = burst.ball.unwrap().0;
        for s in snaps
            .iter()
            .filter(|s| (burst.k - 1..=burst.k + 3).contains(&s.k))
        {
            for (x, n) in s.chompies.iter().zip(CHOMPIES) {
                println!(
                    "  record {} {n}: {:.2} ft from the burst ({:.2} across), {:?} hp {}",
                    s.k + 2,
                    x.pos.distance(b) * FEET_PER_METRE,
                    Vec3::new(x.pos.x - b.x, 0.0, x.pos.z - b.z).length() * FEET_PER_METRE,
                    x.beh,
                    x.health,
                );
            }
        }
    }
    OracleLob {
        facing: thrown.hero_facing,
        first: first - pivot,
        velocity,
        last: (last.k + 2, across(last)),
        burst: (burst.k + 2, across(burst)),
        beaten: (0..4)
            .filter(|&c| after.chompies[c].health < thrown.chompies[c].health)
            .map(|c| CHOMPIES[c].to_owned())
            .collect(),
    }
}

/// AH.10's `fight` lob at F0 + 90 thrown into each of its 20 `fight`
/// drives' scenes (openspec AH.60): him where the oracle had him, the four
/// where each record has them mid stride. The aim turns him to the Chompy
/// the oracle's did, to a hundredth of a degree, and the lob leads it at
/// the oracle's speed within 1 % (the oracle's throw a frame's jitter off
/// ours moves the hand it leaves from); it bursts at the oracle's record
/// and beats the ones the oracle's did, or a record early on a Chompy
/// walking in and beats no more (AH.66). `fight-00` as the box has it: the
/// same record, within the bursts of the ten `fight` drives that threw at
/// (1), (1) and (2) beaten. `AH60_DRIVES=<names>` runs those alone.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP and AH.10's recordings; run on the Mac"]
fn the_lob_at_f0_90_aims_as_ah10s_fights() {
    println!("load before: {}", load());
    let root = env_or_dotenv("GUAC_CAPTURE_DIR").expect("GUAC_CAPTURE_DIR: AH.10's recordings");
    let main = Path::new(&root).join("BLUS30968/ah10-main-1792553632");
    let mut drives: Vec<String> = std::fs::read_dir(&main)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("fight-"))
        .collect();
    drives.sort();
    assert_eq!(drives.len(), 20, "{drives:?}");
    if let Ok(only) = std::env::var("AH60_DRIVES") {
        drives.retain(|d| only.split(',').any(|o| o == d));
    }
    let mut early = Vec::new();
    let mut lobs = BTreeMap::new();
    for name in &drives {
        let drive = ah10_drive(name);
        let oracle = drive.lob();
        let ours = our_lob(&drive);
        let ratio = ours.velocity.length() / oracle.velocity.length();
        println!(
            "{name}: facing {:.3} (oracle {:.3}); first {:.4} (oracle {:.4}), {:.4} m apart; \
             speed {:.3} ft/s (oracle {:.3}, {:+.3} %); last {:?} (oracle {:?}); burst {:?} \
             (oracle {:?}); beaten {:?} (oracle {:?})",
            ours.facing,
            oracle.facing,
            ours.first,
            oracle.first,
            (ours.first - oracle.first).length(),
            ours.velocity.length(),
            oracle.velocity.length(),
            (ratio - 1.0) * 100.0,
            ours.last,
            oracle.last,
            ours.burst,
            oracle.burst,
            ours.beaten,
            oracle.beaten
        );
        assert!(
            (ours.facing - oracle.facing).abs() < 0.01,
            "{name}: the turn"
        );
        assert!((ratio - 1.0).abs() < 0.01, "{name}: the speed");
        match oracle.burst.0 - ours.burst.0 {
            0 => {
                assert_eq!(ours.beaten, oracle.beaten, "{name}");
                // Up to 0.12 m on the longest, where the hand it leaves
                // from is highest off the oracle's.
                assert!(
                    (ours.burst.1 - oracle.burst.1).abs() < 0.15,
                    "{name}: {} against {}",
                    ours.burst.1,
                    oracle.burst.1
                );
            }
            1 => {
                assert!(
                    ours.beaten.iter().all(|b| oracle.beaten.contains(b)),
                    "{name}: {:?} against {:?}",
                    ours.beaten,
                    oracle.beaten
                );
                early.push(name.clone());
            }
            d => panic!("{name}: the burst {d} records off the oracle's"),
        }
        lobs.insert(name.clone(), (ours, oracle));
    }
    println!("a record early (AH.66): {early:?}");
    assert!(early.len() <= 6, "{early:?}");
    if let Some((ours, oracle)) = lobs.get("fight-00") {
        assert!(!early.contains(&"fight-00".to_owned()));
        assert_eq!(oracle.beaten, ["Enemy_Chompy(1)", "Enemy_Chompy(2)"]);
        // The hand it leaves from: his turned hand, his model's tilt on the
        // ground there left out (AH.68).
        assert!((ours.first - oracle.first).length() < 0.03);
        let at_one: Vec<f32> = lobs
            .iter()
            .filter(|(n, (_, o))| n.len() == 8 && (o.facing - oracle.facing).abs() < 0.5)
            .map(|(_, (_, o))| o.burst.1)
            .collect();
        let (lo, hi) = at_one
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &b| (lo.min(b), hi.max(b)));
        println!(
            "fight-00's burst {:.3} m across; the {} main drives at (1) {lo:.3}-{hi:.3} m",
            ours.burst.1,
            at_one.len()
        );
        if drives.len() == 20 {
            assert!(at_one.len() >= 2 && (lo..=hi).contains(&ours.burst.1));
        }
    }
    println!("load after: {}", load());
}

/// A development probe (openspec AH.19): standing still from anchor B,
/// each step a bite lands or a push runs, his health, walk and the hurt
/// chain's numbers on him; `AH19_LOB` adds AH.10's lob and eruption.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; a probe"]
fn probe_the_pushes() {
    println!("load before: {}", load());
    let lob = std::env::var("AH19_LOB").is_ok();
    let stun = std::env::var("AH19_STUN").is_ok();
    let number = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<i32>().ok());
    let (run, snaps) = fight(Script {
        lob: lob.then_some(90),
        erupt: lob.then_some(160),
        stun,
        crit: number("AH19_CRIT"),
        armour: number("AH19_ARMOUR"),
        steps: if stun { 600 } else { 900 },
        ..Script::default()
    });
    for (i, w) in snaps.windows(2).enumerate() {
        let (a, b) = (&w[0], &w[1]);
        if b.health != a.health {
            println!("F0 + {}: his health {} -> {}", b.k, a.health, b.health);
            for s in &snaps[i..(i + 12).min(snaps.len())] {
                println!(
                    "   F0 + {:4}: speed {:7.3} res {:7.3} kt {:9.4} ks {:6.2} mode {} mt {:9.4} state {}",
                    s.k,
                    s.hero_speed,
                    s.hero_hurt.resist,
                    s.hero_hurt.knock_timer,
                    s.hero_hurt.strength,
                    s.hero_hurt.mode,
                    s.hero_hurt.mode_timer,
                    s.hero_hurt.state
                );
            }
        }
        for (c, name) in CHOMPIES.iter().enumerate() {
            let (x, y) = (&a.chompies[c], &b.chompies[c]);
            if y.health != x.health {
                println!(
                    "  {} F0 + {}: health {} -> {}",
                    name, b.k, x.health, y.health
                );
                for s in &snaps[i..(i + 13).min(snaps.len())] {
                    let y = &s.chompies[c];
                    println!(
                        "     F0 + {:4}: speed {:7.3} res {:7.3} kt {:9.4} ks {:6.2} mode {} mt {:9.4} state {} beh {:?}",
                        s.k,
                        y.speed,
                        y.hurt.resist,
                        y.hurt.knock_timer,
                        y.hurt.strength,
                        y.hurt.mode,
                        y.hurt.mode_timer,
                        y.hurt.state,
                        y.beh
                    );
                }
            }
        }
    }
    let registered = |m: &MemberId| {
        INIT_CHAIN
            .iter()
            .chain(HERO_MEMBERS)
            .chain(CREATURES)
            .chain(COMBAT)
            .any(|r| MemberId::named(r.namespace, r.name) == *m)
            || guac_script::Builtin::of(*m).is_some()
    };
    let mut past: Vec<String> = run
        .vm
        .uses()
        .iter()
        .filter(|(m, _)| !registered(m))
        .map(|(m, (r, w))| format!("{} r{r} w{w}", run.vm.config().members.name(*m)))
        .collect();
    past.sort();
    println!("asked, unregistered: {past:#?}");
    println!("load after: {}", load());
}

// ---- AH.19: the hurt and kill chain on the VM ----------------------------

/// A push as the snaps show it: the step its knockback began (the timer
/// set or set again), its knock time (the timer less the game time when it
/// was set: the step's, the UI's tick moving the game timer ahead of every
/// placement's tick that can push and of the projectile manager's in the
/// portal manager's, AH.59's order), the resistance before and after, and
/// the speed each step from it until the timer is cleared.
#[derive(Debug, Clone)]
struct Push {
    k: i64,
    knock: f32,
    resist_before: f32,
    resist_after: f32,
    speeds: Vec<f32>,
}

/// The pushes in `snaps` of whatever `of` reads from a step.
fn pushes(snaps: &[Snap], of: impl Fn(&Snap) -> (Hurt, f32)) -> Vec<Push> {
    let mut out: Vec<Push> = Vec::new();
    for (i, w) in snaps.windows(2).enumerate() {
        let ((a, _), (b, _)) = (of(&w[0]), of(&w[1]));
        if b.knock_timer > 0.0 && b.knock_timer != a.knock_timer {
            let speeds = snaps[i + 1..]
                .iter()
                .take_while(|s| of(s).0.knock_timer == b.knock_timer)
                .map(|s| of(s).1)
                .collect();
            out.push(Push {
                k: w[1].k,
                knock: b.knock_timer - w[1].game_timer,
                resist_before: a.resist,
                resist_after: b.resist,
                speeds,
            });
        }
    }
    out
}

/// Each step his health fell: the step and what it cost.
fn bites_of(snaps: &[Snap]) -> Vec<(i64, f32)> {
    snaps
        .windows(2)
        .filter(|w| w[1].health < w[0].health)
        .map(|w| (w[1].k, w[0].health - w[1].health))
        .collect()
}

/// Bites push him by his resistance, as AH.10 recorded (combat: Knockback,
/// No grace after a hit): 0.13125 s at 24.4 m/s with none, 0.125 with
/// some, his resistance up 12.5 a bite and gone 1.63-1.65 s after a lone
/// one; his hurt reaction 0.6 s, the push slowing 80 ft/s² while it runs
/// (his deceleration put back by it) and eased from nothing to 600 ft/s²
/// over the push without it (a bite inside his reaction's window). The push
/// moves him from the bite's own step, 8 steps frame by frame inside
/// AH.10's 49 reaction pushes and its eased ones: the mover update ticks
/// after the Chompies and his own script ahead of them (AH.59's order).
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn bites_push_him_by_his_resistance_and_hurt_him_for_0_6_s() {
    println!("load before: {}", load());
    let (_, snaps) = fight(Script {
        steps: 900,
        ..Script::default()
    });
    let bites = bites_of(&snaps);
    let pushes = pushes(&snaps, |s| (s.hero_hurt, s.hero_speed));
    println!("bites {bites:?}");
    assert!(bites.len() >= 4, "{bites:?}");
    for (k, cost) in &bites {
        assert!((11.0..=14.0).contains(cost), "F0 + {k}: {cost}");
    }
    let mut lone = 0;
    let mut reacted = 0;
    let mut held = 0;
    let mut eased = 0;
    let mut cuts = 0;
    for p in &pushes {
        println!(
            "push at F0 + {}: knock {:.5} s, resistance {:.3} -> {:.3}, {} steps: {:?}",
            p.k,
            p.knock,
            p.resist_before,
            p.resist_after,
            p.speeds.len(),
            p.speeds
        );
        assert!(bites.iter().any(|b| b.0 == p.k), "a push with no bite");
        let want = ((25.0 - p.resist_before) / 100.0 * 0.525).max(0.125);
        assert!((p.knock - want).abs() < 2e-4, "{} against {want}", p.knock);
        if p.resist_before == 0.0 {
            assert!((p.knock - 0.13125).abs() < 2e-4);
        } else {
            assert!((p.knock - 0.125).abs() < 2e-4);
        }
        // His resistance rises by half the strength, 12.5, on what the
        // combat manager's falling left of it that step: the fall gains
        // 0.003 a step, so a bite late in one loses more of its 12.5 (the
        // AT.44 run's bite at F0 + 601, 73 steps into a fall, 0.223; the
        // runs before it, earlier in theirs, under 0.2).
        let rose = p.resist_after - p.resist_before;
        if p.resist_before == 0.0 {
            assert!((rose - 12.5).abs() < 1e-3, "{rose}");
        } else {
            let at = snaps.iter().position(|s| s.k == p.k).unwrap();
            let fell = snaps[at - 2].hero_hurt.resist - snaps[at - 1].hero_hurt.resist;
            let falls = fell + 0.003;
            assert!(
                (rose - (12.5 - falls)).abs() < 2e-3,
                "{rose} against 12.5 less the step's fall, {falls}"
            );
        }
        // Moving from the bite's own step, as AH.10's from its own frame.
        let at = snaps.iter().position(|s| s.k == p.k).unwrap();
        assert!(
            (snaps[at].hero_speed - 24.384).abs() < 0.02,
            "F0 + {}: {} the bite's step",
            p.k,
            snaps[at].hero_speed
        );
        let s = &p.speeds[..];
        let reaction = snaps[at + 1].hero_hurt.mode == 1 && snaps[at].hero_hurt.mode == 0;
        // Into a wall a push stops after a frame (AH.10): only open-ground
        // pushes are held to their profile.
        if s.iter().filter(|v| **v > 1.0).count() < 7 {
            continue;
        }
        assert_eq!(s.len(), 8, "8 steps moving");
        // A push that carries him a frame off the ground within 0.4 ft of it
        // is cut to 21.5 ft/s (6.553 m/s) the next step, that frame's 10 ft/s
        // down cutting his whole walk (hero-movement's Slopes): of AH.10's
        // 184 knocks, 69 left the ground that low, 63 cut so the record after
        // and 6 ending there, its eased ones as its others (combat's A push
        // off the ground; AG.90: before his scripts read his own pivot off
        // the ground, they never saw such a frame). It slows on from there.
        let cut = 21.5 / FEET_PER_METRE;
        let onto = s
            .windows(2)
            .position(|w| w[0] > cut + 0.01 && w[1] <= cut + 0.01);
        if let Some(i) = onto {
            cuts += 1;
            // Onto the cut, not just under it: his walk across the ground
            // the step after as the original's after its 63 (21.24-21.33
            // ft/s, 6.475-6.503 m/s, the whole 21.5 with the band's 10 ft/s
            // down in it), so a push stopped dead or by a wall isn't one. Its
            // low end 6.44 since chapter 1's way moved the draws (AU.33) and
            // a bite landed where his slope took 0.03 m/s more of it.
            assert!(
                (6.44..=6.513).contains(&s[i + 1]),
                "{s:?}: cut onto {} m/s",
                s[i + 1]
            );
            assert!(
                s[i + 1..].windows(2).all(|w| w[1] <= w[0]),
                "{s:?}: slowing on"
            );
            println!("  cut onto 21.5 ft/s at its step {}", i + 1);
            continue;
        }
        if reaction {
            reacted += 1;
            // 80 ft/s² a step from the step after the bite, his reaction
            // having put his deceleration back: AH.10's 24.384, 23.914-24.026
            // ... 21.488-21.585 m/s, frame by frame. A step the push carries
            // him a frame off the ground but higher than the cut's band
            // slows by the air's 50 ft/s² instead (hero-movement's slopes;
            // AH.20 took F0 + 801's for the order).
            let air = (50.0 / FEET_PER_METRE) / 60.0;
            let ground = (80.0 / FEET_PER_METRE) / 60.0;
            assert!((s[0] - 24.384).abs() < 0.01, "{s:?}");
            for w in s.windows(2) {
                let d = w[0] - w[1];
                assert!(
                    (d - ground).abs() < 0.01 || (d - air).abs() < 0.01,
                    "{s:?}: a step of {d}"
                );
            }
            if s.windows(2).all(|w| (w[0] - w[1] - ground).abs() < 0.01) {
                held += 1;
                assert!(
                    holds(s, &REACTION_PUSH, 0.02),
                    "{s:?} against {REACTION_PUSH:?}"
                );
            }
        } else {
            eased += 1;
            // AH.10's eased pushes, the deceleration slid in as x².
            assert!(holds(s, &EASED_PUSH, 0.1), "{s:?} against {EASED_PUSH:?}");
        }
        // A lone push: nothing more for 1.7 s, the run lasting that long.
        let last = snaps.last().map_or(0, |s| s.k);
        if p.resist_before == 0.0
            && p.k + 102 <= last
            && !pushes.iter().any(|q| q.k > p.k && q.k <= p.k + 102)
        {
            let gone = snaps[at..]
                .iter()
                .find(|s| s.hero_hurt.resist == 0.0)
                .map(|s| (s.k - p.k) as f32 / 60.0);
            println!("  lone: resistance gone {gone:?} s on");
            let gone = gone.expect("its resistance falls back");
            assert!((1.62..=1.66).contains(&gone), "{gone}");
            lone += 1;
        }
    }
    assert!(lone > 0, "a lone push");
    assert!(reacted > 0, "a push in his reaction");
    assert!(held > 0, "a reaction's push held to AH.10's frame by frame");
    // His hurt reaction: 0.6 s of his script's time (AH.10: 0.581-0.585 s,
    // 36-37 frames), none started by a bite inside it or within about a
    // second of its end.
    let mut runs: Vec<(i64, i64)> = Vec::new();
    for w in snaps.windows(2) {
        if w[1].hero_hurt.mode == 1 && w[0].hero_hurt.mode != 1 {
            runs.push((w[1].k, i64::MAX));
        }
        if w[1].hero_hurt.mode != 1
            && w[0].hero_hurt.mode == 1
            && let Some(r) = runs.last_mut()
        {
            r.1 = w[1].k;
        }
    }
    println!("his reactions {runs:?}; eased pushes {eased}; pushes cut off the ground {cuts}");
    for &(a, b) in &runs {
        if b == i64::MAX {
            continue;
        }
        assert!((35..=37).contains(&(b - a)), "{a}..{b}");
    }
    for &(k, _) in &bites {
        let inside = runs.iter().any(|&(a, b)| k >= a && k < b);
        let soon = runs
            .iter()
            .any(|&(_, b)| b != i64::MAX && k >= b && k < b + 58);
        let started = runs.iter().any(|&(a, _)| a == k + 1);
        if inside || soon {
            assert!(!started, "a bite at F0 + {k} started his reaction");
        }
    }
    println!("load after: {}", load());
}

/// One bite's hold (openspec AS.196): its step, his reaction's steps from
/// it, and the steps until he walks at the stick's speed again.
#[derive(Debug)]
#[allow(dead_code)]
struct Held {
    k: i64,
    reaction: usize,
    walking: Option<usize>,
}

/// Each bite's hold in `played`, printed with his speed each step from it:
/// the stick's speed is his commonest speed off a bite.
fn bite_holds(played: &[Snap], who: &str) -> Vec<Held> {
    let mut seen: BTreeMap<i32, usize> = BTreeMap::new();
    for s in played.iter().filter(|s| s.k > 10) {
        *seen
            .entry((s.hero_speed * 100.0).round() as i32)
            .or_default() += 1;
    }
    let walk = seen
        .iter()
        .filter(|(v, _)| **v > 50)
        .max_by_key(|(_, n)| **n)
        .map_or(0.0, |(v, _)| *v as f32 / 100.0);
    println!("{who}'s walk on the stick {walk:.2} m/s");
    let mut out = Vec::new();
    for (k, _) in bites_of(played) {
        let at = played.iter().position(|s| s.k == k).unwrap();
        let reaction = played[at + 1..]
            .iter()
            .take_while(|s| s.hero_hurt.mode == 1)
            .count();
        let walking = played[at + 1..]
            .iter()
            .position(|s| s.hero_speed > 1.0 && (s.hero_speed - walk).abs() < 0.05)
            .map(|i| i + 1);
        let speeds: Vec<String> = played[at..(at + 48).min(played.len())]
            .iter()
            .map(|s| {
                let mark = if s.hero_hurt.mode == 1 { "*" } else { "" };
                format!("{:.2}{mark}", s.hero_speed)
            })
            .collect();
        println!(
            "  {who} bitten at F0 + {k}: his reaction {reaction} steps, walking at {walk:.2} m/s again {walking:?} steps on; {}",
            speeds.join(" ")
        );
        out.push(Held {
            k,
            reaction,
            walking,
        });
    }
    out
}

/// His hurt's clips taken back out of his palette, as a palette file keeps
/// them (openspec AS.196: as before his networks file was read), his
/// palette's lengths and his rig's together, before any bite.
fn hurt_as_a_network(run: &mut Run, f: i64) {
    if f != -1 {
        return;
    }
    let kept = guac_extract::models::without_random_networks(run.rig.palette.clone());
    let template = run
        .files
        .placed
        .iter()
        .find(|p| p.name == "009_Eruptor")
        .expect("his template")
        .obj;
    run.world.set_palette_of(template, &kept);
    run.rig.palette = kept;
}

/// Each start of his hurt (palette slot 41) on him, in order: its length
/// at 100 % and whether it played to its end.
fn hurts_on(run: &Run) -> Vec<(f32, bool)> {
    run.world
        .sequences()
        .iter()
        .filter(|s| s.actor == run.hero)
        .filter(|s| run.world.clip_of(s).is_some_and(|(_, slot)| slot == 41))
        .map(|s| (s.length, s.done))
        .collect()
}

/// openspec AS.196: a bite plays his hurt, his palette's slot 41 a random
/// network of hurts his networks file holds, its first clip at its own
/// length (a Giant's, one clip, played already); taken back out it plays
/// nothing. Walking at them on the stick, he's held by his hurt reaction
/// (his script's 0.6 s) and the push, and the hurt's length holds him no
/// longer: the same bites, pushes, reactions and steps whether it plays
/// or not.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn a_bite_plays_his_hurt_and_its_length_holds_him_no_longer() {
    println!("load before: {}", load());
    let script = |each| Script {
        steps: 900,
        walk: Some([0.0, 0.5]),
        each,
        ..Script::default()
    };
    let (laid, played) = fight(script(None));
    let (kept, unplayed) = fight(script(Some(hurt_as_a_network)));
    let hurt = laid.rig.palette.duration(41).expect("his hurt, laid");
    let clip = laid.rig.palette.clip_at(41, 0.0).unwrap().0.name.clone();
    assert!(kept.rig.palette.duration(41).is_none(), "taken back out");
    let bites = bites_of(&played);
    let hurts = hurts_on(&laid);
    println!(
        "his hurt {clip}, {hurt:.4} s; bites {bites:?}; hurts started {:?}",
        hurts
    );
    assert!(bites.len() >= 3, "{bites:?}");
    assert!((0.2..1.0).contains(&hurt), "{hurt}");
    assert!(!hurts.is_empty(), "a bite plays it");
    for (length, _) in &hurts {
        assert!((length - hurt).abs() < 1e-6, "{length} against {hurt}");
    }
    let unhurt = hurts_on(&kept);
    assert_eq!(unhurt.len(), hurts.len(), "started as often");
    assert!(unhurt.iter().all(|(l, _)| *l == 0.0), "{unhurt:?}");
    // Where he stands, how fast, his health and his reaction, step by step:
    // the hurt's length moves none of them.
    assert_eq!(played.len(), unplayed.len());
    for (a, b) in played.iter().zip(&unplayed) {
        assert_eq!(a.k, b.k);
        assert_eq!(
            (a.hero, a.hero_speed, a.health, a.hero_hurt.mode),
            (b.hero, b.hero_speed, b.health, b.hero_hurt.mode),
            "F0 + {}",
            a.k
        );
    }
    // How long a bite holds him: his speed each step from the bite and
    // when he walks at the stick's speed again; a bite that starts his
    // reaction leaves him walking at it while the reaction still runs:
    // the push holds him, not the reaction.
    let held = bite_holds(&played, "Eruptor");
    assert!(
        held.iter()
            .any(|h| h.walking.is_some_and(|w| w < h.reaction)),
        "walking again in his reaction: {held:?}"
    );
    // A Giant's (Crusher), his hurt one clip (0.43 s), standing at anchor B
    // as the original's was read (openspec AS.1560, level 213, the
    // as-knock-back lane's oracle session g2: Crusher swapped in standing,
    // the four bit him 6 times in 900 flips, 11 to 14 each, Chompies (4),
    // (1) and (3) at 2.62 m, and he never moved). Walked on the stick a Giant
    // went off the pit's edge before any came.
    let (giant, gsnaps) = fight(Script {
        character: Some(CRUSHER),
        walk: None,
        ..script(None)
    });
    let ghurt = giant.rig.palette.duration(41);
    let gname = giant
        .rig
        .palette
        .clip_at(41, 0.0)
        .map(|(c, _)| c.name.clone());
    let ghurts = hurts_on(&giant);
    let gbites = bites_of(&gsnaps);
    println!("Crusher's hurt {gname:?}, {ghurt:?} s; bites {gbites:?}; hurts started {ghurts:?}");
    for f in [0usize, 100, 300, 600, 900] {
        if let Some(s) = gsnaps.iter().find(|s| s.k == f as i64) {
            let c: Vec<String> = s
                .chompies
                .iter()
                .map(|c| {
                    format!(
                        "{:?} {:.0} hp, {:.1} m off{}",
                        c.beh,
                        c.health,
                        (c.pos - s.hero).length(),
                        if c.gone { " gone" } else { "" }
                    )
                })
                .collect();
            println!("  Crusher at F0 + {f}: the four {c:?}, he at {}", s.hero);
        }
    }
    assert!(
        ghurt.is_some(),
        "a Giant's hurt is a clip of his palette's own"
    );
    assert!(gbites.len() >= 3, "the four bite a Giant: {gbites:?}");
    for (k, took) in &gbites {
        assert!(
            (11.0..=14.0).contains(took),
            "a bite at F0 + {k} took {took}"
        );
    }
    assert!(!ghurts.is_empty(), "a bite plays his hurt");
    for (length, _) in &ghurts {
        assert_eq!(Some(*length), ghurt, "his own clip's length");
    }
    // No bite knocks a Giant: his resistance turns each away before it
    // writes a velocity or a time, so no knock holds him at a step's end
    // (one with no time would clear within its step on the ground, so
    // `knock::tests` is what holds that none marks him; the as-knock-back
    // review), and from his first bite on he stands where he was.
    assert!(
        gsnaps.iter().all(|s| !s.knocked),
        "a bite's knock marked on a Giant at F0 + {:?}",
        gsnaps.iter().find(|s| s.knocked).map(|s| s.k)
    );
    let first = gbites[0].0;
    let stood = gsnaps.iter().find(|s| s.k == first).unwrap().hero;
    for s in gsnaps.iter().filter(|s| s.k >= first) {
        assert!(
            (s.hero - stood).length() < 0.1,
            "pushed at F0 + {}: {} from {stood}",
            s.k,
            s.hero
        );
    }
    println!("load after: {}", load());
}

/// Armour turns a bite away whole (combat: Armour can turn a hit away):
/// with his armour at 200 a bite lands only on the roll's top, so standing
/// still bites reach him and take nothing, and nothing pushes him or starts
/// his reaction (AH.10's turned-away bites).
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn a_turned_away_bite_neither_hurts_nor_pushes() {
    println!("load before: {}", load());
    let (_, snaps) = fight(Script {
        armour: Some(200),
        steps: 900,
        ..Script::default()
    });
    let bitten: usize = snaps
        .windows(2)
        .map(|w| {
            (0..4)
                .map(|c| {
                    w[1].chompies[c]
                        .bitten
                        .saturating_sub(w[0].chompies[c].bitten)
                })
                .sum::<usize>()
        })
        .sum();
    let bites = bites_of(&snaps);
    let pushes = pushes(&snaps, |s| (s.hero_hurt, s.hero_speed));
    println!(
        "{bitten} bites reached him; {bites:?} landed; pushes {}",
        pushes.len()
    );
    assert!(bitten >= 3, "bites reach him");
    assert_eq!(
        pushes.len(),
        bites.len(),
        "a push only with a bite that lands"
    );
    assert!(bites.len() < bitten, "most are turned away");
    // His reaction starts the step after a bite that lands, never else.
    assert!(
        snaps
            .windows(2)
            .filter(|w| !bites.iter().any(|b| b.0 == w[1].k - 1))
            .all(|w| !(w[1].hero_hurt.mode == 1 && w[0].hero_hurt.mode == 0)),
        "a reaction with no bite landing"
    );
    println!("load after: {}", load());
}

/// A Lava Lob beats the Chompies its burst reaches (creatures: One Lava
/// Lob; combat: A hit does its attack's damage): each 1 -> 0 at the step
/// it lands, 'death' then, gone 0.8 s on, his player credited each. Thrown
/// at F0 + 20, it lands among the four while they stand noticing him;
/// AH.10's at F0 + 90 lands short of where ours does (AH.60).
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn a_lava_lob_beats_the_chompies_its_burst_reaches() {
    println!("load before: {}", load());
    let (_, snaps) = fight(Script {
        lob: Some(20),
        steps: 300,
        ..Script::default()
    });
    let hit = snaps
        .windows(2)
        .find(|w| (0..4).any(|c| w[1].chompies[c].health < w[0].chompies[c].health))
        .expect("the lob lands");
    let k = hit[1].k;
    let beaten: Vec<usize> = (0..4)
        .filter(|&c| hit[0].chompies[c].health == 1.0 && hit[1].chompies[c].health <= 0.0)
        .collect();
    println!(
        "the lob lands at F0 + {k}: {:?} beaten, defeated {} -> {}",
        beaten.iter().map(|&c| CHOMPIES[c]).collect::<Vec<_>>(),
        hit[0].defeated,
        hit[1].defeated
    );
    assert!(!beaten.is_empty());
    assert_eq!(hit[1].defeated - hit[0].defeated, beaten.len() as i32);
    for &c in &beaten {
        assert_eq!(hit[1].chompies[c].beh.as_deref(), Some("death"));
        // A lob does 8, 12 critical: either takes the 1.
        assert!(
            hit[1].chompies[c].health == -7.0
                || hit[1].chompies[c].health == -11.0
                || hit[1].chompies[c].health == 0.0,
            "{}",
            hit[1].chompies[c].health
        );
        let gone = snaps
            .iter()
            .find(|s| s.k > k && s.chompies[c].gone)
            .map(|s| s.k - k)
            .expect("gone");
        assert!((48..=50).contains(&gone), "{gone}");
    }
    println!("load after: {}", load());
}

/// A stunned Chompy hit again (AH.10's `stun` staging: the four's health
/// poked to 100, a lob every 20 steps): each lob hurts for 8 (12
/// critical); the first stuns it 0.6 s ('disabled'), a lob inside the stun
/// doesn't start it again, nor one within a second of its end or too weak
/// to push it; a lob pushes it 0.15 s from 24.4 m/s at the hit, its knock
/// time set on the step's game timer (the projectile manager landing the
/// hit after the UI's tick moved it, AH.59's order), slowing (eased) to
/// about 17 m/s at its ninth step. It ends the first step its timer is
/// under the game timer, the tenth at 1/60 s a step: 0.15 s is nine steps
/// exactly. AH.10's `stun` stagings ran 9 records in 10 of 14 and 10 in 4
/// on frames of 0.0142-0.0234 s: their own frame times give 12 of the 14
/// lengths counted from the frame the hit lands in (the timer read before
/// that frame's tick and checked before each frame's), 9 counted as ours
/// runs it, and at 1/60 s a step both give 10; the order moves neither
/// (AH.59 and its review).
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP and AH.10's recordings; run on the Mac"]
fn a_stunned_chompy_hit_again_stays_stunned_to_its_first_end() {
    println!("load before: {}", load());
    let (limits, read) =
        ah10_limits_from(&["ah10-main-1792553632", "ah10-staged-1792556887"], |n| {
            !n.starts_with("still_p") && !n.starts_with("fight_")
        });
    println!("AH.10's {read} drives");
    let (_, snaps) = fight(Script {
        stun: true,
        steps: 600,
        ..Script::default()
    });
    let mut hits = 0;
    let mut stuns = 0;
    for (c, name) in CHOMPIES.iter().enumerate() {
        let pushes = pushes(&snaps, |s| (s.chompies[c].hurt, s.chompies[c].speed));
        for (i, w) in snaps.windows(2).enumerate() {
            let (a, b) = (&w[0].chompies[c], &w[1].chompies[c]);
            if b.health >= a.health {
                continue;
            }
            hits += 1;
            let k = w[1].k;
            let lost = a.health - b.health;
            assert!(lost == 8.0 || lost == 12.0, "{} F0 + {k}: {lost}", name);
            let push = pushes.iter().find(|p| p.k == k);
            let stunned = b.hurt.mode == 1 && a.hurt.mode != 1;
            let since_end = snaps[..=i]
                .windows(2)
                .rev()
                .find(|x| x[0].chompies[c].hurt.mode == 1 && x[1].chompies[c].hurt.mode != 1)
                .map(|x| (k - x[1].k) as f32 / 60.0);
            println!(
                "{} F0 + {k}: -{lost}, resist {:.2}, push {:?}, stunned {stunned} (in one {}, {since_end:?} s after the last)",
                name,
                a.hurt.resist,
                push.map(|p| (p.knock, p.speeds.len())),
                a.hurt.mode == 1
            );
            if a.hurt.mode == 1 {
                assert!(!stunned);
                assert_eq!(b.hurt.mode_timer, a.hurt.mode_timer, "not started again");
            } else if since_end.is_some_and(|t| t < 1.0) || a.hurt.resist >= 25.0 {
                assert!(!stunned, "within 1 s of its end or too weak to push it");
            } else {
                assert!(stunned);
                assert_eq!(b.beh.as_deref(), Some("disabled"));
                stuns += 1;
                let end = snaps[i + 1..]
                    .iter()
                    .find(|s| s.chompies[c].hurt.mode != 1)
                    .map(|s| s.k - k)
                    .expect("its stun ends");
                assert!((35..=37).contains(&end), "{end}");
            }
            if a.hurt.resist < 25.0 {
                let p = push.expect("a push");
                let knock = |resist: f32| ((25.0 - resist) / 100.0 * 0.6).max(0.125);
                let want = knock(a.hurt.resist);
                // The combat manager lets a resistance fall before the
                // projectile manager lands the hit, both in the portal
                // manager's tick:
                // the hit sees it a step's fall lower, as much as it fell
                // the step before or a little more as its slide speeds up
                // (AH.54's run: 2.54 seen as 2.24, 0.29 off the step
                // before), and one in its last falling step gone (AH.20's
                // run, 0.12 the step before).
                let fell = (snaps[i.max(1) - 1].chompies[c].hurt.resist - a.hurt.resist).max(0.0);
                let seen = knock((a.hurt.resist - fell).max(0.0));
                let gone = 25.0 / 100.0 * 0.6;
                assert!(
                    (p.knock - want).abs() < 2e-4
                        || (p.knock - seen).abs() < 2e-4 * (1.0 + 10.0 * fell)
                        || a.hurt.resist < 0.5 && (p.knock - gone).abs() < 2e-4,
                    "{} against {want} (or {seen} a step's fall on)",
                    p.knock
                );
                // Its whole run only where its own timer ends it: a lob
                // landing mid-push sets the knockback again (the hurt
                // chain's own), cutting this one short. On AH.195's draws
                // Enemy_Chompy(4)'s from F0 + 184 ran 7 steps, unobstructed
                // at 0.4 m a step, to the next lob at F0 + 191.
                let ran_out = snaps
                    .get(i + 1 + p.speeds.len())
                    .is_none_or(|s| s.chompies[c].hurt.knock_timer == 0.0);
                if a.hurt.resist == 0.0 && ran_out && p.speeds.iter().all(|v| *v > 1.0) {
                    assert!((p.speeds[0] - 24.384).abs() < 1e-3);
                    assert_eq!(p.speeds.len(), 10, "{:?}", p.speeds);
                    assert!((16.4..=17.2).contains(&p.speeds[8]), "{:?}", p.speeds);
                }
            } else {
                assert!(push.is_none(), "too weak to push it");
            }
        }
    }
    println!("{hits} hits, {stuns} stuns");
    // How many lobs land rides on AH.60's aim and the session's draws
    // (AH.19's run 6, AH.20's 4 once the route's coins drew, AH.21's 3 once
    // the destructibles' inits drew); a hit on a Chompy already stunned is
    // the schedule's test's to hold whatever lands.
    assert!(hits >= 3 && stuns >= 2);
    // A Chompy closing in behind another stands against its body rather
    // than walking on the spot (AH.232: its walk the move's, solved), and no
    // 'battle' outlasts AH.10's longest (on AH.195's draws, before it,
    // Enemy_Chompy(3)'s ran 264 steps from F0 + 323, 103 of them walking at
    // 6.1 m/s behind (4)).
    for (c, name) in CHOMPIES.iter().enumerate() {
        let limit = limits
            .iter()
            .find(|l| l.placement == *name && l.behaviour == "battle")
            .map_or(0.0, |l| l.longest_stay);
        println!(
            "{name}'s longest 'battle' {} steps, AH.10's {:.0}",
            longest_stay(&snaps, c, "battle"),
            limit * 60.0
        );
    }
    // The detector fires the step a stay passes AH.10's longest, so what it
    // ran to is read from the steps: the draws moved with chapter 1's way on
    // the listing (AU.33), and a 'battle' a little past the record is no stall.
    // Which of the four waits its turn behind the other three is the roll's,
    // so each is held to the longest 'battle' AH.10 recorded for any of them
    // (openspec AS.815: with his lobs aimed from where he and they stand,
    // Enemy_Chompy(3) stood 256 steps 4.8 m off him while the rest nipped;
    // on the base, seed 12 has it stand 258, seeds 4 and 6 stand (4) 356 and
    // 379 under the rule, and AH.10 holds one 432). Its own record holds a
    // Chompy's walking steps no better: seed 4 has (4) walk 342 of its 356,
    // chasing, past its own 308.
    let four = limits
        .iter()
        .filter(|l| CHOMPIES.contains(&l.placement.as_str()) && l.behaviour == "battle")
        .map(|l| l.longest_stay)
        .fold(0.0, f32::max);
    let limits: Vec<StallLimit> = limits
        .into_iter()
        .map(|mut l| {
            if CHOMPIES.contains(&l.placement.as_str()) && l.behaviour == "battle" {
                l.longest_stay = four;
            }
            l
        })
        .collect();
    let stalled: Vec<Stall> = stalls(&snaps, &limits)
        .into_iter()
        .filter(|s| {
            CHOMPIES
                .iter()
                .position(|n| *n == s.placement)
                .is_none_or(|c| {
                    longest_stay(&snaps, c, &s.behaviour) as f32 / 60.0
                        > s.longest_stay + STALL_SLACK
                })
        })
        .collect();
    assert!(stalled.is_empty(), "{stalled:?}");
    // With the limit any of the four's, the time no longer catches AH.232's
    // fault (and on these draws it didn't before either: with the steered
    // walk's solve put back to the asked walk, 26 runs over 13 rolls, tip and
    // base, passed the old per-placement limit and the new one alike, a
    // Chompy walking on the spot up to 111 steps in a row behind another).
    // So that fault is held directly: no Chompy walks on the spot in
    // 'battle' past AH.10's 6 frames, on this draw and on roll 1, where it
    // shows if the solve is lost (77 steps in a row there; 2 at most on
    // either draw with it, 13 rolls, tip and base).
    let (_, rolled) = fight(Script {
        stun: true,
        steps: 600,
        seed: Some(1),
        ..Script::default()
    });
    for (c, name) in CHOMPIES.iter().enumerate() {
        let (here, there) = (on_the_spot(&snaps, c), on_the_spot(&rolled, c));
        println!("{name} on the spot in 'battle': {here} steps in a row, {there} on roll 1");
        assert!(here <= 6 && there <= 6, "{name}: {here}, {there} on roll 1");
    }
    println!("load after: {}", load());
}

/// The most steps in a row Chompy `c` walks on the spot in 'battle'
/// (openspec AH.232): its walk over 4 m/s while over the 8 steps to it it
/// got under a tenth of that further.
fn on_the_spot(snaps: &[Snap], c: usize) -> usize {
    const SPAN: usize = 8;
    let (mut run, mut most) = (0, 0);
    for i in SPAN..snaps.len() {
        let (was, now) = (&snaps[i - SPAN].chompies[c], &snaps[i].chompies[c]);
        let got = Vec3::new(now.pos.x - was.pos.x, 0.0, now.pos.z - was.pos.z).length();
        let on = !now.gone
            && now.beh.as_deref() == Some("battle")
            && now.speed > 4.0
            && got < 0.1 * now.speed * SPAN as f32 / 60.0;
        run = if on { run + 1 } else { 0 };
        most = most.max(run);
    }
    most
}

/// How far past AH.10's longest stay a stay is still the draws, seconds.
const STALL_SLACK: f32 = 0.5;

/// The most steps in a row `snaps` hold Chompy `c` in `behaviour`.
fn longest_stay(snaps: &[Snap], c: usize, behaviour: &str) -> usize {
    let (mut run, mut most) = (0, 0);
    for s in snaps {
        let here = !s.chompies[c].gone && s.chompies[c].beh.as_deref() == Some(behaviour);
        run = if here { run + 1 } else { 0 };
        most = most.max(run);
    }
    most
}

/// In his eruption (combat: Armour can turn a hit away): a bite in its
/// wind-up hurts him without a push or his reaction; one once it's out
/// takes nothing (AH.10's `erupt_bit`: his invulnerable flag on from the
/// eruption's spawn, 43 steps into its clip, to the clip's end). The four
/// poked to 100 so they live through it, West every 2 s from F0 + 150; his
/// armour 0, so no bite is turned away by its roll (3 in 100 at his own 6:
/// once the Chompies stood behind one another, AH.232, the one wind-up bite
/// on the session's draws rolled under it and took nothing).
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn in_his_eruption_a_bite_hurts_without_a_push_then_takes_nothing() {
    println!("load before: {}", load());
    let (_, snaps) = fight(Script {
        stun_health: true,
        erupt_every: Some(150),
        armour: Some(0),
        steps: 900,
        ..Script::default()
    });
    // Each eruption's invulnerable window, and its wind-up the 43 steps
    // before (AH.17: the lava 43 steps into the clip).
    let mut windows: Vec<(i64, i64)> = Vec::new();
    for w in snaps.windows(2) {
        if w[1].hero_hurt.invulnerable > 0 && w[0].hero_hurt.invulnerable == 0 {
            windows.push((w[1].k, i64::MAX));
        }
        if w[1].hero_hurt.invulnerable == 0
            && w[0].hero_hurt.invulnerable > 0
            && let Some(x) = windows.last_mut()
        {
            x.1 = w[1].k;
        }
    }
    println!("invulnerable {windows:?}");
    assert!(windows.len() >= 3, "eruptions");
    for &(a, b) in &windows {
        if b != i64::MAX {
            // From the lava's spawn to two steps before the clip's end, as
            // the original's flag goes two records before its clip's last
            // (AH.9: on from record 75 to 115; AH.55: his scripts see the
            // clip over in its last two frames): 86 - 43 - 2 steps.
            assert_eq!(b - a, 41, "{a}..{b}");
        }
    }
    let mut wind_up = 0;
    let mut hurt = 0;
    let mut out = 0;
    for (i, w) in snaps.windows(2).enumerate() {
        let reached: usize = (0..4)
            .map(|c| {
                w[1].chompies[c]
                    .bitten
                    .saturating_sub(w[0].chompies[c].bitten)
            })
            .sum();
        if reached == 0 {
            continue;
        }
        let k = w[1].k;
        let lost = w[0].health - w[1].health;
        let pushed = w[1].hero_hurt.knock_timer != w[0].hero_hurt.knock_timer;
        // His reaction starts the step after the bite (the bites test's
        // and the defeat's order), or the bite's own.
        let next = snaps
            .get(i + 2)
            .map_or(w[1].hero_hurt.mode, |n| n.hero_hurt.mode);
        let reaction = (w[1].hero_hurt.mode == 1 && w[0].hero_hurt.mode == 0)
            || (next == 1 && w[1].hero_hurt.mode == 0);
        let inside = windows.iter().any(|&(a, b)| k >= a && k < b);
        let before = windows.iter().any(|&(a, _)| k >= a - 43 && k < a);
        println!(
            "F0 + {k}: {reached} reached him, -{lost}, pushed {pushed}, reaction {reaction}, out {inside}, wind-up {before}"
        );
        if inside {
            out += 1;
            assert_eq!(lost, 0.0, "nothing while it's out");
            assert!(!pushed && !reaction);
        } else if before {
            wind_up += 1;
            // Hurt, never turned away by the eruption (nor his armour's
            // roll at 0: a turned-away bite's own test).
            assert!(lost >= 11.0, "it hurts");
            hurt += usize::from(lost >= 11.0);
            assert!(
                !pushed && !reaction,
                "no push and no reaction in its wind-up"
            );
        }
    }
    println!("{wind_up} in a wind-up ({hurt} hurt), {out} with one out");
    assert!(wind_up + out > 0, "a bite in an eruption");
    assert!(wind_up == 0 || hurt > 0, "a wind-up's bite hurts");
    println!("load after: {}", load());
}

/// The hurt chain's rolls (combat: A hit does its attack's damage, Armour
/// can turn a hit away; script-runtime: Random rolls), the disc's own
/// `Combat - Hurt Creature` called 1,000 times a case over the session's
/// generator, each call's first draw read beforehand: Eruptor's Lava Lob on
/// a Chompy critical exactly when its roll is under his chance of 6
/// (37-83 of 1,000), every one at a chance of 100 (12 each); a Chompy's
/// bite on him turned away exactly when its roll is under his armour's
/// half, 3 (14-46), and at armour 200 landing only on a roll of 100 (1-20);
/// with his invulnerable flag on (an eruption's out, AH.10's `erupt_bit`)
/// none of 100 takes anything, and off each takes its 11, at armour 0 (the
/// eruption test's out window, which a fight's draws needn't land a bite
/// in: AH.232's don't).
/// The calls run back to back, no step between, so nothing the fight does
/// meanwhile (a Chompy walking off the pit's edge to its death) moves the
/// numbers.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn the_hurt_chains_rolls_come_out_as_the_originals() {
    println!("load before: {}", load());
    let started = Instant::now();
    let (mut run, _) = fight(Script {
        steps: 30,
        ..Script::default()
    });
    let m = run.minion.unwrap();
    let him = HERO;
    let (chompy, _) = run.placed("Enemy_Chompy(1)");
    let cid = run.placement("Enemy_Chompy(1)");
    let his_info = path(&run, m, "description", &["creature info"]).unwrap();
    let owner = his_info;
    let its_info = path(&run, cid, "description", &["creature info"]).unwrap();
    let set_hp = |run: &mut Run, info: Value| {
        assert!(run.vm.set_field(info, "hp", Value::Int(1_000_000)));
        let cp = run
            .vm
            .field(info, "character parameters")
            .map(|v| run.vm.value(v))
            .unwrap();
        assert!(run.vm.set_field(cp, "hp max", Value::Int(1_000_000)));
    };
    set_hp(&mut run, its_info);
    set_hp(&mut run, his_info);
    let hp = |run: &Run, info: Value| {
        run.vm
            .field(info, "hp")
            .and_then(|v| run.vm.value(v).as_f32())
            .unwrap()
    };
    let armour = run.vm.field(his_info, "armor").map(|v| run.vm.value(v));
    println!("his armour {armour:?}");
    assert_eq!(armour.and_then(|v| v.as_f32()), Some(6.0));
    let hurt = |run: &mut Run, args: &[(&str, Value)], target: Value| -> (f32, u32) {
        let first = run.generator.clone().next_u32();
        let before = hp(run, target);
        run.with_host(|vm, host| vm.call_with(Some(m), "Combat - Hurt Creature", args, &[], host))
            .unwrap_or_else(|h| panic!("{h}"));
        let lost = before - hp(run, target);
        (lost, first)
    };
    let lob = || {
        vec![
            ("damage", Value::Float(8.0)),
            ("target", Value::Entity(chompy)),
            ("hurt owner info", owner),
            ("critical hit", Value::Int(-1)),
            ("knockback strength", Value::Int(0)),
            ("hurt location actor", Value::Entity(him)),
        ]
    };
    // His critical chance as his joined data sums it.
    let total_crit = |run: &mut Run, crit: i32| {
        let d = run.minion_description();
        assert!(run.vm.set_field(d, "total crit", Value::Int(crit)));
    };
    for chance in [6, 100] {
        total_crit(&mut run, chance);
        let mut crits = 0;
        for _ in 0..1000 {
            let (lost, first) = hurt(&mut run, &lob(), its_info);
            let roll = random_literal(Value::Float(100.0), first)
                .unwrap()
                .as_f32()
                .unwrap();
            let critical = chance as f32 - roll > 0.0;
            if lost != if critical { 12.0 } else { 8.0 } {
                let d = path(&run, cid, "description", &[]).unwrap();
                println!(
                    "{:?} behaviour {:?} removed {} hp {}; description {:?}",
                    CHOMPIES[0],
                    run.vm.behaviour(cid),
                    run.vm.removed(cid),
                    hp(&run, its_info),
                    run.vm.fields(d)
                );
                println!("info {:?}", run.vm.fields(its_info));
            }
            assert_eq!(lost, if critical { 12.0 } else { 8.0 }, "roll {roll}");
            crits += i32::from(critical);
        }
        println!("crit chance {chance}: {crits} of 1,000 critical");
        if chance == 6 {
            assert!((37..=83).contains(&crits), "{crits}");
        } else {
            assert_eq!(crits, 1000);
        }
    }
    let bite = vec![
        ("damage", Value::Float(11.0)),
        ("target", Value::Entity(him)),
        ("critical hit", Value::Int(-1)),
        ("knockback strength", Value::Int(25)),
        ("hurt location actor", Value::Entity(chompy)),
    ];
    for armour in [6, 200] {
        assert!(run.vm.set_field(his_info, "armor", Value::Int(armour)));
        let mut away = 0;
        for _ in 0..1000 {
            let (lost, first) = hurt(&mut run, &bite, his_info);
            let roll = random_literal(Value::Int(100), first)
                .unwrap()
                .as_f32()
                .unwrap();
            let turned = armour as f32 * 0.5 - roll > 0.0;
            assert_eq!(lost, if turned { 0.0 } else { 11.0 }, "roll {roll}");
            away += i32::from(turned);
        }
        println!("armour {armour}: {away} of 1,000 turned away");
        if armour == 6 {
            assert!((14..=46).contains(&away), "{away}");
        } else {
            assert!((980..=999).contains(&away), "{away}");
        }
    }
    assert!(run.vm.set_field(his_info, "armor", Value::Int(0)));
    for (flag, want) in [(1, 0.0), (0, 11.0)] {
        assert!(run.vm.set_field(his_info, "invulnerable", Value::Int(flag)));
        for _ in 0..100 {
            let (lost, _) = hurt(&mut run, &bite, his_info);
            assert_eq!(lost, want, "invulnerable {flag}");
        }
        println!("invulnerable {flag}: each bite took {want}");
    }
    println!("{:.2?}; load after: {}", started.elapsed(), load());
}

/// A Chompy hit on a schedule (combat: No grace after a hit, Knockback),
/// the disc's own `Combat - Hurt Creature` called with a Lava Lob's
/// numbers (8, On Fire at 50, strength 25, his creature info the owner)
/// at set steps, the Chompy's health poked to 100: the first hit stuns it
/// 0.6 s; one inside a stun doesn't start it again; one within a second of
/// its end stuns nothing; hits there build its resistance past 25, and one
/// after that second, too weak to push it, neither pushes nor stuns; one
/// with the resistance gone stuns again; each push its knock time from the
/// strength less the resistance, 0.15 s at none (AH.10's `stun` staging).
/// Each hit is called in the walk where a lob's lands, in the projectile
/// manager's slice of the portal manager's tick (after the UI's tick moved
/// the game timer: AH.59's order).
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn a_chompy_hit_on_a_schedule_is_stunned_by_the_rule() {
    println!("load before: {}", load());
    let (mut run, _) = fight(Script {
        stun_health: true,
        steps: 30,
        ..Script::default()
    });
    let m = run.minion.unwrap();
    let owner = path(&run, m, "description", &["creature info"]).unwrap();
    let (chompy, _) = run.placed("Enemy_Chompy(2)");
    let on_fire = {
        let p = run.vm.program_arc();
        let d = p.macro_named("State - On Fire").expect("On Fire");
        Value::Object(p.defs[p.resolve(d).unwrap() as usize].obj)
    };
    let args = [
        ("damage", Value::Float(8.0)),
        ("target", Value::Entity(chompy)),
        ("damage state", on_fire),
        ("damage state magnitude", Value::Int(50)),
        ("knockback strength", Value::Int(25)),
        ("hurt owner info", owner),
        ("hurt location actor", Value::Entity(HERO)),
    ];
    // A stun at 27; 66 inside the second after it ends; 90, 94 and 98 in
    // that second too, building its resistance past 25 with no stun; 135,
    // out of both, too weak; 250 a stun again, 253 inside it; 420 fresh.
    let schedule = [27u32, 66, 90, 94, 98, 135, 250, 253, 420];
    let pm = scripts::portal_manager_placement(&run.vm, &run.world).expect("the portal manager");
    let mut snaps = vec![run.snap(0)];
    for k in 1..=480u32 {
        let staged = schedule.contains(&k);
        let mut hit = |vm: &mut guac_script::Vm, id, host: &mut dyn guac_script::Host| {
            if staged && id == pm {
                vm.call_with(Some(m), "Combat - Hurt Creature", &args, &[], host)?;
            }
            Ok(())
        };
        run.step_with(&mut hit).unwrap_or_else(|h| panic!("{h}"));
        snaps.push(run.snap(k as i64));
    }
    let c = 1;
    let pushes = pushes(&snaps, |s| (s.chompies[c].hurt, s.chompies[c].speed));
    let mut seen = std::collections::BTreeSet::new();
    for (i, w) in snaps.windows(2).enumerate() {
        let (a, b) = (&w[0].chompies[c], &w[1].chompies[c]);
        if b.health >= a.health {
            continue;
        }
        let k = w[1].k;
        let push = pushes.iter().find(|p| p.k == k);
        let stunned = b.hurt.mode == 1 && a.hurt.mode != 1;
        let since_end = snaps[..=i]
            .windows(2)
            .rev()
            .find(|x| x[0].chompies[c].hurt.mode == 1 && x[1].chompies[c].hurt.mode != 1)
            .map(|x| (k - x[1].k) as f32 / 60.0);
        println!(
            "F0 + {k}: -{}, resist {:.2}, push {:?}, stunned {stunned} (in one {}, {since_end:?} s after the last)",
            a.health - b.health,
            a.hurt.resist,
            push.map(|p| (p.knock, p.speeds.len())),
            a.hurt.mode == 1
        );
        assert_eq!(a.health - b.health, 8.0);
        if a.hurt.mode == 1 {
            seen.insert("inside");
            assert!(!stunned);
            assert_eq!(b.hurt.mode_timer, a.hurt.mode_timer, "not started again");
        } else if since_end.is_some_and(|t| t < 1.0) {
            seen.insert("within 1 s");
            assert!(!stunned);
        } else if a.hurt.resist >= 25.0 {
            seen.insert("too weak");
            assert!(!stunned && push.is_none());
        } else {
            seen.insert("stunned");
            assert!(stunned);
            assert_eq!(b.beh.as_deref(), Some("disabled"));
            let end = snaps[i + 1..]
                .iter()
                .find(|s| s.chompies[c].hurt.mode != 1)
                .map(|s| s.k - k)
                .expect("its stun ends");
            assert!((35..=37).contains(&end), "{end}");
        }
        if a.hurt.resist < 25.0 {
            // On the step's game time, the UI's tick ahead of the hit; on
            // the resistance the combat manager has let fall that step, as
            // a lob's hit in the projectile manager sees it (about what it
            // fell the step before).
            let p = push.expect("a push");
            let knock = |resist: f32| ((25.0 - resist) / 100.0 * 0.6).max(0.125);
            let want = knock(a.hurt.resist);
            let fell = (snaps[i.max(1) - 1].chompies[c].hurt.resist - a.hurt.resist).max(0.0);
            let seen = knock((a.hurt.resist - fell).max(0.0));
            assert!(
                (p.knock - want).abs() < 2e-4
                    || (p.knock - seen).abs() < 2e-4 * (1.0 + 10.0 * fell)
                    || a.hurt.resist < 0.5 && (p.knock - knock(0.0)).abs() < 2e-4,
                "{} against {want} (or {seen} a step's fall on)",
                p.knock
            );
        }
    }
    println!("cases {seen:?}");
    assert_eq!(seen.len(), 4, "every case staged");
    println!("load after: {}", load());
}

/// What the Chompy's bite passes `Combat - Hurt Creature` as `name` (its
/// bite's call in `S2_Enemy_Chompy.ai`, the last of the script's calls):
/// the object a path of one (or its op) names, read as the definition a
/// stub resolves to, and that definition's name.
fn bite_argument(program: &guac_script::Program, name: &str) -> (Value, String) {
    use guac_script::{Elem, Ins, Operand};
    let script = program
        .script_named("S2_Enemy_Chompy.ai")
        .expect("the Chompy's script");
    let ops = &program.scripts[script as usize].ops;
    let call = ops
        .iter()
        .rposition(|&op| called(program, op) == Some("Combat - Hurt Creature"))
        .expect("its bite's call");
    let rhs = ops[call..]
        .iter()
        .find_map(|&op| match &program.ops[op as usize] {
            Ins::Parameter(p) if program.sym(p.name) == name => Some(p.rhs),
            _ => None,
        })
        .flatten()
        .unwrap_or_else(|| panic!("no {name}"));
    let Some(Operand::Path { elems, .. }) = program.operands.get(rhs as usize) else {
        panic!("{name} isn't a path");
    };
    let obj = match elems.as_slice() {
        [Elem::Object(obj)] => *obj,
        [Elem::Op(op)] => program.op_info[*op as usize].obj,
        _ => panic!("{name} isn't one object: {elems:?}"),
    };
    let d = program.def_of(obj).expect("a definition");
    let d = program.resolve(d).unwrap_or(d);
    let def = &program.defs[d as usize];
    (Value::Object(def.obj), def.display.clone())
}

/// AH.10's pushes on him, his speed across the ground (m/s) each frame from
/// the bite's own, the least and the most of the recordings', the review's
/// recount of the 40 main drives: the 49 on open ground that started his
/// hurt reaction (its write of his deceleration holding the push at 80
/// ft/s² a frame), and the three a reaction already running met, which
/// start none (still-02 F0 + 644 and + 838 and still-04-s20261025 + 807,
/// the last into a wall from its sixth frame), easing their deceleration
/// in.
const REACTION_PUSH: [(f32, f32); 8] = [
    (24.384, 24.384),
    (23.914, 24.026),
    (23.506, 23.621),
    (23.098, 23.213),
    (22.702, 22.805),
    (22.291, 22.400),
    (21.846, 21.999),
    (21.488, 21.585),
];
const EASED_PUSH: [(f32, f32); 8] = [
    (24.384, 24.384),
    (24.325, 24.337),
    (24.068, 24.138),
    (23.554, 23.620),
    (22.642, 22.766),
    (21.220, 21.396),
    (19.221, 19.414),
    (16.487, 16.751),
];

/// Whether `speeds` holds `profile` frame by frame, within `slack` m/s.
fn holds(speeds: &[f32], profile: &[(f32, f32)], slack: f32) -> bool {
    speeds.len() >= profile.len()
        && profile
            .iter()
            .zip(speeds)
            .all(|((lo, hi), v)| (lo - slack..=hi + slack).contains(v))
}

/// Bites on him on a schedule (combat: No grace after a hit, Knockback;
/// the AH.19 and AH.20 review): the disc's own `Combat - Hurt Creature`
/// called as `Enemy_Chompy(4)`'s bite calls it (11, its damage state,
/// strength 25, from it) ahead of set steps, his armour 0 so none is turned
/// away. A bite with no reaction running or ended within a second starts
/// his hurt reaction, which holds the push at 80 ft/s² a frame; one inside
/// it, or within a second of its end, starts none, and its push eases its
/// deceleration in. Called in the walk where a Chompy's tick makes it
/// (at the portal manager's place: after his own tick, before the mover
/// update, AH.59's order), each push runs from the bite's own step frame by
/// frame inside AH.10's recorded spread, as a Chompy's own bite's does.
/// The Chompies' own bites add cases, read alike.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn bites_on_him_on_a_schedule_follow_his_reactions_rule() {
    println!("load before: {}", load());
    let (mut run, _) = fight(Script {
        armour: Some(0),
        steps: 30,
        ..Script::default()
    });
    // The bite is the Chompy's call, as its tick makes it, with its own
    // damage state.
    let (chompy, _) = run.placed("Enemy_Chompy(4)");
    let biter = run.placement("Enemy_Chompy(4)");
    let (state, state_name) = bite_argument(&run.vm.program_arc(), "damage state");
    println!("a bite's damage state: {state_name}");
    let args = [
        ("damage", Value::Float(11.0)),
        ("target", Value::Entity(HERO)),
        ("damage state", state),
        ("damage state magnitude", Value::Int(50)),
        ("critical hit", Value::Int(-1)),
        ("knockback strength", Value::Int(25)),
        ("hurt location actor", Value::Entity(chompy)),
    ];
    // Fresh at 40; inside its reaction at 60; within a second of its end
    // at 100; long after at 300.
    let schedule = [40i64, 60, 100, 300];
    let pm = scripts::portal_manager_placement(&run.vm, &run.world).expect("the portal manager");
    let mut snaps = vec![run.snap(30)];
    for k in 31..=420i64 {
        let staged = schedule.contains(&k);
        let mut bite = |vm: &mut guac_script::Vm, id, host: &mut dyn guac_script::Host| {
            if staged && id == pm {
                vm.call_with(Some(biter), "Combat - Hurt Creature", &args, &[], host)?;
            }
            Ok(())
        };
        run.step_with(&mut bite)
            .unwrap_or_else(|h| panic!("F0 + {k}: {h}"));
        snaps.push(run.snap(k));
    }
    let pushes = pushes(&snaps, |s| (s.hero_hurt, s.hero_speed));
    let mut seen = std::collections::BTreeSet::new();
    let (mut held, mut eased) = (0, 0);
    for (i, w) in snaps.windows(2).enumerate() {
        if w[1].health >= w[0].health {
            continue;
        }
        let k = w[1].k;
        let next = snaps
            .get(i + 2)
            .map_or(w[1].hero_hurt.mode, |n| n.hero_hurt.mode);
        let started = (w[1].hero_hurt.mode == 1 && w[0].hero_hurt.mode != 1)
            || (next == 1 && w[1].hero_hurt.mode != 1);
        let running = w[0].hero_hurt.mode == 1;
        let since_end = snaps[..=i]
            .windows(2)
            .rev()
            .find(|x| x[0].hero_hurt.mode == 1 && x[1].hero_hurt.mode != 1)
            .map(|x| (k - x[1].k) as f32 / 60.0);
        let push = pushes.iter().find(|p| p.k == k);
        println!(
            "F0 + {k}: -{}, resist {:.2}, push {:?}, started {started} (running {running}, {since_end:?} s after the last)",
            w[0].health - w[1].health,
            w[0].hero_hurt.resist,
            push.map(|p| (p.knock, p.speeds.clone()))
        );
        if w[0].hero_hurt.resist >= 25.0 {
            seen.insert("too weak");
            assert!(!started && push.is_none(), "too weak to push him");
            continue;
        }
        let p = push.expect("a push");
        let staged = schedule.contains(&k);
        // Into a wall (or a body) a push stops short: only open ground is
        // held to a profile. A stop shows as a speed down to nothing or a
        // step losing more than either profile ever loses in one (AS.448:
        // F0 + 300's push meets something its second step, 24.4 to 6.5 ft/s,
        // and with `Enemy_Chompy(2)` at its recorded place since its idle
        // walks it slows to 3.7 by its eighth, not 0).
        let open = p.speeds.len() >= 8
            && p.speeds[..8].iter().all(|v| *v > 1.0)
            && p.speeds[..8].windows(2).all(|w| w[0] - w[1] < 5.0);
        if running || since_end.is_some_and(|t| t < 1.0) {
            seen.insert(if running { "inside" } else { "within 1 s" });
            assert!(!started, "a bite at F0 + {k} started his reaction");
            if staged && open {
                eased += 1;
                assert!(
                    holds(&p.speeds, &EASED_PUSH, 0.1),
                    "F0 + {k}: {:?} against AH.10's eased {EASED_PUSH:?}",
                    p.speeds
                );
            }
        } else {
            seen.insert("fresh");
            assert!(started, "a bite at F0 + {k} started no reaction");
            if staged && open {
                held += 1;
                assert!(
                    holds(&p.speeds, &REACTION_PUSH, 0.02),
                    "F0 + {k}: {:?} against AH.10's {REACTION_PUSH:?}",
                    p.speeds
                );
            }
        }
    }
    println!("cases {seen:?}; {held} held at 80 ft/s², {eased} eased");
    for case in ["fresh", "inside", "within 1 s"] {
        assert!(seen.contains(case), "{case} staged");
    }
    assert!(held >= 1 && eased >= 2, "each push's profile checked");
    println!("load after: {}", load());
}

/// The player loop's stretches on the disc (openspec AH.20, the AH.19 and
/// AH.20 review): each found in `Spyro_PortalManager.ai`'s tick where the
/// original's tick holds it (ops 3780-3869 the death sequence, 3870-3873
/// the hurts' upkeep, 3874-3878 the combat manager, 3879-3883 the
/// projectile manager, 3964-4024 a player's orbs, loot and health, 4118
/// the last frame's time), and the orbs' call at `GameSystems.ai`'s
/// 356-360: a portal manager whose shape moved fails here, not quietly.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn the_player_loops_stretches_are_the_portal_managers_own() {
    let (run, _) = run_on(Mode::Strict);
    let l = &run.player_loop;
    let program = run.vm.program_arc();
    let script = l.script.expect("the portal manager");
    assert_eq!(program.script_named("Spyro_PortalManager.ai"), Some(script));
    let ops = &program.scripts[script as usize].ops;
    assert_eq!(l.death, Some(3780..3870));
    assert_eq!(l.hurts, Some(3870..3874));
    assert_eq!(l.combat, Some(3874..3879));
    assert_eq!(l.projectiles, Some(3879..3884));
    assert_eq!(l.player, Some(3964..4025));
    assert_eq!(l.last_frame, Some(4118..4119));
    let head =
        |r: &Option<std::ops::Range<u32>>| called(&program, ops[r.clone().unwrap().start as usize]);
    assert_eq!(head(&l.combat), Some("Combat - Manage Combat"));
    assert_eq!(head(&l.projectiles), Some("Manage Projectiles"));
    assert_eq!(head(&l.player), Some("XP Balls - Collect XP Balls"));
    let (gs, orbs) = l.orbs.clone().expect("the game systems' orbs");
    assert_eq!(program.script_named("GameSystems.ai"), Some(gs));
    assert_eq!(orbs, 356..361);
    let gops = &program.scripts[gs as usize].ops;
    assert_eq!(
        called(&program, gops[orbs.start as usize]),
        Some("Xp Balls - Xp Ball Control")
    );
}

/// One orb as a run sees it (openspec AH.20): its worth and the steps from
/// F0 it came out (listed among the active or launching), came down (left
/// the launching set), was taken (into his player's `xp balls collecting`)
/// and arrived (left it, its worth paid); his distance to it, in space and
/// across the ground, ft, at the end of the step before it was taken (what
/// the take read), and across the ground at the end of the step it came
/// down.
#[derive(Debug, Clone, Default)]
struct OrbLife {
    worth: i32,
    out: i64,
    down: Option<i64>,
    taken: Option<i64>,
    arrived: Option<i64>,
    taken_from: Option<(f32, f32)>,
    down_ground: Option<f32>,
    /// Its height each step it's listed, m (the idle bounces, the review's).
    heights: Vec<(i64, f32)>,
    /// Each step it's in his collecting set: whether `scripts::orbs` lists
    /// it flying, and its distance to his pivot across the ground, m
    /// (AH.281: the TV draws its flight off that list).
    flight: Vec<(i64, bool, f32)>,
}

/// What the orbs' sets hold after a step: each orb's entity, its worth
/// and where it is.
#[derive(Debug, Clone, Default)]
struct OrbSets {
    active: Vec<(u64, i32, Vec3)>,
    launching: Vec<u64>,
    collecting: Vec<u64>,
}

impl Run {
    /// `combat control data.$xp ball control`.
    fn xp_control(&self) -> Option<Value> {
        let g = self.vm.program().global_named("combat control data")?;
        let c = self.vm.value(self.vm.global_peek(g)?);
        self.vm
            .field(c, "xp ball control")
            .map(|v| self.vm.value(v))
    }

    /// Each ball of `set` (a set of `Xp Ball Movement`): its orb's entity
    /// and worth.
    fn balls(&self, set: Value) -> Vec<(u64, i32)> {
        let items = self.vm.set(set).map(<[Value]>::to_vec).unwrap_or_default();
        items
            .into_iter()
            .filter_map(|b| {
                let b = self.vm.value(b);
                let xb = self.vm.field(b, "xp ball").map(|v| self.vm.value(v))?;
                let orb = match self.vm.field(xb, "orb").map(|v| self.vm.value(v)) {
                    Some(Value::Entity(e)) => e,
                    _ => return None,
                };
                let worth = self
                    .vm
                    .field(xb, "xp val")
                    .and_then(|v| self.vm.value(v).as_i32())?;
                Some((orb, worth))
            })
            .collect()
    }

    fn orb_sets(&self) -> OrbSets {
        let Some(xbc) = self.xp_control() else {
            return OrbSets::default();
        };
        let set = |name: &str| self.vm.field(xbc, name).map(|v| self.vm.value(v));
        let mut active: Vec<(u64, i32, Vec3)> = Vec::new();
        for n in ["all active balls", "balls launching"] {
            for (orb, worth) in set(n).map(|s| self.balls(s)).unwrap_or_default() {
                if !active.iter().any(|a| a.0 == orb) {
                    let at = self.world.actor(orb).map_or(Vec3::ZERO, |a| a.position);
                    active.push((orb, worth, at));
                }
            }
        }
        let launching = set("balls launching")
            .map(|s| self.balls(s).into_iter().map(|b| b.0).collect())
            .unwrap_or_default();
        let collecting = self
            .minion
            .and_then(|m| {
                path(
                    self,
                    m,
                    "my Minion Description",
                    &["player joined data", "xp balls collecting"],
                )
            })
            .map(|s| self.balls(s).into_iter().map(|b| b.0).collect())
            .unwrap_or_default();
        OrbSets {
            active,
            launching,
            collecting,
        }
    }

    /// His player's `player stat tracking.$exp collected`: what
    /// `Game - Award Experience` has paid this session (the figure's own
    /// experience is AH.23's buffer).
    fn exp_collected(&self) -> i32 {
        self.minion
            .and_then(|m| {
                path(
                    self,
                    m,
                    "my Minion Description",
                    &[
                        "player joined data",
                        "player stat tracking",
                        "exp collected",
                    ],
                )
            })
            .and_then(|v| v.as_i32())
            .unwrap_or(0)
    }
}

/// Follows every orb from step `from` (F0 + `from`) for `steps` steps,
/// `walk` moving the hero before each (given the orbs as the last step left
/// them), and returns each orb's life by its entity and each step's
/// experience paid.
fn follow_orbs(
    run: &mut Run,
    from: i64,
    steps: i64,
    mut walk: impl FnMut(&mut Run, i64, &OrbSets),
) -> (BTreeMap<u64, OrbLife>, Vec<(i64, i32)>) {
    let mut lives: BTreeMap<u64, OrbLife> = BTreeMap::new();
    let mut paid = Vec::new();
    let mut before = run.orb_sets();
    let mut exp_before = run.exp_collected();
    for f in from..from + steps {
        walk(run, f, &before);
        let hero_at_start = run.hero().pivot;
        run.step().unwrap_or_else(|h| panic!("F0 + {f}: {h}"));
        let now = run.orb_sets();
        for (orb, worth, at) in &now.active {
            let life = lives.entry(*orb).or_insert(OrbLife {
                worth: *worth,
                out: f,
                ..OrbLife::default()
            });
            life.heights.push((f, at.y));
            if life.down.is_none() && !now.launching.contains(orb) {
                life.down = Some(f);
                let d = *at - run.hero().pivot;
                life.down_ground = Some(feet(d.x.hypot(d.z)));
            }
        }
        let listed = scripts::orbs(&run.vm, &run.world);
        for orb in &now.collecting {
            let life = lives.get_mut(orb).expect("a taken orb came out");
            let drawn = listed
                .iter()
                .find(|o| o.actor == *orb)
                .filter(|o| o.state == scripts::OrbState::Flying);
            // Across the ground: it flies at his middle, over his pivot, so
            // in space the last steps can read further off as it rises.
            life.flight.push((
                f,
                drawn.is_some(),
                drawn.map_or(f32::NAN, |o| {
                    let d = o.at - run.hero().pivot;
                    d.x.hypot(d.z)
                }),
            ));
            if life.taken.is_none() {
                life.taken = Some(f);
                // Where it was, and he, as the take read them: the step
                // before's end.
                let at = before
                    .active
                    .iter()
                    .find(|a| a.0 == *orb)
                    .map_or(Vec3::ZERO, |a| a.2);
                let d = at - hero_at_start;
                // As the take measures it (`positionmeasurement.horizontal
                // distance`, the host's hypot).
                let ground = feet(d.x.hypot(d.z));
                life.taken_from = Some((feet(d.length()), ground));
                // Landed and taken in one step (the orbs' control lands it
                // ahead of the portal manager's collecting, AH.59's order):
                // down where the take found it.
                if life.down.is_none() {
                    life.down = Some(f);
                    life.down_ground = Some(ground);
                }
            }
        }
        for orb in &before.collecting {
            if !now.collecting.contains(orb) {
                lives.get_mut(orb).unwrap().arrived = Some(f);
            }
        }
        let exp = run.exp_collected();
        if exp != exp_before {
            paid.push((f, exp - exp_before));
        }
        exp_before = exp;
        before = now;
    }
    (lives, paid)
}

/// A lob's kill and its orbs against AH.10's (openspec AH.20, pickups'
/// Experience comes out as orbs and A hero collects orbs): each Chompy
/// beaten makes its experience times the save's multiplier in 1-point
/// orbs; they come out two a step from the second step after the kill
/// (AH.59's order), and down within 1.2 s (AH.10's 4-72 frames); one down
/// within 20 ft of him across the ground is taken the step it comes down,
/// never in the air, and flies in at 55 ft/s, paying its worth the
/// step it arrives (AH.10: 8.4 ft in 10 frames, 20 ft in 22); those out of
/// reach stay until he walks within 20 ft across the ground. Returns the
/// lives, the experience paid and how many Chompies the lob beat.
/// A lob's orbs followed ([`lob_and_collect`]): each orb's life, the
/// experience paid by step, how many the lob beat and the step it did.
struct Lobbed {
    lives: BTreeMap<u64, OrbLife>,
    paid: Vec<(i64, i32)>,
    beaten: usize,
    kill: i64,
    /// His figure's values at the end (AH.23).
    figure: guacamole::figure::Values,
}

fn lob_and_collect(mult: Option<f32>) -> Lobbed {
    let (mut run, _) = fight(Script {
        lob: Some(20),
        xp_multiplier: mult,
        steps: 40,
        ..Script::default()
    });
    let health = |run: &Run, c: usize| {
        let id = run.placement(CHOMPIES[c]);
        path(run, id, "description", &["creature info", "hp"])
            .and_then(|v| v.as_f32())
            .unwrap_or(0.0)
    };
    let mut beaten = [false; 4];
    let mut kill: Option<i64> = None;
    // Where he stands, then once every orb is down a walk to each left,
    // 4 m/s across the ground.
    let mut target: Option<u64> = None;
    let (lives, paid) = follow_orbs(&mut run, 40, 900, |run, f, sets| {
        for (c, b) in beaten.iter_mut().enumerate() {
            if !*b && health(run, c) <= 0.0 {
                *b = true;
                // Its health read 0 at the end of the step before.
                kill.get_or_insert(f - 1);
            }
        }
        if f < 200 || sets.active.iter().any(|a| sets.launching.contains(&a.0)) {
            return;
        }
        if target
            .is_none_or(|t| !sets.active.iter().any(|a| a.0 == t) || sets.collecting.contains(&t))
        {
            let h = run.hero().pivot;
            target = sets
                .active
                .iter()
                .filter(|a| !sets.collecting.contains(&a.0))
                .min_by(|a, b| (a.2 - h).length().total_cmp(&(b.2 - h).length()))
                .map(|a| a.0);
        }
        let Some(at) = target.and_then(|t| sets.active.iter().find(|a| a.0 == t)) else {
            return;
        };
        let h = run.hero().pivot;
        let d = Vec3::new(at.2.x - h.x, 0.0, at.2.z - h.z);
        if d.length() > 0.1 {
            let to = h + d.normalize() * (4.0 / 60.0) - Vec3::Y;
            let facing = run.hero().facing;
            run.put(to, facing);
        }
    });
    let n = beaten.iter().filter(|b| **b).count();
    let kill = kill.expect("the lob beats a Chompy");
    println!("the lob beats {n} at F0 + {kill}");
    let figure = run.figure_values().expect("his figure joined with him");
    Lobbed {
        lives,
        paid,
        beaten: n,
        kill,
        figure,
    }
}

fn check_orbs(l: &Lobbed, per_chompy: usize) {
    let Lobbed {
        lives,
        paid,
        beaten,
        kill,
        figure,
    } = l;
    let (beaten, kill) = (*beaten, *kill);
    assert_eq!(lives.len(), per_chompy * beaten, "orbs per Chompy beaten");
    assert!(lives.values().all(|l| l.worth == 1), "every one worth 1");
    let mut outs: BTreeMap<i64, usize> = BTreeMap::new();
    for l in lives.values() {
        *outs.entry(l.out).or_default() += 1;
    }
    println!("out per step {outs:?}");
    assert!(outs.values().all(|&n| n <= 2), "two a step at most");
    let first = *outs.keys().next().unwrap();
    // The second step after the kill, as in all 69 of AH.10's lob kills
    // (the first orb listed two records after the one the Chompy's health
    // first reads 0 in; AH.59's review). The order before AH.59's had it
    // the step after.
    assert_eq!(
        first,
        kill + 2,
        "the first out at F0 + {first}, the kill at F0 + {kill}"
    );
    let mut taken_where_they_lay = 0;
    let mut walked_to = 0;
    for (orb, l) in lives {
        let down = l.down.expect("every orb comes down");
        let fall = down - l.out;
        println!(
            "orb {orb:#x}: out F0 + {} ({} after the first), down {fall} steps on {:.2} ft across, taken {:?} from {:?}, arrived {:?}",
            l.out,
            l.out - first,
            l.down_ground.unwrap(),
            l.taken,
            l.taken_from,
            l.arrived
        );
        assert!((1..=72).contains(&fall), "down within 1.2 s: {fall}");
        let taken = l.taken.expect("every orb taken, as he walks in");
        assert!(taken >= down, "never taken in the air");
        let (space, ground) = l.taken_from.unwrap();
        // The take reads the step's own points, which `taken_from` has off
        // the step before's end, so to a few micrometres: AH.195's order,
        // moving every draw, landed an orb the take found within 20 ft at
        // 20.000011 by that reading.
        assert!(
            ground <= 20.0 + 1e-4,
            "within 20 ft across the ground: {ground}"
        );
        if l.down_ground.unwrap() <= 20.0 {
            // Down within reach: taken the step it lands, as AH.10's (every
            // orb landed within 20 ft of him went that frame, 178 of 178).
            assert_eq!(taken, down, "taken as it comes down");
            taken_where_they_lay += 1;
        } else {
            // Walked to: out of reach as it came down.
            walked_to += 1;
        }
        let arrived = l.arrived.expect("every orb taken arrives");
        let want = (space / 55.0 * 60.0 - 1e-3).ceil() as i64;
        // Taken the step it lands, its distance is read off the step
        // before's, a step's fall higher; walked to, he closes on it as it
        // flies (AH.10's: the rest sooner as he walked in): up to a step
        // longer than its flight either way.
        let early = i64::from(taken == down || l.down_ground.unwrap() > 20.0);
        assert!(
            (want - early..=want + 1).contains(&(arrived - taken)),
            "{space:.2} ft in {} steps, want {want}",
            arrived - taken
        );
        assert!(
            paid.iter().any(|(f, _)| *f == arrived),
            "its worth paid the step it arrives"
        );
        // AH.281: listed flying every step from its take to the one before
        // it arrives, closing on him each step, so the TV draws its flight.
        let steps: Vec<i64> = l.flight.iter().map(|s| s.0).collect();
        assert_eq!(
            steps,
            (taken..arrived).collect::<Vec<_>>(),
            "in his collecting set from the take until it arrives"
        );
        assert!(
            l.flight.iter().all(|s| s.1),
            "listed flying every step in: {:?}",
            l.flight
        );
        // Closing on him from its first step in flight on: it leaves the
        // take at rest, so him walking off (4 m/s) can open the gap over
        // that step (the AT.44 run's orb taken at F0 + 505: 5.720 ft to
        // 5.736, then closing), by no more than his step at that speed,
        // 0.22 ft (AT.44's review: the others close 0.012-0.050 ft there).
        assert!(
            l.flight
                .windows(2)
                .take(1)
                .all(|w| w[1].2 < w[0].2 + 4.0 * FEET_PER_METRE / 60.0),
            "his step at most over its first: {:?}",
            l.flight
        );
        assert!(
            l.flight.windows(2).skip(1).all(|w| w[1].2 < w[0].2 + 1e-3),
            "closing on him: {:?}",
            l.flight
        );
    }
    let total: i32 = paid.iter().map(|p| p.1).sum();
    assert_eq!(total as usize, lives.len(), "every orb's worth paid");
    // His figure joined fresh: its words hold what the scripts paid, and so
    // does the row the TV's map writes (AH.23).
    let row = row_after(&[*figure]);
    println!("his figure {figure:?}, the row {row:?}");
    assert_eq!(figure.xp as i32, total, "the words hold the scripts' award");
    assert_eq!(row.xp as i32, total, "and the row");
    println!(
        "{taken_where_they_lay} taken where they came down, {walked_to} walked to; {total} experience"
    );
    assert!(walked_to > 0, "some out of reach as they come down");
    // Resting out of reach, an orb bounces every 1.5-2 s (the idle update
    // on the game systems' clock, on screen answered yes;
    // stand-in ledger: `on-screen`):
    // AH.10's 427 bounces of resting orbs came 1.515-2.002 s apart (the
    // AH.19 and AH.20 review). A bounce starts where its height moves after
    // three steps still.
    let mut gaps: Vec<i64> = Vec::new();
    for l in lives.values() {
        let h = &l.heights;
        let starts: Vec<i64> = (3..h.len())
            .filter(|&j| {
                (h[j].1 - h[j - 1].1).abs() > 1e-6
                    && (1..3).all(|n| (h[j - n].1 - h[j - n - 1].1).abs() < 1e-6)
                    && h[j].0 - h[j - 3].0 == 3
                    && l.down.is_some_and(|d| h[j].0 > d)
            })
            .map(|j| h[j].0)
            .collect();
        gaps.extend(starts.windows(2).map(|w| w[1] - w[0]));
    }
    println!(
        "idle bounces {} apart (steps): {:?}",
        gaps.len(),
        (gaps.iter().min(), gaps.iter().max())
    );
    assert!(!gaps.is_empty(), "resting orbs bounce");
    for g in &gaps {
        assert!((90..=121).contains(g), "a bounce {g} steps after the last");
    }
}

/// AH.10's orbs at guacamole's multiplier, 1 (a fresh save): four of 1 a
/// Chompy, so the lob's two make eight and 8 experience.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn a_beaten_chompys_orbs_come_down_and_fly_to_him_as_ah10s() {
    println!("load before: {}", load());
    check_orbs(&lob_and_collect(None), 4);
    println!("load after: {}", load());
}

/// At the oracle's save's multiplier, 1.1 (AH.4's read, one accolade
/// done): a Chompy's 4.4 makes five orbs of 1, the fraction one more
/// (AH.10: the twenty fights' 80 Chompies made 400).
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn at_the_oracles_multiplier_a_chompy_makes_five_orbs() {
    println!("load before: {}", load());
    check_orbs(&lob_and_collect(Some(1.1)), 5);
    println!("load after: {}", load());
}

/// A big orb on the disc's own macro (openspec AH.20; pickups' A big orb):
/// `Xp Balls - Create Exp Balls` called as `Combat - Kill Creature` calls
/// it, for a creature worth 50, 1,000 times on the session's seeded
/// generator, the orbs left waiting to come out (the macro fades the
/// oldest past 50 itself): its first orb is 25 between 207 and 288 times
/// (25 in 101, mean +- 3 sd) and 50 otherwise, every kill's orbs summing
/// to 50.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn a_big_orb_splits_by_the_discs_roll() {
    println!("load before: {}", load());
    // At anchor B, the four awake and their descriptions built.
    let (mut run, _) = fight(Script {
        steps: 1,
        ..Script::default()
    });
    let id = run.placement("Enemy_Chompy(1)");
    let info = path(&run, id, "description", &["creature info"]).unwrap();
    let params = run
        .vm
        .field(info, "character parameters")
        .map(|v| run.vm.value(v))
        .unwrap();
    let started = Instant::now();
    let mut first: BTreeMap<i32, usize> = BTreeMap::new();
    let mut splits: BTreeMap<Vec<i32>, usize> = BTreeMap::new();
    let next_id = |run: &Run| {
        let xbc = run.xp_control().unwrap();
        run.vm
            .field(xbc, "Next Ball ID")
            .and_then(|v| run.vm.value(v).as_i32())
            .unwrap()
    };
    for _ in 0..1000 {
        // Kill Creature zeroes the experience after the call.
        assert!(run.vm.set_field(params, "exp value", Value::Int(50)));
        // This kill's orbs: their ids from the next one on (the pool keeps
        // older ones, the clean-up leaving it, and prunes it to 50 itself).
        let from = next_id(&run);
        run.with_host(|vm, host| {
            vm.call_with(
                Some(id),
                "Xp Balls - Create Exp Balls",
                &[
                    ("incoming creature info", info),
                    ("spawn loc", Value::Null),
                    ("force count", Value::Int(-1)),
                    ("force value", Value::Int(-1)),
                    ("force h rate", Value::Int(-1)),
                    ("time mult", Value::Float(1.0)),
                    ("elemental zone bonus", Value::Int(0)),
                ],
                &[],
                host,
            )
        })
        .unwrap_or_else(|h| panic!("{h}"));
        let xbc = run.xp_control().unwrap();
        let mut balls: BTreeMap<i32, i32> = BTreeMap::new();
        for n in ["ball movement pool", "balls launching"] {
            let set = run.vm.field(xbc, n).map(|v| run.vm.value(v)).unwrap();
            for b in run.vm.set(set).map(<[Value]>::to_vec).unwrap_or_default() {
                let b = run.vm.value(b);
                let xb = run.vm.field(b, "xp ball").map(|v| run.vm.value(v)).unwrap();
                let get = |n: &str| {
                    run.vm
                        .field(xb, n)
                        .and_then(|v| run.vm.value(v).as_i32())
                        .unwrap()
                };
                if get("my ID") >= from {
                    balls.insert(get("my ID"), get("xp val"));
                }
            }
        }
        let worths: Vec<i32> = balls.into_values().collect();
        assert_eq!(worths.iter().sum::<i32>(), 50, "{worths:?}");
        *first.entry(worths[0]).or_default() += 1;
        *splits.entry(worths.clone()).or_default() += 1;
    }
    let xbc = run.xp_control().unwrap();
    let pool = run
        .vm
        .field(xbc, "ball movement pool")
        .and_then(|v| run.vm.set(run.vm.value(v)).map(<[Value]>::len))
        .unwrap();
    println!("the pool at the end: {pool} (its own pruning past 50)");
    assert!(pool <= 60, "{pool}");
    println!(
        "first orb {first:?}; splits {splits:?}; {:.1?}",
        started.elapsed()
    );
    assert_eq!(first.keys().copied().collect::<Vec<_>>(), [25, 50]);
    assert!((207..=288).contains(&first[&25]), "{}", first[&25]);
    println!("load after: {}", load());
}

/// An AH.11 coin drive read back (openspec AH.20): each record's game time
/// (s from its first, by the oracle's clamped frame times), the hero's
/// pivot, the loot entries listed (by placement) and his figure's gold.
struct CoinDrive {
    name: String,
    t: Vec<f32>,
    hero: Vec<Vec3>,
    loot: Vec<Vec<String>>,
    gold: Vec<f32>,
}

impl CoinDrive {
    fn read(dir: &Path) -> Self {
        let json = |n: &str| -> serde_json::Value {
            serde_json::from_str(&std::fs::read_to_string(dir.join(n)).unwrap()).unwrap()
        };
        let rec = json("recording.json");
        let records = json("chain-records.json");
        let mut t = vec![0.0f32];
        for r in rec
            .as_array()
            .unwrap()
            .iter()
            .take(records.as_array().unwrap().len() - 1)
        {
            let c = &r["clock"];
            let dt = if c["logic_stopped"].as_bool().unwrap() {
                0.0
            } else {
                let pr = c["presentation_rate"].as_f64().unwrap() as f32;
                let d = (c["frame_delta"].as_f64().unwrap() as f32).clamp(0.5 * pr, 3.0 * pr);
                d * c["logic_scale"].as_f64().unwrap() as f32
                    * c["object_scale"].as_f64().unwrap() as f32
            };
            t.push(t.last().unwrap() + dt);
        }
        let (mut hero, mut loot, mut gold) = (Vec::new(), Vec::new(), Vec::new());
        for r in records.as_array().unwrap() {
            let items = r["items"].as_array().unwrap();
            let h = items.iter().find(|i| i["kind"] == "hero").unwrap();
            let p: Vec<f32> = h["body"]["position"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap() as f32)
                .collect();
            hero.push(Vec3::new(p[0], p[1], p[2]));
            gold.push(h["vars"]["gold"].as_f64().unwrap() as f32);
            loot.push(
                items
                    .iter()
                    .filter(|i| i["kind"] == "coin")
                    .map(|i| i["placement"].as_str().unwrap().to_owned())
                    .collect(),
            );
        }
        CoinDrive {
            name: dir.file_name().unwrap().to_string_lossy().into_owned(),
            t,
            hero,
            loot,
            gold,
        }
    }

    /// Where he was at game time `at`, between the records either side.
    fn hero_at(&self, at: f32) -> Vec3 {
        let k = self.t.partition_point(|&x| x <= at).max(1) - 1;
        if k + 1 >= self.t.len() {
            return *self.hero.last().unwrap();
        }
        let span = (self.t[k + 1] - self.t[k]).max(1e-6);
        let x = ((at - self.t[k]) / span).clamp(0.0, 1.0);
        self.hero[k].lerp(self.hero[k + 1], x)
    }

    /// Each coin taken in the drive: the game time of the record its entry
    /// is first gone from, and his distance to it in space then (ft).
    fn takes(&self, coin_at: impl Fn(&str) -> Vec3) -> BTreeMap<String, (f32, f32)> {
        let mut out = BTreeMap::new();
        for k in 1..self.loot.len() {
            for c in &self.loot[k - 1] {
                if !self.loot[k].contains(c) {
                    let d = feet((coin_at(c) - self.hero[k - 1]).length());
                    out.insert(c.clone(), (self.t[k], d));
                }
            }
        }
        out
    }

    /// Each rise of his gold: game time and by how much.
    fn gold_rises(&self) -> Vec<(f32, f32)> {
        (1..self.gold.len())
            .filter(|&k| self.gold[k] > self.gold[k - 1])
            .map(|k| (self.t[k], self.gold[k] - self.gold[k - 1]))
            .collect()
    }
}

impl Run {
    /// The loot in play (`Macros_UI`'s `LootInPlay`) and his player's
    /// `loot i collect`: each entry's coin, by its placement's name.
    fn coins(&self) -> (Vec<String>, Vec<String>) {
        let ui_obj = self
            .files
            .placed
            .iter()
            .find(|p| p.name == "Macros_UI")
            .unwrap()
            .obj;
        let ui = self.vm.placement_of(self.handles[&ui_obj]).unwrap();
        let names = |set: Option<Value>| -> Vec<String> {
            let items = set
                .and_then(|s| self.vm.set(self.vm.value(s)).map(<[Value]>::to_vec))
                .unwrap_or_default();
            items
                .into_iter()
                .filter_map(|e| {
                    let e = self.vm.value(e);
                    let a = self.vm.field(e, "lootActor").map(|v| self.vm.value(v))?;
                    let Value::Entity(h) = a else {
                        return None;
                    };
                    let obj = self.handles.iter().find(|(_, x)| **x == h)?.0;
                    self.files
                        .placed
                        .iter()
                        .find(|p| p.obj == *obj)
                        .map(|p| p.name.clone())
                })
                .collect()
        };
        let in_play = names(self.vm.local(ui, "LootInPlay"));
        let collecting = names(self.minion.and_then(|m| {
            path(
                self,
                m,
                "my Minion Description",
                &["player joined data", "loot i collect"],
            )
        }));
        (in_play, collecting)
    }

    /// His player's `player stat tracking.$loot collected`: what
    /// `Game - Award Money` has paid this session (the figure's own gold is
    /// AH.23's buffer).
    fn loot_collected(&self) -> i32 {
        self.minion
            .and_then(|m| {
                path(
                    self,
                    m,
                    "my Minion Description",
                    &[
                        "player joined data",
                        "player stat tracking",
                        "loot collected",
                    ],
                )
            })
            .and_then(|v| v.as_i32())
            .unwrap_or(0)
    }
}

/// AH.11's coin drives replayed headless (openspec AH.20; pickups' Coins):
/// the hero put each step where the drive had him at that game time, from
/// the level's start with his scripts joined. A coin is taken at a check
/// every 0.25 s (15 steps) once within 12 ft of him in space, and not at
/// the check before; its gold paid 0.48 s (29 steps) on, one taken while
/// another slides starting both again so they pay together; within a
/// check's 0.25 s of the drive's own take, by the same coins and the same
/// gold. `Coin_spinning(1)` was taken before anchor F, so it's left out of
/// the fall line's drives.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP and AH.11's recordings; run on the Mac"]
fn spinning_coins_fly_to_him_and_pay_as_ah11s() {
    println!("load before: {}", load());
    let root = env_or_dotenv("GUAC_CAPTURE_DIR").expect("GUAC_CAPTURE_DIR: AH.11's recordings");
    let base = Path::new(&root).join("BLUS30968");
    let mut drives = Vec::new();
    for f in ["ah11-coinsw-1792571832", "ah11-coinsf-1792572230"] {
        let mut d: Vec<PathBuf> = std::fs::read_dir(base.join(f))
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.join("chain-records.json").is_file())
            .collect();
        d.sort();
        drives.extend(d);
    }
    assert_eq!(drives.len(), 6);
    for dir in drives {
        let drive = CoinDrive::read(&dir);
        let (mut run, _) = joined(Mode::Strict);
        let coin_at = |run: &Run, c: &str| run.placed(c).1;
        let theirs = drive.takes(|c| {
            run.files
                .placed
                .iter()
                .find(|p| p.name == c && p.obj.unit == LEVEL)
                .map_or(Vec3::ZERO, |p| Vec3::from_array(p.position))
        });
        let skip = |c: &str| c == "Coin_spinning(1)" || !scripts::PICKUPS.contains(&c);
        let gold_theirs: f32 = drive
            .gold_rises()
            .iter()
            .filter(|(t, _)| *t > 0.0)
            .map(|g| g.1)
            .sum();
        // Two seconds at the drive's start first, for what was taken before
        // it (the fall line's first coin, which wakes as he comes within its
        // range and can't be taken for 0.7 s) to be taken and paid.
        for _ in 0..120 {
            let hero = run.hero_mut();
            hero.pivot = drive.hero[0];
            hero.walk.velocity = Vec3::ZERO;
            run.step().unwrap_or_else(|h| panic!("{}: {h}", drive.name));
        }
        // Ours: the hero where the drive had him, each step.
        let steps = (drive.t.last().unwrap() * 60.0) as i64 + 60;
        let mut ours: BTreeMap<String, (i64, f32)> = BTreeMap::new();
        let mut paid: Vec<(i64, i32)> = Vec::new();
        let (mut before, _) = run.coins();
        let mut paid_before = run.loot_collected();
        let mut checks: Vec<i64> = Vec::new();
        let timer = |run: &Run| {
            let m = run.minion.unwrap();
            path(
                run,
                m,
                "my Minion Description",
                &["player joined data", "timer"],
            )
            .and_then(|v| v.as_f32())
            .unwrap_or(0.0)
        };
        let mut timer_before = timer(&run);
        for s in 0..steps {
            let at = drive.hero_at(s as f32 / 60.0);
            let hero = run.hero_mut();
            hero.pivot = at;
            hero.walk.velocity = Vec3::ZERO;
            let from = at;
            run.step()
                .unwrap_or_else(|h| panic!("{}: step {s}: {h}", drive.name));
            let t = timer(&run);
            if t != timer_before {
                checks.push(s);
            }
            timer_before = t;
            let (now, _) = run.coins();
            for c in &before {
                if !now.contains(c) {
                    let d = feet((coin_at(&run, c) - from).length());
                    ours.insert(c.clone(), (s, d));
                }
            }
            before = now;
            let p = run.loot_collected();
            if p != paid_before {
                paid.push((s, p - paid_before));
            }
            paid_before = p;
        }
        let ours: BTreeMap<String, (i64, f32)> =
            ours.into_iter().filter(|(c, _)| !skip(c)).collect();
        let theirs: BTreeMap<String, (f32, f32)> =
            theirs.into_iter().filter(|(c, _)| !skip(c)).collect();
        println!(
            "{}: theirs {theirs:?}, gold +{gold_theirs}; ours {ours:?}, paid {paid:?}",
            drive.name
        );
        assert_eq!(
            ours.keys().collect::<Vec<_>>(),
            theirs.keys().collect::<Vec<_>>(),
            "the same coins taken"
        );
        for (c, (s, d)) in &ours {
            assert!(*d <= 12.0, "{c}: taken {d:.2} ft off");
            assert!(checks.contains(s), "{c}: taken at a check");
            // Not within 12 ft at the check before.
            let prev = checks.iter().rev().find(|x| **x < *s).copied();
            if let Some(p) = prev {
                let then = drive.hero_at(p as f32 / 60.0);
                let d0 = feet((coin_at(&run, c) - then).length());
                assert!(
                    d0 > 12.0,
                    "{c}: within reach at the check before ({d0:.2} ft)"
                );
            }
            let (t, _) = theirs[c];
            let ours_t = *s as f32 / 60.0;
            assert!(
                (ours_t - t).abs() <= 0.25 + 1.0 / 60.0 + 0.03,
                "{c}: ours {ours_t:.3} s, theirs {t:.3} s"
            );
        }
        // Paid 0.48 s after the last take before it: 29 steps.
        let mut takes: Vec<i64> = ours.values().map(|v| v.0).collect();
        takes.sort();
        for (s, n) in &paid {
            let last = *takes
                .iter()
                .rev()
                .find(|t| *t < s)
                .expect("a take before it");
            assert_eq!(
                s - last,
                29,
                "{}: paid {n} at {s}, the last take {last}",
                drive.name
            );
        }
        let ours_gold: i32 = paid.iter().map(|p| p.1).sum();
        assert_eq!(ours_gold as f32, gold_theirs, "{}: the gold", drive.name);
        // His figure joined fresh: its words hold every coin the scripts
        // paid this session, and so does the row (AH.23).
        let figure = run.figure_values().unwrap();
        let row = row_after(&[figure]);
        assert_eq!(
            (figure.gold as i32, row.gold as i32),
            (run.loot_collected(), run.loot_collected()),
            "{}: the figure's gold",
            drive.name
        );
    }
    println!("load after: {}", load());
}

/// A defeated hero's sequence (openspec AH.20, the player loop's death
/// sequence; combat's A defeated hero), his health set to 20 at F0 so a
/// second bite beats him: his hurt reaction from the step after the
/// killing bite, 8 steps on every creature within 30 ft knocked back at
/// strength 25 and none past it (AH.11's `defeat2`: 8 records, 0.13 s, the
/// Chompies 5.6-20.9 ft off), his mode -1 28 steps after the knock (AH.11's
/// 28 records), and his minion taken off 133-134 steps after his reaction
/// starts, 97-98 after mode -1 (AH.11's `restart1` and `restart2` records):
/// the kill strict through the death's data-mining snapshot.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn a_defeated_hero_knocks_them_back_and_leaves() {
    println!("load before: {}", load());
    let (_, snaps) = fight(Script {
        hero_health: Some(20),
        steps: 900,
        ..Script::default()
    });
    let at = |p: &dyn Fn(&Snap) -> bool| snaps.iter().find(|s| p(s)).map(|s| s.k);
    let bite = at(&|s| s.health <= 0.0).expect("beaten");
    let reaction = at(&|s| s.k > bite && s.hero_hurt.mode == 1).unwrap();
    let knock = at(&|s| s.k > bite && s.chompies.iter().any(|c| c.hurt.strength == 25.0)).unwrap();
    let out = at(&|s| s.k > bite && s.hero_hurt.mode == -1).unwrap();
    let gone = at(&|s| s.hero_gone).expect("he leaves");
    let before = snaps.iter().find(|s| s.k == knock - 1).unwrap();
    let knocked = snaps.iter().find(|s| s.k == knock).unwrap();
    let off: Vec<f32> = before
        .chompies
        .iter()
        .map(|c| feet((c.pos - before.hero).length()))
        .collect();
    println!(
        "beaten at F0 + {bite}; reaction F0 + {reaction}; knock F0 + {knock} ({off:.1?} ft off); mode -1 F0 + {out}; gone F0 + {gone} ({:.3} s after the bite)",
        (gone - bite) as f32 / 60.0
    );
    assert_eq!(reaction, bite + 1);
    assert_eq!(knock - reaction, 8, "0.13 s on");
    for (c, d) in off.iter().enumerate() {
        let k = knocked.chompies[c].hurt.strength == 25.0;
        assert_eq!(k, *d < 30.0, "{}: {d:.1} ft, knocked {k}", CHOMPIES[c]);
    }
    assert!((27..=29).contains(&(out - knock)), "{}", out - knock);
    // In steps, as AH.11's records count, from his reaction's first record
    // (the record after the one the killing bite shows in): 133 and 134 in
    // `restart2` and `restart1`, 97 and 98 of them from mode -1 (AH.59's
    // re-read; AH.11's note had them from the bite).
    assert!(
        (133..=134).contains(&(gone - reaction)),
        "{}",
        gone - reaction
    );
    assert!((97..=98).contains(&(gone - out)), "{}", gone - out);
    println!("load after: {}", load());
}

/// A beaten hero hops and his stars burst where he fell (AH.39's Mac step,
/// openspec AH.250): the portal manager spawns his death actor and, the op
/// after, finds its `dying actor` and sets it to his minion, the reference
/// keeping where he stood then; the death actor's tick lifts him that many
/// feet over it as its ping-pong slider goes out and back (12 ft over
/// 0.35 s each way), spinning him a turn, and its 60 `DeathStar`s burst
/// 0.7 s in, once he's down. AH.11's `restart1` per flip: up 0.645 m in the
/// first, a peak of 3.440 m 19 flips in, back within 2 cm 40 flips in, 336°
/// turned by then (`restart2` 3.436 m, 18 and 40). His height over where he
/// fell and his facing each step beside those, a sanity band, not a match
/// to the bit: up within 2 steps, a peak of 2.9-3.9 m 15-23 steps in, back
/// within 0.1 m by 45, a turn of 300-370°; every star within 1.5 m of where
/// he fell across the ground and under 2.5 m over it, in his element's
/// colour, where the original's land.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn a_beaten_hero_hops_and_his_stars_burst_where_he_fell() {
    println!("load before: {}", load());
    let (mut run, _) = fight(Script {
        hero_health: Some(20),
        steps: 40,
        ..Script::default()
    });
    let mut seen: std::collections::BTreeSet<guac_script::Handle> =
        run.world.clones().into_iter().collect();
    let mut fell: Option<(i64, Vec3, f32)> = None;
    let mut death: Option<(i64, guac_script::Handle)> = None;
    let mut stars: Vec<(i64, Vec3, u32)> = Vec::new();
    // From his death actor's spawn: each step's height over where he fell
    // and his facing.
    let mut hop: Vec<(f32, f32)> = Vec::new();
    for f in 40..900i64 {
        run.step().unwrap_or_else(|h| panic!("F0 + {f}: {h}"));
        if fell.is_none() && run.health().is_some_and(|h| h <= 0.0) {
            fell = Some((f, run.hero().pivot, run.hero().facing));
        }
        for h in run.world.clones() {
            if !seen.insert(h) {
                continue;
            }
            let a = run.world.actor(h).unwrap();
            match run.world.name(h).as_str() {
                "MinionDeath_Actor" => death = Some((f, h)),
                "DeathStar" => stars.push((f, a.position, a.tint)),
                _ => {}
            }
        }
        if let (Some((_, at, _)), Some(_)) = (fell, death) {
            let p = run.hero().pivot;
            let across = (p - at).with_y(0.0).length();
            assert!(
                across < 0.05,
                "F0 + {f}: {across} m across from where he fell"
            );
            hop.push((p.y - at.y, run.hero().facing));
        }
        if !stars.is_empty() {
            break;
        }
    }
    let (beaten, at, _) = fell.expect("beaten");
    let (born, actor) = death.expect("his death actor");
    let id = run.vm.placement_of(actor).expect("it runs");
    assert_eq!(
        run.vm.local(id, "dying actor").map(|v| run.vm.value(v)),
        Some(Value::Entity(run.hero)),
        "its dying actor is him"
    );
    assert_eq!(stars.len(), 60, "its number of spheres");
    let burst = stars[0].0;
    println!(
        "beaten at F0 + {beaten} at {at:?}; his death actor F0 + {born}; 60 stars F0 + {burst}"
    );
    println!(
        "restart1: up 0.645 m in 1 flip, peak 3.440 m at +19, back within 2 cm at +40, 336.3 deg"
    );
    let up = hop.iter().position(|(y, _)| *y > 0.1).expect("lifted");
    let (peak_at, peak) =
        hop.iter().enumerate().fold(
            (0, f32::MIN),
            |m, (k, (y, _))| if *y > m.1 { (k, *y) } else { m },
        );
    let back = (peak_at..hop.len())
        .find(|&k| hop[k].0.abs() < 0.1)
        .expect("back down");
    let mut turned = 0.0f32;
    for w in hop[..=back].windows(2) {
        turned += (w[1].1 - w[0].1 + 540.0).rem_euclid(360.0) - 180.0;
    }
    for (k, (y, facing)) in hop.iter().enumerate().take(back + 3) {
        println!("hop +{k}: {y:.3} m, facing {facing:.1}");
    }
    println!(
        "ours: up at +{up}, peak {peak:.3} m at +{peak_at}, back within 0.1 m at +{back}, {turned:.1} deg turned; the burst +{} from his death actor",
        burst - born
    );
    assert!(up <= 2, "up at +{up}");
    assert!((2.9..3.9).contains(&peak), "peak {peak}");
    assert!((15..=23).contains(&peak_at), "peak at +{peak_at}");
    assert!(back <= 45, "back at +{back}");
    assert!((300.0..370.0).contains(&turned.abs()), "turned {turned}");
    let (mut far, mut low, mut high) = (0.0f32, f32::MAX, f32::MIN);
    for (f, p, tint) in &stars {
        assert_eq!(*f, burst, "all in one step");
        let across = (p.x - at.x).hypot(p.z - at.z);
        let up = p.y - at.y;
        assert!(across < 1.5, "{p:?}: {across} m across from {at:?}");
        assert!((0.0..2.5).contains(&up), "{p:?}: {up} m over his feet");
        assert_ne!(tint & 0xFFFF_FF00, 0, "tinted: {tint:08x}");
        far = far.max(across);
        (low, high) = (low.min(up), high.max(up));
    }
    println!("stars to {far:.3} m across, {low:.3}-{high:.3} m over his feet");
    println!("load after: {}", load());
}

/// Hot Head, the fire Giant (openspec AS.573: chotchki's late flash away).
const HOT_HEAD: Character = Character {
    archive: "character/104_oilblazer.bld",
    load_file: "104_OilBlazer",
    toy: 104,
};

/// Openspec AS.573: a beaten hero's body draws at his tint's alpha as his
/// death slides it 255 to 0 (`guacamole::props::hero_drawn`, what the TV's
/// `fade_hero` lays on him), a small hero and a Giant alike: from the first
/// step under 255 every step drawn at the actor's alpha, never rising, at
/// least 15 steps between 0 and 255, hidden from the step it's 0. Each
/// step's drawn alpha is printed by step from the killing bite. Ends at his
/// minion's going, or fails within 300 steps of no change past the bite.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn a_beaten_heros_body_fades_by_his_tints_alpha() {
    println!("load before: {}", load());
    for (who, character) in [("Eruptor", None), ("Hot Head", Some(HOT_HEAD))] {
        let (mut run, _) = fight(Script {
            hero_health: Some(20),
            steps: 40,
            character,
            ..Script::default()
        });
        let minion = run.minion;
        let mut fell: Option<i64> = None;
        let mut by_step: Vec<(i64, u32, guacamole::props::HeroDrawn)> = Vec::new();
        // His wash by step (openspec AS.590), and whether each part on his
        // nodes holds the same.
        let mut washes: Vec<(i64, Option<[f32; 4]>, bool)> = Vec::new();
        // What hangs on his nodes, each step: alive with its alpha, or gone.
        let mut parts: Vec<(i64, Vec<Option<u32>>)> = Vec::new();
        let mut last_change = 40i64;
        let mut last = None;
        for f in 40..2000i64 {
            run.step().unwrap_or_else(|h| panic!("{who} F0 + {f}: {h}"));
            if fell.is_none() && run.health().is_some_and(|h| h <= 0.0) {
                fell = Some(f);
            }
            let Some(b) = fell else {
                assert!(f < 1500, "{who}: never beaten");
                continue;
            };
            let actor = run.world.actor(run.hero).map(|a| a.tint & 0xFF);
            let drawn = guacamole::props::hero_drawn(false, true, run.world.actor(run.hero));
            if last != Some((actor, drawn)) {
                (last, last_change) = (Some((actor, drawn)), f);
            }
            if let Some(a) = actor {
                by_step.push((f - b, a, drawn));
                let hung: Vec<Option<u32>> = run
                    .world
                    .clones()
                    .into_iter()
                    .filter_map(|h| run.world.actor(h).map(|c| (c, h)))
                    .filter(|(c, _)| run.world.node_owner(c.attach) == Some(run.hero))
                    .map(|(c, _)| (!c.removed).then_some(c.tint & 0xFF))
                    .collect();
                parts.push((f - b, hung));
                let wash = guacamole::props::actor_wash(&run.vm, run.hero);
                let alike = run
                    .world
                    .clones()
                    .into_iter()
                    .filter(|h| {
                        run.world.actor(*h).is_some_and(|c| {
                            !c.removed && run.world.node_owner(c.attach) == Some(run.hero)
                        })
                    })
                    .all(|h| guacamole::props::actor_wash(&run.vm, h) == wash);
                washes.push((f - b, wash, alike));
            }
            if minion.is_some_and(|m| run.vm.removed(m)) {
                break;
            }
            assert!(f - last_change < 300, "{who}: stalled at +{}", f - b);
        }
        let first = by_step
            .iter()
            .position(|(_, a, _)| *a < 255)
            .unwrap_or_else(|| panic!("{who}: his alpha never left 255"));
        let zero = by_step
            .iter()
            .position(|(_, a, _)| *a == 0)
            .unwrap_or_else(|| panic!("{who}: his alpha never reached 0"));
        for (k, a, d) in &by_step[first.saturating_sub(1)..=(zero + 1).min(by_step.len() - 1)] {
            println!("{who} +{k}: alpha {a}, drawn {} at {}", d.body, d.alpha);
        }
        // The wash: his element's colour pulsing (8 to 41 percent) through
        // his hop and rising as the fade comes, whole from its first step to
        // its end; all that hangs on him washed as he is.
        for (k, w, _) in washes.iter().filter(|(k, ..)| k % 4 == 0 && *k <= 68) {
            println!("{who} +{k}: wash {w:?}");
        }
        let before = by_step[first].0;
        let pulse: Vec<f32> = washes
            .iter()
            .filter(|(k, ..)| *k < before)
            .filter_map(|(_, w, _)| w.map(|w| w[3]))
            .collect();
        assert!(
            pulse.iter().all(|a| *a < 0.7) && pulse.iter().any(|a| *a < 0.1),
            "{who}: a pulse, rising toward whole only as the fade comes: {pulse:?}"
        );
        for (k, w, alike) in washes
            .iter()
            .filter(|(k, ..)| (before..=by_step[zero].0).contains(k))
        {
            assert_eq!(
                w.map(|w| w[3]),
                Some(1.0),
                "{who} +{k}: whole while he fades"
            );
            assert!(*alike, "{who} +{k}: what hangs on him washed with him");
        }
        let mut between = 0;
        for w in by_step[first..=zero].windows(2) {
            assert!(w[1].1 <= w[0].1, "{who}: rose at +{}", w[1].0);
        }
        for (k, a, d) in &by_step[first..=zero] {
            assert_eq!(u32::from(d.alpha), *a, "{who} +{k}: drawn at the actor's");
            assert_eq!(d.body, *a > 0, "{who} +{k}: drawn while over 0");
            if *a > 0 {
                between += 1;
            }
        }
        println!(
            "{who}: alpha under 255 at +{}, 0 at +{}, {between} steps drawn between",
            by_step[first].0, by_step[zero].0
        );
        assert!(between >= 15, "{who}: {between} faded steps");
        // What hangs on his nodes (Hot Head's hand grills): his death's
        // `Game - Get Attached Objects` gives it his alpha each step and takes
        // it off at 0, so it fades with him and is gone with him.
        let (_, at_first) = &parts[first];
        let (_, at_zero) = &parts[zero];
        println!("{who}: hung on his nodes {at_first:?} as he fades, {at_zero:?} at 0");
        if who == "Hot Head" {
            assert!(!at_first.is_empty(), "his grills hang on him");
        }
        assert!(
            at_first.iter().all(|a| *a == Some(by_step[first].1)),
            "{who}: each at his alpha: {at_first:?}"
        );
        assert!(
            at_zero.iter().all(Option::is_none),
            "{who}: gone at 0: {at_zero:?}"
        );
    }
    println!("load after: {}", load());
}

/// Anchor A (AH.7): Eruptor still at the foot of the ledge route facing
/// `barrel_b_intact(1)`, metres and degrees.
const ANCHOR_A: ([f32; 3], f32) = ([31.0884, 51.4631, -72.9834], 253.706);

/// The breakables round anchor A an eruption there reaches, or doesn't
/// (AH.9: `pottery_2(5)` 4.743 m off, `gourd_01(10)` 5.491, `barrel_b_intact(1)`
/// 5.932 and `pottery_1(11)` 6.21, which stands).
const ROUND_ANCHOR_A: [&str; 4] = [
    "pottery_2(5)",
    "gourd_01(10)",
    "barrel_b_intact(1)",
    "pottery_1(11)",
];

/// A development probe (AH.54): West from anchor A, the eruption's reach
/// and the breakables round it each step.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; a probe"]
fn probe_the_eruption_at_anchor_a() {
    let (mut run, _) = joined(Mode::Strict);
    run.put(Vec3::from_array(ANCHOR_A.0), ANCHOR_A.1);
    for _ in 0..30 {
        run.step().unwrap();
    }
    let before = run.world.clones();
    let mut eruption = None;
    for k in 0..120u32 {
        run.bench.pads[0] = Pad {
            connected: true,
            actions: [false, (0..6).contains(&k), false, false],
            ..Pad::default()
        };
        run.step().unwrap_or_else(|h| panic!("step {k}: {h}"));
        if eruption.is_none() {
            eruption = run.world.clones().into_iter().find(|c| {
                !before.contains(c)
                    && run
                        .world
                        .actor(*c)
                        .and_then(|a| a.template)
                        .and_then(|t| run.world.name_of(t))
                        .as_deref()
                        == Some("009_LavaAttack")
            });
            if let Some(e) = eruption {
                println!(
                    "step {k}: the eruption at {:?}",
                    run.world.actor(e).unwrap().position
                );
                let g = run.vm.program().global_named("EruptorCreatureInfo");
                let info = g.and_then(|g| run.vm.global(g)).map(|v| run.vm.value(v));
                let sets = info
                    .and_then(|i| run.vm.field(i, "character parameters"))
                    .map(|v| run.vm.value(v))
                    .and_then(|c| run.vm.field(c, "targetting sets"))
                    .map(|v| run.vm.value(v));
                for name in ["foes", "foes and destructibles", "destructibles"] {
                    let set = sets
                        .and_then(|t| run.vm.field(t, name))
                        .map(|v| run.vm.value(v))
                        .and_then(|v| run.vm.set(v).map(<[Value]>::to_vec));
                    let named: Option<Vec<String>> = set.map(|s| {
                        s.iter()
                            .map(|x| {
                                let c = run
                                    .vm
                                    .field(run.vm.value(*x), "creature")
                                    .map(|v| run.vm.value(v));
                                format!("{c:?}")
                            })
                            .collect()
                    });
                    println!("  {name}: {named:?}");
                }
                for n in ROUND_ANCHOR_A {
                    println!("  {n} is {:?}", run.placed(n).0);
                }
            }
        }
        let Some(e) = eruption else { continue };
        let id = run.vm.placement_of(e);
        let reach = id
            .and_then(|id| run.vm.local(id, "Damage Range"))
            .map(|v| run.vm.value(v));
        let hurt = id
            .and_then(|id| run.vm.local(id, "Already Hurt Once Info Set"))
            .and_then(|v| run.vm.set(run.vm.value(v)).map(<[Value]>::len));
        let round: Vec<(String, bool, f32)> = ROUND_ANCHOR_A
            .iter()
            .map(|n| {
                let (h, at) = run.placed(n);
                let e_at = run.world.actor(e).unwrap().position;
                (
                    n.to_string(),
                    run.world.removed(h),
                    ft((at - e_at).length()),
                )
            })
            .collect();
        println!("step {k}: reach {reach:?} hurt {hurt:?} {round:?}");
    }
}

/// A development probe for AT.44 and AR.17: the fight with its sounds and
/// the interface's model to Norticus' scene's end, then every definition
/// called whose name holds one of `AR17_WORDS` (comma-separated, case
/// ignored; "dialogue" by default) with its count, and the VM's notes
/// naming one.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; a probe"]
fn probe_the_dialogue() {
    let words: Vec<String> = std::env::var("AR17_WORDS")
        .unwrap_or_else(|_| "dialogue".into())
        .split(',')
        .map(str::to_ascii_lowercase)
        .collect();
    fn each(run: &mut Run, f: i64) {
        if f == 0 {
            println!("F0 at sound clock {}", run.world.sound_clock());
        }
        if std::env::var_os("AR17_EACH").is_none() {
            return;
        }
        let vm = &mut run.vm;
        let program = vm.program_arc();
        let g53 = program
            .name_of(program.globals[53].0)
            .unwrap_or("?")
            .to_owned();
        let Some(g) = vm.global(53) else { return };
        let ui = vm.value(g);
        let Some(current) = vm.field(ui, "current dialogue ui").map(|v| vm.value(v)) else {
            return;
        };
        if matches!(current, Value::Null) {
            return;
        }
        let state = vm.field(current, "state").map(|v| vm.value(v));
        let text = vm.field(current, "text data").map(|v| vm.value(v));
        let count = |vm: &guac_script::Vm, v: Option<Value>| {
            v.map(|v| vm.value(v))
                .and_then(|s| vm.set(s).map(|e| e.to_vec()))
                .map(|e| {
                    e.iter()
                        .map(|x| format!("{:?}", vm.value(*x)))
                        .collect::<Vec<_>>()
                })
        };
        let sounds = text.and_then(|t| vm.field(t, "sounds"));
        let strings = text.and_then(|t| vm.field(t, "strings"));
        println!(
            "F0 + {f}: {g53}.current dialogue ui {current:?} state {state:?} sounds {:?} strings {:?} fields {:?}",
            count(vm, sounds),
            count(vm, strings),
            text.map(|t| vm
                .fields(t)
                .iter()
                .map(|(n, _)| n.to_string())
                .collect::<Vec<_>>())
        );
    }
    let (run, _) = fight(Script {
        lob: Some(90),
        erupt: Some(160),
        erupt_every: Some(700),
        props: true,
        sounds: true,
        interface: true,
        steps: 1450,
        each: Some(each),
        ..Script::default()
    });
    let program = run.vm.program_arc();
    let hit = |s: &str| {
        let low = s.to_ascii_lowercase();
        words.iter().any(|w| !w.is_empty() && low.contains(w))
    };
    let mut calls: Vec<(String, u64)> = run
        .vm
        .calls()
        .iter()
        .map(|(d, n)| (program.defs[*d as usize].display.clone(), *n))
        .filter(|(d, _)| hit(d))
        .collect();
    calls.sort();
    for (d, n) in &calls {
        println!("called {n}: {d}");
    }
    for l in run.vm.log().iter().filter(|l| hit(&l.text)) {
        println!("note {:?}: {}", l.placement, l.text);
    }
    let w = &run.world;
    let vo = |n: &Option<String>| n.as_deref().is_some_and(|n| n.contains("vo_"));
    for e in w.sounds_ended().filter(|e| vo(&e.name)) {
        println!(
            "ended {:?} {} to {} ({:?})",
            e.name, e.started, e.ended, e.how
        );
    }
    for p in w.plays().iter().filter(|p| vo(&p.name)) {
        println!(
            "playing {:?} from {} length {:.3}",
            p.name, p.started, p.length
        );
    }
    for r in w.sounds_refused().filter(|r| vo(&r.name)) {
        println!("refused {:?} at {}: {}", r.name, r.at, r.why);
    }
    // `AR17_OBJS=<unit>:<index>,...`: each object's name, whether it links
    // as a file variable, and what that holds.
    let mut run = run;
    for spec in std::env::var("AR17_OBJS").unwrap_or_default().split(',') {
        let Some((u, i)) = spec.split_once(':') else {
            continue;
        };
        let obj = Obj {
            unit: u.parse().unwrap(),
            index: i.parse().unwrap(),
        };
        let g = program.global_of(obj);
        let held = g.and_then(|g| run.vm.global(g)).map(|v| run.vm.value(v));
        let elems = held
            .and_then(|v| run.vm.set(v).map(<[Value]>::to_vec))
            .unwrap_or_default();
        let elems: Vec<String> = elems
            .iter()
            .map(|e| match run.vm.value(*e) {
                Value::Object(o) => format!("{:?} {:?}", o, program.name_of(o)),
                other => format!("{other:?}"),
            })
            .collect();
        println!(
            "{obj:?} {:?}: global {g:?} {:?} {elems:?}",
            program.name_of(obj),
            program
                .globals
                .get(g.unwrap_or(u32::MAX) as usize)
                .map(|(_, gl)| format!("{gl:?}").chars().take(300).collect::<String>())
        );
    }
}

/// Where anchor B's pit ends with nothing under it (openspec AS.1501): a
/// walkable edge opening west, no wall, no ground under it at any depth.
const PIT_EDGE_X: f32 = -11.67;

/// openspec AS.1562: a bite that carries a standing hero past an open edge
/// sets him back on the ground at once, as the original's does (level 213 at
/// anchor B, the as-205-mac lane's oracle reads k1 to k3: carried 1.2 m past
/// the pit's west edge, back on the ground 2.7 to 2.9 m inside within 2
/// frames, never lower). Set down 0.7 m inside the edge facing out, the four
/// come for him; a bite takes him past it, he's back inside on the ground
/// within 3 steps each time and never drops under the pit's floor.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP"]
fn a_bite_past_the_pits_open_edge_sets_him_back_on_the_ground() {
    let (mut run, _) = joined(Mode::Strict);
    // Each time he's past the edge: the step, where, and the steps until
    // he's back inside on the ground.
    let mut crossings: Vec<(u32, Vec3, Option<u32>)> = Vec::new();
    let mut lowest = f32::MAX;
    let mut hp = None;
    for k in 0..OPENING + 3000 {
        if k == ROUTE[4].0 {
            let mut waited = 0;
            while guacamole::anchors::route_waits(
                Some(k),
                ROUTE[4].0,
                run.world.holds_sounds_of(LEVEL) && guacamole::anchors::scene_holds(&run.vm),
                waited,
            ) {
                run.bench.pads[0] = stick(Stick::CENTRED);
                run.step().unwrap();
                waited += 1;
            }
        }
        if let Some((_, at, f)) = ROUTE.iter().find(|r| r.0 == k) {
            run.put(Vec3::from_array(*at), *f);
        }
        if k == ROUTE[4].0 || k == OPENING {
            for (name, at, f) in ANCHOR_B {
                run.set_at(name, Vec3::from_array(at), f);
            }
        }
        if k == OPENING {
            run.alert_in(FIRST_ALERT);
            run.put(Vec3::new(PIT_EDGE_X + 0.72, 22.4, -21.06), 270.0);
        }
        run.bench.pads[0] = stick(Stick::CENTRED);
        run.step().unwrap();
        if k < OPENING {
            continue;
        }
        let t = k - OPENING;
        let now = run.health();
        if now != hp {
            println!("step {t}: health {hp:?} -> {now:?} at {}", run.hero().pivot);
            hp = now;
        }
        let p = run.hero().pivot;
        lowest = lowest.min(p.y);
        let past = p.x < PIT_EDGE_X - 0.2;
        match crossings.last_mut() {
            Some((at, _, back @ None)) if !past && run.hero().footing.supported => {
                *back = Some(t - *at);
                println!("step {t}: back on the ground at {p}");
            }
            Some((_, _, None)) => {
                if t.is_multiple_of(50) {
                    println!("step {t}: still out at {p}");
                }
            }
            _ if past => {
                println!("step {t}: past the edge at {p}");
                crossings.push((t, p, None));
            }
            _ => {}
        }
    }
    println!("crossings {crossings:?}; lowest {lowest:.3}");
    assert!(!crossings.is_empty(), "no bite took him past the edge");
    for (at, p, back) in &crossings {
        assert!(
            back.is_some_and(|b| b <= 3),
            "past the edge at step {at} ({p}): back {back:?}"
        );
    }
    assert!(lowest > 22.3, "he fell: lowest {lowest}");
}

/// openspec AV.2 (found by AV.1's record on `giants_swap_fit`, 2026-12-07):
/// chapter 1's Chompy spawner (`Enemy_ChompySpawner(1)`, listed) clones its
/// Chompies off the undead Chompy template (`Enemy_Chompy_Undead`), which
/// chapter 1's listing never named: each came out inert and stood where it
/// was made, never coming at him, and the spawner kept them in its group.
/// Listed, a hero by the spawner, woken as a script wakes it, meets
/// Chompies that run their own script.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP"]
fn chapter_1s_chompy_spawner_lets_out_chompies_that_run() {
    let (mut run, _) = joined(Mode::Play);
    let (sp, at) = run.placed("Enemy_ChompySpawner(1)");
    run.put(at + Vec3::new(3.0, 0.0, 3.0), 0.0);
    // Asleep until a script wakes it (range 0, a buffer): woken as one does.
    assert!(run.world.wake(sp));
    let mut made = Vec::new();
    for k in 0..1800u32 {
        run.step_play().unwrap_or_else(|h| panic!("step {k}: {h}"));
        made = run
            .world
            .clones()
            .into_iter()
            .filter(|c| run.world.name(*c) == "Enemy_Chompy_Undead")
            .collect();
        if made.len() >= 2 && k > 300 {
            break;
        }
    }
    println!("the spawner's Chompies: {}", made.len());
    assert!(!made.is_empty(), "the spawner made none");
    for c in &made {
        assert!(!run.vm.is_inert_handle(*c), "an inert Chompy");
        let id = run.vm.placement_of(*c).unwrap();
        let b = run.vm.behaviour(id).unwrap_or("").to_owned();
        println!("{c:#x}: {b}");
        assert!(!b.is_empty(), "a Chompy with no behaviour");
    }
}

/// What [`the_latch_rides_him_and_lets_go`] saw, step by step from F0.
#[derive(Default)]
struct Latched {
    /// The step the latch state was set, and the Chompy's distance then.
    forced: Option<(i64, f32)>,
    /// The first and last step it hung on him.
    on: Option<(i64, i64)>,
    /// `Chompies Attached`' count each step it hung on him.
    counts: Vec<usize>,
    /// His health the step before it hung on him and the step it let go.
    health: (Option<f32>, Option<f32>),
    /// His pivot as it hung on and as it let go.
    pivots: Option<(Vec3, Vec3)>,
    /// The Chompy's behaviours over the 5 steps after it let go.
    after: Vec<String>,
}

thread_local! {
    static LATCHED: std::cell::RefCell<Latched> = std::cell::RefCell::new(Latched::default());
}

/// `Enemy_Chompy(2)`'s own latch (`attack - latch`, `S2_Enemy_Chompy.ai`)
/// set as its enemy system sets a state, once it's in its fight within
/// 2.5 m of him, and each step's hold on him noted; the stick full right
/// while it hangs on (a kid walking off).
fn latch_each(run: &mut Run, f: i64) {
    let c = run.placed("Enemy_Chompy(2)").0;
    let behaviour = run
        .vm
        .placement_of(c)
        .and_then(|id| run.vm.behaviour(id))
        .map(str::to_owned);
    let near = (run.at("Enemy_Chompy(2)") - run.hero().pivot).length();
    let hung = run.world.actor(c).is_some_and(|a| a.attach != Value::Null);
    let count = run
        .vm
        .program()
        .global_named("Chompies Attached")
        .and_then(|g| run.vm.global_peek(g))
        .map(|v| run.vm.value(v))
        .and_then(|v| run.vm.set(v).map(<[Value]>::len))
        .unwrap_or(0);
    let health = run.health();
    let pivot = run.hero().pivot;
    let forced = LATCHED.with(|l| l.borrow().forced.is_some());
    if !forced && near <= 2.5 && matches!(behaviour.as_deref(), Some("battle" | "attack - nip")) {
        let id = run.vm.placement_of(c).unwrap();
        let sm = run
            .vm
            .local(id, "statemachine")
            .map(|v| run.vm.value(v))
            .unwrap();
        let g = run
            .vm
            .program()
            .global_named("_Enemy_Chompy_State_AttackLatch")
            .unwrap();
        let key = run.vm.global_peek(g).map(|v| run.vm.value(v));
        let states = run.vm.field(sm, "states").map(|v| run.vm.value(v)).unwrap();
        let latch = run
            .vm
            .set(states)
            .unwrap()
            .to_vec()
            .into_iter()
            .find(|s| run.vm.field(*s, "key").map(|v| run.vm.value(v)) == key)
            .expect("its latch state");
        assert!(run.vm.set_reference(sm, "current state", latch));
        assert!(run.vm.set_field(sm, "changestate", Value::Int(1)));
        let tracking = run
            .vm
            .field(sm, "state tracking")
            .map(|v| run.vm.value(v))
            .unwrap();
        assert!(run.vm.set_field(tracking, "state", Value::Int(0)));
        LATCHED.with(|l| l.borrow_mut().forced = Some((f, near)));
    }
    LATCHED.with(|l| {
        let mut l = l.borrow_mut();
        match (hung, l.on) {
            (true, None) => {
                l.on = Some((f, f));
                l.pivots = Some((pivot, pivot));
            }
            (true, Some((first, last))) if last + 1 == f => {
                l.on = Some((first, f));
                l.pivots = l.pivots.map(|(a, _)| (a, pivot));
                l.health.1 = health;
            }
            (false, Some((_, last))) if f <= last + 5 => {
                l.after.extend(behaviour.clone());
            }
            _ => {}
        }
        if hung {
            l.counts.push(count);
        } else if l.on.is_none() {
            l.health.0 = health;
        }
    });
    LATCHED.with(|l| {
        let l = l.borrow();
        if hung {
            STICK.with(|s| s.set(Some([1.0, 0.0])));
        } else if l.on.is_some() {
            STICK.with(|s| s.set(None));
        }
    });
}

thread_local! {
    /// The stick [`latch_each`] asks for next step, over the fight's own.
    static STICK: std::cell::Cell<Option<[f32; 2]>> = const { std::cell::Cell::new(None) };
}

/// openspec AS.2765: a Chompy's latch, the path the second hat-wear review
/// feared the attach nodes' names opened (AS.2725). Nothing in Giants'
/// scripts but 214's speed reveal (`IGC_Chompy_Speed_Reveal.ai`, its
/// trigger off our listing) sends a Chompy into it, so it's set here as its
/// enemy system sets a state. It leaps, hangs on one of his nodes (one in
/// `Chompies Attached`) and bites; he walks on with it riding him; the shake
/// prompt's actor isn't made (`ShakeSpriteMaster`, off every listing), so
/// its first check after the latch's 2 s dot reads him shaken free: it lets
/// go 120 steps on, its own release hurts it to death, and nothing stays on
/// him. The names don't decide it: `Game - Get Distance-Ordered Set of
/// Attach Nodes` keeps a node whose name reads nothing, and with the names
/// taken away it hangs on the same node.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP"]
fn the_latch_rides_him_and_lets_go() {
    LATCHED.with(|l| *l.borrow_mut() = Latched::default());
    let (run, _) = fight(Script {
        steps: 600,
        each: Some(latch_each),
        interface: true,
        ..Script::default()
    });
    let l = LATCHED.with(|l| std::mem::take(&mut *l.borrow_mut()));
    let (forced, near) = l.forced.expect("Chompy(2) came within 2.5 m in its fight");
    println!("latch set at F0 + {forced}, {near:.2} m off");
    let (first, last) = l.on.expect("it hung on one of his nodes");
    let (from, to) = l.pivots.unwrap();
    println!(
        "hung on him F0 + {first} to F0 + {last}; health {:?} to {:?}; he walked {:.2} m with it; after, {:?}",
        l.health.0,
        l.health.1,
        (to - from).length(),
        l.after
    );
    assert!(l.counts.iter().all(|&c| c == 1), "one Chompy attached");
    // Its 2 s dot, then the check that frees him (no shake prompt): never
    // past the latch's own 6 s.
    assert!(
        (100..=360).contains(&(last - first)),
        "held {} steps",
        last - first
    );
    assert!(l.health.1 < l.health.0, "its bite and dot hurt him");
    assert!((to - from).length() > 2.0, "he walks on while it hangs on");
    assert!(
        l.after.iter().any(|b| is_death(b)),
        "its release kills it: {:?}",
        l.after
    );
    let c = run.placed("Enemy_Chompy(2)").0;
    assert!(run.world.actor(c).is_none_or(|a| a.attach == Value::Null));
}
