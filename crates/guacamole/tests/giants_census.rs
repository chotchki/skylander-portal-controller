//! The census tables against the disc (openspec AE.25, AG.43): every key the
//! 01.00 roster's figures draw on a card (each character model with what a
//! fresh figure of it carries, AE.23) and every key chapter 1 draws, read off
//! `GUAC_GIANTS_DUMP` through the extractor's own readers (in memory, no
//! extract written) and keyed by the TV's own derivation (the warm's for a
//! card, the level loader's for chapter 1, its props and what its scripts
//! spawn), equal to
//! `guacamole::census`'s tables. A table that drifts prints the rows the
//! dump gives, in the table's syntax. Every glowing part the level draws
//! keys its level glow mask too (each segment's, not only the first
//! material's on a key), and every character that walks (AG.21),
//! drawn in the level as the hero, keys his own rows there: the level's
//! point lights on (openspec AH.65).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use guac_extract::{levels, models, roster};
use guac_formats::igz::Igz;
use guac_ir::shading::Scene;
use guac_ir::{DumpIdentity, Sha256};
use guacamole::census::{self, Row};
use guacamole::character::attach;
use guacamole::character::key::Pass;
use guacamole::character::turntable::rig_scene;
use guacamole::character::warm::{self, WarmKey};
use guacamole::level_scene;
use guacamole::props::LevelProps;
use guacamole::walkers;

/// `key` from the environment, else from the repo's `.env.dev`.
fn env_or_dotenv(key: &str) -> Option<String> {
    if let Ok(v) = std::env::var(key) {
        return Some(v);
    }
    let dotenv = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.env.dev");
    let text = std::fs::read_to_string(dotenv).ok()?;
    text.lines().find_map(|line| {
        let (k, v) = line.trim().split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').to_owned())
    })
}

fn identity() -> DumpIdentity {
    DumpIdentity {
        title_id: "BLUS30968".into(),
        app_ver: "01.00".into(),
        manifest_hash: Sha256([0; 32]),
    }
}

/// What the card side read: its keys, the models and what they carry.
struct Cards {
    keys: Vec<WarmKey>,
    /// Each walker's keys in the level as the hero.
    heroes: Vec<(String, Vec<WarmKey>)>,
    models: usize,
    /// Attached models over every model, and those the turntable draws
    /// nothing of (helpers whose material it doesn't read, and the parts his
    /// scripts hang see-through, AS.2100).
    carried: usize,
    undrawn: usize,
    /// The characters no part of whose model, nor of what a fresh figure of
    /// him carries, the directional lights reach (AG.286: the lit parts'
    /// sum, which only these escape).
    unlit: Vec<String>,
}

/// Every key the roster's figures draw on a card, as the warm reads them
/// off a shelf: each model, with what a fresh figure carries (read as the
/// model stage reads it, with `global.bld`'s templates), keyed by the
/// warm's own derivation in the rig's scene.
fn card_keys(dump: &Path, hero_scene: &Scene) -> Cards {
    let usrdir = dump.join("PS3_GAME/USRDIR");
    let roster = roster::read(dump, identity()).expect("the roster");
    let level_of = |archive: &str| {
        let bytes =
            std::fs::read(usrdir.join(archive)).unwrap_or_else(|e| panic!("{archive}: {e}"));
        models::level(&bytes, archive).unwrap_or_else(|e| panic!("{archive}: {e}"))
    };
    let (global, bootstrap) = (level_of(roster::GLOBAL), level_of(roster::BOOTSTRAP));
    let globals = models::Globals::new(&global, &bootstrap).expect("global's templates");
    let rig = models::rig(&global, identity()).expect("the sprite rig");
    let scene = rig_scene(&rig).expect("the rig's scene");
    let mut cards = Cards {
        keys: Vec::new(),
        heroes: Vec::new(),
        models: 0,
        carried: 0,
        undrawn: 0,
        unlit: Vec::new(),
    };
    for load in &models::character_loads(&roster) {
        let path = models::archive_path(&usrdir, load);
        let archive = models::archive(&path, load).expect("the archive");
        let level = models::level(&archive, load).expect("its level");
        let model = models::read(&level, load, identity(), Some(&globals))
            .unwrap_or_else(|e| panic!("{load}: {e}"))
            .model;
        assert!(
            model.attachments_unsettled.is_none(),
            "{load}: {:?}",
            model.attachments_unsettled
        );
        cards.models += 1;
        // His body's materials and what a fresh figure of him carries
        // (Legendary Stealth Elf's body is unlit, his knives lit).
        let lit_material = |m: &guac_ir::model::Material| {
            guacamole::character::material::reference_material(m).is_ok_and(|r| r.directional)
        };
        let lit = model.materials.iter().any(lit_material)
            || model.attachments.iter().any(|a| {
                a.model
                    .materials
                    .iter()
                    .filter_map(level_scene::drawn_material)
                    .any(|m| lit_material(&m))
            });
        if !lit {
            cards.unlit.push(load.to_string());
        }
        cards.carried += model.attachments.len();
        cards.undrawn += attach::segments(&model, &attach::drawn(&model))
            .iter()
            .filter(|s| s.is_empty())
            .count();
        for (k, _) in warm::keys(&model, &scene).unwrap_or_else(|e| panic!("{load}: {e}")) {
            if !cards.keys.contains(&k) {
                cards.keys.push(k);
            }
        }
        // Every character as the hero in the level (AG.27: every modelled
        // one walks; a replacement's keys compiled in play under his
        // arrival until the arrival lane's run, 2026-10-31), his glowing
        // parts' masks too (AH.65).
        let keys = warm::level_keys(&model, hero_scene).unwrap_or_else(|e| panic!("{load}: {e}"));
        cards
            .heroes
            .push((load.to_string(), keys.into_iter().map(|(k, _)| k).collect()));
    }
    cards
}

/// What chapter 1 keys: its own segments', its props', what its scripts
/// spawn, how many materials they draw, and the scene the hero draws in
/// there.
struct Chapter1 {
    keys: Vec<WarmKey>,
    props: Vec<WarmKey>,
    spawns: Vec<WarmKey>,
    /// The particle part's generators' keys (AH.87).
    particles: Vec<WarmKey>,
    /// The first fight's creatures' keys in the hero's scene (AH.25).
    creatures: Vec<WarmKey>,
    creature_models: usize,
    materials: usize,
    prop_models: usize,
    spawn_models: usize,
    hero: Scene,
}

/// The walkers the extract's scripts part lists (AG.27): the roster's
/// modelled characters but a fighter, whose archives the spawn and particle
/// parts read since openspec AU.1.
fn walkers(dump: &Path) -> Vec<String> {
    let roster = roster::read(dump, identity()).expect("the roster");
    guac_extract::scripts::walker_loads(&models::character_loads(&roster))
}

/// The spawn part's models (AH.22) off the dump through the extractor's own
/// reader, every spawn archive's (every modelled character's since AU.1),
/// a character's body left out, as the TV draws them (AH.24).
fn spawn_models(dump: &Path) -> Vec<guacamole::props::PropModel> {
    let usrdir = dump.join("PS3_GAME/USRDIR");
    let boot = guac_extract::scripts::entry(&usrdir, guac_extract::roster::BOOTSTRAP)
        .expect("bootstrap.bld's entry");
    let mut out = Vec::new();
    for archive in guac_extract::scripts::spawn_archives_with(&walkers(dump)) {
        let entry = guac_extract::scripts::entry(&usrdir, &archive)
            .unwrap_or_else(|e| panic!("{archive}: {e}"));
        let igz = Igz::parse(&entry).unwrap_or_else(|e| panic!("{archive}: {e}"));
        let body = guac_extract::scripts::body(&igz, &archive);
        // `global.bld`'s own models through its exports (AH.39).
        let effects = guac_extract::scripts::own_effects(&archive, &igz, &boot)
            .unwrap_or_else(|e| panic!("{archive}: {e}"));
        let read =
            guac_extract::scripts::spawn_models(&igz, &archive, identity(), body, effects.as_ref())
                .unwrap_or_else(|e| panic!("{archive}: {e}"));
        out.extend(
            guacamole::props::spawn_models(&read.ir).unwrap_or_else(|e| panic!("{archive}: {e}")),
        );
    }
    out
}

/// The skinned models in the walkers' own archives (openspec AU.37: what a
/// clone of them draws, `creature_models::spawn_models`), each path once, off
/// the dump through the extractor's own reader.
fn walker_creatures(dump: &Path) -> Vec<(String, guac_ir::Model)> {
    let usrdir = dump.join("PS3_GAME/USRDIR");
    let mut out: Vec<(String, guac_ir::Model)> = Vec::new();
    for load in walkers(dump) {
        let archive = guac_extract::scripts::character_archive(&load);
        let entry = guac_extract::scripts::entry(&usrdir, &archive)
            .unwrap_or_else(|e| panic!("{archive}: {e}"));
        let igz = Igz::parse(&entry).unwrap_or_else(|e| panic!("{archive}: {e}"));
        let body = guac_extract::scripts::body(&igz, &archive);
        let read = guac_extract::scripts::spawn_models(&igz, &archive, identity(), body, None)
            .unwrap_or_else(|e| panic!("{archive}: {e}"));
        for (path, model) in guacamole::creature_models::spawn_models(&read.ir, &identity()) {
            if !out.iter().any(|(p, _)| *p == path) {
                out.push((path, model));
            }
        }
    }
    out
}

/// The particle part's emitters (AH.87) off the dump through the
/// extractor's own reader, every spawn archive's, and chapter 1's own
/// (openspec AS.17, its particles part's reader on `igz`), keyed in `view`
/// as the TV keys them (their materials, `guacamole::particles::drawn` and
/// `drawn_placed`).
fn particle_keys(dump: &Path, igz: &Igz<'_>, view: &Scene) -> (Vec<WarmKey>, usize) {
    let usrdir = dump.join("PS3_GAME/USRDIR");
    let mut emitters = Vec::new();
    for archive in guac_extract::particles::archives_with(&walkers(dump)) {
        let entry = guac_extract::scripts::entry(&usrdir, &archive)
            .unwrap_or_else(|e| panic!("{archive}: {e}"));
        let igz = Igz::parse(&entry).unwrap_or_else(|e| panic!("{archive}: {e}"));
        emitters.push(guac_extract::particles::emitters(&igz, &archive, identity()).ir);
    }
    let (drawn, _) = guacamole::particles::drawn(&emitters);
    let own = levels::particles(igz, levels::LEVELS[0], identity())
        .expect("chapter 1's emitters")
        .ir;
    assert!(
        own.refused.is_empty(),
        "chapter 1's emitters: {:?}",
        own.refused
    );
    let (placed, _) = guacamole::particles::drawn_placed(&own);
    let mut keys: Vec<WarmKey> = Vec::new();
    for d in [&drawn, &placed] {
        for (k, _) in level_scene::keys(d, view).expect("the particles' keys") {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    (keys, drawn.materials.len() + placed.materials.len())
}

/// Every key chapter 1 draws, as the level loader keys it (through its own
/// `level_scene::at_start`): its drawn segments in its scene at the fresh
/// state's camera, lit and fogged by its start's zone (AG.41), the sky
/// unfogged as that zone has it; its props' models in the same scene
/// (`props::LevelProps`, AG.25); and the scene the hero draws in there.
fn level_keys(dump: &Path) -> Chapter1 {
    let usrdir = dump.join("PS3_GAME/USRDIR");
    let level = levels::LEVELS[0];
    let archive = std::fs::read(levels::archive_path(&usrdir, level)).expect("the level archive");
    let bld = levels::level_bld(&archive).expect("its level.bld");
    let igz = Igz::parse(&bld).expect("the level parses");
    let scene = levels::scene(&igz, level, identity()).expect("the scene");
    // Each texture's layout off its KTX2's header, as the TV's load reads
    // it (openspec AS.13's normal-map refusal).
    let mut formats: std::collections::HashMap<String, u32> = scene
        .textures
        .iter()
        .map(|(path, ktx2)| (path.clone(), ktx2_format(ktx2)))
        .collect();
    let scene = scene.ir;
    let lights = levels::lights(&igz, level, identity())
        .expect("the lights")
        .ir;
    let atmosphere = levels::atmosphere(&igz, level, identity())
        .expect("the atmosphere")
        .ir;
    let props = levels::props(&igz, level, identity()).expect("the props");
    formats.extend(
        props
            .textures
            .iter()
            .map(|(path, ktx2)| (path.clone(), ktx2_format(ktx2))),
    );
    let props = props.ir;
    let placements = levels::placements(&igz, level, identity())
        .expect("the placements")
        .ir;
    // The dev view frames another level's start as the fresh state frames
    // this one (AS.13).
    assert_eq!(
        level_scene::start_point(&placements).map(|p| p.to_array()),
        Ok(level_scene::CHAPTER_1_START),
        "chapter 1's start"
    );
    let format_of = |t: &str| formats.get(t).copied();
    let start = level_scene::at_start(scene, &lights, &atmosphere, &format_of)
        .expect("chapter 1 at its start");
    // Chapter 1 draws every material it holds.
    assert_eq!(start.refused, [], "chapter 1 refuses no material");
    let view = level_scene::view_scene(&start.lights, &start.fog, level_scene::fresh_state_view());
    let creatures = guacamole::creature_models::skinned_models(&placements, &props, &identity());
    let mut props = LevelProps::new(&props, &placements).expect("chapter 1's props");
    assert_eq!(
        props.refuse(&view, &format_of),
        [],
        "chapter 1's props refuse no material"
    );
    let hero = level_scene::hero_scene(&start.lights, &start.fog, level_scene::fresh_state_view());
    let spawned = spawn_models(dump);
    let (particles, _) = particle_keys(dump, &igz, &view);
    Chapter1 {
        keys: start.keys.into_iter().map(|(k, _)| k).collect(),
        props: props.keys(&view).expect("the props' keys"),
        spawns: spawn_keys(&spawned, &view),
        particles,
        creatures: guacamole::creature_models::keys(&creatures, &hero)
            .expect("the creatures' keys"),
        creature_models: creatures.len(),
        materials: start.drawn.materials.len(),
        prop_models: props.models.len(),
        spawn_models: spawned.len(),
        hero,
    }
}

/// A KTX2's `vkFormat`, off its header (0 for one too short to hold it).
fn ktx2_format(ktx2: &[u8]) -> u32 {
    ktx2.get(12..16)
        .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The keys the spawn models draw in `view`, then those a clone draws while
/// the scripts fade it in (AH.67) that they don't, each once.
fn spawn_keys(spawned: &[guacamole::props::PropModel], view: &Scene) -> Vec<WarmKey> {
    let mut keys = guacamole::props::models_keys(spawned, view).expect("the spawn models' keys");
    for k in guacamole::props::faded_keys(spawned, view).expect("the faded keys") {
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    keys
}

/// The rows `keys` give, sorted as the tables keep them.
fn rows(keys: &[WarmKey]) -> BTreeSet<Row> {
    keys.iter().map(Row::of).collect()
}

/// Whether the dump's keys are the table's, printing the dump's rows in the
/// table's syntax when they aren't.
fn check(what: &str, from_disc: &[WarmKey], table: &[Row], skinned: bool) -> Result<(), String> {
    let disc = rows(from_disc);
    let kept: BTreeSet<Row> = table.iter().copied().collect();
    if let Some(k) = from_disc.iter().find(|k| k.mesh.skinned != skinned) {
        return Err(format!("{what}: a key skinned the other way: {k:?}"));
    }
    if disc == kept {
        return Ok(());
    }
    eprintln!("{what}: the dump gives {} rows:", disc.len());
    for r in &disc {
        eprintln!("        {}", r.source());
    }
    let missing: Vec<_> = disc.difference(&kept).collect();
    let extra: Vec<_> = kept.difference(&disc).collect();
    Err(format!(
        "{what}: the table differs; {} missing, {} extra: {missing:?} {extra:?}",
        missing.len(),
        extra.len()
    ))
}

/// The colour pass's keys of `keys`.
fn colour(keys: &[WarmKey]) -> Vec<WarmKey> {
    keys.iter()
        .filter(|k| k.material.pass == Pass::Colour)
        .copied()
        .collect()
}

/// The level glow masks' keys of `keys` (openspec AH.65).
fn glows(keys: &[WarmKey]) -> Vec<WarmKey> {
    keys.iter()
        .filter(|k| k.material.pass == Pass::LevelGlow)
        .copied()
        .collect()
}

/// The keys of `keys` drawn in `pass`: a grass shell's or a warp's
/// (openspec AG.24).
fn in_pass(keys: &[WarmKey], pass: Pass) -> Vec<WarmKey> {
    keys.iter()
        .filter(|k| k.material.pass == pass)
        .copied()
        .collect()
}

/// `keys` with none twice, in the order first met.
fn once(keys: impl IntoIterator<Item = WarmKey>) -> Vec<WarmKey> {
    let mut out: Vec<WarmKey> = Vec::new();
    for k in keys {
        if !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

/// `keys` whose rows none of `tables` hold.
fn beyond(keys: &[WarmKey], tables: &[&[Row]]) -> Vec<WarmKey> {
    keys.iter()
        .filter(|k| !tables.iter().any(|t| t.contains(&Row::of(k))))
        .copied()
        .collect()
}

#[test]
#[ignore = "disc: reads the 01.00 roster's models and chapter 1 off GUAC_GIANTS_DUMP (AE.25)"]
fn the_census_is_the_discs() {
    let dump = PathBuf::from(
        env_or_dotenv("GUAC_GIANTS_DUMP").expect("set GUAC_GIANTS_DUMP to the Giants dump"),
    );
    let started = Instant::now();
    let Chapter1 {
        keys: level_all,
        props: props_all,
        spawns: spawns_all,
        particles: particles_all,
        creatures: creatures_all,
        creature_models,
        materials,
        prop_models,
        spawn_models,
        hero: hero_scene,
    } = level_keys(&dump);
    let level_took = started.elapsed();
    let (level, props, spawns) = (colour(&level_all), colour(&props_all), colour(&spawns_all));
    // The props' keys the level's table doesn't hold already.
    let props_beyond = beyond(&props, &[census::LEVEL]);
    // What the scripts spawn keys past the level's and its props' (AH.24).
    let spawns_beyond = beyond(&spawns, &[census::LEVEL, census::LEVEL_PROPS]);
    // The glowing parts' masks, the level's, its props' and its clones'.
    let glow = once(
        glows(&level_all)
            .into_iter()
            .chain(glows(&props_all))
            .chain(glows(&spawns_all)),
    );
    // The grass's shells and the warps (AG.24): the level's, its props'
    // and its clones' (the level-up's ring).
    let effect = |pass| {
        once(
            in_pass(&level_all, pass)
                .into_iter()
                .chain(in_pass(&props_all, pass))
                .chain(in_pass(&spawns_all, pass)),
        )
    };
    let (grass, warp) = (effect(Pass::Grass), effect(Pass::Warp));
    eprintln!(
        "the grass: {} keys; the warps: {} keys ({} of the level's, {} of its props', {} of the clones')",
        grass.len(),
        warp.len(),
        in_pass(&level_all, Pass::Warp).len(),
        in_pass(&props_all, Pass::Warp).len(),
        in_pass(&spawns_all, Pass::Warp).len()
    );
    eprintln!(
        "what the scripts spawn: {} keys off {spawn_models} models, {} past the level's and its props'; {} level glow masks",
        spawns.len(),
        spawns_beyond.len(),
        glow.len()
    );
    let started = Instant::now();
    let cards = card_keys(&dump, &hero_scene);
    let cards_took = started.elapsed();
    let (skinned, unskinned): (Vec<WarmKey>, Vec<WarmKey>) =
        cards.keys.iter().partition(|k| k.mesh.skinned);
    eprintln!(
        "cards: {} keys ({} skinned, {} static) off {} models carrying {} ({} drawing nothing) in {:.1} s; chapter 1: {} keys off {materials} materials, its props {} off {prop_models} models ({} beyond the level's), in {:.1} s",
        cards.keys.len(),
        skinned.len(),
        unskinned.len(),
        cards.models,
        cards.carried,
        cards.undrawn,
        cards_took.as_secs_f64(),
        level.len(),
        props.len(),
        props_beyond.len(),
        level_took.as_secs_f64()
    );
    // AG.286's guard: Eruptor alone of the roster's characters has no part
    // the directional lights reach, so AE.12's look checked on him alone
    // said nothing of the lit parts' sum every other character draws with.
    eprintln!("characters with no lit part: {:?}", cards.unlit);
    assert_eq!(cards.unlit, ["009_Eruptor"], "only Eruptor is unlit");
    // Every character drawn in the level as the hero (AH.65: his keys there
    // carry its point lights, and his glowing parts draw their masks).
    assert_eq!(
        cards.heroes.len(),
        cards.models,
        "every character's model read"
    );
    assert!(
        walkers::WALKERS
            .iter()
            .all(|w| cards.heroes.iter().any(|(l, _)| l == w.load_file)),
        "the measured walkers among them"
    );
    let heroes = once(cards.heroes.iter().flat_map(|(_, k)| k.iter().copied()));
    let (mut hero_skinned, hero_static): (Vec<WarmKey>, Vec<WarmKey>) =
        colour(&heroes).into_iter().partition(|k| k.mesh.skinned);
    // AS.573: his body fades by his tint (his death's 0.35 s slide to 0),
    // each opaque colour key of his skinned body blending as it does; what
    // he carries on a static mesh draws only off his scripts, never faded.
    for k in hero_skinned.clone() {
        let mut f = k;
        f.material.states = k.material.states.faded();
        if !hero_skinned.contains(&f) {
            hero_skinned.push(f);
        }
    }
    // A part no light or fog reaches keys as it does on a card: the
    // cards' table holds those.
    let hero_skinned = beyond(&hero_skinned, &[census::TURNTABLE]);
    let hero_static = beyond(
        &hero_static,
        &[
            census::LEVEL,
            census::LEVEL_PROPS,
            census::SPAWNS,
            census::WALKER_SPAWNS,
            census::TURNTABLE_STATIC,
        ],
    );
    let (hero_glow_skinned, hero_glow_static): (Vec<WarmKey>, Vec<WarmKey>) =
        glows(&heroes).into_iter().partition(|k| k.mesh.skinned);
    let hero_glow_static = beyond(
        &hero_glow_static,
        &[census::LEVEL_GLOW, census::WALKER_GLOW],
    );
    // The first fight's creatures and the skinned templates' clones (AH.25,
    // AG.150, AS.63), skinned in the hero's scene: what the heroes' and the
    // cards' tables don't hold (AS.63's rule draws a template whose key a
    // card draws too).
    let creatures = beyond(
        &colour(&creatures_all),
        &[census::HEROES, census::TURNTABLE],
    );
    let creature_glow = beyond(&glows(&creatures_all), &[census::HEROES_GLOW]);
    eprintln!(
        "the first fight's creatures and the skinned clones: {} keys off {creature_models} models ({} past the heroes'), {} level glow masks ({} past)",
        colour(&creatures_all).len(),
        creatures.len(),
        glows(&creatures_all).len(),
        creature_glow.len()
    );
    // The walkers' own skinned models (openspec AU.37).
    let walker_models = walker_creatures(&dump);
    let walker_all = guacamole::creature_models::keys(&walker_models, &hero_scene)
        .expect("the walkers' skinned models' keys");
    let walker_creatures = beyond(
        &colour(&walker_all),
        &[census::HEROES, census::TURNTABLE, census::CREATURES],
    );
    let walker_creature_glow = beyond(
        &glows(&walker_all),
        &[census::HEROES_GLOW, census::CREATURES_GLOW],
    );
    eprintln!(
        "the walkers' skinned models: {} keys off {} models ({} past the heroes' and the creatures'), {} level glow masks ({} past)",
        colour(&walker_all).len(),
        walker_models.len(),
        walker_creatures.len(),
        glows(&walker_all).len(),
        walker_creature_glow.len()
    );
    for (load, keys) in &cards.heroes {
        eprintln!(
            "{load} as the hero: {} keys, {} level glow masks",
            colour(keys).len(),
            glows(keys).len()
        );
    }
    // The particles' (AH.87): past everything else's colour keys, and
    // their glowing generators' masks past the level's.
    let particles = colour(&particles_all);
    let particles_beyond = beyond(
        &particles,
        &[
            census::LEVEL,
            census::LEVEL_PROPS,
            census::SPAWNS,
            census::WALKER_SPAWNS,
        ],
    );
    let particle_glow = beyond(
        &glows(&particles_all),
        &[census::LEVEL_GLOW, census::WALKER_GLOW],
    );
    eprintln!(
        "the particles: {} keys, {} past the level's, its props' and its spawns'; {} level glow masks, {} past the level's",
        particles.len(),
        particles_beyond.len(),
        glows(&particles_all).len(),
        particle_glow.len()
    );
    // What every walker spawns is apart from the base's since openspec AU.19,
    // asked of the warm when one's placed; the dump gives them together.
    let spawn_rows: Vec<Row> = [census::SPAWNS, census::WALKER_SPAWNS].concat();
    let glow_rows: Vec<Row> = [census::LEVEL_GLOW, census::WALKER_GLOW].concat();
    let checks = [
        check("the particles", &particles_beyond, census::PARTICLES, false),
        check(
            "the particles' glow masks",
            &particle_glow,
            census::PARTICLES_GLOW,
            false,
        ),
        check("cards, skinned", &skinned, census::TURNTABLE, true),
        check("cards, static", &unskinned, census::TURNTABLE_STATIC, false),
        check("chapter 1", &level, census::LEVEL, false),
        check(
            "chapter 1's props",
            &props_beyond,
            census::LEVEL_PROPS,
            false,
        ),
        check("what the scripts spawn", &spawns_beyond, &spawn_rows, false),
        check("the level's glow masks", &glow, &glow_rows, false),
        check("the grass", &grass, census::GRASS, false),
        check("the warps", &warp, census::WARP, false),
        check("the heroes, skinned", &hero_skinned, census::HEROES, true),
        check(
            "the heroes, static",
            &hero_static,
            census::HEROES_STATIC,
            false,
        ),
        check(
            "the heroes' glow masks, skinned",
            &hero_glow_skinned,
            census::HEROES_GLOW,
            true,
        ),
        check(
            "the heroes' glow masks, static",
            &hero_glow_static,
            census::HEROES_GLOW_STATIC,
            false,
        ),
        check("the creatures", &creatures, census::CREATURES, true),
        check(
            "the creatures' glow masks",
            &creature_glow,
            census::CREATURES_GLOW,
            true,
        ),
        check(
            "the walkers' skinned models",
            &walker_creatures,
            census::WALKER_CREATURES,
            true,
        ),
        check(
            "the walkers' skinned models' glow masks",
            &walker_creature_glow,
            census::WALKER_CREATURES_GLOW,
            true,
        ),
    ];
    for c in &checks {
        if let Err(why) = c {
            eprintln!("{why}");
        }
    }
    assert!(checks.iter().all(Result::is_ok), "a table isn't the dump's");
    assert_eq!(
        (cards.models, cards.carried, cards.undrawn),
        (67, 102, 4),
        "AE.5's models, what AE.23 found them carrying, and the global inviso.mdl's three with \
         Eye-Brawl's see-through nerve (AS.2100)"
    );
    assert_eq!(
        (skinned.len(), unskinned.len(), level.len()),
        (33, 24, 67),
        "the census's counts (chapter 1's 55 before AG.23's shadow split shadowed parts from unshadowed)"
    );
    assert_eq!(
        (prop_models, props.len(), props_beyond.len()),
        // AS.63: 91, 74 and 68 while AG.60's, AG.239's and AH.138's names
        // said which clones draw.
        (177, 131, 124),
        "chapter 1's props: the models that can stand and that their clones draw (AS.63's rule), their keys, those past the level's"
    );
    // AH.39: 13 models, 13 keys and 3 past before `global.bld`'s 23 read
    // (22 of them static; its cinematic camera's rig is skinned and left out
    // of the spawn models).
    assert_eq!(
        (spawn_models, spawns.len(), spawns_beyond.len()),
        // AS.63: 13 past while its rule hadn't taken 6 into the props', 35
        // models and 26 keys while the 3 that show nothing (`inviso.mdl`
        // and `design_inviso.mdl`) were drawn; 32, 25 and 7 while only
        // global's and Eruptor's archives gave the part its models (before
        // openspec AU.1 read every character's).
        (913, 147, 86),
        "what the scripts spawn: the spawn part's models, their keys and their faded ones, those past the level's and its props'"
    );
    assert_eq!(
        (
            glow.len(),
            hero_skinned.len(),
            hero_static.len(),
            hero_glow_skinned.len(),
            hero_glow_static.len()
        ),
        // AH.39: 22 glow masks before `global.bld`'s models; the heroes'
        // 1, 0, 1, 0 while only Eruptor's were (before the arrival lane),
        // their static keys 7 before AG.23's receiving level keys left 16
        // of them to the heroes' table; 29 glow masks before AS.63's rule;
        // 37 masks and the heroes' 8 static ones before openspec AU.1's
        // every character's spawn models (whose masks hold those 8); his
        // skinned keys 33 before AS.573's faded twins.
        (78, 52, 23, 17, 0),
        "the level's glow masks, the heroes' keys and their glow masks"
    );
    assert_eq!(
        (creature_models, creatures.len(), creature_glow.len()),
        // AH.139: 5 keys before each opaque one's faded twin; 10 before
        // every character's keys as the hero took 8 of them; 4 models, 2
        // keys and no glow mask while AG.150's names said which skinned
        // clones draw (AS.63); 21 before AS.573's fading hero took 6 into
        // the heroes' table; 32 models before AS.1845's listed scripted
        // placements (`Robot_Platform`, whose keys the tables already hold);
        // 33 and 15 before AS.3040's placements listed by script path (the
        // goats' model, whose pair the walkers' table held).
        (34, 17, 1),
        "the first fight's creatures' and the skinned clones' models (the Chompies', Norticus', every skinned template's whose clones draw), their keys past the heroes', their glow masks"
    );
}
