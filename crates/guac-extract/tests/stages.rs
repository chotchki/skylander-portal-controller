//! The extraction's stages in order (openspec AE.3, AE.6, AG.14, AG.15,
//! AH.2, AH.22) on synthetic dumps: a PARAM.SFO, the roster builder's four
//! archives (the progression tables in two of them, scripts in three), the
//! model builder's character archive under nine of the roster's eleven
//! character load files (one of them without a hero, one more refused for a
//! gloss-map bit, one missing), its character with a script and the models
//! it hangs as the fighter's archive, the level builder's chapter 1 (its
//! chest running a whitelisted script), two voice-over archives and two
//! movies, transcoded by a fake ffmpeg (a shell script that copies its
//! input into each output). Unix only, as AB's
//! transcode tests; the real dump runs in `giants_stages.rs`,
//! `giants_model_stage.rs` and `giants_level_stage.rs`.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use guac_extract::intros::IrFormat;
use guac_extract::known::KnownDump;
use guac_extract::levels::{self, LEVELS, PARTS, PLAYED};
use guac_extract::stages::{self, Event, Files, StageEnd};
use guac_extract::{DirState, ExtractRoot, IR_VERSION, LAYOUT_VERSION, Manifest, Stale, open};
use guac_extract::{interface, models, roster, scripts};
use guac_formats::iga::builder::IgaBuilder;
use guac_formats::level::builder::{StageSpec, stage_level, stage_sample};
use guac_formats::model::builder as model;
use guac_formats::roster::builder::{DiscSpec, disc, sample};
use guac_formats::sfo::builder::SfoBuilder;
use guac_ir::{IntroSource, Roster};

/// The sounds part's IR files: global.bld, each
/// modelled character's the dump has (the roster's eleven loads but the missing
/// one), and the level's. None of them holds a sound, so no audio.
const SOUND_ARCHIVES: usize = 1 + LOADS - 1 + 1;
/// The sample roster's figure count, each with a portrait.
const FIGURES: usize = 24;
/// Its character load files, and those [`make_dump`] gives a good model:
/// all but a missing one and one whose body asks for bit 6.
const LOADS: usize = 11;
const MODELS: usize = 9;
const MISSING: &str = "MinionLoad_016_SpyroDark";
const REFUSED: &str = "MinionLoad_112_TitanLifeAlt";
/// Of the nine, the one whose archive holds no actor: its model extracts and
/// its hero doesn't settle.
const HEROES: usize = 8;
/// AH.50's attach nodes: one a model that reads.
const NODES: usize = MODELS;
const HEROLESS: &str = "MinionLoad_106_IceSorcLegendary";
/// The model builder's sample binds eight textures, five distinct.
const TEXTURES: usize = 5;
/// The model stage's own IR beside the models: the rig and its record
/// (AT.30).
const MODEL_PART_IR: usize = 2;
/// The level builder's sample: eight scene textures, the props' five (the
/// chest is the model builder's sample, the gourd its colour map), one
/// shared between them: twelve, of which the characters' store already
/// holds five.
const LEVEL_TEXTURES: usize = 12;
const LEVEL_SHARED: usize = 5;
/// The interface part's own (AT.8): the collection archive's portraits, the
/// one menu archive the roster builder's dump holds.
const INTERFACE_TEXTURES: usize = 6;
/// A level's events: none of the parts the TV reads done, then each.
const LEVEL_EVENTS: usize = PLAYED.len() + 1;
/// The emitters' archives: global.bld, the fighter's and since AU.1 each
/// walker's.
const PARTICLE_ARCHIVES: usize = 2 + WALKERS;
/// The script stage's events: none of its two parts done, then each.
const SCRIPT_EVENTS: usize = 3;
/// The script entries (bootstrap, global, init_setup and the fighter's),
/// the scripts in them (none, Spyro_PortalManager.ai, three Init_Setup
/// scripts and the fighter's Def and hero scripts) and the fighter's
/// models past his body (two knives, armour, a gun, a spear, a boomerang
/// and a hat). Their one texture is the character sample's colour map.
const BASE_ENTRIES: usize = 4;
/// AG.27: the roster's other modelled characters, each a walker with an
/// entry of his own (the model builder's character, no scripts of its own).
const WALKERS: usize = 10;
/// What the scripts part records: those and the walkers' list (a file of
/// it).
const ENTRIES: usize = BASE_ENTRIES + WALKERS + 1;
const SCRIPTS: usize = 6;
const SPAWN_PROPS: usize = 7;
/// The level's scripts: the spawn's, the chest's and the definition's.
const LEVEL_SCRIPTS: usize = 3;
/// The sample's five clips a palette: idle, walk, run, falling, landing.
const SAMPLE_CLIPS: usize = 5;
/// The progression builder's sample level table.
const SAMPLE_LEVELS: [u32; 5] = [0, 400, 1100, 2500, 4500];

const ENCODERS: &str = "Encoders:\\n ------\\n V....D libx264  x\\n A....D libmp3lame  y\\n";
const DECODERS: &str = "Decoders:\\n ------\\n V....D binkvideo  x\\n A....D binkaudio_dct  y\\n A....D binkaudio_rdft  z\\n";

fn fake_ffmpeg(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let script = format!(
        r#"#!/bin/sh
case "$1" in
  -version) echo "ffmpeg version fake"; exit 0;;
  -hide_banner)
    case "$2" in
      -encoders) printf '{ENCODERS}'; exit 0;;
      -decoders) printf '{DECODERS}'; exit 0;;
    esac;;
esac
prev=''; in=''
for a in "$@"; do
  if [ "$prev" = "-i" ]; then in="${{a#file:}}"; fi
  prev="$a"
done
prev=''
for a in "$@"; do
  case "$a" in file:*) if [ "$prev" != "-i" ]; then cat "$in" > "${{a#file:}}"; fi;; esac
  prev="$a"
done
printf 'frame=10\nout_time_us=1000000\nprogress=end\n'
"#
    );
    let p = dir.join("ffmpeg");
    fs::write(&p, script).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

/// The roster builder's sample disc, Eruptor (toy 9) by his voice-over and
/// Jet-Vac (toy 100) by the roster's name, with chapter 1.
fn make_dump(tmp: &Path) -> PathBuf {
    make_dump_with(tmp, &stage_sample())
}

fn make_dump_with(tmp: &Path, level: &StageSpec) -> PathBuf {
    make_dump_from(tmp, &sample(), level)
}

fn make_dump_from(tmp: &Path, roster: &DiscSpec, level: &StageSpec) -> PathBuf {
    let dump = tmp.join("dump");
    let usr = dump.join("PS3_GAME/USRDIR");
    fs::create_dir_all(usr.join("movies")).unwrap();
    fs::create_dir_all(usr.join("character")).unwrap();
    fs::write(
        dump.join("PS3_GAME/PARAM.SFO"),
        SfoBuilder::disc_game("BLUS30968", "01.00", "01.00").build(),
    )
    .unwrap();
    for (path, bytes) in disc(roster).archives() {
        let path = usr.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let vo = "champion_audio/eruptor/vo_eruptor_01.wav/0.wav.hz.wav.enc";
    let eruptor = IgaBuilder::new().stored(vo, b"wav").build();
    fs::write(usr.join("character/009_eruptor.arc"), eruptor).unwrap();
    let eagle = IgaBuilder::new().stored("model.igz", b"igz").build();
    fs::write(usr.join("character/100_eagle.arc"), eagle).unwrap();
    // The fighter's archive (AH.22): a script and what it hangs.
    let fighter = model::archive(&model::character(&model::attached()));
    fs::write(usr.join(scripts::character_archive("009_Eruptor")), fighter).unwrap();
    // Each character's hurt a random network (openspec AS.196), as on 46
    // of the disc's 67.
    let mut sample = model::sample();
    sample
        .slots
        .push(model::SlotSpec::network(41, &["Hurt00.ma", "Hurt01.ma"]));
    let good = model::archive(&model::character(&sample));
    let mut bad = sample.clone();
    bad.materials[0].pixel = Some((0x5C, 0x2FF));
    let bad = model::archive(&model::character(&bad));
    let mut heroless = sample.clone();
    heroless.actors.clear();
    let heroless = model::archive(&model::character(&heroless));
    for load in [
        "MinionLoad_000_AirDragon",
        "MinionLoad_000_AirDragonLegendary",
        "MinionLoad_007_GemGolem",
        "MinionLoad_016_Spyro",
        "MinionLoad_100_Eagle",
        "MinionLoad_100_EagleLegendary",
        "MinionLoad_106_IceSorc",
        HEROLESS,
        "MinionLoad_112_TitanLife",
    ] {
        let path = usr.join(format!("character/{}.bld", load.to_ascii_lowercase()));
        let archive = if load == HEROLESS { &heroless } else { &good };
        fs::write(path, archive).unwrap();
    }
    let path = usr.join(format!("character/{}.bld", REFUSED.to_ascii_lowercase()));
    fs::write(path, &bad).unwrap();
    fs::write(usr.join("movies/eruptor.mov"), b"eruptor bink").unwrap();
    fs::write(usr.join("movies/jetvac.mov"), b"jetvac bink").unwrap();
    let path = levels::archive_path(&usr, LEVELS[0]);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, model::archive(&stage_level(level))).unwrap();
    dump
}

fn known_for(dump: &Path) -> Vec<KnownDump> {
    let scan = guac_extract::dump::scan(dump, &Default::default(), &|_| {}).unwrap();
    vec![KnownDump {
        title_id: "BLUS30968",
        app_ver: "01.00",
        manifest_hash: Box::leak(scan.identity.manifest_hash.to_string().into_boxed_str()),
        source: "test",
    }]
}

/// One event, as a test reads it back.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Seen {
    ReadingRoster,
    Portraits(usize, usize),
    RosterReady(usize),
    /// The level table.
    ProgressionReady(Vec<u32>),
    Models(usize, usize),
    ModelsReady(Vec<String>),
    Level(usize, usize),
    Scripts(usize, usize),
    Particles(usize, usize),
    LevelReady,
    Sprites(usize, usize),
    Sounds(usize, usize),
    SoundsReady,
    Interface(usize, usize),
    /// The hats part's read and writes (openspec AS.2631).
    Hats(usize, usize),
    Indexing,
    Transcode,
}

impl Seen {
    /// The progress events; a stage's end ([`Event::Ended`], AT.31) is
    /// [`ended`]'s.
    fn of(e: &Event) -> Option<Self> {
        Some(match e {
            Event::ReadingRoster => Self::ReadingRoster,
            Event::Portraits { done, total } => Self::Portraits(*done, *total),
            Event::RosterReady(r) => Self::RosterReady(r.figures.len()),
            Event::ProgressionReady(p) => Self::ProgressionReady(p.level_xp.clone()),
            Event::Models { done, total } => Self::Models(*done, *total),
            Event::ModelsReady { failed } => {
                Self::ModelsReady(failed.iter().map(|f| f.load_file.clone()).collect())
            }
            Event::Level { done, total } => Self::Level(*done, *total),
            Event::Scripts { done, total } => Self::Scripts(*done, *total),
            Event::Hats { done, total } => Self::Hats(*done, *total),
            Event::Particles { done, total } => Self::Particles(*done, *total),
            Event::LevelReady => Self::LevelReady,
            Event::Sprites { done, total } => Self::Sprites(*done, *total),
            Event::Sounds { done, total } => Self::Sounds(*done, *total),
            Event::SoundsReady => Self::SoundsReady,
            Event::Interface { done, total } => Self::Interface(*done, *total),
            Event::Indexing => Self::Indexing,
            Event::Transcode(_) => Self::Transcode,
            Event::Ended(_) => return None,
        })
    }
}

/// A stage's end by name, `None` for any other event (AT.31).
fn ended(e: &Event) -> Option<&'static str> {
    let Event::Ended(end) = e else {
        return None;
    };
    Some(match **end {
        StageEnd::Roster(_) => "roster",
        StageEnd::Progression(_) => "progression",
        StageEnd::Models(_) => "models",
        StageEnd::Level(_) => "level",
        StageEnd::Scripts(_) => "scripts",
        StageEnd::Particles(_) => "particles",
        StageEnd::Sprites(_) => "sprites",
        StageEnd::Sounds(_) => "sounds",
        StageEnd::Interface(_) => "interface",
    })
}

struct Setup {
    _tmp: tempfile::TempDir,
    dump: PathBuf,
    root: ExtractRoot,
    known: Vec<KnownDump>,
    ffmpeg: PathBuf,
}

fn setup() -> Setup {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path());
    let known = known_for(&dump);
    let root = ExtractRoot::checked(tmp.path().join("out/extract")).unwrap();
    let ffmpeg = fake_ffmpeg(&tmp.path().join("bin"));
    Setup {
        _tmp: tmp,
        dump,
        root,
        known,
        ffmpeg,
    }
}

fn manifest_on_disk(dir: &Path) -> Manifest {
    serde_json::from_str(&fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap()
}

fn recorded(m: &Manifest, prefix: &str) -> usize {
    m.outputs
        .iter()
        .filter(|o| o.path.starts_with(prefix))
        .count()
}

#[test]
fn the_roster_is_written_before_any_intro_work_starts() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(opened.state, DirState::Fresh);
    let dir = opened.dir.path().to_path_buf();
    let seen = Mutex::new(Vec::new());
    // What the manifest on disk held when chapter 1 was handed over and
    // when the intros started.
    let at_ready = Mutex::new(None);
    let at_indexing = Mutex::new(None);
    let at_sounds = Mutex::new(None);
    let done = stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|e| {
        if matches!(e, Event::LevelReady) {
            *at_ready.lock().unwrap() = Some(manifest_on_disk(&dir));
        }
        if matches!(e, Event::SoundsReady) {
            *at_sounds.lock().unwrap() = Some(manifest_on_disk(&dir));
        }
        if matches!(e, Event::Indexing) {
            *at_indexing.lock().unwrap() = Some(manifest_on_disk(&dir));
        }
        seen.lock().unwrap().extend(Seen::of(&e));
    })
    .unwrap();

    let seen = seen.into_inner().unwrap();
    let ready = seen.iter().position(|e| *e == Seen::RosterReady(FIGURES));
    let indexing = seen.iter().position(|e| *e == Seen::Indexing);
    let first_transcode = seen.iter().position(|e| *e == Seen::Transcode);
    assert_eq!(seen[0], Seen::ReadingRoster);
    assert_eq!(seen[1], Seen::Portraits(0, FIGURES));
    assert_eq!(seen[FIGURES + 1], Seen::Portraits(FIGURES, FIGURES));
    assert_eq!(ready, Some(FIGURES + 2));
    // The progression tables next, then the models, one event each, the
    // turntable's cue with what didn't extract, then the level's parts,
    // before the intros.
    assert_eq!(
        seen[FIGURES + 3],
        Seen::ProgressionReady(SAMPLE_LEVELS.into())
    );
    let models: Vec<Seen> = (0..=LOADS).map(|i| Seen::Models(i, LOADS)).collect();
    assert_eq!(seen[FIGURES + 4..FIGURES + 5 + LOADS], models[..]);
    assert_eq!(
        seen[FIGURES + 5 + LOADS],
        Seen::ModelsReady(vec![MISSING.into(), REFUSED.into()])
    );
    let level: Vec<Seen> = (0..LEVEL_EVENTS)
        .map(|i| Seen::Level(i, PLAYED.len()))
        .collect();
    let at = FIGURES + 6 + LOADS;
    assert_eq!(seen[at..at + LEVEL_EVENTS], level[..]);
    // The script entries and the spawn models, then the emitters, an
    // archive each, then chapter 1's hand-off (AT.26).
    let at = at + LEVEL_EVENTS;
    assert_eq!(
        seen[at..at + SCRIPT_EVENTS],
        [
            Seen::Scripts(0, 2),
            Seen::Scripts(1, 2),
            Seen::Scripts(2, 2)
        ]
    );
    let at = at + SCRIPT_EVENTS;
    let particles: Vec<Seen> = (0..=PARTICLE_ARCHIVES)
        .map(|i| Seen::Particles(i, PARTICLE_ARCHIVES))
        .collect();
    assert_eq!(seen[at..=at + PARTICLE_ARCHIVES], particles[..]);
    let at = at + PARTICLE_ARCHIVES + 1;
    assert_eq!(seen[at], Seen::LevelReady);
    assert_eq!(
        seen.iter().filter(|e| **e == Seen::LevelReady).count(),
        1,
        "{seen:?}"
    );
    // Then what nothing draws yet: the level's sprites, the sounds an
    // archive each, the interface an archive each; then the intros.
    assert_eq!(
        seen[at + 1..at + 3],
        [Seen::Sprites(0, 1), Seen::Sprites(1, 1)]
    );
    let at = at + 3;
    let sounds: Vec<Seen> = (0..=SOUND_ARCHIVES)
        .map(|i| Seen::Sounds(i, SOUND_ARCHIVES))
        .collect();
    assert_eq!(seen[at..=at + SOUND_ARCHIVES], sounds[..]);
    // The sounds part in: a level loaded before it takes it up (AR.21).
    let at = at + SOUND_ARCHIVES + 1;
    assert_eq!(seen[at], Seen::SoundsReady);
    let at = at + 1;
    let Seen::Interface(0, menus) = seen[at] else {
        panic!("{:?}", &seen[at..]);
    };
    assert_eq!(menus, done.interface.archives);
    let interface: Vec<Seen> = (0..=menus).map(|i| Seen::Interface(i, menus)).collect();
    assert_eq!(seen[at..=at + menus], interface[..]);
    assert_eq!(indexing, Some(at + menus + 1));
    assert!(first_transcode > indexing, "{seen:?}");

    // At the hand-off every part chapter 1 loads with was recorded, and
    // none of what reads after it.
    let m = at_ready
        .into_inner()
        .unwrap()
        .expect("chapter 1 handed over");
    let held = &m.levels[LEVELS[0]].parts;
    assert!(PLAYED.iter().all(|p| held.contains_key(*p)), "{held:?}");
    assert!(!held.contains_key(levels::SPRITES));
    assert!(scripts::complete(&m));
    assert!(m.parts.contains_key("particles"));
    for later in ["sounds", "interface"] {
        assert!(!m.parts.contains_key(later), "{later}");
    }
    assert_eq!(recorded(&m, "interface/"), 0);
    assert_eq!(recorded(&m, "sounds/"), 0);
    // At the sounds' ready their part was recorded whole, the interface
    // not yet.
    let m = at_sounds.into_inner().unwrap().expect("the sounds' ready");
    assert!(m.parts.contains_key("sounds") && !m.parts.contains_key("interface"));
    assert_eq!(recorded(&m, "sounds/"), SOUND_ARCHIVES);

    // The roster's IR, every portrait, the models, their textures, the
    // heroes and the rig were recorded before the intro index.
    let m = at_indexing
        .into_inner()
        .unwrap()
        .expect("the intros started");
    assert_eq!(recorded(&m, "ir/roster.ron"), 1);
    assert_eq!(recorded(&m, "ir/progression.ron"), 1);
    assert!(guac_extract::progression::complete(&m));
    assert_eq!(recorded(&m, "portraits/"), FIGURES);
    assert_eq!(recorded(&m, "models/"), MODELS);
    assert_eq!(
        recorded(&m, "textures/"),
        TEXTURES + LEVEL_TEXTURES - LEVEL_SHARED + INTERFACE_TEXTURES
    );
    assert_eq!(recorded(&m, "heroes/"), HEROES);
    assert_eq!(recorded(&m, "ir/rig.ron"), 1);
    assert_eq!(recorded(&m, "levels/"), PARTS.len());
    assert!(levels::complete(&m), "every part recorded before ffmpeg");
    // AH.22's: a palette a model, the script entries, the spawn models.
    assert_eq!(recorded(&m, "palettes/"), MODELS);
    assert_eq!(m.parts["palettes"].len(), MODELS);
    // AH.50's: the attach nodes a model.
    assert_eq!(recorded(&m, "nodes/"), NODES);
    assert_eq!(m.parts["nodes"].len(), NODES);
    assert_eq!(recorded(&m, "scripts/"), ENTRIES);
    // Global's, the fighter's and since AU.1 each walker's.
    assert_eq!(recorded(&m, "spawns/"), 2 + WALKERS);
    assert!(scripts::complete(&m));
    // AS.364's: the card game's part recorded, the synthetic dump holding
    // none of its archives, each named.
    assert!(m.parts[guac_extract::screens::CARD_GAME_PART].is_empty());
    assert!(m.parts[guac_extract::screens::CARD_STONES_PART].is_empty());
    // AS.483's: the card game's palettes, likewise no file.
    assert!(m.parts[guac_extract::screens::CARD_PALETTES_PART].is_empty());
    // AS.365's: the card game's art, likewise no file.
    assert!(m.parts[guac_extract::screens::CARD_ART_PART].is_empty());
    assert!(done.scripts.card_art.read);
    assert_eq!(
        done.scripts.cards.missing.len(),
        guac_extract::screens::CARD_GAME.len()
    );
    // AH.87's: an archive's emitters each (the builders' place none).
    assert_eq!(recorded(&m, "particles/"), PARTICLE_ARCHIVES);
    assert_eq!(m.parts["particles"].len(), PARTICLE_ARCHIVES);
    assert!(done.particles.read && done.particles.failed.is_none());
    assert_eq!(recorded(&m, "ir/characters"), 0);
    assert_eq!(recorded(&m, "video/"), 0);
    assert!(!m.complete);
    let p = &done.progression;
    let tables = p.progression.as_ref().unwrap();
    assert!(p.read);
    assert_eq!((p.files.written, p.files.kept), (1, 0));
    assert_eq!(
        (tables.level_xp.as_slice(), tables.gold_cap),
        (&SAMPLE_LEVELS[..], 9000)
    );
    let on_disk: guac_ir::progression::Progression =
        guac_ir::from_ron(&fs::read_to_string(dir.join("ir/progression.ron")).unwrap()).unwrap();
    assert_eq!(on_disk, **tables);
    // The parts the TV reads, then the sprites alone after the hand-off.
    let lv = &done.levels;
    assert_eq!(
        (lv.levels, lv.parts_read, lv.parts_kept),
        (1, PLAYED.len(), 0)
    );
    let sp = &done.sprites;
    assert_eq!((sp.levels, sp.parts_read, sp.parts_kept), (1, 1, 0));
    assert!(sp.failed.is_empty(), "{:?}", sp.failed);
    assert_eq!((sp.files.written, sp.files.kept), (1, 0));
    assert!(lv.failed.is_empty(), "{:?}", lv.failed);
    assert_eq!((lv.props, lv.refused_props.len()), (2, 1));
    // The level's entry, and its one creature's palette: the chest runs the
    // Chompy's script, its idle alone in its set.
    assert_eq!(lv.scripts, LEVEL_SCRIPTS);
    assert_eq!(
        (lv.palettes.palettes, lv.palettes.clips, lv.palettes.refused),
        (1, 1, 0)
    );
    assert_eq!(lv.palettes.files.written, 1);
    let entry = fs::read(dir.join(levels::script_path(LEVELS[0]))).unwrap();
    assert_eq!(
        entry,
        guac_formats::level::builder::stage_level(&stage_sample()),
        "the entry as the disc holds it"
    );
    let creatures: guac_ir::palette::LevelPalettes = guac_ir::from_ron(
        &fs::read_to_string(dir.join("levels/level_213_tutotial/palettes.v6.ron")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        creatures.palettes[0].owner,
        "C:/tfb/Content/Models/Objects/Treasure_Chest.mdl"
    );
    assert_eq!((lv.textures, lv.shared), (LEVEL_TEXTURES, LEVEL_SHARED));
    assert_eq!(
        (lv.files.written, lv.files.kept),
        (PLAYED.len() + LEVEL_TEXTURES - LEVEL_SHARED, LEVEL_SHARED)
    );
    let scene: guac_ir::level::Scene = guac_ir::from_ron(
        &fs::read_to_string(dir.join("levels/level_213_tutotial/scene.ron")).unwrap(),
    )
    .unwrap();
    assert_eq!(scene.scenes[0].segments.len(), 5);

    // Nine models; the one asking for bit 6 and the missing one reported.
    let md = &done.models;
    assert_eq!(
        (md.models, md.textures, md.binds),
        (MODELS, TEXTURES, 8 * MODELS)
    );
    let failed: Vec<&str> = md.failed.iter().map(|f| f.load_file.as_str()).collect();
    assert_eq!(failed, [MISSING, REFUSED]);
    assert!(
        md.failed[0].reason.contains("no archive"),
        "{:?}",
        md.failed[0]
    );
    assert!(
        md.failed[1].reason.contains("layer4UsesPositions"),
        "{:?}",
        md.failed[1]
    );
    assert!(
        md.failed
            .iter()
            .all(|f| f.reason.starts_with("GUAC-E-MODEL-UNREADABLE"))
    );
    // Eight heroes; the one with no actor reported, its model kept.
    assert_eq!(md.heroes, HEROES);
    let unsettled: Vec<&str> = md.unsettled.iter().map(|f| f.load_file.as_str()).collect();
    assert_eq!(unsettled, [HEROLESS]);
    assert!(
        md.unsettled[0]
            .reason
            .starts_with("GUAC-E-HERO-UNSETTLED: MinionLoad_106_IceSorcLegendary's hero"),
        "{:?}",
        md.unsettled[0]
    );
    assert!(dir.join(format!("models/{HEROLESS}.ron")).is_file());
    assert!(!dir.join(format!("heroes/{HEROLESS}.ron")).exists());
    assert!(md.heroes_took <= md.took);
    // A palette for each model, the hero-less one's too, its files apart
    // from the models', each one's hurt a network (AS.196).
    let pc = &md.palettes;
    assert_eq!(
        (pc.palettes, pc.clips, pc.networks, pc.refused),
        (MODELS, MODELS * SAMPLE_CLIPS, MODELS, 0)
    );
    assert_eq!((pc.files.written, pc.files.kept), (MODELS, 0));
    assert!(pc.took <= md.took);
    assert!(dir.join(format!("palettes/{HEROLESS}.ron")).is_file());
    // The script stage: the four parts read, the entries as the disc holds
    // them, the spawn models' one texture already in the store.
    let sc = &done.scripts;
    assert_eq!((sc.parts_read, sc.parts_kept), (4, 0));
    assert!(sc.failed.is_empty(), "{:?}", sc.failed);
    assert_eq!((sc.entries, sc.scripts), (BASE_ENTRIES + WALKERS, SCRIPTS));
    assert_eq!((sc.walkers, sc.walkers_left_out.len()), (WALKERS, 1));
    // The one the dump has no archive for keeps his card, listed with why.
    assert_eq!(sc.walkers_left_out[0].0, "MinionLoad_016_SpyroDark");
    assert!(
        sc.walkers_left_out[0]
            .1
            .contains("minionload_016_spyrodark.bld")
    );
    // The fighter's models past his body; since AU.1 each walker's spawn
    // file too, which holds none (the model builder's character, nothing
    // past his body).
    assert_eq!((sc.props, sc.refused_props.len()), (SPAWN_PROPS, 0));
    assert_eq!(
        (
            sc.script_files.written,
            sc.spawn_files.written,
            sc.spawn_files.kept
        ),
        (ENTRIES, 2 + WALKERS + 1 + WALKERS + 1 + WALKERS, 1)
    );
    // And its spawn nodes (AS.661): the builder's character's scripts hang
    // their clones on one static template's list, read on no joint.
    let nodes: guac_ir::spawn::SpawnNodes =
        guac_ir::from_ron(&fs::read_to_string(dir.join("spawn_nodes/009_eruptor.ron")).unwrap())
            .unwrap();
    assert_eq!(nodes.archive, "character/009_eruptor.bld");
    assert_eq!(
        (
            nodes.models.len(),
            sc.spawn_node_lists,
            sc.refused_spawn_nodes.len()
        ),
        (1, 1, 0)
    );
    assert!(nodes.models[0].nodes.iter().all(|n| n.joint.is_none()));
    // Every character archive's rigs (AU.37): the model builder's character
    // holds none past his body.
    let rigs: guac_ir::spawn::SpawnRigs =
        guac_ir::from_ron(&fs::read_to_string(dir.join("spawn_rigs/009_eruptor.ron")).unwrap())
            .unwrap();
    assert_eq!(rigs.archive, "character/009_eruptor.bld");
    assert_eq!((rigs.rigs.len(), sc.rigs, sc.refused_rigs.len()), (0, 0, 0));
    assert_eq!(
        fs::read(dir.join("scripts/global.igz")).unwrap(),
        disc(&sample()).global
    );
    let spawns: guac_ir::spawn::SpawnModels =
        guac_ir::from_ron(&fs::read_to_string(dir.join("spawns/009_eruptor.ron")).unwrap())
            .unwrap();
    assert_eq!(spawns.props.len(), SPAWN_PROPS);
    assert_eq!(spawns.archive, "character/009_eruptor.bld");
    let hero: guac_ir::Hero = guac_ir::from_ron(
        &fs::read_to_string(dir.join("heroes/MinionLoad_100_Eagle.ron")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        (hero.load_file.as_str(), hero.actor.as_str()),
        ("MinionLoad_100_Eagle", "009_Eruptor")
    );
    let walk = hero.locomotion.walk.as_ref().unwrap();
    assert_eq!((walk.slot, walk.clip.name.as_str()), (1, "Eruptor_Walk.ma"));
    let eagle: guac_ir::Model = guac_ir::from_ron(
        &fs::read_to_string(dir.join("models/MinionLoad_100_Eagle.ron")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        (eagle.load_file.as_str(), eagle.vertices()),
        ("MinionLoad_100_Eagle", 8)
    );
    for slot in eagle.materials.iter().flat_map(|m| &m.textures) {
        assert!(dir.join(&slot.texture).is_file(), "{}", slot.texture);
    }
    let rig: guac_ir::Rig =
        guac_ir::from_ron(&fs::read_to_string(dir.join("ir/rig.ron")).unwrap()).unwrap();
    assert_eq!(rig.lights.len(), 3);

    // What landed: the roster reads back, the intros by disc and by the
    // roster's name, the manifest marked.
    let roster: Roster =
        guac_ir::from_ron(&fs::read_to_string(dir.join("ir/roster.ron")).unwrap()).unwrap();
    assert_eq!(roster, *done.roster.roster);
    assert_eq!(roster.figures.len(), FIGURES);
    for f in &roster.figures {
        let png = fs::read(dir.join(f.portrait.as_deref().unwrap())).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "{}", f.id());
    }
    assert_eq!(
        done.roster.files,
        Files {
            written: FIGURES + 1,
            kept: 0,
            bytes: done.roster.files.bytes
        }
    );
    let intros = done.intros.unwrap();
    let c = &intros.index.table.characters;
    assert_eq!(c[&9].intro.as_ref().unwrap().source, IntroSource::Disc);
    assert_eq!(
        c[&100].intro.as_ref().unwrap().source,
        IntroSource::NameFallback
    );
    assert_eq!(intros.summary.transcoded, 2);
    assert!(manifest_on_disk(&dir).complete);
    assert_eq!(
        open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
        DirState::Current
    );
}

/// AT.31: each stage's result goes out the moment it ends, after its last
/// progress event and before the next stage's first, once a stage, the same
/// as the run hands back at its end; the sounds' ready right after theirs
/// (AR.21).
#[test]
fn each_stage_ends_with_its_result_before_the_next_starts() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    // Every event in order: a stage's end by its name, the rest as read.
    let seen: Mutex<Vec<Result<Seen, &'static str>>> = Mutex::new(Vec::new());
    let sounds_ended = Mutex::new(None);
    let interface_ended = Mutex::new(None);
    let done = stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|e| {
        if let Event::Ended(end) = &e {
            match &**end {
                StageEnd::Sounds(x) => *sounds_ended.lock().unwrap() = Some(x.clone()),
                StageEnd::Interface(x) => *interface_ended.lock().unwrap() = Some(x.clone()),
                _ => {}
            }
        }
        let one = match ended(&e) {
            Some(name) => Err(name),
            None => Ok(Seen::of(&e).unwrap()),
        };
        seen.lock().unwrap().push(one);
    })
    .unwrap();
    let seen = seen.into_inner().unwrap();
    let ends: Vec<&str> = seen
        .iter()
        .filter_map(|e| e.as_ref().err().copied())
        .collect();
    assert_eq!(
        ends,
        [
            "roster",
            "progression",
            "models",
            "level",
            "scripts",
            "particles",
            "sprites",
            "sounds",
            "interface"
        ]
    );
    let at = |e: &Seen| seen.iter().position(|x| x.as_ref() == Ok(e)).unwrap();
    let end = |name: &str| seen.iter().position(|x| *x == Err(name)).unwrap();
    let menus = done.interface.archives;
    // Each end between its stage's last event and the next one's first.
    for (name, last, next) in [
        (
            "roster",
            Seen::Portraits(FIGURES, FIGURES),
            Seen::RosterReady(FIGURES),
        ),
        (
            "progression",
            Seen::RosterReady(FIGURES),
            Seen::ProgressionReady(SAMPLE_LEVELS.into()),
        ),
        (
            "models",
            Seen::Models(LOADS, LOADS),
            Seen::ModelsReady(vec![MISSING.into(), REFUSED.into()]),
        ),
        (
            "level",
            Seen::Level(PLAYED.len(), PLAYED.len()),
            Seen::Scripts(0, 2),
        ),
        (
            "scripts",
            Seen::Scripts(2, 2),
            Seen::Particles(0, PARTICLE_ARCHIVES),
        ),
        (
            "particles",
            Seen::Particles(PARTICLE_ARCHIVES, PARTICLE_ARCHIVES),
            Seen::LevelReady,
        ),
        (
            "sprites",
            Seen::Sprites(1, 1),
            Seen::Sounds(0, SOUND_ARCHIVES),
        ),
        (
            "sounds",
            Seen::Sounds(SOUND_ARCHIVES, SOUND_ARCHIVES),
            Seen::SoundsReady,
        ),
        ("interface", Seen::Interface(menus, menus), Seen::Indexing),
    ] {
        assert!(
            at(&last) < end(name) && end(name) < at(&next),
            "{name}: {seen:?}"
        );
    }
    assert!(at(&Seen::SoundsReady) < at(&Seen::Interface(0, menus)));
    // What each end carried is what the run handed back.
    let so = sounds_ended.into_inner().unwrap().unwrap();
    assert!(so.read && so.failed.is_none());
    assert_eq!(
        (so.archives, so.sounds, so.data, so.files),
        (
            done.sounds.archives,
            done.sounds.sounds,
            done.sounds.data,
            done.sounds.files
        )
    );
    let i = interface_ended.into_inner().unwrap().unwrap();
    assert_eq!(
        (i.archives, i.templates, i.files),
        (
            done.interface.archives,
            done.interface.templates,
            done.interface.files
        )
    );
}

/// AT.31 and AR.21: a sounds part that doesn't read ends with the archive
/// and why, before the interface's first event, and sends no ready; the
/// rest of the run goes on, the intros included.
#[test]
fn a_sounds_part_that_doesnt_read_ends_with_why_and_no_ready() {
    let s = setup();
    // `global.arc` is the sounds' alone: nothing else reads it.
    fs::write(s.dump.join("PS3_GAME/USRDIR/permanent/global.arc"), b"nope").unwrap();
    let known = known_for(&s.dump);
    let mut opened = open(&s.dump, &s.root, &known, &|_| {}).unwrap();
    let seen: Mutex<Vec<Result<Seen, &'static str>>> = Mutex::new(Vec::new());
    let failed = Mutex::new(None);
    let done = stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|e| {
        if let Event::Ended(end) = &e
            && let StageEnd::Sounds(x) = &**end
        {
            *failed.lock().unwrap() = Some(x.failed.clone());
        }
        let one = match ended(&e) {
            Some(name) => Err(name),
            None => Ok(Seen::of(&e).unwrap()),
        };
        seen.lock().unwrap().push(one);
    })
    .unwrap();
    let seen = seen.into_inner().unwrap();
    let (archive, why) = failed.into_inner().unwrap().unwrap().expect("failed");
    assert_eq!(archive, roster::GLOBAL);
    assert!(why.contains(".arc"), "{why}");
    assert_eq!(done.sounds.failed, Some((archive, why)));
    assert!(!seen.contains(&Ok(Seen::SoundsReady)), "{seen:?}");
    let end = seen.iter().position(|e| *e == Err("sounds")).unwrap();
    let interface = seen
        .iter()
        .position(|e| matches!(e, Ok(Seen::Interface(0, _))))
        .unwrap();
    assert!(end < interface, "{seen:?}");
    assert!(done.intros.is_ok());
    let m = manifest_on_disk(opened.dir.path());
    assert!(!m.parts.contains_key("sounds"));
}

#[test]
fn without_ffmpeg_the_roster_and_portraits_land_and_the_intros_are_unavailable() {
    let s = setup();
    let missing = s.ffmpeg.with_file_name("missing-ffmpeg");
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    let seen = Mutex::new(Vec::new());
    let done = stages::run(&mut opened.dir, Some(&missing), IrFormat::Ron, &|e| {
        seen.lock().unwrap().extend(Seen::of(&e));
    })
    .unwrap();

    let e = done.intros.unwrap_err();
    assert_eq!(e.code(), "GUAC-E-NO-FFMPEG", "{e}");
    assert_eq!(done.roster.roster.figures.len(), FIGURES);
    let seen = seen.into_inner().unwrap();
    // The models, the turntable's cue, the level, the scripts, the
    // emitters, chapter 1's hand-off and the parts after it: nothing of the
    // intros.
    let at = seen
        .iter()
        .position(|e| *e == Seen::Level(0, PLAYED.len()))
        .unwrap();
    assert_eq!(seen[at - 2], Seen::Models(LOADS, LOADS));
    assert_eq!(
        seen[at - 1],
        Seen::ModelsReady(vec![MISSING.into(), REFUSED.into()])
    );
    assert_eq!(
        seen[at + LEVEL_EVENTS - 1],
        Seen::Level(PLAYED.len(), PLAYED.len())
    );
    assert_eq!(
        seen[at + LEVEL_EVENTS + SCRIPT_EVENTS - 1],
        Seen::Scripts(2, 2)
    );
    assert!(seen.contains(&Seen::LevelReady), "{seen:?}");
    let menus = done.interface.archives;
    assert_eq!(seen.last(), Some(&Seen::Interface(menus, menus)));
    assert!(!seen.contains(&Seen::Indexing));
    let m = manifest_on_disk(&dir);
    assert_eq!(recorded(&m, "ir/roster.ron"), 1);
    assert_eq!(recorded(&m, "portraits/"), FIGURES);
    assert_eq!(recorded(&m, "models/"), MODELS);
    assert_eq!(recorded(&m, "heroes/"), HEROES);
    // No ffmpeg costs the intros alone: the level is written and its
    // entry complete.
    assert_eq!(recorded(&m, "levels/"), PARTS.len());
    assert!(levels::complete(&m));
    for part in PARTS {
        let files = &m.levels[LEVELS[0]].parts[part];
        assert!(
            files.contains(&levels::part_path(IrFormat::Ron, LEVELS[0], part)),
            "{part}"
        );
        for f in files {
            assert!(dir.join(f).is_file(), "{f}");
        }
    }
    // So are AH.22's palettes, script entries and spawn models.
    assert!(m.parts.contains_key("palettes") && scripts::complete(&m));
    for part in [
        "palettes",
        "scripts",
        scripts::SPAWNS,
        scripts::SPAWN_RIGS,
        scripts::SPAWN_NODES,
        "nodes",
        guac_extract::particles::PART,
        guac_extract::sounds::PART,
    ] {
        for f in &m.parts[part] {
            assert!(dir.join(f).is_file(), "{f}");
        }
    }
    // AR.5's sounds land without ffmpeg: one file for global.bld, each
    // character archive the dump has and the level, none of them holding
    // a sound.
    assert_eq!(m.parts[guac_extract::sounds::PART].len(), SOUND_ARCHIVES);
    assert_eq!(recorded(&m, "ir/characters"), 0);
    assert!(!m.complete, "only the whole extraction marks it");

    // With ffmpeg, the next start resumes: the roster's files are kept and
    // only the intros run.
    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(again.state, DirState::Resume);
    let done = stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!(
        (done.roster.files.written, done.roster.files.kept),
        (0, FIGURES + 1)
    );
    assert_eq!(
        (done.models.files.written, done.models.files.kept),
        (0, MODELS + NODES + HEROES + TEXTURES + MODEL_PART_IR)
    );
    // The progression and the level, whole, are kept without reading them.
    assert!(!done.progression.read);
    assert_eq!(
        (done.progression.files.written, done.progression.files.kept),
        (0, 1)
    );
    assert_eq!(
        (done.levels.parts_read, done.levels.parts_kept),
        (0, PLAYED.len())
    );
    assert_eq!((done.sprites.parts_read, done.sprites.parts_kept), (0, 1));
    assert_eq!(done.levels.files.written, 0);
    // The palettes are written again as they were (kept); the script
    // parts, whole, are kept without reading them.
    assert_eq!(
        (
            done.models.palettes.files.written,
            done.models.palettes.files.kept
        ),
        (0, MODELS)
    );
    let sc = &done.scripts;
    assert_eq!((sc.parts_read, sc.parts_kept, sc.entries), (0, 4, 0));
    // The entries, the spawn models' two base files and texture, each
    // walker's spawn models (AU.1), the fighter's and each walker's rigs
    // (AU.37) and their spawn nodes (AS.661).
    assert_eq!(
        (sc.files.written, sc.files.kept),
        (0, ENTRIES + 3 + WALKERS + 1 + WALKERS + 1 + WALKERS)
    );
    let pa = &done.particles;
    assert!(pa.kept && !pa.read);
    assert_eq!((pa.files.written, pa.files.kept), (0, PARTICLE_ARCHIVES));
    let so = &done.sounds;
    assert!(so.kept && !so.read);
    assert_eq!((so.files.written, so.files.kept), (0, SOUND_ARCHIVES));
    assert_eq!(done.intros.unwrap().summary.transcoded, 2);
    assert!(manifest_on_disk(&dir).complete);
}

#[test]
fn a_resume_rewrites_only_the_files_that_arent_as_recorded() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    let missing = s.ffmpeg.with_file_name("missing-ffmpeg");
    stages::run(&mut opened.dir, Some(&missing), IrFormat::Ron, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    drop(opened);

    // One portrait gone, one changed, one cut off mid-write: three redone.
    fs::remove_file(dir.join("portraits/000000-0000.png")).unwrap();
    fs::write(dir.join("portraits/000064-0000.png"), b"not a png").unwrap();
    fs::rename(
        dir.join("portraits/00001c-0000.png"),
        dir.join("portraits/00001c-0000.png.partial"),
    )
    .unwrap();
    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(again.state, DirState::Resume);
    let stage = stages::roster_stage(&mut again.dir, IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!((stage.files.written, stage.files.kept), (3, FIGURES - 2));
    for id in ["000000-0000", "000064-0000", "00001c-0000"] {
        let rel = format!("portraits/{id}.png");
        assert!(again.dir.output_done(&rel).unwrap(), "{rel}");
    }
    assert!(!dir.join("portraits/00001c-0000.png.partial").exists());

    // A model, a hero and a texture gone, the rig changed: exactly those
    // redone.
    fs::remove_file(dir.join("models/MinionLoad_007_GemGolem.ron")).unwrap();
    fs::remove_file(dir.join("heroes/MinionLoad_016_Spyro.ron")).unwrap();
    let texture = again
        .dir
        .manifest()
        .outputs
        .iter()
        .find(|o| o.path.starts_with("textures/"))
        .unwrap()
        .path
        .clone();
    fs::remove_file(dir.join(&texture)).unwrap();
    fs::write(dir.join("ir/rig.ron"), b"()").unwrap();
    let roster = stage.roster.clone();
    let models = stages::model_stage(&mut again.dir, &roster, IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!(
        (models.files.written, models.files.kept),
        (4, MODELS + NODES + HEROES + TEXTURES + MODEL_PART_IR - 4)
    );
    assert!(again.dir.output_done(&texture).unwrap());
    assert!(
        again
            .dir
            .output_done("heroes/MinionLoad_016_Spyro.ron")
            .unwrap()
    );

    // A level part's file and a texture only the scene binds gone: those
    // two parts are read again, and only the two files written.
    let gloss = {
        let scene: guac_ir::level::Scene = IrFormat::Ron
            .decode(&again.dir, &IrFormat::Ron.level_path(LEVELS[0], "scene"))
            .unwrap();
        let guac_ir::level::LevelMaterial::Multi2(m) = &scene.scenes[0].materials[1] else {
            panic!("the gloss material");
        };
        m.texture(guac_ir::model::TextureRole::Layer3ColorMap)
            .unwrap()
            .texture
            .clone()
    };
    fs::remove_file(dir.join(&gloss)).unwrap();
    fs::remove_file(dir.join(IrFormat::Ron.level_path(LEVELS[0], "placements"))).unwrap();
    let lv = stages::level_stage(&mut again.dir, IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!((lv.parts_read, lv.parts_kept), (2, PARTS.len() - 2));
    assert_eq!(lv.files.written, 2);
    assert!(again.dir.output_done(&gloss).unwrap());
    assert!(lv.failed.is_empty());
    // A part is in for the format asked for: in postcard every part is
    // read again and only its IR written, beside the RON, the textures
    // kept.
    let lv = stages::level_stage(&mut again.dir, IrFormat::Postcard, &|_| {}).unwrap();
    // The script entry is the same file in either format: kept.
    assert_eq!(
        (lv.parts_read, lv.parts_kept, lv.files.written),
        (PARTS.len() - 1, 1, PARTS.len() - 1)
    );
    assert_eq!(lv.files.kept, LEVEL_TEXTURES + 1);
    for part in PARTS {
        for ir in [IrFormat::Postcard, IrFormat::Ron] {
            assert!(
                dir.join(levels::part_path(ir, LEVELS[0], part)).is_file(),
                "{part}"
            );
        }
    }

    // An IR in the other format is a file of its own, written beside.
    let stage = stages::roster_stage(&mut again.dir, IrFormat::Postcard, &|_| {}).unwrap();
    assert_eq!((stage.files.written, stage.files.kept), (1, FIGURES));
    let bytes = fs::read(dir.join("ir/roster.postcard")).unwrap();
    assert_eq!(
        guac_ir::from_postcard::<Roster>(&bytes).unwrap(),
        *stage.roster
    );
}

#[test]
fn a_v1_extract_is_rebuilt_and_extracted_again() {
    let s = setup();
    // A finished AB-era extract: layout 1, IR 1, intros and no roster.
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    opened
        .dir
        .write_output("video/intro/eruptor.mp4", b"old")
        .unwrap();
    opened
        .dir
        .write_output("ir/characters.ron", b"(ir_version: 1, body: ())")
        .unwrap();
    opened.dir.mark_complete().unwrap();
    let dir = opened.dir.path().to_path_buf();
    drop(opened);
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    json["layout"] = 1.into();
    json["ir_version"] = 1.into();
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();

    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(again.state, DirState::Rebuilt(Stale::Layout { found: 1 }));
    assert!(!dir.join("video/intro/eruptor.mp4").exists());
    let m = again.dir.manifest();
    assert_eq!((m.layout, m.ir_version), (LAYOUT_VERSION, IR_VERSION));
    assert_eq!((LAYOUT_VERSION, IR_VERSION), (4, 6));
    let done = stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!(done.roster.files.written, FIGURES + 1);
    assert!(done.intros.is_ok());
    let m = manifest_on_disk(&dir);
    assert!(m.complete);
    assert_eq!(recorded(&m, "portraits/"), FIGURES);
    // The IR alone stale, with the layout current, rebuilds too.
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    json["ir_version"] = 1.into();
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    let again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(
        again.state,
        DirState::Rebuilt(Stale::IrVersion { found: 1 })
    );
    drop(again);
    // An AE.3-era extract (layout 2, IR 2: a roster, no models) too.
    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    drop(again);
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    json["layout"] = 2.into();
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    let again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(again.state, DirState::Rebuilt(Stale::Layout { found: 2 }));
    drop(again);
    // An AE.6-era extract (layout 3, IR 2: models, no heroes) too, and it
    // comes back with them.
    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    drop(again);
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    json["layout"] = 3.into();
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(again.state, DirState::Rebuilt(Stale::Layout { found: 3 }));
    assert!(!dir.join("heroes").exists() && !dir.join("levels").exists());
    let done = stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!(done.models.heroes, HEROES);
    assert_eq!(
        done.levels.parts_read + done.sprites.parts_read,
        PARTS.len()
    );
    let m = manifest_on_disk(&dir);
    assert_eq!(recorded(&m, "heroes/"), HEROES);
    assert_eq!(recorded(&m, "levels/"), PARTS.len());
    // Once: the next start finds it current.
    drop(again);
    assert_eq!(
        open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
        DirState::Current
    );
    // An extract either branch's IR v3 wrote (layout 4: AG.15's multiply
    // and material tracks, or AE.11's glow, each without the other) too.
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(json["layout"], 4);
    json["ir_version"] = 3.into();
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    let again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(
        again.state,
        DirState::Rebuilt(Stale::IrVersion { found: 3 })
    );
}

#[test]
fn a_roster_that_doesnt_read_stops_the_run_before_ffmpeg() {
    let s = setup();
    // The toy table's archive holds the collection's level instead.
    let usr = s.dump.join("PS3_GAME/USRDIR");
    fs::copy(
        usr.join("misc/ui_collection_champions.bld"),
        usr.join("character/init_setup.bld"),
    )
    .unwrap();
    let known = known_for(&s.dump);
    let mut opened = open(&s.dump, &s.root, &known, &|_| {}).unwrap();
    let seen = Mutex::new(Vec::new());
    let e = stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|e| {
        seen.lock().unwrap().extend(Seen::of(&e));
    })
    .unwrap_err();
    assert_eq!(e.code(), "GUAC-E-ROSTER-UNREADABLE", "{e}");
    assert!(e.to_string().contains("character/init_setup.bld"), "{e}");
    assert_eq!(seen.into_inner().unwrap(), [Seen::ReadingRoster]);
    let m = manifest_on_disk(opened.dir.path());
    assert!(m.outputs.is_empty() && !m.complete);
}

/// Every file under `dir` with its bytes and modified time.
fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let modified = fs::metadata(&p).unwrap().modified().unwrap();
                out.push((p.clone(), fs::read(&p).unwrap(), modified));
            }
        }
    }
    out.sort();
    out
}

/// AE.4's start-time lookup: a complete extract is found and its roster
/// loads, with nothing read off the dump but its PARAM.SFO and listing and
/// nothing written; anything short of complete is no extract at all.
#[test]
fn a_current_extract_is_found_without_writing_and_its_roster_loads() {
    let s = setup();
    // Nothing extracted yet: no manifest vouches for the dump's files.
    assert!(
        guac_extract::find_current(&s.dump, &s.root, &s.known)
            .unwrap()
            .is_none()
    );

    // The roster stage alone: not complete, so not current.
    let missing = s.ffmpeg.with_file_name("missing-ffmpeg");
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    let done = stages::run(&mut opened.dir, Some(&missing), IrFormat::Ron, &|_| {}).unwrap();
    assert!(done.intros.is_err());
    assert!(
        guac_extract::find_current(&s.dump, &s.root, &s.known)
            .unwrap()
            .is_none()
    );

    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let before = tree(s.root.path());
    let found = guac_extract::find_current(&s.dump, &s.root, &s.known)
        .unwrap()
        .expect("a complete extract");
    assert_eq!(found.path(), dir);
    let roster = guac_extract::roster::load(&found, IrFormat::Ron).unwrap();
    assert_eq!(roster, *done.roster.roster);
    assert_eq!(tree(s.root.path()), before, "the lookup wrote something");

    // A dump file changed since: telling would mean hashing, so no.
    let movie = s.dump.join("PS3_GAME/USRDIR/movies/jetvac.mov");
    fs::write(&movie, b"jetvac bink, edited").unwrap();
    assert!(
        guac_extract::find_current(&s.dump, &s.root, &s.known)
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_roster_naming_another_dump_or_unreadable_is_refused() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    let done = stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let found = guac_extract::find_current(&s.dump, &s.root, &s.known)
        .unwrap()
        .unwrap();

    let mut other = (*done.roster.roster).clone();
    other.identity.app_ver = "01.02".into();
    fs::write(dir.join("ir/roster.ron"), guac_ir::to_ron(&other).unwrap()).unwrap();
    let e = guac_extract::roster::load(&found, IrFormat::Ron).unwrap_err();
    assert!(e.to_string().contains("names another dump"), "{e}");

    fs::write(dir.join("ir/roster.ron"), b"(not a roster)").unwrap();
    assert!(guac_extract::roster::load(&found, IrFormat::Ron).is_err());
}

/// A sounds part recorded before the objectives screen's archive was read
/// (openspec AS.624), on a dump that holds the archive: the extract isn't
/// current, so a family's next Giants pick reads the part again rather
/// than leaving the tally silent until the cache is deleted. The dump's
/// record of the archive is written into the manifest by hand: the
/// synthetic dump has no screen archive of its own.
#[test]
fn a_sounds_part_without_a_screen_the_dump_holds_resumes() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    drop(opened);
    assert_eq!(
        open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
        DirState::Current
    );
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let sources = json["sources"].as_array_mut().unwrap();
    let mut screen = sources[0].clone();
    screen["path"] = guac_extract::screens::ARCHIVES[0].into();
    sources.push(screen);
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    assert_eq!(
        open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
        DirState::Resume
    );
}

/// A part the extract lacks, as an extract made before the part existed
/// does (AG.27's script data will be one): the extract isn't current, and
/// the next run reads that part alone, the roster's, models' and intros'
/// files and the other parts kept.
#[test]
fn a_level_part_the_manifest_lacks_resumes_alone() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    drop(opened);
    assert_eq!(
        open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
        DirState::Current
    );
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let parts = json["levels"][LEVELS[0]]["parts"].as_object_mut().unwrap();
    assert!(parts.remove("lights").is_some());
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    let lights = IrFormat::Ron.level_path(LEVELS[0], "lights");
    let before = fs::metadata(dir.join(&lights)).unwrap().modified().unwrap();

    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(again.state, DirState::Resume);
    assert!(
        guac_extract::find_current(&s.dump, &s.root, &s.known)
            .unwrap()
            .is_none()
    );
    let seen = Mutex::new(Vec::new());
    let done = stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|e| {
        seen.lock().unwrap().extend(Seen::of(&e));
    })
    .unwrap();
    // The parts kept whole each say so at once: none done, then all
    // (AT.26), and chapter 1 goes over once its lights are in again.
    let seen = seen.into_inner().unwrap();
    let Some(&Seen::Interface(0, menus)) = seen.iter().find(|e| matches!(e, Seen::Interface(0, _)))
    else {
        panic!("{seen:?}");
    };
    assert!(done.interface.kept && menus > 0, "{seen:?}");
    let particles = PARTICLE_ARCHIVES;
    for (none, all) in [
        (
            Seen::Particles(0, particles),
            Seen::Particles(particles, particles),
        ),
        (
            Seen::Sounds(0, SOUND_ARCHIVES),
            Seen::Sounds(SOUND_ARCHIVES, SOUND_ARCHIVES),
        ),
        (Seen::Interface(0, menus), Seen::Interface(menus, menus)),
        (Seen::Sprites(0, 1), Seen::Sprites(1, 1)),
    ] {
        let at = seen.iter().position(|e| *e == none).unwrap();
        assert_eq!(seen[at + 1], all, "{seen:?}");
    }
    assert!(done.particles.kept && done.sounds.kept);
    assert!(seen.contains(&Seen::LevelReady));
    assert_eq!(done.roster.files.written, 0);
    assert_eq!(done.models.files.written, 0);
    let lv = &done.levels;
    assert_eq!((lv.parts_read, lv.parts_kept), (1, PLAYED.len() - 1));
    assert_eq!((done.sprites.parts_read, done.sprites.parts_kept), (0, 1));
    // Its file was there as recorded: kept, not written again.
    assert_eq!(
        (lv.files.written, lv.files.kept),
        (0, PLAYED.len() + LEVEL_TEXTURES)
    );
    assert_eq!(
        fs::metadata(dir.join(&lights)).unwrap().modified().unwrap(),
        before
    );
    assert_eq!(done.intros.unwrap().summary.transcoded, 0);
    drop(again);
    assert_eq!(
        open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
        DirState::Current
    );
}

/// An extract this IR version wrote before AG.41's atmosphere part (AE.23's
/// v5 landed beside it): no `atmosphere` in its level's parts, no file, no
/// output recorded. It resumes, not rebuilt, the level stage reading that
/// part alone, nothing else written, then it's current at the same version.
#[test]
fn an_extract_from_before_the_atmosphere_adds_it_alone() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    drop(opened);
    let atmosphere = IrFormat::Ron.level_path(LEVELS[0], levels::ATMOSPHERE);
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let parts = json["levels"][LEVELS[0]]["parts"].as_object_mut().unwrap();
    assert!(parts.remove(levels::ATMOSPHERE).is_some());
    let outputs = json["outputs"].as_array_mut().unwrap();
    let before = outputs.len();
    outputs.retain(|o| o["path"] != atmosphere.as_str());
    assert_eq!(outputs.len(), before - 1);
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    fs::remove_file(dir.join(&atmosphere)).unwrap();

    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(again.state, DirState::Resume);
    let done = stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!(done.roster.files.written, 0);
    assert_eq!(done.models.files.written, 0);
    assert_eq!(done.progression.files.written, 0);
    let lv = &done.levels;
    assert_eq!((lv.parts_read, lv.parts_kept), (1, PLAYED.len() - 1));
    assert_eq!(done.sprites.parts_kept, 1);
    assert_eq!(lv.files.written, 1);
    assert!(lv.failed.is_empty(), "{:?}", lv.failed);
    assert_eq!(done.intros.unwrap().summary.transcoded, 0);
    assert!(dir.join(&atmosphere).is_file());
    drop(again);
    let m = manifest_on_disk(&dir);
    assert_eq!((m.layout, m.ir_version), (LAYOUT_VERSION, IR_VERSION));
    assert!(m.outputs.iter().any(|o| o.path == atmosphere));
    assert_eq!(
        open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
        DirState::Current
    );
}

/// An extract made before the progression tables (its manifest has no
/// `parts`): not current, and the next run reads the tables alone, every
/// other file kept, then the extract is current.
#[test]
fn the_progression_part_an_older_manifest_lacks_resumes_alone() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    drop(opened);
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert!(json.as_object_mut().unwrap().remove("parts").is_some());
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();

    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(again.state, DirState::Resume);
    let seen = Mutex::new(Vec::new());
    let done = stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|e| {
        seen.lock().unwrap().extend(Seen::of(&e));
    })
    .unwrap();
    let p = &done.progression;
    assert!(p.read, "read again off the dump");
    // Its file was there as recorded: kept, not written again.
    assert_eq!((p.files.written, p.files.kept), (0, 1));
    assert!(
        seen.into_inner()
            .unwrap()
            .contains(&Seen::ProgressionReady(SAMPLE_LEVELS.into()))
    );
    assert_eq!(done.roster.files.written, 0);
    assert_eq!(done.models.files.written, 0);
    assert_eq!(
        (done.levels.parts_read, done.levels.parts_kept),
        (0, PLAYED.len())
    );
    assert_eq!((done.sprites.parts_read, done.sprites.parts_kept), (0, 1));
    // Without `parts` the palettes and both script parts are missing too:
    // read again, their files kept.
    assert_eq!(done.models.palettes.files.written, 0);
    let sc = &done.scripts;
    assert_eq!((sc.parts_read, sc.files.written), (4, 0));
    assert_eq!(done.intros.unwrap().summary.transcoded, 0);
    drop(again);
    assert_eq!(
        open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
        DirState::Current
    );
}

/// Tables that don't read are reported and stop nothing: every other stage
/// lands and the manifest is marked, but the extract isn't current, so the
/// next start tries them again.
#[test]
fn progression_tables_that_dont_read_leave_the_rest() {
    let tmp = tempfile::tempdir().unwrap();
    let mut roster = sample();
    roster.progression = None;
    let dump = make_dump_from(tmp.path(), &roster, &stage_sample());
    let known = known_for(&dump);
    let root = ExtractRoot::checked(tmp.path().join("out/extract")).unwrap();
    let ffmpeg = fake_ffmpeg(&tmp.path().join("bin"));
    let mut opened = open(&dump, &root, &known, &|_| {}).unwrap();
    let seen = Mutex::new(Vec::new());
    let done = stages::run(&mut opened.dir, Some(&ffmpeg), IrFormat::Ron, &|e| {
        seen.lock().unwrap().extend(Seen::of(&e));
    })
    .unwrap();
    let why = done.progression.progression.unwrap_err();
    assert!(why.starts_with("GUAC-E-PROGRESSION-UNREADABLE"), "{why}");
    assert!(
        !seen
            .into_inner()
            .unwrap()
            .iter()
            .any(|e| matches!(e, Seen::ProgressionReady(_)))
    );
    assert_eq!(done.models.models, MODELS);
    assert_eq!(
        done.levels.parts_read + done.sprites.parts_read,
        PARTS.len()
    );
    assert_eq!(done.intros.unwrap().summary.transcoded, 2);
    let dir = opened.dir.path().to_path_buf();
    drop(opened);
    let m = manifest_on_disk(&dir);
    assert!(m.complete && !guac_extract::progression::complete(&m));
    assert_eq!(
        open(&dump, &root, &known, &|_| {}).unwrap().state,
        DirState::Resume
    );
}

/// The level's colour map is the character sample's: one file, written by
/// the model stage, kept by the level's, recorded once.
#[test]
fn a_texture_already_in_the_store_isnt_written_twice() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    let roster = stages::roster_stage(&mut opened.dir, IrFormat::Ron, &|_| {}).unwrap();
    stages::model_stage(&mut opened.dir, &roster.roster, IrFormat::Ron, &|_| {}).unwrap();
    let store: Vec<String> = opened
        .dir
        .manifest()
        .outputs
        .iter()
        .filter(|o| o.path.starts_with("textures/"))
        .map(|o| o.path.clone())
        .collect();
    let dir = opened.dir.path().to_path_buf();
    let modified = |p: &str| fs::metadata(dir.join(p)).unwrap().modified().unwrap();
    let stamps: Vec<_> = store.iter().map(|p| modified(p)).collect();
    let lv = stages::level_stage(&mut opened.dir, IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!(lv.shared, LEVEL_SHARED);
    assert_eq!(
        lv.files.written,
        PARTS.len() + LEVEL_TEXTURES - LEVEL_SHARED
    );
    for (p, stamp) in store.iter().zip(&stamps) {
        assert_eq!(modified(p), *stamp, "{p} rewritten");
    }
    let m = opened.dir.manifest();
    let scene = &m.levels[LEVELS[0]].parts["scene"];
    let shared: Vec<&String> = scene.iter().filter(|f| store.contains(f)).collect();
    assert_eq!(shared.len(), 1, "the ground's colour map");
    assert_eq!(m.outputs.iter().filter(|o| &o.path == shared[0]).count(), 1);
}

/// A part that won't read (the scene asking for bit 9) is reported; the
/// others land; the extract isn't current, so the next start tries it.
#[test]
fn a_level_part_that_doesnt_read_leaves_the_others() {
    let tmp = tempfile::tempdir().unwrap();
    let mut level = stage_sample();
    level.scene[0].pixel = Some((0x21C, 0x3FF));
    let dump = make_dump_with(tmp.path(), &level);
    let known = known_for(&dump);
    let root = ExtractRoot::checked(tmp.path().join("out/extract")).unwrap();
    let ffmpeg = fake_ffmpeg(&tmp.path().join("bin"));
    let mut opened = open(&dump, &root, &known, &|_| {}).unwrap();
    let seen = Mutex::new(Vec::new());
    let done = stages::run(&mut opened.dir, Some(&ffmpeg), IrFormat::Ron, &|e| {
        seen.lock().unwrap().extend(Seen::of(&e));
    })
    .unwrap();
    // A level the TV can't load isn't handed over (AT.26); its sprites
    // still read after.
    let seen = seen.into_inner().unwrap();
    assert!(!seen.contains(&Seen::LevelReady), "{seen:?}");
    assert!(seen.contains(&Seen::Sprites(1, 1)), "{seen:?}");
    assert_eq!((done.sprites.levels, done.sprites.parts_read), (1, 1));
    let lv = &done.levels;
    assert_eq!((lv.levels, lv.parts_read), (0, PLAYED.len() - 1));
    let [f] = &lv.failed[..] else {
        panic!("{:?}", lv.failed);
    };
    assert_eq!((f.level.as_str(), f.part.as_str()), (LEVELS[0], "scene"));
    assert!(
        f.reason
            .starts_with("GUAC-E-LEVEL-UNREADABLE: level_213_tutotial's scene didn't read:"),
        "{}",
        f.reason
    );
    assert!(f.reason.contains("receivesReflections"), "{}", f.reason);
    assert!(done.intros.is_ok());
    let m = manifest_on_disk(opened.dir.path());
    assert!(m.complete && !levels::complete(&m));
    assert_eq!(recorded(&m, "levels/"), PARTS.len() - 1);
    drop(opened);
    assert_eq!(
        open(&dump, &root, &known, &|_| {}).unwrap().state,
        DirState::Resume
    );
    // A dump without the level reports every part, and the rest extracts.
    fs::remove_file(levels::archive_path(
        &dump.join("PS3_GAME/USRDIR"),
        LEVELS[0],
    ))
    .unwrap();
    let known = known_for(&dump);
    let mut again = open(&dump, &root, &known, &|_| {}).unwrap();
    let done = stages::run(&mut again.dir, Some(&ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!(done.levels.failed.len(), PLAYED.len());
    assert_eq!(done.sprites.failed.len(), 1);
    assert!(
        done.levels.failed[0].reason.contains("no archive at"),
        "{:?}",
        done.levels.failed[0]
    );
    assert!(done.intros.is_ok());
}

/// `part` taken out of a finished extract as an extract made before AH.22
/// lacks it: its record gone from the manifest, with its files' outputs and
/// the files themselves (textures too, which another part may share and
/// so keep). `level` says whether it's chapter 1's part or extract-wide.
/// AG.27: an extract made before the walkers (its scripts part recorded
/// with the base's entries alone, no walker's entry and no walkers' list)
/// isn't current: the start resumes with no version bump, the scripts part
/// is read again alone (the walkers' entries and the list written, every
/// other file kept), and the next start is current.
#[test]
fn an_extract_made_before_the_walkers_resumes_for_its_scripts_part_alone() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    drop(opened);
    let base: Vec<String> = scripts::archives()
        .iter()
        .map(|a| scripts::script_path(a))
        .collect();
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let files = json["parts"][scripts::SCRIPTS].as_array_mut().unwrap();
    let gone: Vec<String> = files
        .iter()
        .map(|f| f.as_str().unwrap().to_owned())
        .filter(|f| !base.contains(f))
        .collect();
    assert_eq!(gone.len(), WALKERS + 1, "{gone:?}");
    files.retain(|f| base.iter().any(|b| f == b.as_str()));
    let outputs = json["outputs"].as_array_mut().unwrap();
    outputs.retain(|o| !gone.iter().any(|f| o["path"] == f.as_str()));
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    for f in &gone {
        fs::remove_file(dir.join(f)).unwrap();
    }
    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(again.state, DirState::Resume);
    let done = stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let sc = &done.scripts;
    assert_eq!(
        (sc.parts_read, sc.parts_kept),
        (1, 3),
        "the scripts part alone"
    );
    assert_eq!(
        (sc.script_files.written, sc.script_files.kept),
        (WALKERS + 1, BASE_ENTRIES),
        "the walkers' entries and the list; the base's kept"
    );
    assert_eq!(
        done.roster.files.written
            + done.progression.files.written
            + done.models.files.written
            + done.models.palettes.files.written
            + done.levels.files.written
            + sc.files.written,
        WALKERS + 1,
        "only those: every other part kept"
    );
    assert_eq!(sc.walkers, WALKERS);
    drop(again);
    assert_eq!(
        open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
        DirState::Current
    );
}

/// AU.1: an extract made before the walkers' archives gave the spawn
/// models and the particles their files (each part holding the base's
/// alone, `global.bld`'s and the fighter's) isn't current: it opens as a
/// resume and reads those two parts again, writing only the walkers'
/// files, every other part kept, then is current.
#[test]
fn an_extract_made_before_au1_reads_the_walkers_spawns_and_particles_alone() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    drop(opened);
    let base: Vec<String> = scripts::spawn_archives()
        .iter()
        .flat_map(|a| {
            [
                IrFormat::Ron.spawn_path(a),
                guac_extract::particles::path(IrFormat::Ron, a),
            ]
        })
        .collect();
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let mut gone = Vec::new();
    for part in [scripts::SPAWNS, guac_extract::particles::PART] {
        let files = json["parts"][part].as_array_mut().unwrap();
        let ir = |f: &str| f.starts_with("spawns/") || f.starts_with("particles/");
        gone.extend(
            files
                .iter()
                .map(|f| f.as_str().unwrap().to_owned())
                .filter(|f| ir(f) && !base.contains(f)),
        );
        files.retain(|f| !ir(f.as_str().unwrap()) || base.iter().any(|b| f == b.as_str()));
    }
    assert_eq!(gone.len(), 2 * WALKERS, "{gone:?}");
    let outputs = json["outputs"].as_array_mut().unwrap();
    outputs.retain(|o| !gone.iter().any(|f| o["path"] == f.as_str()));
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    for f in &gone {
        fs::remove_file(dir.join(f)).unwrap();
    }
    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(again.state, DirState::Resume);
    let done = stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let sc = &done.scripts;
    assert_eq!(
        (sc.parts_read, sc.parts_kept),
        (1, 3),
        "the spawn models part, the scripts, spawn rigs and spawn nodes parts kept"
    );
    assert!(done.particles.read, "the particles part read again");
    let written = done.roster.files.written
        + done.progression.files.written
        + done.models.files.written
        + done.models.palettes.files.written
        + done.levels.files.written
        + sc.script_files.written
        + done.sounds.files.written;
    assert_eq!(written, 0, "every other part kept");
    for f in &gone {
        assert!(again.dir.output_done(f).unwrap(), "{f}");
    }
    drop(again);
    assert_eq!(
        open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
        DirState::Current
    );
}

fn without_part(dir: &Path, level: bool, part: &str) -> Vec<String> {
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let parts = if level {
        json["levels"][LEVELS[0]]["parts"].as_object_mut().unwrap()
    } else {
        json["parts"].as_object_mut().unwrap()
    };
    let files: Vec<String> = parts
        .remove(part)
        .unwrap_or_else(|| panic!("no {part}"))
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap().to_owned())
        .filter(|f| !f.starts_with("textures/"))
        .collect();
    let outputs = json["outputs"].as_array_mut().unwrap();
    outputs.retain(|o| !files.iter().any(|f| o["path"] == f.as_str()));
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    for f in &files {
        fs::remove_file(dir.join(f)).unwrap();
    }
    files
}

/// AH.39: an extract made before `global.bld`'s own models read holds its
/// spawn models under the part's old name, `spawns`, all of `global.bld`'s
/// refused: it opens as a resume and reads the spawn part alone, recording
/// it under the new name, then is current.
#[test]
fn an_extract_whose_spawn_part_predates_ah39_reads_it_again() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    drop(opened);
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let parts = json["parts"].as_object_mut().unwrap();
    let files = parts.remove(scripts::SPAWNS).expect("the spawn part");
    parts.insert("spawns".to_owned(), files);
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(again.state, DirState::Resume);
    let done = stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let sc = &done.scripts;
    assert_eq!(
        (sc.parts_read, sc.parts_kept),
        (1, 3),
        "the spawn part alone"
    );
    assert_eq!(done.levels.parts_read, 0);
    assert!(again.dir.manifest().parts.contains_key(scripts::SPAWNS));
    drop(again);
    assert_eq!(
        open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
        DirState::Current
    );
}

/// The interface part's and chapter 1's sprites part's IR files back to
/// AT.8's names (`interface/<stem>.ron`, `sprites.ron`), in the manifest and
/// on disk, as an extract made before AT.27 holds them; how many.
fn to_at8_record(dir: &Path) -> usize {
    let old = |f: &str| match f.strip_suffix(".ron").and_then(|f| f.rsplit_once(".v")) {
        Some((stem, n)) if n.chars().all(|c| c.is_ascii_digit()) => format!("{stem}.ron"),
        _ => f.to_owned(),
    };
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let mut renamed = Vec::new();
    let mut rename = |files: &mut serde_json::Value| {
        for f in files.as_array_mut().unwrap() {
            let name = f.as_str().unwrap().to_owned();
            if old(&name) != name {
                *f = serde_json::Value::String(old(&name));
                renamed.push(name);
            }
        }
    };
    rename(&mut json["parts"][interface::PART]);
    rename(&mut json["levels"][levels::FIRST_RUN[0]]["parts"][levels::SPRITES]);
    // An old name a run before left behind is taken over by the rename.
    let olds: Vec<String> = renamed.iter().map(|p| old(p)).collect();
    let outputs = json["outputs"].as_array_mut().unwrap();
    outputs.retain(|o| !olds.iter().any(|f| o["path"] == f.as_str()));
    for o in outputs {
        let p = o["path"].as_str().unwrap().to_owned();
        if renamed.contains(&p) {
            fs::rename(dir.join(&p), dir.join(old(&p))).unwrap();
            o["path"] = serde_json::Value::String(old(&p));
        }
    }
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    renamed.len()
}

/// AT.27: a whole extract whose interface and sprites parts hold AT.8's
/// record isn't current, though every part's key is there: it opens as a
/// resume and its next run reads those two parts again and nothing else,
/// then is current. One made at 2.0's tip before AT.30 (no `models` part
/// either) reads the models as well, and still nothing else.
#[test]
fn an_extract_holding_at8s_interface_record_reads_its_two_parts_again() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    drop(opened);
    for without_models in [false, true] {
        assert_eq!(
            open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
            DirState::Current
        );
        let renamed = to_at8_record(&dir);
        assert!(renamed > 1, "the archives' IR and chapter 1's sprites");
        if without_models {
            let path = dir.join("manifest.json");
            let mut json: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            json["parts"]
                .as_object_mut()
                .unwrap()
                .remove(models::PART)
                .unwrap();
            fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
        }
        let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
        assert_eq!(again.state, DirState::Resume, "AT.8's record isn't current");
        assert!(
            guac_extract::find_current(&s.dump, &s.root, &s.known)
                .unwrap()
                .is_none()
        );
        let done = stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
        assert!(done.interface.read && !done.interface.kept, "read again");
        assert_eq!(
            (done.sprites.parts_read, done.sprites.parts_kept),
            (1, 0),
            "chapter 1's sprites read again"
        );
        assert_eq!(done.models.kept, !without_models);
        assert_eq!(
            done.models.files.written + done.models.palettes.files.written,
            0
        );
        assert!(!done.progression.read);
        assert_eq!(done.levels.parts_read, 0);
        assert_eq!(done.scripts.parts_read, 0);
        assert!(done.particles.kept && done.sounds.kept);
        assert_eq!(done.roster.files.written, 0);
        assert_eq!(done.intros.unwrap().summary.transcoded, 0);
        drop(again);
    }
    assert_eq!(
        open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
        DirState::Current
    );
}

/// Each of AH.22's parts, AH.50's attach nodes, AH.87's emitters and AR.5's
/// sounds, missing
/// alone from a finished extract (one made before the build that adds it),
/// resumes alone: the extract isn't current, the next run writes that part's
/// files and no other (the model stage, which reads every archive on a
/// resume, keeps every file but the missing part's), and then it's
/// current.
#[test]
fn each_of_the_fights_parts_resumes_alone() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    drop(opened);
    for (level, part) in [
        (false, "palettes"),
        (false, "nodes"),
        (true, levels::SCRIPT),
        (true, levels::PALETTES),
        (false, scripts::SCRIPTS),
        (false, scripts::SPAWNS),
        (false, scripts::SPAWN_RIGS),
        // AS.661: a family's extract made before the spawn nodes reads them
        // on its next start, alone, nothing deleted by hand.
        (false, scripts::SPAWN_NODES),
        (false, guac_extract::particles::PART),
        (false, guac_extract::sounds::PART),
    ] {
        let gone = without_part(&dir, level, part);
        assert!(!gone.is_empty(), "{part}");
        let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
        assert_eq!(again.state, DirState::Resume, "{part}");
        let done = stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
        let written = done.roster.files.written
            + done.progression.files.written
            + done.models.files.written
            + done.models.palettes.files.written
            + done.levels.files.written
            + done.scripts.files.written
            + done.particles.files.written
            + done.sounds.files.written;
        assert_eq!(written, gone.len(), "{part}: only its files");
        assert_eq!(
            done.particles.read,
            part == guac_extract::particles::PART,
            "{part}"
        );
        assert_eq!(
            done.sounds.read,
            part == guac_extract::sounds::PART,
            "{part}"
        );
        let (lv, sc) = (&done.levels, &done.scripts);
        let (level_read, script_read) = match (level, part) {
            (true, _) => (1, 0),
            (false, "palettes" | "nodes" | "particles" | "sounds") => (0, 0),
            _ => (0, 1),
        };
        assert_eq!(lv.parts_read, level_read, "{part}");
        assert_eq!(sc.parts_read, script_read, "{part}");
        assert_eq!(sc.parts_kept, 4 - script_read, "{part}");
        assert_eq!(done.intros.unwrap().summary.transcoded, 0);
        for f in &gone {
            assert!(again.dir.output_done(f).unwrap(), "{part}: {f}");
        }
        drop(again);
        assert_eq!(
            open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
            DirState::Current,
            "{part}"
        );
    }
    // A file the build adds to a part (a fighter joining) reads as the part
    // not in: the scripts part recorded without the fighter's entry is read
    // again, its files kept.
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let files = json["parts"][scripts::SCRIPTS].as_array_mut().unwrap();
    files.retain(|f| f != "scripts/009_eruptor.igz");
    assert_eq!(files.len(), ENTRIES - 1);
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    let sc = stages::script_stage(&mut again.dir, IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!((sc.parts_read, sc.parts_kept), (1, 3));
    assert_eq!(
        (sc.script_files.written, sc.script_files.kept),
        (0, ENTRIES)
    );
    assert_eq!(again.dir.manifest().parts[scripts::SCRIPTS].len(), ENTRIES);
    // AG.27: a second walker added. The list the part was made with drops
    // one character (as a build whose roster named one fewer would have
    // written it), so the roster's names a walker the part has no word on:
    // the part is read again alone, the others' files kept and only his
    // entry and the list written.
    let list = scripts::read_walkers(again.dir.path()).unwrap();
    assert_eq!(list.listed.len(), WALKERS);
    let added = list.listed.last().unwrap().clone();
    let added_rel = scripts::script_path(&scripts::character_archive(&added));
    let mut fewer = list.clone();
    fewer.listed.pop();
    // Through the dir, so the list is as recorded: only the added walker
    // makes the part read again.
    again
        .dir
        .write_output(scripts::WALKERS_FILE, &serde_json::to_vec(&fewer).unwrap())
        .unwrap();
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let files = json["parts"][scripts::SCRIPTS].as_array_mut().unwrap();
    files.retain(|f| f != &serde_json::Value::from(added_rel.clone()));
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    fs::remove_file(again.dir.path().join(&added_rel)).unwrap();
    drop(again);
    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    let sc = stages::script_stage(&mut again.dir, IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!((sc.parts_read, sc.parts_kept), (1, 3));
    assert_eq!(sc.walkers, WALKERS);
    assert_eq!(
        (sc.script_files.written, sc.script_files.kept),
        (2, ENTRIES - 2),
        "his entry and the list; every other file kept"
    );
    assert!(again.dir.output_done(&added_rel).unwrap());
    assert_eq!(
        scripts::read_walkers(again.dir.path())
            .unwrap()
            .listed
            .len(),
        WALKERS
    );
    // A part's file gone with its record kept (the review's case): the
    // part isn't in, so it's read again and only that file written.
    let spawn = IrFormat::Ron.spawn_path(scripts::spawn_archives()[0].as_str());
    for f in ["scripts/009_eruptor.igz", spawn.as_str()] {
        fs::remove_file(again.dir.path().join(f)).unwrap();
    }
    let sc = stages::script_stage(&mut again.dir, IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!((sc.parts_read, sc.parts_kept), (2, 2));
    assert_eq!(
        (sc.script_files.written, sc.script_files.kept),
        (1, ENTRIES - 1)
    );
    assert_eq!(sc.spawn_files.written, 1);
}

/// A portrait as the roster stage wrote it before AE.31: the stored rows,
/// bottom row first, as the PNG's rows, so upside down.
fn upside_down_png(t: &guac_formats::texture::Texture) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, t.width, t.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&t.rgba8(0).unwrap()).unwrap();
    writer.finish().unwrap();
    out
}

/// An extract finished before AE.31 (its portraits upside down, no
/// `portraits` part) isn't current; the next run rewrites the portraits the
/// right way up, writes nothing else, records the part and is current.
#[test]
fn upside_down_portraits_resume_alone() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let m = opened.dir.manifest();
    let (_, portraits) =
        guac_extract::roster::read_with_portraits(&s.dump, m.identity.clone()).unwrap();
    assert_eq!(portraits.len(), FIGURES);
    let mut recorded: Vec<&str> = m.parts[roster::PORTRAITS]
        .iter()
        .map(String::as_str)
        .collect();
    recorded.sort_unstable();
    let mut paths: Vec<&str> = portraits.iter().map(|p| p.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(recorded, paths);
    // Back to what AE.3's stage left: each portrait's stored rows as written.
    let mut flipped = 0;
    for p in &portraits {
        let old = upside_down_png(&p.texture);
        flipped += usize::from(old != roster::png(p).unwrap());
        opened.dir.write_output(&p.path, &old).unwrap();
    }
    assert!(
        flipped > 0,
        "the sample's portraits all read the same both ways up"
    );
    let dir = opened.dir.path().to_path_buf();
    drop(opened);
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    json["parts"]
        .as_object_mut()
        .unwrap()
        .remove(roster::PORTRAITS)
        .unwrap();
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();

    let mut again = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(again.state, DirState::Resume);
    let done = stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!(done.roster.files.written, flipped);
    let others = done.progression.files.written
        + done.models.files.written
        + done.models.palettes.files.written
        + done.levels.files.written
        + done.scripts.files.written;
    assert_eq!(others, 0);
    assert_eq!(done.intros.unwrap().summary.transcoded, 0);
    for p in &portraits {
        let on_disk = fs::read(dir.join(&p.path)).unwrap();
        assert_eq!(on_disk, roster::png(p).unwrap(), "{}", p.path);
    }
    drop(again);
    assert_eq!(
        open(&s.dump, &s.root, &s.known, &|_| {}).unwrap().state,
        DirState::Current
    );
}

/// A level whose scripts don't read (AG.3's sample names one with no op
/// list): its script part is refused by name and not written; the parts
/// that read land.
#[test]
fn a_level_whose_scripts_dont_read_keeps_its_entry_out() {
    let tmp = tempfile::tempdir().unwrap();
    let dump = make_dump(tmp.path());
    let usr = dump.join("PS3_GAME/USRDIR");
    let bare = guac_formats::level::builder::sample().bytes;
    fs::write(
        levels::archive_path(&usr, LEVELS[0]),
        IgaBuilder::new().stored("level.bld", &bare).build(),
    )
    .unwrap();
    let known = known_for(&dump);
    let root = ExtractRoot::checked(tmp.path().join("out/extract")).unwrap();
    let mut opened = open(&dump, &root, &known, &|_| {}).unwrap();
    let roster = stages::roster_stage(&mut opened.dir, IrFormat::Ron, &|_| {}).unwrap();
    stages::model_stage(&mut opened.dir, &roster.roster, IrFormat::Ron, &|_| {}).unwrap();
    let lv = stages::level_stage(&mut opened.dir, IrFormat::Ron, &|_| {}).unwrap();
    let script = lv
        .failed
        .iter()
        .find(|f| f.part == levels::SCRIPT)
        .expect("the script part refused");
    assert!(
        script
            .reason
            .starts_with("GUAC-E-LEVEL-UNREADABLE: level_213_tutotial's script didn't read:")
            && script.reason.contains("_opList"),
        "{}",
        script.reason
    );
    assert_eq!(lv.scripts, 0);
    assert!(
        !opened
            .dir
            .path()
            .join(levels::script_path(LEVELS[0]))
            .exists()
    );
    let m = opened.dir.manifest();
    assert!(!m.levels[LEVELS[0]].parts.contains_key(levels::SCRIPT));
    // The collision and the placements read off the same file.
    for part in [levels::COLLISION, levels::PLACEMENTS] {
        assert!(m.levels[LEVELS[0]].parts.contains_key(part), "{part}");
    }
}

/// The fighter's archive unreadable: both script parts need it, so both are
/// reported against it and neither recorded; the palettes, the level's
/// script and creatures and the intros land, the manifest is marked, but
/// the extract isn't current, so the next start tries the two again.
#[test]
fn script_parts_that_dont_read_leave_the_rest() {
    let s = setup();
    let usr = s.dump.join("PS3_GAME/USRDIR");
    let fighter = usr.join(scripts::character_archive("009_Eruptor"));
    fs::write(&fighter, b"not an archive").unwrap();
    let known = known_for(&s.dump);
    let mut opened = open(&s.dump, &s.root, &known, &|_| {}).unwrap();
    let done = stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let sc = &done.scripts;
    assert_eq!((sc.parts_read, sc.parts_kept), (0, 0));
    let parts: Vec<(&str, &str)> = sc
        .failed
        .iter()
        .map(|f| (f.part.as_str(), f.archive.as_str()))
        .collect();
    assert_eq!(
        parts,
        [
            ("scripts", "character/009_eruptor.bld"),
            (scripts::SPAWNS, "character/009_eruptor.bld"),
            (scripts::SPAWN_RIGS, "character/009_eruptor.bld"),
            (scripts::SPAWN_NODES, "character/009_eruptor.bld")
        ]
    );
    for f in &sc.failed {
        assert!(
            f.reason.starts_with(&format!(
                "GUAC-E-SCRIPTS-UNREADABLE: the {} from character/009_eruptor.bld didn't read:",
                f.part
            )),
            "{}",
            f.reason
        );
    }
    // Nothing of either part written, not even the entries that read.
    assert_eq!(sc.files, Files::default());
    assert_eq!(done.models.palettes.palettes, MODELS);
    assert!(done.levels.failed.is_empty());
    assert_eq!(
        done.levels.parts_read + done.sprites.parts_read,
        PARTS.len()
    );
    assert_eq!(done.intros.unwrap().summary.transcoded, 2);
    let dir = opened.dir.path().to_path_buf();
    drop(opened);
    let m = manifest_on_disk(&dir);
    assert!(m.complete && !scripts::complete(&m));
    assert_eq!(recorded(&m, "scripts/") + recorded(&m, "spawns/"), 0);
    assert!(m.parts.contains_key("palettes") && levels::complete(&m));
    let mut again = open(&s.dump, &s.root, &known, &|_| {}).unwrap();
    assert_eq!(again.state, DirState::Resume);
    // The next start tries them again, and nothing else is written.
    let done = stages::run(&mut again.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    assert_eq!(done.scripts.failed.len(), 4);
    assert_eq!(done.levels.parts_read, 0);
    assert_eq!(done.models.palettes.files.written, 0);
}

/// The script part read back by AH.13's readers: every entry the extract
/// holds, the level's included, parses and its graph reads, holding the
/// scripts the synthetic files carry.
#[test]
fn the_script_part_reads_back_through_ah13s_readers() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let dir = opened.dir.path();
    let m = opened.dir.manifest();
    let mut files = m.parts[scripts::SCRIPTS].clone();
    files.retain(|f| f.ends_with(".igz"));
    files.extend(m.levels[LEVELS[0]].parts[levels::SCRIPT].clone());
    let mut names = Vec::new();
    for f in &files {
        let bytes = fs::read(dir.join(f)).unwrap();
        let igz = guac_formats::igz::Igz::parse(&bytes).unwrap();
        let graph = guac_formats::script::Graph::read(&igz).unwrap();
        for s in &graph.scripts {
            names.push(s.name.unwrap().rsplit('/').next().unwrap().to_owned());
        }
    }
    assert_eq!(
        names,
        [
            "Spyro_PortalManager.ai",
            "Init_Setup.ai",
            "Init_Setup_Minions.ai",
            "Init_Setup_SaveGame_Portal.ai",
            "026_Def_Synthetic.ai",
            "026_Synthetic.ai",
            "InitializeLevel.ai",
            "S2_Enemy_Chompy.ai",
            "Level_Definition_900.ai",
        ]
    );
}

/// Every character load file's archive on the dump (what the model stage
/// reads), by path.
fn character_archives(dump: &Path) -> Vec<PathBuf> {
    let dir = dump.join("PS3_GAME/USRDIR/character");
    let mut out: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("minionload_") && n.ends_with(".bld"))
        })
        .collect();
    out.sort();
    out
}

/// AT.30: a start that holds the model stage's part (its record, the
/// palettes and the nodes) keeps it without opening an archive, every
/// character archive unreadable here, and reports the record's models and
/// failures: the missing and the refused model to the turntable, the
/// heroless one unsettled.
#[test]
fn a_start_holding_the_models_part_keeps_it_without_opening_an_archive() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    let first = stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    assert!(!first.models.kept);
    let dir = opened.dir.path().to_path_buf();
    let part = opened.dir.manifest().parts[models::PART].clone();
    assert!(part.contains(&IrFormat::Ron.model_record_path().to_owned()));
    assert!(part.contains(&IrFormat::Ron.rig_path().to_owned()));
    drop(opened);
    // Not current: a level part gone (the level stage reads the level's
    // archive alone), so the next start runs the stages.
    without_part(&dir, true, levels::LIGHTS);
    let mut reopened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    // Every character load file's archive unreadable from here: a model
    // stage that opened one would stop the run.
    let archives = character_archives(&s.dump);
    assert_eq!(archives.len(), LOADS - 1, "all but the missing one");
    for a in &archives {
        fs::set_permissions(a, fs::Permissions::from_mode(0o000)).unwrap();
    }
    let seen = Mutex::new(Vec::new());
    let again = stages::run(&mut reopened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|e| {
        seen.lock().unwrap().extend(Seen::of(&e))
    });
    for a in &archives {
        fs::set_permissions(a, fs::Permissions::from_mode(0o644)).unwrap();
    }
    let again = again.expect("no archive opened");
    let m = &again.models;
    assert!(m.kept, "kept off the record");
    assert_eq!(
        (m.models, m.heroes, m.textures, m.binds),
        (
            first.models.models,
            first.models.heroes,
            first.models.textures,
            first.models.binds
        )
    );
    let names = |f: &[guac_extract::stages::ModelFailure]| -> Vec<String> {
        f.iter().map(|f| f.load_file.clone()).collect()
    };
    assert_eq!(names(&m.failed), [MISSING, REFUSED]);
    assert_eq!(
        m.failed.iter().map(|f| &f.reason).collect::<Vec<_>>(),
        first
            .models
            .failed
            .iter()
            .map(|f| &f.reason)
            .collect::<Vec<_>>(),
        "each reason as the read gave it"
    );
    assert_eq!(names(&m.unsettled), [HEROLESS]);
    assert_eq!(m.palettes.palettes, first.models.palettes.palettes);
    assert_eq!(m.files.written, 0);
    assert_eq!(
        m.files.kept,
        first.models.files.written + first.models.files.kept
    );
    let seen = seen.into_inner().unwrap();
    assert!(seen.contains(&Seen::ModelsReady(vec![MISSING.into(), REFUSED.into()])));
    let models: Vec<&Seen> = seen
        .iter()
        .filter(|e| matches!(e, Seen::Models(..)))
        .collect();
    assert_eq!(
        models,
        [&Seen::Models(0, LOADS), &Seen::Models(LOADS, LOADS)],
        "none done, then all at once"
    );
}

/// AT.30: a roster naming other load files than the record's reads the
/// models again, as does a record the part lacks. A read over files already
/// in records every one as the first read did, so a hero it found in place
/// and a crash then left short is read and written again, not kept.
#[test]
fn a_record_for_other_load_files_reads_the_models_again() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let first_part = opened.dir.manifest().parts[models::PART].clone();
    let rel = IrFormat::Ron.model_record_path();
    let mut record: models::StageRecord = IrFormat::Ron.decode(&opened.dir, rel).unwrap();
    record.loads.pop();
    let bytes = IrFormat::Ron.encode(&record, &opened.dir, rel).unwrap();
    opened.dir.write_output(rel, &bytes).unwrap();
    let roster = guac_extract::roster::load(&opened.dir, IrFormat::Ron).unwrap();
    let m = stages::model_stage(&mut opened.dir, &roster, IrFormat::Ron, &|_| {}).unwrap();
    assert!(!m.kept, "another roster's record");
    assert_eq!(m.models, MODELS);
    let m = stages::model_stage(&mut opened.dir, &roster, IrFormat::Ron, &|_| {}).unwrap();
    assert!(m.kept, "its own record written again");
    assert_eq!(
        opened.dir.manifest().parts[models::PART],
        first_part,
        "every file the read held recorded, as a fresh read records it"
    );
    let dir = opened.dir.path().to_path_buf();
    let hero = IrFormat::Ron.hero_path("MinionLoad_112_TitanLife");
    fs::write(dir.join(&hero), b"short").unwrap();
    let m = stages::model_stage(&mut opened.dir, &roster, IrFormat::Ron, &|_| {}).unwrap();
    assert!(!m.kept, "a hero the part holds isn't as recorded");
    assert!(opened.dir.output_done(&hero).unwrap(), "written again");
    // The palettes' part gone (its files kept): read again and recorded.
    drop(opened);
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    json["parts"]
        .as_object_mut()
        .unwrap()
        .remove(models::PALETTES)
        .unwrap();
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    let m = stages::model_stage(&mut opened.dir, &roster, IrFormat::Ron, &|_| {}).unwrap();
    assert!(!m.kept, "the palettes' part missing");
    assert!(opened.dir.part_holds(models::PALETTES, &[]).unwrap());
}

/// openspec AS.196: a whole read writes each model's random networks beside
/// its palette, which keeps them as networks; an extract made before the
/// part (no record, no files) keeps its models and reads the networks
/// alone, the same files a whole read writes, under one manifest save, and
/// the next start keeps them unread. A character whose archive went
/// missing is reported and left out, the others written.
#[test]
fn an_extract_made_before_the_networks_reads_them_alone_and_keeps_its_models() {
    use guac_ir::palette::{Networks, Palette, SlotEntry};
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    let first = stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let n = &first.models.networks;
    assert!(!n.kept && !n.read_alone, "written with the models");
    assert_eq!((n.characters, n.slots), (MODELS, MODELS));
    assert_eq!((n.files.written, n.files.kept), (MODELS, 0));
    let dir = opened.dir.path().to_path_buf();
    let load = "MinionLoad_007_GemGolem";
    let read = |rel: &str| fs::read_to_string(dir.join(rel)).unwrap();
    let palette: Palette = guac_ir::from_ron(&read(&IrFormat::Ron.palette_path(load))).unwrap();
    assert!(
        matches!(palette.get(41).map(|e| &e.entry), Some(SlotEntry::Network)),
        "his palette keeps the hurt a network, as a build before AS.180 reads it"
    );
    let networks: Networks = guac_ir::from_ron(&read(&IrFormat::Ron.network_path(load))).unwrap();
    assert_eq!(networks.owner, load);
    assert_eq!(networks.slots.len(), 1);
    assert_eq!(networks.slots[0].slot, 41);
    let names: Vec<&str> = networks.slots[0]
        .choices
        .iter()
        .map(|c| c.clip.name.as_str())
        .collect();
    assert_eq!(names, ["Hurt00.ma", "Hurt01.ma"]);
    let laid = palette.with_networks(&networks);
    assert_eq!(laid.duration(41), Some(8.0 / 30.0), "the first clip's");
    let whole: Vec<(String, String)> = opened.dir.manifest().parts[models::NETWORKS]
        .iter()
        .map(|rel| (rel.clone(), read(rel)))
        .collect();
    assert_eq!(whole.len(), MODELS);
    drop(opened);

    // Made before the part: no record, no outputs, no files.
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    json["parts"]
        .as_object_mut()
        .unwrap()
        .remove(models::NETWORKS)
        .unwrap();
    let prefix = format!("{}/", models::NETWORK_DIR);
    json["outputs"]
        .as_array_mut()
        .unwrap()
        .retain(|o| !o["path"].as_str().unwrap().starts_with(&prefix));
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    fs::remove_dir_all(dir.join(models::NETWORK_DIR)).unwrap();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    assert_eq!(opened.state, DirState::Resume, "a part this build reads");
    let roster = guac_extract::roster::load(&opened.dir, IrFormat::Ron).unwrap();
    let m = stages::model_stage(&mut opened.dir, &roster, IrFormat::Ron, &|_| {}).unwrap();
    assert!(m.kept, "the models kept");
    assert_eq!(m.files.written + m.palettes.files.written, 0);
    let n = &m.networks;
    assert!(n.read_alone && !n.kept);
    assert_eq!((n.characters, n.slots), (MODELS, MODELS));
    assert_eq!((n.files.written, n.files.kept), (MODELS, 0));
    assert!(n.failed.is_empty(), "{:?}", n.failed);
    let again: Vec<(String, String)> = opened.dir.manifest().parts[models::NETWORKS]
        .iter()
        .map(|rel| (rel.clone(), read(rel)))
        .collect();
    assert_eq!(again, whole, "the files a whole read writes");
    // The next start keeps them unread.
    let m = stages::model_stage(&mut opened.dir, &roster, IrFormat::Ron, &|_| {}).unwrap();
    assert!(m.kept && m.networks.kept && !m.networks.read_alone);
    assert_eq!(
        (m.networks.files.written, m.networks.files.kept),
        (0, MODELS)
    );
    drop(opened);

    // Read alone with a character's archive gone: he's reported and left
    // out, the others written, the part in.
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    json["parts"]
        .as_object_mut()
        .unwrap()
        .remove(models::NETWORKS)
        .unwrap();
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    // Gone after the dump was scanned, as a disc unplugged mid-start.
    let usr = s.dump.join("PS3_GAME/USRDIR");
    fs::remove_file(models::archive_path(&usr, load)).unwrap();
    let m = stages::model_stage(&mut opened.dir, &roster, IrFormat::Ron, &|_| {}).unwrap();
    assert!(m.kept && m.networks.read_alone);
    assert_eq!(m.networks.characters, MODELS - 1);
    let failed: Vec<&str> = m
        .networks
        .failed
        .iter()
        .map(|f| f.load_file.as_str())
        .collect();
    assert_eq!(failed, [load]);
    assert_eq!(
        (m.networks.files.written, m.networks.files.kept),
        (0, MODELS - 1),
        "the others as they were"
    );
    assert!(opened.dir.part_holds(models::NETWORKS, &[]).unwrap());
    assert_eq!(
        opened.dir.manifest().parts[models::NETWORKS].len(),
        MODELS - 1
    );
}

/// AT.30: a model's files go in under one manifest save; a stage stopped
/// partway (its last models' files on disk but unrecorded, the part and
/// its record not yet in) is read again by the next start and comes out
/// the same extract, every file as an uninterrupted run left it.
#[test]
fn a_model_batch_stopped_partway_resumes_to_the_same_extract() {
    let s = setup();
    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    stages::run(&mut opened.dir, Some(&s.ffmpeg), IrFormat::Ron, &|_| {}).unwrap();
    let dir = opened.dir.path().to_path_buf();
    let whole: Vec<(String, u64, String)> = opened
        .dir
        .manifest()
        .outputs
        .iter()
        .map(|o| (o.path.clone(), o.size, o.sha256.to_string()))
        .collect();
    drop(opened);
    // Stopped partway: the part, the palettes' and nodes' parts and the
    // record never recorded, the last model's files written but their batch's
    // save never made.
    let path = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    for part in [
        models::PART,
        models::PALETTES,
        models::NETWORKS,
        models::NODES,
    ] {
        json["parts"].as_object_mut().unwrap().remove(part).unwrap();
    }
    let last = "MinionLoad_112_TitanLife";
    let unsaved = |p: &str| p.contains(last) || p == IrFormat::Ron.model_record_path();
    let before = json["outputs"].as_array().unwrap().len();
    json["outputs"]
        .as_array_mut()
        .unwrap()
        .retain(|o| !unsaved(o["path"].as_str().unwrap()));
    let dropped = before - json["outputs"].as_array().unwrap().len();
    assert_eq!(
        dropped,
        1 + 1 + 1 + 1 + 1 + 1,
        "its model, hero, palette, networks, nodes and the record"
    );
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();

    let mut opened = open(&s.dump, &s.root, &s.known, &|_| {}).unwrap();
    let roster = guac_extract::roster::load(&opened.dir, IrFormat::Ron).unwrap();
    let m = stages::model_stage(&mut opened.dir, &roster, IrFormat::Ron, &|_| {}).unwrap();
    assert!(!m.kept);
    assert_eq!(
        m.files.written + m.palettes.files.written + m.networks.files.written,
        dropped
    );
    let again: Vec<(String, u64, String)> = opened
        .dir
        .manifest()
        .outputs
        .iter()
        .map(|o| (o.path.clone(), o.size, o.sha256.to_string()))
        .collect();
    assert_eq!(again, whole, "the same extract, file for file");
    for part in [
        models::PART,
        models::PALETTES,
        models::NETWORKS,
        models::NODES,
    ] {
        assert!(opened.dir.part_holds(part, &[]).unwrap(), "{part}");
    }
}
