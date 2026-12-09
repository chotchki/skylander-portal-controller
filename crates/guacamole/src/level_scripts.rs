//! The script part at level load (openspec AH.22, design decision 7): the
//! entries the extract holds as the disc does (`bootstrap.bld`'s,
//! `global.bld`'s, `init_setup.bld`'s, each fighter's and the level's own),
//! parsed by `guac-formats` and linked into one `guac-script` program on
//! the level's reading task, behind the portal like the rest of the load,
//! with what the host reads off the files (AH.16, [`crate::scripts::Files`]):
//! the TV installs the run from them ([`crate::scripts::install`]). A level
//! reports what it linked and how long it took; one that won't load leaves
//! the level drawn without it, the reason reported.

use std::path::Path;
use std::time::{Duration, Instant};

use guac_extract::intros::IrFormat;
use guac_extract::{levels, roster, scripts};
use guac_formats::igz::Igz;
use guac_formats::script::Graph;
use guac_ir::progression::Progression;
use guac_script::{Program, Role, Unit};

use crate::figure::Layout;
use crate::scripts::Files;

/// The figure's layout off the progression tables in the extract at `dir`
/// (AH.2's part, AH.23): why not when the part isn't there or its rows
/// don't lay a figure out (the e2e fixture's tables have none).
pub fn figure_layout(dir: &Path, ir: IrFormat) -> Result<Layout, String> {
    let rel = ir.progression_path();
    let bytes = std::fs::read(dir.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
    let p: Progression = match ir {
        IrFormat::Ron => std::str::from_utf8(&bytes)
            .map_err(|e| e.to_string())
            .and_then(|t| guac_ir::from_ron(t).map_err(|e| e.to_string())),
        IrFormat::Postcard => guac_ir::from_postcard(&bytes).map_err(|e| e.to_string()),
    }
    .map_err(|e| format!("{rel}: {e}"))?;
    Layout::of(&p)
}

/// A level's palette as the scripts' world takes it for the placements
/// naming its model: each slot's clip length at 100 % (0 where a slot holds
/// no clip, openspec AH.27), its animation info, the looping bit among it
/// (AS.442), and its clip's name (AS.461), as the headless runs set them
/// ([`crate::scripts::ScriptWorld::set_palette_with`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptPalette {
    /// The model's path, as its placements name it.
    pub owner: String,
    pub lengths: Vec<f32>,
    pub infos: Vec<crate::scripts::ClipInfo>,
    pub names: Vec<String>,
}

impl ScriptPalette {
    /// `palette` with `loops` its looping slots.
    pub fn of(palette: &guac_ir::palette::Palette, loops: &[u16]) -> Self {
        Self {
            owner: palette.owner.clone(),
            lengths: lengths(palette),
            infos: crate::scripts::clip_infos(palette, loops),
            names: clip_names(palette),
        }
    }
}

/// Each animation palette the extract's level palettes part holds (AH.22:
/// every slot of every model a placement of the level names), by its
/// model's path ([`ScriptPalette`]: what the TV sets for the level's
/// placements, as the headless runs set them). Why not when the part isn't
/// there or is another dump's or level's.
pub fn level_palettes(dir: &Path, level: &str, ir: IrFormat) -> Result<Vec<ScriptPalette>, String> {
    let rel = levels::part_path(ir, level, levels::PALETTES);
    let bytes = std::fs::read(dir.join(&rel)).map_err(|e| format!("{rel}: {e}"))?;
    let p: guac_ir::palette::LevelPalettes = match ir {
        IrFormat::Ron => std::str::from_utf8(&bytes)
            .map_err(|e| e.to_string())
            .and_then(|t| guac_ir::from_ron(t).map_err(|e| e.to_string())),
        IrFormat::Postcard => guac_ir::from_postcard(&bytes).map_err(|e| e.to_string()),
    }
    .map_err(|e| format!("{rel}: {e}"))?;
    if p.level != level {
        return Err(format!("{rel} holds {}'s palettes", p.level));
    }
    Ok(p.palettes
        .iter()
        .map(|palette| ScriptPalette::of(palette, p.loops_of(&palette.owner)))
        .collect())
}

/// [`level_palettes`] of `level` with those of the files it streams in
/// (openspec AS.157: the ship's engines turn on their own clips); a stream
/// whose part doesn't read is left out, its clones holding their idles.
pub fn palettes_with_streams(
    dir: &Path,
    level: &str,
    streams: &[String],
    ir: IrFormat,
) -> Result<Vec<ScriptPalette>, String> {
    let mut palettes = level_palettes(dir, level, ir)?;
    for s in streams {
        match level_palettes(dir, s, ir) {
            Ok(more) => palettes.extend(more),
            Err(why) => {
                tracing::warn!(stream = %s, reason = %why, "a stream's palettes didn't read: its clones hold their idles");
            }
        }
    }
    Ok(palettes)
}

/// The card game's templates' palettes off the extract at `dir` (openspec
/// AS.483, [`guac_extract::screens::CARD_PALETTES_PART`]), each with its
/// lengths, kinds, loops and names as [`level_palettes`] reads a level's.
/// Why not when the part's file isn't there or doesn't read.
pub fn card_palettes(dir: &Path, ir: IrFormat) -> Result<Vec<ScriptPalette>, String> {
    let rel = ir.card_palettes_path();
    let bytes = std::fs::read(dir.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
    let p: guac_ir::palette::LevelPalettes = match ir {
        IrFormat::Ron => std::str::from_utf8(&bytes)
            .map_err(|e| e.to_string())
            .and_then(|t| guac_ir::from_ron(t).map_err(|e| e.to_string())),
        IrFormat::Postcard => guac_ir::from_postcard(&bytes).map_err(|e| e.to_string()),
    }
    .map_err(|e| format!("{rel}: {e}"))?;
    Ok(script_palettes(&p))
}

/// `p`'s palettes as the scripts' world takes them, each with its loops.
pub fn script_palettes(p: &guac_ir::palette::LevelPalettes) -> Vec<ScriptPalette> {
    p.palettes
        .iter()
        .map(|palette| ScriptPalette::of(palette, p.loops_of(&palette.owner)))
        .collect()
}

/// Each placement of `units` whose model one of `palettes` names given it
/// ([`crate::scripts::ScriptWorld::set_script_palette`]): the card game's
/// streams' and stones' templates on the TV's load and in the headless runs
/// alike (openspec AS.483). How many were set.
pub fn set_unit_palettes(
    world: &mut crate::scripts::ScriptWorld,
    files: &crate::scripts::Files,
    units: &[u16],
    palettes: &[ScriptPalette],
) -> usize {
    let mut set = 0;
    for p in files.placed.iter().filter(|p| units.contains(&p.obj.unit)) {
        if let Some(model) = &p.model
            && let Some(palette) = palettes.iter().find(|x| &x.owner == model)
        {
            world.set_script_palette(p.obj, palette);
            set += 1;
        }
    }
    set
}

/// What `load_file`'s skinned spawns play off the extract (openspec AU.37):
/// his beast's or his knives' palette, read when he's placed as the rest of
/// his spawns are ([`crate::scripts::ScriptWorld::set_rigs`]). Why not when
/// the part isn't there or is another character's.
pub fn spawn_rigs(
    dir: &Path,
    load_file: &str,
    ir: IrFormat,
) -> Result<guac_ir::spawn::SpawnRigs, String> {
    let archive = guac_extract::scripts::character_archive(load_file);
    let rel = ir.spawn_rig_path(&archive);
    let bytes = std::fs::read(dir.join(&rel)).map_err(|e| format!("{rel}: {e}"))?;
    let r: guac_ir::spawn::SpawnRigs = match ir {
        IrFormat::Ron => std::str::from_utf8(&bytes)
            .map_err(|e| e.to_string())
            .and_then(|t| guac_ir::from_ron(t).map_err(|e| e.to_string())),
        IrFormat::Postcard => guac_ir::from_postcard(&bytes).map_err(|e| e.to_string()),
    }
    .map_err(|e| format!("{rel}: {e}"))?;
    if r.archive != archive {
        return Err(format!("{rel} holds {}'s rigs", r.archive));
    }
    Ok(r)
}

/// What hangs on `load_file`'s static spawns off the extract (openspec
/// AS.661): each static model's attach list in his archive, read when he's
/// placed as his rigs are. Why not when the part isn't there or is another
/// character's.
pub fn spawn_nodes(
    dir: &Path,
    load_file: &str,
    ir: IrFormat,
) -> Result<guac_ir::spawn::SpawnNodes, String> {
    let archive = guac_extract::scripts::character_archive(load_file);
    let rel = ir.spawn_node_path(&archive);
    let bytes = std::fs::read(dir.join(&rel)).map_err(|e| format!("{rel}: {e}"))?;
    let n: guac_ir::spawn::SpawnNodes = match ir {
        IrFormat::Ron => std::str::from_utf8(&bytes)
            .map_err(|e| e.to_string())
            .and_then(|t| guac_ir::from_ron(t).map_err(|e| e.to_string())),
        IrFormat::Postcard => guac_ir::from_postcard(&bytes).map_err(|e| e.to_string()),
    }
    .map_err(|e| format!("{rel}: {e}"))?;
    if n.archive != archive {
        return Err(format!("{rel} holds {}'s nodes", n.archive));
    }
    Ok(n)
}

/// Each slot's clip's name as its palette names it, a random network's
/// first clip's (the one [`guac_ir::palette::Palette::clip_at`] plays),
/// empty where a slot holds none (openspec AS.461).
pub fn clip_names(palette: &guac_ir::palette::Palette) -> Vec<String> {
    use guac_ir::palette::SlotEntry;
    let mut out = vec![String::new(); usize::from(palette.slots)];
    for e in &palette.entries {
        let name = match &e.entry {
            SlotEntry::Clip { clip, .. } => Some(&clip.name),
            SlotEntry::Blocks { clip, .. } => Some(&clip.name),
            SlotEntry::Random { choices } => choices.first().map(|c| &c.clip.name),
            SlotEntry::Network => None,
        };
        if let (Some(n), Some(o)) = (name, out.get_mut(usize::from(e.slot))) {
            n.clone_into(o);
        }
    }
    out
}

/// Each slot's clip length at 100 %, 0 where a slot holds no clip; a clip
/// past one Havok block its whole length (openspec AS.78: the animator
/// cameras' shots last it).
pub fn lengths(palette: &guac_ir::palette::Palette) -> Vec<f32> {
    let mut out = vec![0.0; usize::from(palette.slots)];
    for e in &palette.entries {
        if let Some(d) = palette.duration(e.slot)
            && let Some(l) = out.get_mut(usize::from(e.slot))
        {
            *l = d;
        }
    }
    out
}

/// A level's script part linked, with what the load cost: the level's
/// reading task makes one beside the parts it draws.
#[derive(Debug)]
pub struct Linked {
    pub program: Program,
    /// What the host reads off `global.bld`'s, `init_setup.bld`'s, each
    /// fighter's and the level's files, and the units whose placements run
    /// from the level's start, in the order they run.
    pub placements: Files,
    pub order: Vec<u16>,
    /// Each fighter's load file and its unit: his file's placements join the
    /// run when he's the hero (openspec AH.24).
    pub fighters: Vec<(String, u16)>,
    /// The units the level's streams link as, after the level's (openspec
    /// AS.157: a hub stage's ship parts, [`load_with_streams`]): their
    /// placements join the run once its save is in.
    pub streams: Vec<u16>,
    /// Each stream's part id, in the same order
    /// ([`crate::ship_parts::part_id`]); none for a stream that has none.
    pub stream_ids: Vec<i32>,
    /// The card game's streams, linked after those on a level that places a
    /// pirate (openspec AS.364, [`card_streams_for`]): their placements join
    /// the run as a script asks for each.
    pub card_streams: crate::card_game::CardStreams,
    /// Each walker's (AG.27: every other modelled character the part holds
    /// an entry of) load file, unit and scripts: his file's placements join
    /// the run the same way, to walk on his own scripts, never to attack.
    pub walkers: Vec<crate::scripts::WalkerScripts>,
    /// The load files the part was made without, with why: each keeps his
    /// card.
    pub left_out: Vec<(String, String)>,
    /// Where a figure's values sit in its tag's words, from the extract's
    /// progression tables ([`figure_layout`], AH.23), or why not: [`load`]
    /// leaves it unread, the level's load reads it beside.
    pub layout: Result<Layout, String>,
    /// The level's placements' palettes by model ([`level_palettes`]), or
    /// why not: [`load`] leaves them unread, the level's load reads them
    /// beside.
    pub palettes: Result<Vec<ScriptPalette>, String>,
    /// The card game's templates' palettes ([`card_palettes`], openspec
    /// AS.483), kept apart from the level's: they're set on the card game's
    /// streams' placements alone ([`set_unit_palettes`]). Empty where the
    /// level links no card stream or the part doesn't read.
    pub card_palettes: Vec<ScriptPalette>,
    /// The sounds part for the linked units ([`crate::sounds::load`],
    /// openspec AR.9): [`load`] leaves it unread, the level's load reads it
    /// beside.
    pub sounds: Option<crate::sounds::SoundPart>,
    /// What the interface's model needs of each unit's file, read here where
    /// the files are parsed (openspec AT.9), and `global.bld`'s exports.
    pub interface_keys: Vec<guac_interface::load::Keys>,
    pub interface_imports: Option<guac_interface::load::Imports>,
    /// The model the run starts from ([`crate::interface_host::load`]):
    /// [`load`] leaves it unread, the level's load reads it beside.
    pub interface: Option<crate::interface_host::InterfacePart>,
    /// The disc's levels by archive name, off the extract's manifest
    /// (openspec AS.15): a script's request naming one changes level. Empty
    /// when the manifest doesn't read.
    pub levels: Vec<String>,
    /// Every entry, the level's own included, and their bytes in all.
    pub files: usize,
    pub bytes: u64,
    /// Reading the files, parsing them and their graphs, and linking.
    pub read: Duration,
    pub parsed: Duration,
    pub linked: Duration,
}

impl Linked {
    pub fn took(&self) -> Duration {
        self.read + self.parsed + self.linked
    }
}

/// Each entry the level's scripts load with, by its file in the extract, in
/// link order, with what it is to the export ids: the base's, then the
/// level's (no walkers; [`files_with`] has them).
pub fn files(level: &str) -> Vec<(String, Role)> {
    files_with(&[], level)
}

/// [`files`] with the walkers' entries (`walkers`: load files, as
/// [`scripts::WalkerList::listed`]) between the fighters' and the level's.
pub fn files_with(walkers: &[String], level: &str) -> Vec<(String, Role)> {
    files_with_screens(walkers, &[], level)
}

/// [`files_with`] and then the screens' entries the extract holds
/// (`screens`: their files, [`guac_extract::screens::path`], openspec
/// AS.53) before the level's, which stays last: linked, their placements
/// never run, the level's end calling their macros.
pub fn files_with_screens(
    walkers: &[String],
    screens: &[String],
    level: &str,
) -> Vec<(String, Role)> {
    let role = |archive: &str| match archive {
        guac_extract::roster::BOOTSTRAP => Role::Bootstrap,
        guac_extract::roster::GLOBAL => Role::Global,
        _ => Role::Other,
    };
    scripts::archives_with(walkers)
        .iter()
        .map(|a| (scripts::script_path(a), role(a)))
        .chain(screens.iter().map(|s| (s.clone(), Role::Other)))
        .chain(std::iter::once((levels::script_path(level), Role::Other)))
        .collect()
}

/// The screens' entries the extract at `dir` holds (openspec AS.53): each
/// of the screens part's files there, none for an extract the part hasn't
/// reached yet (an older one resuming, a dump without the archive).
pub fn screens_in(dir: &Path) -> Vec<String> {
    guac_extract::screens::ARCHIVES
        .iter()
        .map(|a| guac_extract::screens::path(a))
        .filter(|p| dir.join(p).is_file())
        .collect()
}

/// The disc's levels by archive name, off the manifest of the extract at
/// `dir` (`guac_extract::levels::on_disc_at`), the ones a player is taken
/// into alone (`Kind::is_level`: a stream a script names, the voice pack
/// `challengevo` among them, or the title or the credits isn't a level
/// change; AS.15's review): none, logged, when it doesn't read.
pub fn disc_levels(dir: &Path) -> Vec<String> {
    match levels::on_disc_at(dir) {
        Ok(l) => l
            .into_iter()
            .filter(|l| l.kind.is_level())
            .map(|l| l.name)
            .collect(),
        Err(why) => {
            tracing::warn!(reason = %why, "the disc's level list didn't read: no script's request changes level");
            Vec::new()
        }
    }
}

/// `level`'s script part from the extract at `dir`, parsed and linked. Why
/// it can't be is the error, naming the file.
pub fn load(dir: &Path, level: &str) -> Result<Linked, String> {
    load_with_streams(dir, level, &[])
}

/// [`load`] with the files `level` streams in (`streams`, by archive: a hub
/// stage's ship parts, openspec AS.157) linked after its own, each its
/// script part's entry; their placements run from no start
/// ([`Linked::streams`]). A stream whose script part doesn't read is left
/// out, as one whose parts didn't extract is: a stream costs its own part,
/// never the level's run.
pub fn load_with_streams(dir: &Path, level: &str, streams: &[String]) -> Result<Linked, String> {
    let readable: Vec<String> = streams
        .iter()
        .filter(|s| match stream_reads(dir, s) {
            Ok(()) => true,
            Err(why) => {
                tracing::warn!(stream = %s, reason = %why, "a stream's script part doesn't read: it's left out");
                false
            }
        })
        .cloned()
        .collect();
    link(dir, level, &readable)
}

/// Whether `stream`'s script part reads as a graph, or why not.
fn stream_reads(dir: &Path, stream: &str) -> Result<(), String> {
    let rel = levels::script_path(stream);
    let bytes = std::fs::read(dir.join(&rel)).map_err(|e| format!("{rel}: {e}"))?;
    let igz = Igz::parse(&bytes).map_err(|e| format!("{rel}: {e}"))?;
    Graph::read(&igz).map_err(|e| format!("{rel}: {e}"))?;
    Ok(())
}

/// The card game's streams to link with the level whose script part is
/// `level_rel` in the extract at `dir` (openspec AS.364): every one the
/// extract holds when the level places a card pirate running, in
/// [`crate::card_game::STREAMS`]' order; none on any other level, or for
/// an extract the card scripts' part hasn't reached (an older one resuming,
/// a dump without the archives), whose pirate's loads read as loaded with
/// nothing joining, as before. After them every hat the level's boxes give
/// that the hats part holds (openspec AS.2104, [`crate::hats::boxes_hats`]),
/// on any level.
fn card_streams_for(dir: &Path, level_rel: &str) -> Result<Vec<&'static str>, String> {
    let held: Vec<&'static str> = crate::card_game::STREAMS
        .iter()
        .chain(crate::card_game::stones())
        .copied()
        .filter(|a| dir.join(scripts::script_path(a)).is_file())
        .collect();
    let hats_held = crate::hats::archives()
        .iter()
        .any(|a| dir.join(scripts::script_path(a)).is_file());
    if held.is_empty() && !hats_held {
        return Ok(held);
    }
    let bytes = std::fs::read(dir.join(level_rel)).map_err(|e| format!("{level_rel}: {e}"))?;
    let igz = Igz::parse(&bytes).map_err(|e| format!("{level_rel}: {e}"))?;
    let pirate =
        crate::card_game::file_places_a_pirate(&igz).map_err(|e| format!("{level_rel}: {e}"))?;
    let mut out = match pirate {
        true => held,
        false => Vec::new(),
    };
    // The hats the level's boxes give (openspec AS.2104) and then every
    // other (AS.2105: a hat a figure wears joins at his join), each the
    // hats part holds, after the card game's: the same join takes their
    // asks.
    out.extend(
        crate::hats::file_hats(&igz)
            .map_err(|e| format!("{level_rel}: {e}"))?
            .into_iter()
            .filter(|a| dir.join(scripts::script_path(a)).is_file()),
    );
    Ok(out)
}

/// [`load_with_streams`]'s link, every one of `streams` read.
fn link(dir: &Path, level: &str, streams: &[String]) -> Result<Linked, String> {
    // The walkers the part was made with (AG.27); none for an extract made
    // before them.
    let list = scripts::read_walkers(dir)?;
    let mut files = files_with_screens(&list.listed, &screens_in(dir), level);
    let level_unit = (files.len() - 1) as u16;
    files.extend(
        streams
            .iter()
            .map(|s| (levels::script_path(s), Role::Other)),
    );
    let stream_end = files.len() as u16;
    // The card game's streams after them, on a level that places a pirate
    // (openspec AS.364).
    let card_archives = card_streams_for(dir, &files[level_unit as usize].0)?;
    files.extend(
        card_archives
            .iter()
            .map(|a| (scripts::script_path(a), Role::Other)),
    );
    let started = Instant::now();
    let mut entries = Vec::with_capacity(files.len());
    for (rel, role) in &files {
        let bytes = std::fs::read(dir.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
        entries.push((rel.as_str(), *role, bytes));
    }
    let read = started.elapsed();
    let started = Instant::now();
    let parsed = entries
        .iter()
        .map(|(rel, _, bytes)| Igz::parse(bytes).map_err(|e| format!("{rel}: {e}")))
        .collect::<Result<Vec<_>, _>>()?;
    let graphs = parsed
        .iter()
        .zip(&entries)
        .map(|(igz, (rel, ..))| Graph::read(igz).map_err(|e| format!("{rel}: {e}")))
        .collect::<Result<Vec<_>, _>>()?;
    let parse_took = started.elapsed();
    let started = Instant::now();
    let units: Vec<Unit<'_, '_>> = entries
        .iter()
        .zip(parsed.iter().zip(&graphs))
        .map(|((rel, role, _), (igz, graph))| Unit {
            name: rel,
            role: *role,
            igz,
            graph,
        })
        .collect();
    let program = Program::link(&units).map_err(|e| e.to_string())?;
    // global.bld's placements run first (the init setup writes through the
    // references their STARTUPs set), then init_setup.bld's, then the
    // level's.
    let unit = |rel: &str| {
        files
            .iter()
            .position(|(r, _)| r == rel)
            .map(|u| u as u16)
            .ok_or_else(|| format!("{rel}: not in the part"))
    };
    let order = vec![
        unit(&scripts::script_path(roster::GLOBAL))?,
        unit(&scripts::script_path(roster::INIT_SETUP))?,
        level_unit,
    ];
    let stream_units: Vec<u16> = (level_unit + 1..stream_end).collect();
    let card_units: Vec<u16> = (stream_end..files.len() as u16).collect();
    let fighters: Vec<(String, u16)> = scripts::FIGHTERS
        .iter()
        .map(|f| {
            Ok((
                (*f).to_owned(),
                unit(&scripts::script_path(&scripts::character_archive(f)))?,
            ))
        })
        .collect::<Result<_, String>>()?;
    let walker_units: Vec<(String, u16)> = list
        .listed
        .iter()
        .map(|w| {
            Ok((
                w.clone(),
                unit(&scripts::script_path(&scripts::character_archive(w)))?,
            ))
        })
        .collect::<Result<_, String>>()?;
    let units: Vec<(u16, &Igz<'_>)> = order
        .iter()
        .copied()
        .chain(fighters.iter().map(|(_, u)| *u))
        .chain(walker_units.iter().map(|(_, u)| *u))
        .chain(stream_units.iter().copied())
        .chain(card_units.iter().copied())
        .map(|u| (u, &parsed[u as usize]))
        .collect();
    let placements = Files::read(&units).map_err(|e| format!("placements: {e}"))?;
    // Each walker's scripts for the whitelist, and the asks of the gameplay
    // viewport they add (AG.27, AH.107).
    let walkers = crate::scripts::walker_scripts(&program, &placements, &walker_units);
    // What the interface's model needs of the files (openspec AT.9).
    let interface_keys = parsed
        .iter()
        .enumerate()
        .map(|(u, igz)| guac_interface::load::Keys::read(u as u16, igz))
        .collect();
    let role_unit = |r: Role| entries.iter().position(|(_, role, _)| *role == r);
    let interface_imports = match (role_unit(Role::Bootstrap), role_unit(Role::Global)) {
        (Some(b), Some(g)) => guac_formats::exports::Exports::new(&parsed[b], &parsed[g])
            .ok()
            .map(|exports| guac_interface::load::Imports {
                exports,
                bootstrap: b as u16,
                global: g as u16,
            }),
        _ => None,
    };
    Ok(Linked {
        program,
        placements,
        order,
        fighters,
        streams: stream_units,
        stream_ids: streams
            .iter()
            .filter_map(|s| crate::ship_parts::part_id(s))
            .collect(),
        card_streams: crate::card_game::CardStreams::linked(&card_archives, &card_units),
        walkers,
        left_out: list.left_out,
        layout: Err("not read".into()),
        palettes: Err("not read".into()),
        card_palettes: Vec::new(),
        sounds: None,
        interface_keys,
        interface_imports,
        interface: None,
        levels: disc_levels(dir),
        files: entries.len(),
        bytes: entries.iter().map(|(_, _, b)| b.len() as u64).sum(),
        read,
        parsed: parse_took,
        linked: started.elapsed(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use guac_formats::roster::builder::{disc, sample};

    const LEVEL: &str = "level_213_tutotial";

    /// AS.15's review: the disc's level list a script's request is held
    /// against holds the levels a player is taken into, off the manifest,
    /// and none of what levels stream or menus load (the voice pack,
    /// `global.bld` names in English, a ship part, the title, the credits);
    /// a folder with no manifest gives none.
    #[test]
    fn the_disc_levels_a_request_is_held_against_are_the_levels_alone() {
        use guac_extract::dump::SourceFile;
        use guac_extract::extract::{MANIFEST, Manifest};
        let tmp = tempfile::tempdir().unwrap();
        let source = |path: &str| SourceFile {
            path: path.into(),
            size: 1,
            mtime_ns: None,
            ino: None,
            ctime_ns: None,
            sha256: guac_ir::Sha256([0; 32]),
        };
        let manifest = Manifest {
            extractor: "test".into(),
            layout: 0,
            ir_version: 0,
            identity: guac_ir::DumpIdentity {
                title_id: "BLUS30968".into(),
                app_ver: "01.00".into(),
                manifest_hash: guac_ir::Sha256([0; 32]),
            },
            source_dir: String::new(),
            complete: true,
            sources: [
                "level/challengevo.bld",
                "level/credits_giants.bld",
                "level/level_214_tutotial_2.bld",
                "level/pvp_level_001_cubedungeon.bld",
                "level/ship_part_003.bld",
                "level/title.bld",
                "permanent/global.bld",
            ]
            .map(source)
            .to_vec(),
            outputs: Vec::new(),
            transcode: None,
            levels: Default::default(),
            parts: Default::default(),
        };
        assert!(disc_levels(tmp.path()).is_empty(), "no manifest, no list");
        std::fs::write(
            tmp.path().join(MANIFEST),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();
        assert_eq!(
            disc_levels(tmp.path()),
            ["level_214_tutotial_2", "pvp_level_001_cubedungeon"]
        );
    }

    /// An extract dir holding a synthetic script part: the roster
    /// builder's bootstrap, global and init_setup entries, AH.13's creature
    /// as the fighter's and the level builder's chapter 1 as the level's.
    fn extract() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let d = disc(&sample());
        let (creature, _) = guac_formats::script::builder::creature();
        let level = guac_formats::level::builder::stage_level(
            &guac_formats::level::builder::stage_sample(),
        );
        let bytes = [&d.bootstrap, &d.global, &d.init_setup, &creature, &level];
        for ((rel, _), bytes) in files(LEVEL).iter().zip(bytes) {
            let path = tmp.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        tmp
    }

    #[test]
    fn the_part_is_five_entries_in_link_order() {
        let f = files(LEVEL);
        let names: Vec<(&str, Role)> = f.iter().map(|(r, role)| (r.as_str(), *role)).collect();
        assert_eq!(
            names,
            [
                ("scripts/bootstrap.igz", Role::Bootstrap),
                ("scripts/global.igz", Role::Global),
                ("scripts/init_setup.igz", Role::Other),
                ("scripts/009_eruptor.igz", Role::Other),
                ("levels/level_213_tutotial/script.igz", Role::Other),
            ]
        );
    }

    #[test]
    fn a_levels_script_part_links_into_one_program() {
        let tmp = extract();
        let linked = load(tmp.path(), LEVEL).unwrap();
        assert_eq!(linked.files, 5);
        let scripts: Vec<&str> = linked
            .program
            .scripts
            .iter()
            .map(|s| s.name.rsplit('/').next().unwrap())
            .collect();
        assert_eq!(
            scripts,
            [
                "Spyro_PortalManager.ai",
                "Init_Setup.ai",
                "Init_Setup_Minions.ai",
                "Init_Setup_SaveGame_Portal.ai",
                "Creature.ai",
                "InitializeLevel.ai",
                "S2_Enemy_Chompy.ai",
                "Level_Definition_900.ai",
            ]
        );
        assert!(linked.program.script_named("Creature.ai").is_some());
        assert!(linked.took() >= linked.linked);
    }

    /// openspec AS.157: the files a level streams in link after its own,
    /// their units the part's streams; the run's start order stays the
    /// base's and the level's, and their placements are among the files'.
    #[test]
    fn a_levels_streams_link_after_it() {
        let tmp = extract();
        let stream = guac_formats::level::builder::stage_level(
            &guac_formats::level::builder::stage_sample(),
        );
        let names = ["ship_part_900".to_owned(), "ship_part_901".to_owned()];
        for n in &names {
            let path = tmp.path().join(levels::script_path(n));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, &stream).unwrap();
        }
        let plain = load(tmp.path(), LEVEL).unwrap();
        assert!(plain.streams.is_empty());
        let linked = load_with_streams(tmp.path(), LEVEL, &names).unwrap();
        assert_eq!(linked.files, 7);
        assert_eq!(linked.order, plain.order, "the level's unit stays its own");
        assert_eq!(linked.streams, [5, 6]);
        assert_eq!(*linked.order.last().unwrap(), 4);
        for u in [4u16, 5, 6] {
            assert!(
                linked.placements.placed.iter().any(|p| p.obj.unit == u),
                "unit {u}'s placements"
            );
        }
        // One missing and one that doesn't read are left out, the others
        // and the level linked all the same (the au-ship-parts review: one
        // stream's script part took the hub's whole run).
        let bad = "ship_part_902".to_owned();
        let path = tmp.path().join(levels::script_path(&bad));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"not an igz").unwrap();
        let some = [
            names[0].clone(),
            "ship_part_999".to_owned(),
            bad,
            names[1].clone(),
        ];
        let linked = load_with_streams(tmp.path(), LEVEL, &some).unwrap();
        assert_eq!(linked.files, 7);
        assert_eq!(linked.streams, [5, 6]);
        assert_eq!(linked.stream_ids, [900, 901]);
        let none = load_with_streams(tmp.path(), LEVEL, &["ship_part_999".to_owned()]).unwrap();
        assert!(none.streams.is_empty() && none.stream_ids.is_empty());
        assert_eq!(none.files, 5);
    }

    /// openspec AS.364: on a level that places a card pirate running, the
    /// card game's streams the extract holds link after the level and its
    /// ship parts, in their order, the start order the level's own; a level
    /// without one, or an extract without them, links none.
    #[test]
    fn a_pirates_level_links_the_card_games_streams_after_its_own() {
        let tmp = extract();
        let mut spec = guac_formats::level::builder::stage_sample();
        spec.skinned_script = Some(
            "C:/tfb/Content/Levels/Includes/GameElement_CardGame_Sky2/Scripts/CardPirate_Template.ai",
        );
        // The sample's skinned placement is asleep behind its one prop; a
        // second prop before it sets it running.
        let asleep = guac_formats::level::builder::stage_level(&spec);
        spec.props.push(spec.props[0].clone());
        let pirate = guac_formats::level::builder::stage_level(&spec);
        let plain = load(tmp.path(), LEVEL).unwrap();
        let path = tmp.path().join(levels::script_path(LEVEL));
        std::fs::write(&path, &pirate).unwrap();
        let held = load(tmp.path(), LEVEL).unwrap();
        assert!(
            held.card_streams.units.is_empty(),
            "an extract without them"
        );
        let stream = guac_formats::level::builder::stage_level(
            &guac_formats::level::builder::stage_sample(),
        );
        for a in crate::card_game::STREAMS {
            std::fs::write(tmp.path().join(scripts::script_path(a)), &stream).unwrap();
        }
        std::fs::write(&path, &asleep).unwrap();
        let sleeping = load(tmp.path(), LEVEL).unwrap();
        assert!(sleeping.card_streams.units.is_empty(), "a pirate asleep");
        std::fs::write(&path, &pirate).unwrap();
        let ship = "ship_part_900".to_owned();
        let ship_path = tmp.path().join(levels::script_path(&ship));
        std::fs::create_dir_all(ship_path.parent().unwrap()).unwrap();
        std::fs::write(ship_path, &stream).unwrap();
        let linked = load_with_streams(tmp.path(), LEVEL, std::slice::from_ref(&ship)).unwrap();
        assert_eq!(linked.files, 9);
        assert_eq!(linked.order, plain.order);
        assert_eq!(linked.streams, [5]);
        assert_eq!(
            linked.card_streams.units,
            crate::card_game::STREAMS
                .iter()
                .copied()
                .zip([6, 7, 8])
                .collect::<Vec<_>>()
        );
        for u in [6u16, 7, 8] {
            assert!(
                linked.placements.placed.iter().any(|p| p.obj.unit == u),
                "unit {u}"
            );
        }
        // The same extract, the level without a pirate: none.
        let level = guac_formats::level::builder::stage_level(
            &guac_formats::level::builder::stage_sample(),
        );
        std::fs::write(&path, &level).unwrap();
        let none = load(tmp.path(), LEVEL).unwrap();
        assert!(none.card_streams.units.is_empty());
        assert_eq!(none.files, 5);
    }

    /// openspec AS.2104: a level placing a hat box links the hat its id
    /// numbers after its own, from the hats part, on a level with no pirate;
    /// an extract without that hat's entry links none. Since AS.2105 a level
    /// with no box links every hat the part holds too (a figure's own hat
    /// joins at his join).
    #[test]
    fn a_boxs_level_links_its_hat_after_its_own() {
        let tmp = extract();
        let mut spec = guac_formats::level::builder::stage_sample();
        spec.skinned_script = Some("C:/tfb/Content/Levels/Includes/Hats/scripts/Hat_Pickup.ai");
        spec.skinned_id = Some(52);
        // A second prop before it sets it running (the sample's skinned
        // placement is a template behind its one prop).
        spec.props.push(spec.props[0].clone());
        let boxed = guac_formats::level::builder::stage_level(&spec);
        let path = tmp.path().join(levels::script_path(LEVEL));
        std::fs::write(&path, &boxed).unwrap();
        let hats = {
            let igz = Igz::parse(&boxed).unwrap();
            crate::hats::file_boxes_hats(&igz).unwrap()
        };
        let [hat] = hats[..] else {
            panic!("the box's hat: {hats:?}")
        };
        let none = load(tmp.path(), LEVEL).unwrap();
        assert!(none.card_streams.units.is_empty(), "an extract without it");
        let stream = guac_formats::level::builder::stage_level(
            &guac_formats::level::builder::stage_sample(),
        );
        std::fs::write(tmp.path().join(scripts::script_path(hat)), &stream).unwrap();
        let linked = load(tmp.path(), LEVEL).unwrap();
        assert_eq!(hat, "outfit/hat_052.bld");
        assert_eq!(linked.card_streams.units, [(hat, 5)]);
        assert_eq!(linked.files, 6);
        // The level's own unit stays last of the start order, never the hat
        // linked after it (the TV's music, walkers, camera and save read
        // the level by it, `ScriptSource::level_unit`).
        assert_eq!(*linked.order.last().unwrap(), 4, "the level's own unit");
        assert!(linked.placements.placed.iter().any(|p| p.obj.unit == 5));
        let plain = guac_formats::level::builder::stage_level(
            &guac_formats::level::builder::stage_sample(),
        );
        std::fs::write(&path, &plain).unwrap();
        assert_eq!(
            load(tmp.path(), LEVEL).unwrap().card_streams.units,
            [(hat, 5)],
            "a level with no box links the hats the part holds"
        );
    }

    /// The level's palettes part (openspec AH.27): each palette by its
    /// model's path, each slot's clip length at 100 % (0 where a slot holds
    /// none); another level's refused, a missing part named.
    #[test]
    fn the_levels_palettes_by_model() {
        use guac_ir::palette::{LevelPalettes, Palette, PaletteSlot, SlotEntry};
        let tmp = tempfile::tempdir().unwrap();
        let ir = IrFormat::Ron;
        let rel = levels::part_path(ir, LEVEL, levels::PALETTES);
        let e = level_palettes(tmp.path(), LEVEL, ir).unwrap_err();
        assert!(e.starts_with(&rel), "{e}");
        let identity = guac_ir::DumpIdentity {
            title_id: "BLUS30968".into(),
            app_ver: "01.00".into(),
            manifest_hash: guac_ir::Sha256([0; 32]),
        };
        let clip = guac_ir::clip::Clip {
            name: "Coin_Spin.ma".into(),
            duration: 0.5,
            frame_duration: 1.0 / 30.0,
            frames: 16,
            tracks: Vec::new(),
        };
        let palettes = LevelPalettes {
            loops: vec![guac_ir::palette::Loops {
                owner: "C:/x/Coin.mdl".into(),
                slots: vec![1, 2],
            }],
            identity: identity.clone(),
            level: LEVEL.into(),
            palettes: vec![Palette {
                identity,
                owner: "C:/x/Coin.mdl".into(),
                slots: 3,
                entries: vec![PaletteSlot {
                    slot: 1,
                    name: None,
                    label: None,
                    entry: SlotEntry::Clip {
                        additive: false,
                        partial: false,
                        layered: false,
                        motion_extraction: 0,
                        clip,
                    },
                }],
                refused: Vec::new(),
            }],
        };
        let path = tmp.path().join(&rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, guac_ir::to_ron(&palettes).unwrap()).unwrap();
        let read = level_palettes(tmp.path(), LEVEL, ir).unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].owner, "C:/x/Coin.mdl");
        assert_eq!(read[0].lengths, [0.0, 0.5, 0.0]);
        assert_eq!(read[0].names, ["", "Coin_Spin.ma", ""]);
        // Its slot 1 loops as the part holds it (openspec AS.442); slot 2,
        // which holds no clip, keeps the bit too, slot 0 none.
        let looping: Vec<bool> = read[0].infos.iter().map(|i| i.looping).collect();
        assert_eq!(looping, [false, true, true]);
        // Another level's, where level 212's should be: past the first
        // run's levels, under the name its rule carries (openspec AS.54).
        let past = levels::part_path(ir, "level_212", levels::PALETTES);
        assert_eq!(past, "levels/level_212/palettes.v5.ron");
        let other = tmp.path().join(&past);
        std::fs::create_dir_all(other.parent().unwrap()).unwrap();
        std::fs::copy(&path, &other).unwrap();
        let e = level_palettes(tmp.path(), "level_212", ir).unwrap_err();
        assert!(e.contains(&format!("holds {LEVEL}'s palettes")), "{e}");
        // openspec AS.157 (the au-ship-parts review): a stream's palettes
        // beside the level's, one whose part doesn't read left out.
        let stream = "ship_part_900";
        let mut theirs = palettes.clone();
        theirs.level = stream.into();
        theirs.palettes[0].owner = "C:/x/Engine.mdl".into();
        let at = tmp
            .path()
            .join(levels::part_path(ir, stream, levels::PALETTES));
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, guac_ir::to_ron(&theirs).unwrap()).unwrap();
        let both = palettes_with_streams(
            tmp.path(),
            LEVEL,
            &[stream.to_owned(), "ship_part_999".to_owned()],
            ir,
        )
        .unwrap();
        let owners: Vec<&str> = both.iter().map(|p| p.owner.as_str()).collect();
        assert_eq!(owners, ["C:/x/Coin.mdl", "C:/x/Engine.mdl"]);
    }

    /// An extract dir holding the synthetic part with the walkers (AG.27)
    /// `walkers` between the fighter's entry and the level's, as the script
    /// stage writes them, and the list that names them.
    fn extract_with_walkers(
        walkers: &[(&str, Vec<u8>)],
        left_out: &[(&str, &str)],
    ) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let d = disc(&sample());
        let (creature, _) = guac_formats::script::builder::creature();
        let level = guac_formats::level::builder::stage_level(
            &guac_formats::level::builder::stage_sample(),
        );
        let mut bytes: Vec<&[u8]> = vec![&d.bootstrap, &d.global, &d.init_setup, &creature];
        bytes.extend(walkers.iter().map(|(_, b)| b.as_slice()));
        bytes.push(&level);
        let loads: Vec<String> = walkers.iter().map(|(l, _)| (*l).to_owned()).collect();
        for ((rel, _), bytes) in files_with(&loads, LEVEL).iter().zip(bytes) {
            let path = tmp.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        let list = scripts::WalkerList {
            listed: loads,
            left_out: left_out
                .iter()
                .map(|(l, w)| ((*l).to_owned(), (*w).to_owned()))
                .collect(),
        };
        std::fs::write(
            tmp.path().join(scripts::WALKERS_FILE),
            serde_json::to_vec(&list).unwrap(),
        )
        .unwrap();
        tmp
    }

    /// AG.27: the walkers' entries link between the fighter's and the
    /// level's; a walker's scripts are the ones his file's placements run at
    /// the join and his minion's (the template his definition's `Portal -
    /// Define Minion` names, whose script isn't named for his load file),
    /// his attacks' and spawns' left off; the TV's listing gains them; the
    /// characters the extract left out come through with why.
    #[test]
    fn the_walkers_link_and_their_scripts_join_the_listing() {
        use guac_formats::script::builder::{
            WALKER_LOAD, WALKER_MINION, WALKER_TEMPLATE, WalkerFault, walker,
        };
        let tmp = extract_with_walkers(
            &[(WALKER_LOAD, walker(WalkerFault::None))],
            &[("070_TreeRex", "no level.bld")],
        );
        let linked = load(tmp.path(), LEVEL).unwrap();
        assert_eq!(linked.files, 6, "the base, the walker and the level");
        assert_eq!(
            linked.left_out,
            [("070_TreeRex".to_owned(), "no level.bld".to_owned())]
        );
        let [w] = linked.walkers.as_slice() else {
            panic!("{:?}", linked.walkers);
        };
        assert_eq!(w.load_file, WALKER_LOAD);
        assert_eq!(w.unit, 4, "after the base's four, before the level's");
        let minion = format!("/{WALKER_MINION}");
        assert_eq!(w.scripts, ["/026_Def_Synthetic.ai", minion.as_str()]);
        assert_eq!(w.minion.as_deref(), Some(minion.as_str()));
        // The template is the placement his definition defines, not one
        // named for him.
        let template = linked
            .placements
            .placed
            .iter()
            .find(|p| Some(p.obj) == w.template)
            .expect("his minion's template");
        assert_eq!(template.name, WALKER_TEMPLATE);
        assert_eq!(w.asks, 0);
        // The level's own entry is the last unit still.
        assert_eq!(linked.order.last(), Some(&5));
        // Only the walker's scripts join the TV's listing, and with them the
        // minion's whole tick.
        let base = crate::scripts::smash_config(guac_script::Mode::Play);
        let with = crate::scripts::with_walkers(base.clone(), &linked.walkers);
        for script in [
            format!("C:/x/{WALKER_MINION}"),
            "C:/x/026_Def_Synthetic.ai".to_owned(),
        ] {
            assert!(!base.whitelist.lists("", &script), "{script}");
            assert!(with.whitelist.lists("", &script), "{script}");
        }
        // Nothing is listed for being named like him.
        assert!(!with.whitelist.lists("", "C:/x/026_Synthetic.ai"));
        assert!(!with.whitelist.lists("", "C:/x/026_Synthetic_Attack.ai"));
        assert!(
            !with
                .whitelist
                .lists("", &format!("C:/x/XX_{WALKER_MINION}"))
        );
    }

    /// AG.27: a walker whose definition defines no minion has none to list,
    /// and none of his scripts join the TV's listing: he keeps his card.
    #[test]
    fn a_walker_whose_definition_defines_no_minion_isnt_listed() {
        use guac_formats::script::builder::{WALKER_LOAD, WalkerFault, walker};
        let tmp = extract_with_walkers(&[(WALKER_LOAD, walker(WalkerFault::NoMinion))], &[]);
        let linked = load(tmp.path(), LEVEL).unwrap();
        let [w] = linked.walkers.as_slice() else {
            panic!("{:?}", linked.walkers);
        };
        assert_eq!((w.minion.as_deref(), w.asks), (None, 0));
        assert_eq!(w.scripts, ["/026_Def_Synthetic.ai"]);
        let base = crate::scripts::smash_config(guac_script::Mode::Play);
        let with = crate::scripts::with_walkers(base, &linked.walkers);
        assert!(!with.whitelist.lists("", "C:/x/026_Def_Synthetic.ai"));
    }

    /// AG.27 with AH.107: a walker whose scripts ask a point against the
    /// gameplay viewport, which the host answers "on screen" for every
    /// point, is counted (1 ask) and left off the listing, with the reason
    /// listed; one that doesn't isn't.
    #[test]
    fn a_walker_asking_the_viewport_is_counted_and_not_listed() {
        use guac_formats::script::builder::{WALKER_LOAD, WalkerFault, walker};
        let tmp = extract_with_walkers(&[(WALKER_LOAD, walker(WalkerFault::Asks))], &[]);
        let linked = load(tmp.path(), LEVEL).unwrap();
        assert_eq!(linked.walkers[0].asks, 1);
        let base = crate::scripts::smash_config(guac_script::Mode::Play);
        let with = crate::scripts::with_walkers(base, &linked.walkers);
        assert!(!with.whitelist.lists(
            "",
            &format!("C:/x/{}", guac_formats::script::builder::WALKER_MINION)
        ));
        assert!(!with.whitelist.lists("", "C:/x/026_Def_Synthetic.ai"));
    }

    /// AG.27: an extract made before the walkers (no list) links the base
    /// alone, as it always did.
    #[test]
    fn an_extract_without_the_walkers_list_links_the_base() {
        let tmp = extract();
        let linked = load(tmp.path(), LEVEL).unwrap();
        assert!(linked.walkers.is_empty() && linked.left_out.is_empty());
        assert_eq!(linked.files, 5);
    }

    /// AU.37: a walker's spawn rigs read by his load file, in either IR's
    /// path; another archive's kept under his name is why, not his clips.
    #[test]
    fn a_walkers_rigs_are_his_own_archives() {
        let dir = tempfile::tempdir().unwrap();
        let load = "108_Alchemist";
        let rigs = |archive: String| guac_ir::spawn::SpawnRigs {
            identity: guac_ir::DumpIdentity {
                title_id: "BLUS30968".into(),
                app_ver: "01.00".into(),
                manifest_hash: guac_ir::Sha256([7; 32]),
            },
            archive,
            rigs: Vec::new(),
            refused: Vec::new(),
        };
        let archive = guac_extract::scripts::character_archive(load);
        let rel = dir.path().join(IrFormat::Ron.spawn_rig_path(&archive));
        assert!(
            spawn_rigs(dir.path(), load, IrFormat::Ron).is_err(),
            "no file"
        );
        std::fs::create_dir_all(rel.parent().unwrap()).unwrap();
        std::fs::write(&rel, guac_ir::to_ron(&rigs(archive.clone())).unwrap()).unwrap();
        let read = spawn_rigs(dir.path(), load, IrFormat::Ron).unwrap();
        assert_eq!(read.archive, archive);
        std::fs::write(&rel, guac_ir::to_ron(&rigs("elsewhere".into())).unwrap()).unwrap();
        let why = spawn_rigs(dir.path(), load, IrFormat::Ron).unwrap_err();
        assert!(why.contains("elsewhere"), "{why}");
    }

    #[test]
    fn a_part_that_wont_load_names_its_file() {
        let tmp = extract();
        std::fs::remove_file(tmp.path().join("scripts/009_eruptor.igz")).unwrap();
        let e = load(tmp.path(), LEVEL).unwrap_err();
        assert!(e.starts_with("scripts/009_eruptor.igz: "), "{e}");
        std::fs::write(tmp.path().join("scripts/009_eruptor.igz"), b"not an igz").unwrap();
        let e = load(tmp.path(), LEVEL).unwrap_err();
        assert!(e.starts_with("scripts/009_eruptor.igz: "), "{e}");
        // A script with no op list: AH.13's graph refuses it.
        std::fs::write(
            tmp.path().join("levels/level_213_tutotial/script.igz"),
            guac_formats::level::builder::sample().bytes,
        )
        .unwrap();
        std::fs::write(
            tmp.path().join("scripts/009_eruptor.igz"),
            guac_formats::script::builder::creature().0,
        )
        .unwrap();
        let e = load(tmp.path(), LEVEL).unwrap_err();
        assert!(e.contains("_opList"), "{e}");
    }
}
