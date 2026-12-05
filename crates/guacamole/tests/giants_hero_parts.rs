//! What of a hero the TV draws through his attacks (openspec AS.444),
//! headless with guacamole's host on the TV's listing for level 201: his
//! body by [`guacamole::props::hero_drawn`] (hidden while his tint is
//! see-through), the parts the extract hangs on a fresh figure (AE.23's,
//! read here off his archive as guac-extract reads them) only while his
//! scripts don't carry him, and every clone his scripts hang on him drawn
//! while it hangs on something live and isn't see-through. Ignored by
//! default; they read `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_hero_parts -- --ignored --nocapture --test-threads=1`
//!
//! The roster check joins a few figures by default; `GUAC_HERO_PARTS_ALL=1`
//! joins every numbered character archive (68 with `113_sniper`, which the
//! roster never loads: 1,119 s at load 2.5-6 on 2026-11-16).

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use common::*;
use guac_formats::attachments::{self, Template};
use guac_formats::exports::Exports;
use guac_formats::iga::Archive;
use guac_formats::igz::Igz;
use guac_formats::model;
use guac_motion::seam::{Quat, Vec3};
use guac_motion::stick::Stick;
use guac_script::{Handle, Mode, Value};
use guacamole::props::{actor_shows, hero_drawn, hero_drawn_scale};
use guacamole::script_engine::Pad;

const LEVEL_201: &str = "level_201";
const LEVEL_205: &str = "level_205_piratecards";

const EYE_BRAWL: Character = Character {
    archive: "character/114_mummy.bld",
    load_file: "114_Mummy",
    toy: 114,
};

const NINJINI: Character = Character {
    archive: "character/109_djini.bld",
    load_file: "109_Djini",
    toy: 109,
};
const WARNADO: Character = Character {
    archive: "character/002_skyturtle.bld",
    load_file: "002_SkyTurtle",
    toy: 2,
};
const CHOP_CHOP: Character = Character {
    archive: "character/030_pandoranelite.bld",
    load_file: "030_PandoranElite",
    toy: 30,
};

fn level_bld(path: &Path) -> Vec<u8> {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let arc = Archive::parse(&bytes).unwrap();
    arc.read(arc.find("level.bld").unwrap())
        .unwrap()
        .into_owned()
}

fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()
}

/// The model files of the parts the extract hangs on `archive`'s fresh
/// figure (AE.23's rule over the dump, as guac-extract's model stage runs
/// it), each with its placement.
fn fresh_parts(archive: &str, load_file: &str) -> Vec<(String, String)> {
    let usr = dump().join("PS3_GAME/USRDIR");
    let boot = level_bld(&usr.join("permanent/bootstrap.bld"));
    let glob = level_bld(&usr.join("permanent/global.bld"));
    let (boot, global) = (Igz::parse(&boot).unwrap(), Igz::parse(&glob).unwrap());
    let exports = Exports::new(&boot, &global).unwrap();
    let bytes = level_bld(&usr.join(archive));
    let igz = Igz::parse(&bytes).unwrap();
    let portal = model::portal_model(&igz).unwrap();
    let hero = model::hero_actor(&igz, &portal, load_file).unwrap();
    let fresh = attachments::fresh(&igz, &hero).unwrap();
    let model_of = |t: &Template| -> Option<(bool, usize)> {
        match t {
            Template::Local(p) => attachments::placement_model(&igz, *p)
                .unwrap()
                .map(|m| (true, m)),
            Template::Global(id) => {
                let o = exports.resolve_import(id)?.ok()?.object()?;
                attachments::placement_model(&global, o)
                    .unwrap()
                    .map(|m| (false, m))
            }
        }
    };
    let name = |igz: &Igz<'_>, model: usize| -> String {
        igz.objects()[model]
            .field(8)
            .and_then(|at| igz.string(at, "_name").ok().flatten())
            .map(file_name)
            .unwrap_or_default()
    };
    let placement = |igz: &Igz<'_>, p: usize| -> String {
        guac_formats::level::Placements::read(igz)
            .ok()
            .and_then(|ps| {
                ps.actors
                    .iter()
                    .find(|a| a.index == p)
                    .and_then(|a| a.name())
                    .map(str::to_owned)
            })
            .unwrap_or_default()
    };
    attachments::hung(&fresh, |t| model_of(t).is_some())
        .unwrap_or_else(|e| panic!("{load_file}: {e}"))
        .iter()
        .map(|h| {
            let (local, m) = model_of(&h.template).unwrap();
            let file = if local {
                name(&igz, m)
            } else {
                name(&global, m)
            };
            let at = match h.template {
                Template::Local(p) => placement(&igz, p),
                Template::Global(_) => String::new(),
            };
            (at, file)
        })
        .collect()
}

/// What `h` hangs on: the actor of the node it's set at, else the actor
/// itself.
fn owner(run: &Run, h: Handle) -> Option<Handle> {
    let a = run.world.actor(h)?;
    run.world.node_owner(a.attach).or(match a.attach {
        Value::Entity(o) if run.world.actor(o).is_some() => Some(o),
        _ => None,
    })
}

/// Whether `h` hangs on the hero, or on what hangs on him, up the chain.
fn on_hero(run: &Run, h: Handle) -> bool {
    let mut at = h;
    for _ in 0..8 {
        match owner(run, at) {
            Some(o) if o == run.hero => return true,
            Some(o) if o != at => at = o,
            _ => return false,
        }
    }
    false
}

/// What of him draws as the step leaves it: his body, and each drawn
/// model file with how many times it draws (the extract's fresh parts
/// while [`hero_drawn`] lets them, his scripts' clones on him while they
/// hang on something live and aren't see-through).
#[derive(Debug, Default, Clone, PartialEq)]
struct Drawn {
    body: bool,
    models: BTreeMap<String, usize>,
    /// His drawn scale ([`hero_drawn_scale`]), percent per axis.
    scale: [f32; 3],
}

impl Drawn {
    fn of(run: &Run, fresh: &[(String, String)]) -> Drawn {
        let actor = run.world.actor(run.hero);
        let joined = run.minion.is_some();
        let rule = hero_drawn(false, joined, actor);
        let mut out = Drawn {
            body: rule.body,
            scale: (hero_drawn_scale(actor.map_or([100.0; 3], |a| a.scale), 1.0) * 100.0)
                .to_array(),
            ..Drawn::default()
        };
        if rule.fresh_parts {
            for (_, file) in fresh {
                *out.models.entry(file.clone()).or_default() += 1;
            }
        }
        for c in run.world.clones() {
            if run.world.removed(c) || !on_hero(run, c) || run.world.hangs_on_nothing(c) {
                continue;
            }
            let Some(a) = run.world.actor(c) else {
                continue;
            };
            let model = a
                .template
                .and_then(|t| run.world.template(t))
                .and_then(|p| p.model.as_deref())
                .map(file_name);
            if let Some(m) = model
                && actor_shows(a)
            {
                *out.models.entry(m).or_default() += 1;
            }
        }
        out
    }

    fn count(&self, file: &str) -> usize {
        self.models.get(file).copied().unwrap_or(0)
    }
}

/// One step in play with `actions` held and the stick at rest; a hero
/// under 60 health is topped up, as the Mac's runs do.
fn play(run: &mut Run, actions: [bool; 4]) {
    run.bench.pads[0] = Pad {
        stick: Stick::new(0.0, 0.0),
        actions,
        connected: true,
    };
    let stops = run.step_play().unwrap_or_else(|h| panic!("{h}"));
    assert!(stops.is_empty(), "step {}: {stops:?}", run.steps);
    if let (Some(hp), Some(m)) = (run.health(), run.minion)
        && hp < 60.0
    {
        guacamole::scripts::set_health(&mut run.vm, m, 200);
    }
}

/// `who` joined on level 201, its intro skipped as the swap tests skip it,
/// then a second of standing.
fn joined_on_201(who: Character) -> Run {
    joined_on(LEVEL_201, who)
}

/// [`joined_on_201`] on `level`.
fn joined_on(level: &str, who: Character) -> Run {
    let setup = Setup {
        interface: true,
        props: true,
        sounds: true,
        character: Some(who),
        ..Setup::default()
    };
    let (mut run, _) = run_on_level(Mode::Play, level, setup);
    run.step().unwrap();
    run.step().unwrap();
    run.join().unwrap_or_else(|h| panic!("{h}"));
    for k in 0..3000u32 {
        play(&mut run, [false, false, false, k > 120 && k % 20 == 10]);
        if k > 300 && cutscene_name(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    for _ in 0..60 {
        play(&mut run, [false; 4]);
    }
    run
}

/// His attack: `action` held for `hold` steps of `steps`, what draws
/// recorded each step (before the press first), the run stopping once
/// what draws has been as it was before the press for `settle` steps in a
/// row after `min` steps (a stall ends it too: the cap).
fn attack(
    run: &mut Run,
    fresh: &[(String, String)],
    action: usize,
    hold: u32,
    steps: u32,
) -> Vec<(u32, Drawn)> {
    let mut out = vec![(run.steps, Drawn::of(run, fresh))];
    for k in 0..steps {
        let mut a = [false; 4];
        a[action] = k < hold;
        play(run, a);
        out.push((run.steps, Drawn::of(run, fresh)));
    }
    out
}

fn print(who: &str, seen: &[(u32, Drawn)]) {
    let mut last: Option<&Drawn> = None;
    for (step, d) in seen {
        if last != Some(d) {
            println!(
                "{who} step {step}: body {} scale {:?} {:?}",
                d.body, d.scale, d.models
            );
        }
        last = Some(d);
    }
}

/// Ninjini's bottle (her second action): her scripts squeeze her across,
/// then set her tint's alpha to 0 while the bottle, hung on her armature,
/// stands for her, and bring her back. Drawn: the bottle once on every
/// step, her body hidden while she's in it and back after, her scale drawn
/// per axis while it squeezes.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn ninjinis_bottle_hides_her_and_draws_it_once() {
    let fresh = fresh_parts(NINJINI.archive, NINJINI.load_file);
    println!("fresh parts {fresh:?}");
    assert_eq!(fresh.len(), 1, "her bottle");
    let bottle = fresh[0].1.clone();
    let mut run = joined_on_201(NINJINI);
    let seen = attack(&mut run, &fresh, 1, 180, 420);
    print("ninjini", &seen);
    for (step, d) in &seen {
        assert_eq!(d.count(&bottle), 1, "step {step}: her bottle once: {d:?}");
    }
    let before = &seen[0].1;
    assert!(before.body, "her body before");
    let hidden: Vec<u32> = seen
        .iter()
        .filter(|(_, d)| !d.body)
        .map(|(s, _)| *s)
        .collect();
    println!("hidden at steps {:?}", hidden.first().zip(hidden.last()));
    assert!(
        hidden.len() > 60,
        "in her bottle a second at least: {}",
        hidden.len()
    );
    let squeezed = seen
        .iter()
        .filter(|(_, d)| d.body && d.scale[0] < 75.0 && d.scale[1] > d.scale[0] + 20.0)
        .count();
    assert!(squeezed > 0, "squeezed across as she's drawn in");
    let back = seen.iter().rposition(|(_, d)| !d.body).unwrap();
    let after = &seen[seen.len() - 1].1;
    assert!(back + 1 < seen.len(), "out of her bottle before the end");
    assert_eq!(after, before, "as she was once she's out");
}

const STEALTH_ELF: Character = Character {
    archive: "character/026_stealthelf.bld",
    load_file: "026_StealthElf",
    toy: 26,
};

/// Stealth Elf's stealth (her second action, the AS.444 review): her
/// scripts hide her and her knives through `Minion - Set Minion Tint`, wait
/// on her go-invisible clip by its palette entry, then on a 2 s timer, and
/// bring her back. With that wait read as nothing she stayed see-through
/// for good. Hidden a second at least, back within 420 steps of a tap; a
/// second press mid-stealth ends it too; taken off mid-stealth, the next
/// figure stands drawn.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn stealth_elfs_stealth_ends_and_draws_her_again() {
    let fresh = fresh_parts(STEALTH_ELF.archive, STEALTH_ELF.load_file);
    let mut run = joined_on_201(STEALTH_ELF);
    let seen = attack(&mut run, &fresh, 1, 10, 420);
    print("stealth elf", &seen);
    let hidden = seen.iter().filter(|(_, d)| !d.body).count();
    assert!(hidden > 60, "unseen a second at least: {hidden}");
    let last = seen.iter().rposition(|(_, d)| !d.body).unwrap();
    assert!(
        last + 60 < seen.len(),
        "drawn again a second before the end: {last}"
    );
    assert!(seen[seen.len() - 1].1.body);
    // A second press while she's unseen.
    let seen = attack(&mut run, &fresh, 1, 10, 30);
    assert!(seen.iter().any(|(_, d)| !d.body), "unseen again");
    let again = attack(&mut run, &fresh, 1, 10, 420);
    assert!(again[again.len() - 1].1.body, "drawn after a second press");
    // Taken off mid-stealth and put back: drawn.
    let seen = attack(&mut run, &fresh, 1, 10, 30);
    assert!(
        seen.iter().any(|(_, d)| !d.body),
        "unseen before the take-off"
    );
    run.deactivate().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..30 {
        play(&mut run, [false; 4]);
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let after = attack(&mut run, &fresh, 1, 0, 60);
    assert!(after.iter().all(|(_, d)| d.body), "the next figure drawn");
}

/// Chop Chop's sword (his first action): his scripts hang his sword and
/// shield as clones of their own, which the extract lists on a fresh
/// figure too. Each draws once on every step of his swing, his body all
/// through.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn chop_chops_swing_draws_one_sword() {
    let fresh = fresh_parts(CHOP_CHOP.archive, CHOP_CHOP.load_file);
    println!("fresh parts {fresh:?}");
    assert_eq!(fresh.len(), 2, "his shield and sword");
    let mut run = joined_on_201(CHOP_CHOP);
    let seen = attack(&mut run, &fresh, 0, 10, 120);
    print("chop chop", &seen);
    for (step, d) in &seen {
        assert!(d.body, "step {step}: his body");
        for (_, file) in &fresh {
            assert_eq!(d.count(file), 1, "step {step}: {file} once: {d:?}");
        }
    }
}

/// Warnado (openspec AS.444's third): his spin (first action) hangs him on
/// a dummy, his club feet on him, and plays his shell clip on his own body;
/// his tornado (second) throws a tornado off him. His scripts hide nothing
/// of him in either, so his body draws all through: what the TV draws, as
/// asked. His feet draw once mid-spin and are gone after; nothing the
/// extract lists for him.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn warnados_spin_and_tornado_keep_his_body() {
    let fresh = fresh_parts(WARNADO.archive, WARNADO.load_file);
    assert!(fresh.is_empty(), "{fresh:?}");
    let mut run = joined_on_201(WARNADO);
    let spin = attack(&mut run, &fresh, 0, 180, 240);
    print("warnado spin", &spin);
    let before = spin[0].1.clone();
    let feet: Vec<&Drawn> = spin
        .iter()
        .map(|(_, d)| d)
        .filter(|d| d.models.len() > before.models.len())
        .collect();
    assert!(!feet.is_empty(), "his feet hung on him mid-spin");
    assert!(feet.iter().all(|d| d.models.values().all(|&n| n == 1)));
    assert!(spin.iter().all(|(_, d)| d.body), "his body all through");
    assert_eq!(spin.last().unwrap().1, before, "as he was after");
    let tornado = attack(&mut run, &fresh, 1, 120, 300);
    print("warnado tornado", &tornado);
    assert!(tornado.iter().all(|(_, d)| d.body), "his body all through");
    assert!(
        tornado
            .iter()
            .any(|(_, d)| d.models.len() > before.models.len()),
        "his tornado hung on him as it starts"
    );
}

/// Parts the extract hangs on a fresh figure that his own scripts keep
/// see-through while he stands, so they draw nowhere once he's joined:
/// Eye-Brawl's optic nerve (alpha 0 standing, stretched to his eye). Every
/// other named part on the roster draws as a clone of his scripts. The
/// lib's list, which the turntable and a hero before his join leave out
/// (openspec AS.2100), so this test pins it against every figure.
use guacamole::character::attach::SEE_THROUGH_STANDING;

/// The roster check under AS.444's rule: every named part the extract
/// hangs on a fresh figure is a clone his own scripts made once he's
/// joined and the TV draws (hung on something live, a model, not
/// see-through), so the extract's draws give way to theirs without a part
/// going missing; [`SEE_THROUGH_STANDING`]'s are the ones his scripts hide.
/// A few figures by default, `GUAC_HERO_PARTS_ALL=1` every load file.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn every_fresh_part_is_one_his_scripts_hang() {
    let usr = dump().join("PS3_GAME/USRDIR/character");
    let all = std::env::var_os("GUAC_HERO_PARTS_ALL").is_some();
    let mut loads: Vec<String> = std::fs::read_dir(&usr)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".bld").map(str::to_owned))
        .filter(|n| n.as_bytes().first().is_some_and(u8::is_ascii_digit))
        .collect();
    loads.sort();
    if !all {
        let few = [
            "014_gillgrunt",
            "026_stealthelf",
            "030_pandoranelite",
            "109_djini",
            "114_mummy",
        ];
        loads.retain(|l| few.contains(&l.as_str()));
    }
    let start = std::time::Instant::now();
    let (mut checked, mut carrying, mut parts) = (0, 0, 0);
    for archive in &loads {
        let path: &'static str = Box::leak(format!("character/{archive}.bld").into_boxed_str());
        // The load file as the archive's own hero names it (any case).
        let bytes = level_bld(&usr.join(format!("{archive}.bld")));
        let igz = Igz::parse(&bytes).unwrap();
        let Ok(portal) = model::portal_model(&igz) else {
            println!("{archive}: no portal model, not a figure's");
            continue;
        };
        let Ok(hero) = model::hero_actor(&igz, &portal, archive) else {
            println!("{archive}: no hero actor, not one the roster loads");
            continue;
        };
        let load_file: &'static str =
            Box::leak(hero.name().unwrap_or(archive).to_owned().into_boxed_str());
        let toy: u16 = archive[..3].parse().unwrap();
        let fresh = fresh_parts(path, load_file);
        let setup = Setup {
            interface: true,
            props: true,
            sounds: true,
            character: Some(Character {
                archive: path,
                load_file,
                toy,
            }),
            ..Setup::default()
        };
        let (mut run, _) = run_on_level(Mode::Play, LEVEL_201, setup);
        run.step().unwrap();
        run.step().unwrap();
        run.join().unwrap_or_else(|h| panic!("{load_file}: {h}"));
        for _ in 0..30 {
            play(&mut run, [false; 4]);
        }
        // His scripts' live clones by placement that the TV draws: hung on
        // something live, a model, not see-through (the AS.444 review: a
        // clone at alpha 0 counted as carried and drew nothing).
        let live: Vec<(String, Option<String>, String)> = run
            .world
            .clones()
            .into_iter()
            .filter(|&c| !run.world.removed(c) && !run.world.hangs_on_nothing(c))
            .filter_map(|c| {
                let a = run.world.actor(c)?;
                let model = a
                    .template
                    .and_then(|t| run.world.template(t))
                    .and_then(|p| p.model.as_deref())
                    .map(file_name)?;
                actor_shows(a).then(|| {
                    (
                        run.world.name(c),
                        owner(&run, c).map(|o| run.world.name(o)),
                        model,
                    )
                })
            })
            .collect();
        println!("{load_file}: fresh {fresh:?}");
        for (placement, file) in &fresh {
            // A global template's part has no placement name to find its
            // clone by (three `inviso.mdl`s on the roster).
            if placement.is_empty() {
                println!("   ({file}): a global template's, not matched");
                continue;
            }
            let want = fresh.iter().filter(|(p, _)| p == placement).count();
            let mine: Vec<_> = live.iter().filter(|(n, ..)| n == placement).collect();
            println!("   {placement} ({file}): {mine:?}");
            if SEE_THROUGH_STANDING.contains(&placement.as_str()) {
                assert!(mine.is_empty(), "{placement} drawn standing now: {mine:?}");
                continue;
            }
            assert!(
                mine.len() >= want,
                "{load_file}: {placement} ({file}) a drawn clone of his scripts: {mine:?}"
            );
        }
        checked += 1;
        carrying += usize::from(!fresh.is_empty());
        parts += fresh.len();
    }
    println!(
        "{checked} figures, {carrying} carrying, {parts} parts, each a live clone of his scripts, {:.0} s, load {}",
        start.elapsed().as_secs_f32(),
        load()
    );
    assert!(checked >= 5);
}

const SPROCKET: Character = Character {
    archive: "character/111_turretmaster.bld",
    load_file: "111_TurretMaster",
    toy: 111,
};

/// Sprocket's turret fades in (openspec AS.690): her piece macro clones
/// each piece at alpha 0 and hands its `placement.tint` alpha by reference
/// to her own slide macro, which writes it up to 255 each step. Each of the
/// four pieces is drawn (its alpha over 0) and reaches 255 within a second
/// of its spawn; before AS.690 the reference held a number of its own and
/// every piece stayed at alpha 0 to its expiry.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn sprockets_turret_fades_in_through_her_slide() {
    let mut run = joined_on_201(SPROCKET);
    // Per piece: the step it was first seen, the first step its alpha read
    // over 0, the first it read 255.
    let mut seen: BTreeMap<String, (u32, Option<u32>, Option<u32>)> = BTreeMap::new();
    for k in 0..400u32 {
        play(&mut run, [false, k < 200, false, false]);
        for c in run.world.clones() {
            let name = run.world.name(c);
            if !name.contains("Turret_00") || run.world.removed(c) {
                continue;
            }
            let alpha = run.world.actor(c).unwrap().tint & 0xFF;
            let e = seen.entry(name).or_insert((k, None, None));
            if alpha > 0 && e.1.is_none() {
                e.1 = Some(k);
            }
            if alpha == 0xFF && e.2.is_none() {
                e.2 = Some(k);
            }
        }
    }
    println!("pieces (spawned, drawn, whole): {seen:?}");
    for piece in ["Bottom", "Top", "Body", "Seat"] {
        let (spawned, drawn, whole) = *seen
            .get(&format!("111_Turret_00_{piece}"))
            .unwrap_or_else(|| panic!("her turret's {piece} spawned: {seen:?}"));
        let drawn = drawn.unwrap_or_else(|| panic!("{piece} drawn: {seen:?}"));
        assert!(
            drawn - spawned < 30,
            "{piece} drawn within a second: {seen:?}"
        );
        let whole = whole.unwrap_or_else(|| panic!("{piece} reaches 255: {seen:?}"));
        assert!(
            whole - spawned < 60,
            "{piece} whole within a second of its spawn: {seen:?}"
        );
    }
}

/// Each live clone hung on one of `run`'s hero's posed nodes, by its
/// template's model file: how far it's drawn from that node as his body is
/// drawn now (his pivot, turned by his facing and his lean).
fn off_his_nodes(run: &Run) -> Vec<(String, f32)> {
    let hero = run.hero();
    let drawn = hero.rotation();
    let pivot = hero.pivot;
    let Some(nodes) = run.world.nodes(run.hero) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for c in run.world.clones() {
        if run.world.removed(c) {
            continue;
        }
        let Some(a) = run.world.actor(c) else {
            continue;
        };
        let Some((owner, i)) = run.world.node_of(a.attach) else {
            continue;
        };
        if owner != run.hero {
            continue;
        }
        let Some(node) = nodes.get(i as usize) else {
            continue;
        };
        let model = a
            .template
            .and_then(|t| run.world.template(t))
            .and_then(|p| p.model.as_deref())
            .map_or_else(|| format!("clone {c:#x}"), file_name);
        // Where the TV draws it: leaned with his body (`hands::leaned`).
        let (at, _) = guacamole::hands::leaned(a.position, Quat::IDENTITY, pivot, hero.up);
        out.push((model, at.distance(pivot + drawn * node.at)));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// openspec AS.1124: what a hero's scripts hang on his nodes (Chill's
/// helmet, shield and javelin) stays on his body as it's drawn leaned on a
/// slope as well as upright: chotchki's 2026-11-27 playtest saw her helmet
/// and shield off her on the hub's stairs, where she leaned 31°, each
/// 0.8 m off the node it hangs on. Each hero joined on 201 stands upright,
/// then leaned that much (his controller's `up`, as a slope leaves it,
/// set for one posing), and every clone on his nodes is held within 2 cm
/// of its upright distance from where its node is drawn (on it, or at the
/// offset his scripts hang it at). `GUAC_HERO_PARTS_ALL=1` takes
/// every numbered character archive in place of the few.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn what_hangs_on_a_hero_stays_on_him_leaned() {
    let usr = dump().join("PS3_GAME/USRDIR/character");
    let all = std::env::var_os("GUAC_HERO_PARTS_ALL").is_some();
    let mut loads: Vec<String> = std::fs::read_dir(&usr)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".bld").map(str::to_owned))
        .filter(|n| n.as_bytes().first().is_some_and(u8::is_ascii_digit))
        .collect();
    loads.sort();
    if !all {
        loads.retain(|l| ["106_icesorc", "030_pandoranelite"].contains(&l.as_str()));
    }
    let start = std::time::Instant::now();
    let (mut with_props, mut props) = (0, 0);
    for archive in &loads {
        let path: &'static str = Box::leak(format!("character/{archive}.bld").into_boxed_str());
        let bytes = level_bld(&usr.join(format!("{archive}.bld")));
        let igz = Igz::parse(&bytes).unwrap();
        let Ok(portal) = model::portal_model(&igz) else {
            continue;
        };
        let Ok(hero) = model::hero_actor(&igz, &portal, archive) else {
            continue;
        };
        let load_file: &'static str =
            Box::leak(hero.name().unwrap_or(archive).to_owned().into_boxed_str());
        let toy: u16 = archive[..3].parse().unwrap();
        let mut run = joined_on_201(Character {
            archive: path,
            load_file,
            toy,
        });
        run.pose_hands();
        let upright = off_his_nodes(&run);
        let up = run.hero().up;
        run.bench.heroes.get_mut(&run.hero).unwrap().up =
            Quat::from_rotation_x(31f32.to_radians()) * Vec3::Y;
        run.pose_hands();
        let leaned = off_his_nodes(&run);
        run.bench.heroes.get_mut(&run.hero).unwrap().up = up;
        println!("{load_file}: upright {upright:?}, leaned {leaned:?}");
        assert_eq!(
            upright.iter().map(|p| &p.0).collect::<Vec<_>>(),
            leaned.iter().map(|p| &p.0).collect::<Vec<_>>(),
            "{load_file}: the same clones hang"
        );
        // Each stands as far from its node leaned as upright: on it, or at
        // the offset his scripts hang it at (Camo's `inviso.mdl` 1 ft off).
        for ((model, up), (_, lean)) in upright.iter().zip(&leaned) {
            assert!(
                (lean - up).abs() < 0.02,
                "{load_file}: {model} {lean} m off its node leaned, {up} upright"
            );
        }
        if !leaned.is_empty() {
            with_props += 1;
            props += leaned.len();
        }
    }
    println!(
        "{} heroes, {with_props} with clones on their nodes ({props}), {:.0} s",
        loads.len(),
        start.elapsed().as_secs_f64()
    );
    if !all {
        assert!(with_props >= 1, "Chill hangs her props on her nodes");
    }
}

/// Where Eye-Brawl's eye flies, by its movement dummy: the live clone
/// his second attack makes, if it's out.
fn eye_dummy(run: &Run) -> Option<Vec3> {
    run.world
        .clones()
        .into_iter()
        .filter(|&c| !run.world.removed(c))
        .find(|&c| run.world.name(c) == "114_Eyeball_Movement_Dummy")
        .and_then(|c| run.world.actor(c).map(|a| a.position))
}

/// The flying eye as it's drawn: the live winged eye clone.
fn flying_eye(run: &Run) -> Option<Vec3> {
    run.world
        .clones()
        .into_iter()
        .filter(|&c| !run.world.removed(c))
        .find(|&c| run.world.name(c) == "114_EyeBall_With_Wings")
        .and_then(|c| run.world.actor(c).map(|a| a.position))
}

/// Eye-Brawl's second attack on `level`: his eye pops out, flies under a
/// full stick held 80 steps (his attack hands his pad to its movement
/// dummy, openspec AS.2101) and comes back to him at the attack's end. The
/// popped eye, then how far it flew and where it ended, and the step it
/// came back on. A stall ends it: no eye 60 steps after the press, or not
/// back 600 steps after it.
fn eye_flies(level: &str) -> (f32, Vec3, u32) {
    let mut run = joined_on(level, EYE_BRAWL);
    let me = run.hero().pivot;
    let mut popped = None;
    for k in 0..60u32 {
        play(&mut run, [false, k < 20, false, false]);
        if let Some(at) = eye_dummy(&run) {
            popped = Some(at);
            break;
        }
    }
    let popped = popped.expect("his eye out within 60 steps of the press");
    let mut far: f32 = 0.0;
    let mut eye_far: f32 = 0.0;
    for _ in 0..80 {
        run.bench.pads[0] = Pad {
            stick: Stick::new(0.0, 1.0),
            actions: [false; 4],
            connected: true,
        };
        let stops = run.step_play().unwrap_or_else(|h| panic!("{h}"));
        assert!(stops.is_empty(), "{stops:?}");
        if let Some(at) = eye_dummy(&run) {
            far = far.max(Vec3::new(at.x - popped.x, 0.0, at.z - popped.z).length());
        }
        if let Some(at) = flying_eye(&run) {
            eye_far = eye_far.max(Vec3::new(at.x - popped.x, 0.0, at.z - popped.z).length());
        }
    }
    let ended = eye_dummy(&run).unwrap_or(popped);
    println!(
        "{level}: popped at {popped}, him at {me}, the dummy {far:.2} m out, the eye {eye_far:.2} m, ended at {ended}"
    );
    assert!(
        (eye_far - far).abs() < 0.5,
        "the eye flew with its dummy: {eye_far} against {far}"
    );
    let still = run.hero().pivot;
    assert!(
        still.distance(me) < 0.5,
        "he stood while his eye flew: {still}"
    );
    let mut back = None;
    for _ in 0..600u32 {
        play(&mut run, [false; 4]);
        if eye_dummy(&run).is_none() && flying_eye(&run).is_none() {
            back = Some(run.steps);
            break;
        }
    }
    (far, ended, back.expect("his eye back within 600 steps"))
}

/// openspec AS.2101 (chotchki's playtest of 2026-12-04, his point 20):
/// Eye-Brawl's flying eye goes where the stick sends it, on 201's dock and
/// on 205's ground, and comes back to him. Before the fix it sat where it
/// popped out (0 m) until the attack's timer called it back.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn eye_brawls_eye_flies_on_the_stick_and_comes_back() {
    println!("load at start: {}", load());
    for level in [LEVEL_201, LEVEL_205] {
        let (far, _, back) = eye_flies(level);
        assert!(far > 4.0, "{level}: the eye flew {far} m in 80 steps");
        println!("{level}: back at step {back}");
    }
}

/// openspec AS.2100's card on the disc's own Eye-Brawl: the turntable's
/// framing sweep of his idle (body and fresh parts) stays within a quarter
/// of his body's own across and up, though his optic nerve hangs on him
/// stretched out at its reference pose. Before the fix the nerve's far end
/// set the framing and drew him a fraction of the plate.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn eye_brawls_card_frames_his_body_and_not_his_nerve() {
    use guacamole::character::turntable::Sweep;
    let setup = Setup {
        character: Some(EYE_BRAWL),
        ..Setup::default()
    };
    let (run, _) = run_on_level(Mode::Play, LEVEL_201, setup);
    let m = &run.rig.model;
    assert!(
        m.attachments
            .iter()
            .any(|a| SEE_THROUGH_STANDING.contains(&a.placement.as_str())),
        "his nerve hangs on the fresh figure"
    );
    let mut bare = m.clone();
    bare.attachments.clear();
    let body = Sweep::of_idle(&bare, 8).expect("his body");
    let card = Sweep::of_idle(m, 8).expect("his card");
    println!("body {body:?}; card {card:?}");
    assert!(
        card.radius <= body.radius * 1.25,
        "the card frames {} m across against his body's {} m",
        card.radius,
        body.radius
    );
    assert!(
        card.top - card.bottom <= (body.top - body.bottom) * 1.25,
        "the card frames {} m up against his body's {} m",
        card.top - card.bottom,
        body.top - body.bottom
    );
}

/// Level 213's four Chompies past anchor B, by placement.
const CHOMPIES_213: [&str; 4] = [
    "Enemy_Chompy(1)",
    "Enemy_Chompy(2)",
    "Enemy_Chompy(3)",
    "Enemy_Chompy(4)",
];

/// A creature's hit points as its scripts hold them, once made.
fn hit_points(run: &Run, h: Handle) -> Option<f32> {
    let vm = &run.vm;
    let id = vm.placement_of(h)?;
    let d = vm.local(id, "description").map(|v| vm.value(v))?;
    let c = vm.field(d, "creature info").map(|v| vm.value(v))?;
    vm.field(c, "hp").map(|v| vm.value(v))?.as_f32()
}

/// openspec AS.2110 (chotchki's point 20): Eye-Brawl's flying eye hurts
/// what it's steered at. At level 213's anchor B, the four Chompies
/// alerted, his second attack sends the eye; steered at the nearest one,
/// his first attack pulsed while it flies fires its beam ('114 - Make
/// Laser', `Combat - Hurt Creature`), and a Chompy is beaten while the eye
/// is out and he stands. The eye flies there on the stick (AS.2101: it sat
/// where it popped out before). Beating the four starts the fight's end
/// scene with the eye out, which takes the eye home; after it the stick
/// walks him. A stall ends it: no eye 60 steps after the press, the flight
/// past 600 steps, or the scene past 1,800.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn eye_brawls_flying_eye_beats_awake_chompies_and_he_walks_after() {
    use guacamole::anchors::{ANCHOR_B, FIRST_ALERT, OPENING, ROUTE};
    println!("load at start: {}", load());
    let (mut run, _) = joined_with(
        Mode::Play,
        Setup {
            props: true,
            sounds: true,
            interface: true,
            character: Some(EYE_BRAWL),
            ..Setup::default()
        },
    );
    let mut stops: Vec<String> = Vec::new();
    let idle = |run: &mut Run, stops: &mut Vec<String>, pad: Pad| {
        run.bench.pads[0] = pad;
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        // He stands while the eye flies: the bites don't beat him first.
        if let (Some(hp), Some(m)) = (run.health(), run.minion)
            && hp < 60.0
        {
            guacamole::scripts::set_health(&mut run.vm, m, 200);
        }
    };
    let rest = Pad {
        connected: true,
        ..Pad::default()
    };
    for k in 0..OPENING {
        if k == ROUTE[4].0 {
            let mut waited = 0;
            while guacamole::anchors::route_waits(
                Some(k),
                ROUTE[4].0,
                guacamole::anchors::scene_holds(&run.vm),
                waited,
            ) {
                idle(&mut run, &mut stops, rest);
                waited += 1;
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
        idle(&mut run, &mut stops, rest);
    }
    for (name, at, facing) in ANCHOR_B {
        run.set_at(name, Vec3::from_array(at), facing);
    }
    run.alert_in(FIRST_ALERT);
    let to = run.at("Enemy_Chompy(2)") - run.hero().pivot;
    run.bench.view = guacamole::script_engine::heading_of(to);
    let foes: Vec<Handle> = CHOMPIES_213.iter().map(|n| run.placed(n).0).collect();
    let hp = |run: &Run| -> Vec<Option<f32>> { foes.iter().map(|h| hit_points(run, *h)).collect() };
    let before = hp(&run);
    let me = run.hero().pivot;
    // The eye out: his second attack held 20 steps.
    let mut popped = None;
    for k in 0..60u32 {
        let mut pad = rest;
        pad.actions[1] = k < 20;
        idle(&mut run, &mut stops, pad);
        if let Some(at) = eye_dummy(&run) {
            popped = Some(at);
            break;
        }
    }
    let popped = popped.expect("his eye out within 60 steps of the press");
    let (mut far, mut beaten, mut f) = (0.0f32, None, 0u32);
    while let Some(d) = eye_dummy(&run) {
        assert!(f < 600, "the flight past 600 steps");
        let mut pad = rest;
        let near = foes
            .iter()
            .filter_map(|h| run.world.actor(*h).filter(|a| !a.removed))
            .map(|a| a.position)
            .min_by(|a, b| a.distance(d).total_cmp(&b.distance(d)));
        if let Some(t) = near {
            let to = Vec3::new(t.x - d.x, 0.0, t.z - d.z);
            if to.length() > 1.0 {
                let rel = (guacamole::script_engine::heading_of(to) - run.bench.view).to_radians();
                pad.stick = Stick::new(rel.sin(), rel.cos());
            }
        }
        // His first attack pulsed, two steps in twelve.
        pad.actions[0] = f % 12 < 2;
        idle(&mut run, &mut stops, pad);
        far = far.max(Vec3::new(d.x - popped.x, 0.0, d.z - popped.z).length());
        let now = hp(&run);
        if beaten.is_none()
            && eye_dummy(&run).is_some()
            && now
                .iter()
                .zip(&before)
                .any(|(n, b)| b.is_some_and(|b| n.is_none_or(|n| n < b)))
        {
            beaten = Some((f, run.hero().pivot));
        }
        f += 1;
    }
    println!(
        "the eye flew {far:.2} m from {popped}; a Chompy hurt at {beaten:?}; the four {:?} from {before:?}",
        hp(&run)
    );
    assert!(far > 3.0, "the eye flew {far} m toward them");
    let (at, stood) = beaten.expect("a Chompy hurt while the eye flew");
    assert!(
        stood.distance(me) < 0.5,
        "he stood while it flew: {stood} at {at}"
    );
    // The fight's end scene, then the stick.
    let mut waited = 0;
    while guacamole::anchors::scene_holds(&run.vm) {
        assert!(waited < 1_800, "the scene past 1,800 steps");
        idle(&mut run, &mut stops, rest);
        waited += 1;
    }
    for _ in 0..30 {
        idle(&mut run, &mut stops, rest);
    }
    assert!(
        eye_dummy(&run).is_none() && flying_eye(&run).is_none(),
        "the eye home"
    );
    let from = run.hero().pivot;
    for _ in 0..40 {
        let mut pad = rest;
        pad.stick = Stick::new(0.0, 1.0);
        idle(&mut run, &mut stops, pad);
    }
    let walked = run.hero().pivot.distance(from);
    println!(
        "the scene waited {waited} steps; the stick walks him {walked:.2} m; load at end: {}",
        load()
    );
    assert!(walked > 1.0, "the stick walks him after: {walked}");
    assert!(stops.is_empty(), "{stops:#?}");
}

const LIGHTNING_ROD: Character = Character {
    archive: "character/003_stormgiant.bld",
    load_file: "003_StormGiant",
    toy: 3,
};

/// Where the live clone named `name` is, if one is out.
fn live_clone(run: &Run, name: &str) -> Option<Vec3> {
    run.world
        .clones()
        .into_iter()
        .filter(|&c| !run.world.removed(c))
        .find(|&c| run.world.name(c) == name)
        .and_then(|c| run.world.actor(c).map(|a| a.position))
}

/// The other actor the pad walk reaches on the roster (openspec AS.2101's
/// review): Lightning Rod's second attack makes `003_SuperLightning` and
/// his script hands it his pad. On level 201's dock, the attack held 20
/// steps, the lightning goes where a full stick held 40 steps sends it
/// (it stood where it was made before the pad walk), it ends, and the stick
/// walks him after. A stall ends it: none 60 steps after the press, or
/// still out 900 steps on.
#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn lightning_rods_super_lightning_goes_where_the_stick_sends_it() {
    let mut run = joined_on(LEVEL_201, LIGHTNING_ROD);
    let mut made = None;
    for k in 0..60u32 {
        play(&mut run, [false, k < 20, false, false]);
        if let Some(at) = live_clone(&run, "003_SuperLightning") {
            made = Some(at);
            break;
        }
    }
    let made = made.expect("his lightning out within 60 steps of the press");
    let mut far: f32 = 0.0;
    for _ in 0..40 {
        run.bench.pads[0] = Pad {
            stick: Stick::new(0.0, 1.0),
            actions: [false; 4],
            connected: true,
        };
        let stops = run.step_play().unwrap_or_else(|h| panic!("{h}"));
        assert!(stops.is_empty(), "{stops:?}");
        if let Some(at) = live_clone(&run, "003_SuperLightning") {
            far = far.max(Vec3::new(at.x - made.x, 0.0, at.z - made.z).length());
        }
    }
    let mut gone = None;
    for k in 0..900u32 {
        play(&mut run, [false; 4]);
        if live_clone(&run, "003_SuperLightning").is_none() {
            gone = Some(k);
            break;
        }
    }
    let from = run.hero().pivot;
    for _ in 0..25 {
        run.bench.pads[0] = Pad {
            stick: Stick::new(0.0, 1.0),
            actions: [false; 4],
            connected: true,
        };
        run.step_play().unwrap_or_else(|h| panic!("{h}"));
    }
    let walked = run.hero().pivot.distance(from);
    println!(
        "made at {made}; {far:.2} m on the stick; gone {gone:?} steps on; he walks {walked:.2} m"
    );
    assert!(far > 2.0, "the lightning went {far} m on the stick");
    assert!(gone.is_some(), "the lightning still out 900 steps on");
    assert!(walked > 1.0, "the stick walks him after: {walked}");
}
