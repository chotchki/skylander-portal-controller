//! The hero's own scripts on the TV (openspec AH.24, AH design decisions 1,
//! 5 and 21; hero-attacks, pad-input's The face buttons attack): his walk
//! and his attacks from his scripts on the VM, in the level from the spawn,
//! Eruptor's since AH.24 and every other modelled character's since AU.1.
//!
//! - The run: once the level's script part links, the VM runs the TV's
//!   listing ([`guacamole::scripts::fight_config`], openspec AH.27 and
//!   AH.28): the init chain, the UI's and the movement update's ticks, a
//!   fighter's or a walker's scripts once he joins
//!   ([`guacamole::scripts::with_walkers`], AG.27), AH.20's pickups and
//!   AH.21's breakables (the loot system's init, the spinning coins in
//!   reach, the archetype setups, the destructibles system through the
//!   player loop), AG.60's start scripts on the props, AG.28's camera
//!   volumes and activator ([`guacamole::scripts::CAMERA_SCRIPTS`]) and
//!   AH.8's route ([`guacamole::scripts::ROUTE_SCRIPTS`]: the cannon's ball,
//!   the push blocks' water ends, the spike gate, the pit's intro
//!   cutscene), with the first fight's placements, asleep until the route's
//!   triggers wake them. No creature runs but the first fight's: what the
//!   scripts wake past that stays inert (decision 6). The level's
//!   placements take their palettes off the level's palettes part, as the
//!   headless runs do.
//! - The activity rule ([`step_scripts`], AG.7's rule): each step, each
//!   managed placement woken or put to sleep by the hero's pivot, by the
//!   level's start before he's in (as the props stand), so a breakable out
//!   of its range has no ground and sleeps, as AH.21 runs it.
//! - The join: the hero placed on the TV whose file the part holds, a
//!   fighter ([`guac_extract::scripts::FIGHTERS`], Eruptor) or a walker
//!   (AG.27, every other modelled character), joins by AH.17's join
//!   ([`guacamole::scripts::join_request`],
//!   then on the next step [`guacamole::scripts::join_enter`], the
//!   original's entry beam run each step after by
//!   [`guacamole::scripts::entry_beams`] until it activates his minion as its
//!   column lands, openspec AH.224; stand-in ledger: `join`), the step the
//!   TV enters the level, drawn nowhere until then; from then
//!   on his walk, facing, attacks and clips are his scripts' and his step the
//!   engine's alone ([`ScriptedHero`]), a walker's attack buttons reaching
//!   his scripts as Eruptor's do (hero-attacks' Which characters attack,
//!   openspec AU.1: what his attacks spawn listed where its viewport asks
//!   are read, [`scripts::WalkerScripts::attack_scripts`]). Eruptor with no
//!   run (the part lacking his file), a join that fails or his script
//!   stopped in play
//!   walks on AG.16's controller, logged (stand-in ledger: `walker`); a
//!   walker whose join fails keeps his card ([`KeepsCard`]), one whose
//!   script stops in play walks on it at what his scripts had set.
//! - A step ([`step_scripts`], [`Frame::Scripts`]): the frame's slides,
//!   his join's next half, then the walking pad's stick and, once he's in,
//!   its attacks ([`HeroActions`]) read as the first player's pad, then the
//!   walk in the original's order ([`guacamole::frame`], openspec AH.59): his
//!   minion first, every awake placement as it woke with the player loop's
//!   slices in their placements' places, the mover update last; the clones
//!   of scripted templates made outside it added; then the camera's scripts
//!   judged ([`CameraScripts`], AG.28): theirs the view once a hero has
//!   joined and they place the viewport, handed back for good once one of
//!   them or the portal manager stops (AG.191), and from his fall-back until
//!   the next hero's scripts join (AG.190, AG.211). After the hero's step, the
//!   engine's frame ([`advance_scripts`], [`Frame::Actors`]): the sequences
//!   on, what the scripts threw flying through the seam.
//! - His script stopped in play (AG.27's fall-back, stand-in ledger: `walker`):
//!   AG.16's controller walks him from that step on Eruptor's
//!   measured table or a walker's `movement parameters`, falling as every
//!   mover does (AG.173), his walk and facing the controller's alone in the
//!   host (AH.151, [`ScriptWorld::hand_back_walk`]: the mover update would
//!   hand the engine the velocity his stopped minion no longer keeps), and
//!   the view handed to the TV's chain where it stood (AG.190: nothing
//!   steps his camera target off the joined run) until the next hero's
//!   scripts join the run (AG.211: their activation makes his camera target
//!   afresh on his minion, the camera's frame never stopped, so their next
//!   write takes the view back, [`ScriptWorld::hand_back_view_until_a_join`]);
//!   a take-off is no fall-back and leaves the scripts the view. His clips
//!   AG.30's from there (stand-in ledger: `locomotion`), carried on from
//!   where his scripts' picks left him (AH.198, [`pick_gaits`]), a walker's
//!   mixing the walk and run his own scripts define (AG.219).
//! - The engine the host reads ([`TvEngine`], decision 21): the hero's
//!   controller by query on his entity, Avian's side of the seam, the
//!   follow camera's view, each standing prop's body as its placement (a
//!   ball stopping on a barrel touches the barrel, not the level); nothing
//!   copied in or out.
//! - What's drawn: his clips the scripts start, layered over his locomotion
//!   ([`crate::play`]), and each clone whose template names a model the
//!   extract's spawn part holds ([`draw_clones`]), at its actor's place,
//!   turn and scale, eased between steps.
//! - His hands (AH.50): after each step's locomotion, his attach nodes are
//!   posed off his model's attach list by the clips on him, his
//!   locomotion's with his scripts' laid over them ([`pose_hands`],
//!   [`guacamole::hands`]), and what hangs from them set there: the
//!   collider his throw hangs on `lHand` or `rHand`, which the ball leaves
//!   from, as the original's engine poses it.
//!
//! Leaving the level installs the run again from the part, the level's
//! start as the next entry finds it. The hero coming off the portal
//! mid-level (AG.29, [`crate::play`]) takes his scripts off the run by the
//! deactivate path ([`crate::swap`], openspec AH.105), the level's scripts
//! running on; the hero who comes in where he stood joins that run as the
//! first did.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use bevy::camera::visibility::RenderLayers;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_transform_interpolation::prelude::TransformInterpolation;
use guac_ir::Model;
use guac_ir::nodes::AttachNodes;
use guac_ir::palette::Palette;
use guac_motion::hero::Hero;
use guac_motion::locomotion::Locomotion;
use guac_motion::seam::{BodyId, PhysicsSeam};
use guac_motion::solid::SolidInfo;
use guac_script::{Halt, Handle, Obj, PlacementId, Program, Value};
use guacamole::figure::{self, Layout};
use guacamole::frame::Frame;
use guacamole::script_engine::{Engine, Pad};
use guacamole::scripts::{
    self, Files, RetiredClone, ScriptClone, ScriptRuntime, ScriptWorld, WalkerScripts, WorldHost,
};
#[cfg(feature = "unmodel")]
use guacamole::unmodel::{UNMODEL_KEY, Unmodel, take_out};
use guacamole::walkers::{self, Fallback, Kept, Movement, Origin, Stage};
use serde::Serialize;
use tracing::{info, warn};

use crate::hero::{
    CameraScripts, FollowCamera, HeroActions, HeroBody, HeroGaits, HeroInput, HeroRest,
    ScriptedHero,
};
use crate::level::{LEVEL_LAYER, Level};
use crate::pad::LevelPads;
use crate::physics::AvianSeam;
use crate::play::{self, HeroClips};
use crate::progress::Earning;
use skylander_core::SlotIndex;

/// The level's script part as it linked, kept to install the run again.
#[derive(Resource, Clone)]
pub(crate) struct ScriptSource {
    program: Arc<Program>,
    pub(crate) files: Files,
    order: Vec<u16>,
    /// Each fighter's load file and the unit his file links as.
    fighters: Vec<(String, u16)>,
    /// The units the level's streams link as (openspec AS.157): their
    /// placements join each run once its save is in, and their part ids.
    streams: Vec<u16>,
    stream_ids: Vec<i32>,
    /// The card game's streams the level links (openspec AS.364).
    card_streams: guacamole::card_game::CardStreams,
    /// Each walker's scripts (AG.27): the other modelled characters whose
    /// own scripts the part holds.
    walkers: Vec<WalkerScripts>,
    /// The characters the part was made without, with why: each keeps his
    /// card.
    left_out: Vec<(String, String)>,
    /// Where a figure's values sit in its tag's words, from the extract's
    /// progression tables (AH.23); none when the extract has no rows to lay
    /// them out by, and then no figure reaches his scripts.
    layout: Option<Layout>,
    /// The level's placements' palettes by model (openspec AH.27).
    palettes: Vec<guacamole::level_scripts::ScriptPalette>,
    /// The card game's templates' palettes by model (openspec AS.483), set
    /// on its streams' placements alone.
    card_palettes: Vec<guacamole::level_scripts::ScriptPalette>,
    /// The sounds the run's units play (openspec AR.9); none read, none
    /// play.
    sounds: Option<guacamole::sounds::SoundPart>,
    /// The original's interface each install starts its run from (openspec
    /// AT.9); none when the extract held no part at the level's load.
    interface: Option<guacamole::interface_host::InterfacePart>,
    /// The level whose own file the part links last, by archive (openspec
    /// AS.51): chapter 1's listing is its own.
    level: String,
    /// The disc's levels by archive name (openspec AS.15): what a script's
    /// request is held against.
    levels: Arc<std::collections::HashSet<String>>,
    /// The extract the part came from, and each unit's interface keys: what
    /// a level end whose string the run can't read is read again by, off
    /// the interface's part once it's in (openspec AS.15's review).
    extract: Option<(std::path::PathBuf, guac_extract::intros::IrFormat)>,
    interface_keys: Vec<guac_interface::load::Keys>,
}

impl ScriptSource {
    /// The English text of the file string `obj`, off the interface's part
    /// in the extract the part came from ([`guacamole::interface_host::file_text`]).
    pub(crate) fn file_text(&self, obj: guac_script::Obj) -> Result<String, String> {
        let (dir, ir) = self
            .extract
            .as_ref()
            .ok_or("the part's extract isn't known")?;
        guacamole::interface_host::file_text(
            dir,
            *ir,
            &self.program.units,
            &self.interface_keys,
            obj,
        )
    }

    /// The extract the part came from and its format, when known: what
    /// the completion screen reads its art off (openspec AU.5).
    pub(crate) fn extract(&self) -> Option<&(std::path::PathBuf, guac_extract::intros::IrFormat)> {
        self.extract.as_ref()
    }

    /// The disc's levels read again off the extract the part came from
    /// (openspec AS.15's review); none when that isn't known or the list
    /// doesn't read.
    pub(crate) fn disc_levels(&self) -> Arc<std::collections::HashSet<String>> {
        Arc::new(
            self.extract
                .as_ref()
                .map(|(dir, _)| guacamole::level_scripts::disc_levels(dir))
                .unwrap_or_default()
                .into_iter()
                .collect(),
        )
    }

    /// The level whose own file the part links last, by archive.
    pub(crate) fn level(&self) -> &str {
        &self.level
    }

    /// Whether the part is chapter 1's, whose listing names its first
    /// fight's placements (openspec AS.51).
    pub(crate) fn chapter_1(&self) -> bool {
        guac_extract::levels::FIRST_RUN.contains(&self.level.as_str())
    }

    /// The unit the level's own file links as: the last whose placements
    /// run from the level's start.
    pub(crate) fn level_unit(&self) -> Option<u16> {
        self.order.last().copied()
    }

    /// What the host reads off the part's files.
    pub(crate) fn files(&self) -> &Files {
        &self.files
    }

    /// The linked program the run was installed over.
    pub(crate) fn program(&self) -> &Arc<Program> {
        &self.program
    }

    /// The sounds part read again once it landed after the level's load
    /// (openspec AR.21): what a reinstall hands the run from now on.
    pub(crate) fn set_sounds(&mut self, sounds: guacamole::sounds::SoundPart) {
        self.sounds = Some(sounds);
    }

    /// The sounds part the run was installed with, or read again into.
    #[cfg(test)]
    pub(crate) fn sounds(&self) -> Option<&guacamole::sounds::SoundPart> {
        self.sounds.as_ref()
    }

    /// The unit `load_file`'s scripts link as, if he's a fighter.
    pub(crate) fn fighter(&self, load_file: &str) -> Option<u16> {
        self.fighters
            .iter()
            .find(|(f, _)| f == load_file)
            .map(|(_, u)| *u)
    }

    /// The walker `load_file` is, if the part holds his scripts (the file
    /// names the load file in the case the disc writes it).
    pub(crate) fn walker(&self, load_file: &str) -> Option<&WalkerScripts> {
        self.walkers
            .iter()
            .find(|w| w.load_file.eq_ignore_ascii_case(load_file))
    }

    /// Whether `load_file` walks on his own scripts (AG.27): why not when
    /// the part holds none of his or his scripts ask the gameplay viewport
    /// something no one has read yet (AH.150's reads). A fighter (Eruptor)
    /// always does, and a character the part holds no word on isn't a
    /// walker of this part's (`Ok(None)`: he walks only on measured
    /// numbers, if any are).
    pub(crate) fn walks(&self, load_file: &str) -> Result<Option<Origin>, String> {
        if self.fighter(load_file).is_some() {
            return Ok(Some(Origin::Measured));
        }
        if let Some(w) = self.walker(load_file) {
            return match (w.asks, &w.minion) {
                (_, None) => Err("his definition names no minion his file holds".to_owned()),
                (0, Some(_)) => Ok(Some(Origin::Scripts)),
                (n, Some(_)) => Err(format!(
                    "his scripts ask {n} points against the gameplay viewport not read for what they gate, which the TV would answer on screen for every point"
                )),
            };
        }
        match self
            .left_out
            .iter()
            .find(|(l, _)| l.eq_ignore_ascii_case(load_file))
        {
            Some((_, why)) => Err(format!("the extract left his scripts out: {why}")),
            None => Ok(None),
        }
    }

    /// Every character the part keeps on his card, with why (AG.27).
    pub(crate) fn kept(&self) -> Vec<Kept> {
        let left = self.left_out.iter().map(|(l, why)| Kept {
            load_file: l.clone(),
            reason: format!("the extract left his scripts out: {why}"),
            slot: None,
        });
        let held = self.walkers.iter().filter_map(|w| {
            Some(Kept {
                load_file: w.load_file.clone(),
                reason: self.walks(&w.load_file).err()?,
                slot: None,
            })
        });
        left.chain(held).collect()
    }
}

#[cfg(test)]
impl ScriptSource {
    /// A part with `files` linked as `program`, the level's unit last of
    /// `order`, no fighters.
    pub(crate) fn of(program: Arc<Program>, files: Files, order: Vec<u16>) -> Self {
        Self {
            program,
            files,
            order,
            fighters: Vec::new(),
            streams: Vec::new(),
            stream_ids: Vec::new(),
            card_streams: Default::default(),
            walkers: Vec::new(),
            left_out: Vec::new(),
            layout: None,
            palettes: Vec::new(),
            card_palettes: Vec::new(),
            sounds: None,
            interface: None,
            level: guac_extract::levels::LEVELS[0].to_owned(),
            levels: Arc::default(),
            extract: None,
            interface_keys: Vec::new(),
        }
    }

    /// This part as level `level`'s, its own file linked last.
    pub(crate) fn of_level(mut self, level: &str) -> Self {
        self.level = level.to_owned();
        self
    }

    /// This part as read off the extract at `dir`, its units' interface
    /// keys `keys`.
    pub(crate) fn with_extract(
        mut self,
        dir: &std::path::Path,
        ir: guac_extract::intros::IrFormat,
        keys: Vec<guac_interface::load::Keys>,
    ) -> Self {
        self.extract = Some((dir.to_path_buf(), ir));
        self.interface_keys = keys;
        self
    }
}

/// A level's script part as the level's load hands it to the TV.
pub(crate) struct Part {
    pub(crate) program: Arc<Program>,
    pub(crate) files: Files,
    pub(crate) order: Vec<u16>,
    pub(crate) fighters: Vec<(String, u16)>,
    pub(crate) streams: Vec<u16>,
    pub(crate) stream_ids: Vec<i32>,
    pub(crate) card_streams: guacamole::card_game::CardStreams,
    pub(crate) walkers: Vec<WalkerScripts>,
    pub(crate) left_out: Vec<(String, String)>,
    pub(crate) layout: Option<Layout>,
    pub(crate) palettes: Vec<guacamole::level_scripts::ScriptPalette>,
    /// The card game's templates' palettes (openspec AS.483).
    pub(crate) card_palettes: Vec<guacamole::level_scripts::ScriptPalette>,
    pub(crate) sounds: Option<guacamole::sounds::SoundPart>,
    /// The original's interface each run starts from (openspec AT.9).
    pub(crate) interface: Option<guacamole::interface_host::InterfacePart>,
    /// The level whose own file the part links last, and the disc's levels
    /// (openspec AS.15, AS.51).
    pub(crate) level: String,
    pub(crate) levels: Vec<String>,
    /// The extract it came from and its units' interface keys (AS.15's
    /// review: a level end read again off the interface's part).
    pub(crate) extract: Option<(std::path::PathBuf, guac_extract::intros::IrFormat)>,
    pub(crate) interface_keys: Vec<guac_interface::load::Keys>,
}

/// Installs the run over a linked part (the level's load), keeping the part
/// to install it again when the TV leaves the level.
/// The level's attach nodes on its models' own origins, off its `nodes`
/// part; none where that doesn't read, what hangs on a prop's node standing
/// at its pivot.
fn origin_nodes(source: &ScriptSource) -> HashMap<String, Vec<guacamole::script_engine::NodePose>> {
    let Some((dir, ir)) = source.extract() else {
        return HashMap::new();
    };
    let path = dir.join(guac_extract::levels::part_path(
        *ir,
        source.level(),
        guac_extract::levels::NODES,
    ));
    match crate::turntable::read_ir::<guac_ir::nodes::LevelNodes>(*ir, &path) {
        Ok(part) => scripts::origin_nodes(&part),
        Err(why) => {
            warn!(reason = %why, "the level's nodes didn't read: what hangs on a prop stands at its pivot");
            HashMap::new()
        }
    }
}

/// The level's lightning emitters off its particles part (openspec AS.700,
/// `guacamole::lightning::templates`), linked as the level's unit; none where
/// the part doesn't read.
pub(crate) fn lightning_templates(
    source: &ScriptSource,
) -> HashMap<guac_script::Obj, guacamole::lightning::Template> {
    let (Some((dir, ir)), Some(unit)) = (source.extract(), source.level_unit()) else {
        return HashMap::new();
    };
    let path = dir.join(guac_extract::levels::part_path(
        *ir,
        source.level(),
        guac_extract::levels::PARTICLES,
    ));
    match crate::turntable::read_ir::<guac_ir::particle::LevelEmitters>(*ir, &path) {
        Ok(part) => guacamole::lightning::templates(unit, &part),
        Err(why) => {
            warn!(reason = %why, "the level's particles didn't read: no lightning draws");
            HashMap::new()
        }
    }
}

pub(crate) fn install(world: &mut World, part: Part) {
    let source = ScriptSource {
        program: part.program,
        files: part.files,
        order: part.order,
        fighters: part.fighters,
        streams: part.streams,
        stream_ids: part.stream_ids,
        card_streams: part.card_streams,
        walkers: part.walkers,
        left_out: part.left_out,
        layout: part.layout,
        palettes: part.palettes,
        card_palettes: part.card_palettes,
        sounds: part.sounds,
        interface: part.interface,
        level: part.level,
        levels: Arc::new(part.levels.into_iter().collect()),
        extract: part.extract,
        interface_keys: part.interface_keys,
    };
    install_from(world, &source);
    world.insert_resource(source);
    world.insert_resource(ScriptSteps::default());
}

/// A new run's camera: idle until a hero joins it (openspec AG.28), the
/// placements running the camera's level scripts listed so a stop among them
/// hands the view back.
fn fresh_camera(world: &mut World, source: &ScriptSource) {
    world.insert_resource(CameraScripts::default());
    let script_world = world.resource::<ScriptWorld>();
    let placements = source
        .files
        .placed
        .iter()
        .filter(|p| p.script.as_deref().is_some_and(scripts::is_camera_script))
        .filter_map(|p| script_world.handles().get(&p.obj).copied())
        .collect();
    world.insert_resource(CameraPlacements(placements));
}

/// The placements running the camera's level scripts
/// ([`scripts::CAMERA_SCRIPTS`]), by handle.
#[derive(Resource, Debug, Clone, Default)]
pub(crate) struct CameraPlacements(Vec<Handle>);

/// The run from `source`, its entities and an earlier run's gone first: the
/// TV's listing ([`guacamole::scripts::fight_config`]: AH.27's
/// [`scripts::smash_config`], Eruptor's scripts, the pickups, the
/// breakables, AG.60's start scripts, AG.28's camera volumes and activator
/// and AH.28's route, with the first fight's placements, asleep until AH.8's
/// route wakes them, openspec AH.28) with the walkers' (AG.27,
/// [`scripts::with_walkers`]), each of the level's placements with a model
/// the level's palettes part holds given its palette, the camera's scripts
/// idle until a hero joins ([`fresh_camera`]).
fn install_from(world: &mut World, source: &ScriptSource) {
    // The level's own listing (openspec AS.51) with its cutscene objects'
    // definitions (AS.82), the streams' (AS.157) and the card game's
    // scripts (AS.364), the locks whose boards the TV plays (AS.1690) and
    // the walkers', as the disc tests hold it (AS.2955).
    #[allow(unused_mut)]
    let mut config = scripts::tv_config(
        &source.program,
        &source.files,
        source.level_unit(),
        source.level(),
        &source.streams,
        &source.card_streams.unit_list(),
        &source.walkers,
        cfg!(feature = "played-lock-puzzles"),
    );
    // A staged creature and its trigger listed (openspec AS.680, test-hooks
    // builds only).
    #[cfg(feature = "test-hooks")]
    let stage = world.get_resource::<crate::stage::Stage>().cloned();
    #[cfg(feature = "test-hooks")]
    crate::stage::listed(stage.as_ref(), source.level(), &mut config);
    // The interface's members on the model, when the run holds one (AT.9).
    if source.interface.is_some() {
        config = guacamole::interface_host::with_interface(config);
    }
    #[cfg(feature = "unmodel")]
    if let Some(Unmodel(request)) = world.get_resource::<Unmodel>() {
        match take_out(&mut config, request) {
            Ok(name) => info!("{UNMODEL_KEY}: {name} taken out of the run's registry"),
            Err(why) => tracing::error!("{UNMODEL_KEY}: {why}; the run installed unchanged"),
        }
    }
    scripts::install_with(
        world,
        source.program.clone(),
        &source.files,
        &source.order,
        config,
    );
    fresh_camera(world, source);
    let Some(level) = source.level_unit() else {
        return;
    };
    let mut script_world = world.resource_mut::<ScriptWorld>();
    // The streams whose placements join once the save is in (openspec
    // AS.157, `ship_parts::start`).
    script_world.ship_parts.units = source.streams.clone();
    script_world.ship_parts.ids = source.stream_ids.clone();
    // The card game's streams, each joining as a script asks for it
    // (openspec AS.364).
    script_world.card_streams = guacamole::card_game::CardStreams::fresh(&source.card_streams);
    // A build named for it plays the game on the TV (openspec AS.367's first
    // rung, off by default, with `test-hooks`); one without answers a yes as a
    // quit.
    #[cfg(feature = "played-card-games")]
    script_world.card_streams.play_games();
    // A build named for it plays the lock puzzles its listing names
    // (openspec AS.1690, off by default, with `test-hooks`); one without
    // lists no lock.
    #[cfg(feature = "played-lock-puzzles")]
    script_world.lock_puzzles.play();
    // The hand select's page waits for the TV's own (openspec AS.555,
    // `crate::card_screens`); on a run that plays no game it never comes up.
    script_world.card_streams.answer_hands_on_screen();
    // The sounds its starts play (openspec AR.9).
    if let Some(s) = &source.sounds {
        script_world.set_sounds(s.book.clone(), s.stems.clone());
    }
    // A fresh copy of the interface's model (openspec AT.9).
    if let Some(i) = &source.interface {
        script_world.set_interface(i.keeper.clone());
    }
    // Where a static prop's attach nodes stand (the au-chests review).
    script_world.set_origin_nodes(origin_nodes(source));
    // The level's lightning emitters (openspec AS.700).
    script_world.set_lightning(lightning_templates(source));
    // What a script's request is held against (openspec AS.15), and whose
    // own people its placements are (AS.176).
    script_world.set_levels(source.levels.clone());
    script_world.set_level(source.level());
    // The level end's movie, which the TV plays before the level it names
    // (openspec AS.19, `crate::movies`).
    script_world.plays_movies = true;
    // And its completion screen, which the TV shows until a continue
    // (openspec AU.5, `crate::completion`).
    script_world.sequence.shows_completion = true;
    // Chapter 1's first fight and goats by their names (another level's
    // placements so named are its own: AS.51); another level's first
    // encounter, where the TV runs one (AS.54).
    if source.chapter_1() {
        script_world.walk_first_fight(level);
        script_world.walk_goats(level);
    }
    for e in scripts::encounters(source.level())
        .filter(|e| !guacamole::level_210::held_off_tv(source.level(), e))
    {
        let (walked, templates) = script_world.walk_encounter(level, e);
        info!(level = %source.level(), walked, templates, "the level's encounter walks");
    }
    #[cfg(feature = "test-hooks")]
    crate::stage::walked(stage.as_ref(), source.level(), level, &mut script_world);
    for p in source
        .files
        .placed
        .iter()
        .filter(|p| p.obj.unit == level || source.streams.contains(&p.obj.unit))
    {
        // Its lengths, kinds, loops and names, as the headless runs set
        // them (openspec AS.442: the TV set the lengths alone, so a
        // person's additive look clips were laid over as whole poses).
        if let Some(model) = &p.model
            && let Some(palette) = source.palettes.iter().find(|x| &x.owner == model)
        {
            script_world.set_script_palette(p.obj, palette);
        }
        if p.model
            .as_deref()
            .is_some_and(guacamole::hands::camera_rig_model)
        {
            script_world.set_rig(p.obj);
        }
    }
    // The card game's templates' (openspec AS.483): the board times its
    // flips by their clips.
    if !source.card_palettes.is_empty() {
        let set = guacamole::level_scripts::set_unit_palettes(
            &mut script_world,
            &source.files,
            &source.card_streams.unit_list(),
            &source.card_palettes,
        );
        info!(set, "the card game's templates' palettes");
    }
    // The level's music waits for its sounds (openspec AR.23).
    hold_music(world, source, level);
    // Its intro waits for a hero (openspec AS.47).
    if let Some(intro) = scripts::intro(source.level()) {
        let held = world.resource_scope::<ScriptRuntime, _>(|world, mut runtime| {
            let mut script_world = world.resource_mut::<ScriptWorld>();
            scripts::hold_intro(
                &mut runtime.vm,
                &mut script_world,
                &source.files,
                level,
                intro,
            )
        });
        if held {
            info!(level = %source.level(), "the level's intro waits for a hero");
        }
    }
}

/// [`scripts::hold_music_while`] on the run just installed, logged: the
/// level's music waits for its sounds only while they're on their way
/// ([`crate::level::sounds_coming`], openspec AR.30: a first run's chapter
/// 1, handed over ahead of its sounds stage). A level past chapter 1 brings
/// its sounds with it (AR.30); one whose sounds aren't coming runs silent
/// from its start, never waiting for good (AR.27).
fn hold_music(world: &mut World, source: &ScriptSource, level: u16) {
    let coming = crate::level::sounds_coming(world.get_resource());
    let music = world.resource_scope::<ScriptRuntime, _>(|world, mut runtime| {
        let mut script_world = world.resource_mut::<ScriptWorld>();
        scripts::hold_music_while(
            &mut runtime.vm,
            &mut script_world,
            &source.files,
            level,
            coming,
        )
    });
    log_music(music);
}

/// What [`scripts::hold_music`] did, logged: at the install and when the
/// sounds part lands after it (AR.21's read again).
pub(crate) fn log_music(music: scripts::Music) {
    match music {
        scripts::Music::Waits(held) => {
            info!(held, "the level's music waits for its sounds")
        }
        scripts::Music::Starts(released) => {
            info!(released, "the level's music starts with its sounds")
        }
        scripts::Music::Silent(released) => {
            info!(
                released,
                "the level's music runs silent: its sounds aren't coming"
            )
        }
        scripts::Music::Runs => {}
    }
}

/// The run installed again from its part: what leaving the level does, the
/// level's next entry a fresh start, every figure's stored data (its health
/// kept across a swap, AH.62) gone with the level, as a level change clears
/// the portal manager's.
pub(crate) fn reinstall(world: &mut World) {
    let Some(source) = world.get_resource::<ScriptSource>().cloned() else {
        return;
    };
    install_from(world, &source);
    world.insert_resource(ScriptSteps::default());
    info!("the scripts installed again for the level's next entry");
}

/// The steps a run makes before a hero's file joins it: the init chain's
/// two, as AH.17's headless runs make them (the portal's loaded objects are
/// set by then). The run on the portal view has made them long before the
/// first hero comes in, and a swap's next hero joins the run the last one
/// left (openspec AH.105).
pub(crate) const INIT_STEPS: u64 = 2;

/// Where a hero's join is.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Join {
    /// Placed and in: his file's placements join at the next step once the
    /// run has made [`INIT_STEPS`].
    Asked,
    /// His file's placements in; his minion's entry begins at the next step.
    Requested,
    /// His entry beam runs (openspec AH.224, [`scripts::join_enter`]): his
    /// minion activates as its column lands. Until then he's drawn nowhere.
    Entering,
    /// His scripts run as this placement.
    Joined(PlacementId),
    /// His scripts don't run: why. He walks on AG.16's controller
    /// (stand-in ledger: `walker`).
    Off(String),
}

impl Join {
    /// His minion hasn't come in yet: asked, requested or his entry beam
    /// running. He's drawn nowhere (openspec AH.224: the original's minion
    /// is in the world from his activation on), and a replacement goes up
    /// to drop onto his place only once he's in (AG.100).
    pub(crate) fn pending(&self) -> bool {
        matches!(self, Join::Asked | Join::Requested | Join::Entering)
    }

    pub(crate) fn name(&self) -> &'static str {
        match self {
            Join::Asked => "asked",
            Join::Requested => "requested",
            Join::Entering => "entering",
            Join::Joined(_) => "joined",
            Join::Off(_) => "off",
        }
    }
}

/// The hero whose scripts join the run: his load file, his file's unit, his
/// palette (each slot's clip, which his scripts' sequences play and the TV
/// draws), what poses his attach nodes and his join.
#[derive(Component, Debug, Clone)]
pub(crate) struct HeroRun {
    pub(crate) load_file: String,
    pub(crate) unit: u16,
    pub(crate) palette: Option<Arc<Palette>>,
    /// What his skinned spawns play (openspec AU.37): given his templates
    /// with his palette, at his join.
    pub(crate) rigs: Option<Arc<guac_ir::spawn::SpawnRigs>>,
    /// Where what hangs on his static spawns stands (openspec AS.661):
    /// added to the run's origin nodes at his join.
    pub(crate) spawn_nodes: Option<SpawnOrigins>,
    /// None when his attach nodes didn't read: every node at his pivot.
    pub(crate) rig: Option<HandRig>,
    pub(crate) join: Join,
    /// The portal slot his figure stands in: its values make his tag's words.
    pub(crate) slot: SlotIndex,
    /// His figure's tag data once his scripts join holding it (AH.23), and
    /// the generation its words were made under.
    pub(crate) figure: Option<(Value, i64)>,
    /// Steps his activation has waited on his figure's saved hat loading
    /// into his slot (openspec AS.2686, [`guacamole::treasure::
    /// load_hat_before_spawn`]).
    pub(crate) hat_wait: u32,
    /// Where his numbers are from (AG.27): a measured walker's scripts
    /// write the numbers he already carries, a scripted walker's are all he
    /// has.
    pub(crate) origin: Origin,
    /// The `CollisionInfo` his solid is built from, before his scale: the
    /// disc's until his setup has run, then his scripts' (AG.170); his solid,
    /// his scale and his drawn model's are his scripts' alone (AH design
    /// decision 5), taken from the VM ([`apply_scripted_solid`]).
    pub(crate) shape: SolidInfo,
    /// The scale his solid and his drawn model stand at now.
    pub(crate) scale: f32,
    /// His drawn model's root, which that scale sets.
    pub(crate) root: Option<Entity>,
    /// The last whole `movement parameters` his scripts held while he was
    /// joined: what a fall-back walks him on when his attack swapped them
    /// for a set of its own just before it stopped (Sunburn's teleport
    /// leaves one holding only its knockback resistance; the au-fighters
    /// review).
    pub(crate) movement: Option<Movement>,
}

#[cfg(test)]
impl HeroRun {
    /// A run for `load_file` in `slot` at `join`, on Eruptor's shape: the
    /// play tests' stand-in for one [`ask_join`] made.
    pub(crate) fn for_test(load_file: &str, slot: SlotIndex, join: Join) -> Self {
        HeroRun {
            load_file: load_file.to_owned(),
            unit: 0,
            palette: None,
            rigs: None,
            spawn_nodes: None,
            rig: None,
            join,
            slot,
            figure: None,
            hat_wait: 0,
            origin: walkers::Origin::Measured,
            shape: guac_motion::tuning::ERUPTOR_SHAPE,
            scale: 1.0,
            root: None,
            movement: None,
        }
    }
}

/// A walker whose scripts didn't run through (AG.27): he keeps his card,
/// the reason listed. [`crate::play`] takes him out of the level.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeepsCard(pub(crate) String);

/// What poses his attach nodes (AH.50): his model (its skeleton and idle),
/// his locomotion's other clips, his model's attach list and his scale.
#[derive(Debug, Clone)]
pub(crate) struct HandRig {
    pub(crate) model: Arc<Model>,
    pub(crate) clips: Arc<HeroClips>,
    pub(crate) nodes: Arc<AttachNodes>,
    pub(crate) scale: f32,
}

/// A character's static spawns' attach nodes on their origins, by model
/// path (openspec AS.661, [`scripts::spawn_origin_nodes`]).
pub(crate) type SpawnOrigins = Arc<HashMap<String, Vec<guacamole::script_engine::NodePose>>>;

/// What a hero's own archive gives the run past his body at his join: his
/// skinned spawns' clips (openspec AU.37) and his static spawns' attach
/// nodes (AS.661).
#[derive(Debug, Clone, Default)]
pub(crate) struct Spawns {
    pub(crate) rigs: Option<Arc<guac_ir::spawn::SpawnRigs>>,
    pub(crate) nodes: Option<SpawnOrigins>,
}

/// Asks for `hero`'s scripts to join the run, if the part holds his file;
/// true when they will (he then walks and attacks on them, [`ScriptedHero`]):
/// a fighter (Eruptor) or a walker (AG.27), whose attack buttons reach his
/// scripts as Eruptor's do since openspec AU.1.
pub(crate) fn ask_join(
    commands: &mut Commands,
    hero: Entity,
    walk: &walkers::Walk,
    palette: Option<Arc<Palette>>,
    spawns: Spawns,
    rig: Option<HandRig>,
    source: Option<&ScriptSource>,
    slot: SlotIndex,
    root: Option<Entity>,
) -> bool {
    let load_file = walk.load_file.as_str();
    let found = source.and_then(|s| {
        s.fighter(load_file).or_else(|| match s.walks(load_file) {
            Ok(Some(_)) => s.walker(load_file).map(|w| w.unit),
            _ => None,
        })
    });
    let Some(unit) = found else {
        info!(
            load_file,
            "his scripts aren't in the level's part: he walks on the stand-in, his attack buttons do nothing"
        );
        return false;
    };
    commands.entity(hero).insert((
        HeroRun {
            load_file: load_file.to_owned(),
            unit,
            palette,
            rigs: spawns.rigs,
            spawn_nodes: spawns.nodes,
            rig,
            join: Join::Asked,
            slot,
            figure: None,
            hat_wait: 0,
            origin: walk.origin,
            shape: walk.shape,
            scale: walk.scale,
            root,
            movement: None,
        },
        ScriptedHero,
    ));
    info!(load_file, unit, "his scripts join at the next step");
    true
}

/// What the scripts reach that the TV's entities own (decision 21): the
/// heroes' controllers on their entities, Avian's side of the seam, the
/// follow camera's view as the step before left it, and which body in the
/// seam each standing prop is (openspec AH.27: a breakable's solid is its
/// placement to the scripts, as the headless runs map it).
pub(crate) struct TvEngine<'a, 'w, 's> {
    heroes: &'a mut Query<'w, 's, (Entity, &'static mut HeroBody)>,
    seam: &'a dyn PhysicsSeam,
    view: f32,
    props: &'a [(Handle, BodyId)],
}

impl<'a, 'w, 's> TvEngine<'a, 'w, 's> {
    /// Over the heroes' controllers, Avian's side of the seam, the view's
    /// heading and the standing props ([`standing_props`]).
    pub(crate) fn new(
        heroes: &'a mut Query<'w, 's, (Entity, &'static mut HeroBody)>,
        seam: &'a dyn PhysicsSeam,
        view: f32,
        props: &'a [(Handle, BodyId)],
    ) -> Self {
        Self {
            heroes,
            seam,
            view,
            props,
        }
    }
}

/// Each prop standing with its solid in Avian's world, as its placement's
/// handle and its body: the level's file's placements by their object; then
/// the heroes' and the creatures' bodies the TV keeps there
/// ([`crate::creatures`], openspec AH.25).
pub(crate) fn standing_props(
    level: &Level,
    world: &ScriptWorld,
    source: Option<&ScriptSource>,
) -> Vec<(Handle, BodyId)> {
    let Some(unit) = source.and_then(ScriptSource::level_unit) else {
        return world.embodied.clone();
    };
    level
        .standing_bodies()
        .into_iter()
        .filter_map(|(index, body)| {
            world
                .handles()
                .get(&Obj { unit, index })
                .map(|&h| (h, body))
        })
        .chain(world.embodied.iter().copied())
        .collect()
}

impl Engine for TvEngine<'_, '_, '_> {
    fn hero(&mut self, h: Handle) -> Option<&mut Hero> {
        let e = Entity::try_from_bits(h)?;
        self.heroes
            .get_mut(e)
            .ok()
            .map(|(_, b)| &mut b.into_inner().hero)
    }
    fn heroes(&self) -> Vec<Handle> {
        self.heroes.iter().map(|(e, _)| e.to_bits()).collect()
    }
    fn seam(&self) -> &dyn PhysicsSeam {
        self.seam
    }
    fn view_heading(&self) -> f32 {
        self.view
    }
    fn pad(&self, _: usize) -> Pad {
        Pad::default()
    }
    fn body(&self, actor: Handle) -> Option<BodyId> {
        body_of(self.props, actor)
    }
    fn actor_of(&self, body: BodyId) -> Option<Handle> {
        actor_of(self.props, body)
    }
}

/// The body a standing prop's placement is, in [`standing_props`]' list.
pub(crate) fn body_of(props: &[(Handle, BodyId)], actor: Handle) -> Option<BodyId> {
    props.iter().find(|(h, _)| *h == actor).map(|(_, b)| *b)
}

/// The placement a standing prop's body is, in [`standing_props`]' list.
pub(crate) fn actor_of(props: &[(Handle, BodyId)], body: BodyId) -> Option<Handle> {
    props.iter().find(|(_, b)| *b == body).map(|(h, _)| *h)
}

/// The steps the run has made since it was installed, for the log.
#[derive(Resource, Debug, Default)]
pub(crate) struct ScriptSteps {
    /// Started sequences (a [`ScriptWorld::start_count`]) and clones
    /// already logged.
    started: (usize, usize),
    clones: HashSet<Handle>,
    gone: HashSet<Handle>,
    /// The clones made while a clip his scripts started once he'd joined
    /// played on him: his attacks' (a throw's ball, an eruption's lava), not
    /// the level's or his join's, which plays his arrival's clip on him
    /// while it spawns his helpers (Eruptor's `009_LavaCollider` draws the
    /// original's invisible `design_inviso.mdl`).
    attacks: HashSet<Handle>,
    /// The hero's clips playing, by index into the started sequences, with
    /// their slots and whether each started once he'd joined: logged as
    /// ended once played out or stopped.
    playing: Vec<(usize, u32, bool)>,
}

/// One step of the run as `/api/_test/tv/scripts` hands it out (AH.24):
/// the attacks the first player's pad held, what the scripts started on the
/// hero, what they spawned and what they took off.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub(crate) struct ScriptStep {
    /// The log's step, from 1, counting on across the run's installs
    /// (the level left and entered again).
    pub step: u64,
    pub actions: [bool; 4],
    /// The hero's join: `asked`, `requested`, `entering` (his entry beam
    /// running, openspec AH.224), `joined` or `off`; none without a hero.
    pub join: Option<&'static str>,
    /// Clips started on the hero this step: palette slot, length (s at
    /// 100 %) and rate (percent).
    pub started: Vec<Started>,
    /// The palette slots of his clips that played out (or were stopped)
    /// over this step's engine frame.
    pub ended: Vec<u32>,
    /// Clones made this step, by their template's name, where.
    pub spawned: Vec<Spawned>,
    /// Clones taken off this step.
    pub gone: Vec<Spawned>,
    /// Scripts play mode stopped this step.
    pub stopped: Vec<String>,
    /// When the step ran, on the frame log's clock (`/api/_test/tv/frames`,
    /// the TV's real time), and how long its scripts took on the frame's
    /// thread (the activity rule, the slides, the player loop, the join and
    /// every placement's tick), both ms (openspec AH.27: a long frame told
    /// apart from a long step).
    pub at_ms: f64,
    pub took_ms: f64,
    /// How long the engine's frame after it took (the sequences, what the
    /// scripts threw moved through the seam), ms.
    pub advance_ms: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Started {
    pub slot: u32,
    pub length: f32,
    pub rate: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Spawned {
    pub name: String,
    pub at: [f32; 3],
}

/// Steps the log keeps: over half an hour at 60 a second.
const STEPS_KEPT: usize = 120_000;

/// The run's steps, shared with `/api/_test/tv/scripts`.
#[derive(Resource, Clone, Default)]
pub(crate) struct ScriptLog(pub(crate) Arc<Mutex<std::collections::VecDeque<ScriptStep>>>);

impl ScriptLog {
    fn push(&self, step: ScriptStep) {
        let mut log = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if log.len() == STEPS_KEPT {
            log.pop_front();
        }
        log.push_back(step);
    }

    /// The last step logged; 0 with none.
    pub(crate) fn last(&self) -> u64 {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .back()
            .map_or(0, |s| s.step)
    }

    /// The steps logged after `since` (the newest's number and how many)
    /// and their time on the frame's thread, the step's and the engine's
    /// frame after it, ms (AG.288's slow frames); read from the newest back.
    pub(crate) fn work_since(&self, since: u64) -> (u64, usize, f64) {
        let log = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let last = log.back().map_or(since, |s| s.step.max(since));
        let (n, ms) = log
            .iter()
            .rev()
            .take_while(|s| s.step > since)
            .fold((0, 0.0), |(n, ms), s| {
                (n + 1, ms + s.took_ms + s.advance_ms)
            });
        (last, n, ms)
    }

    /// The steps after `since`, oldest first.
    pub(crate) fn since(&self, since: u64) -> Vec<ScriptStep> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|s| s.step > since)
            .cloned()
            .collect()
    }
}

/// The run on the TV ([`guacamole::frame`]'s sets): its step in
/// [`Frame::Scripts`], the engine's frame and the clones' draws in
/// [`Frame::Actors`] after the hero's, his hands in [`Frame::Hands`].
pub(crate) struct HeroScriptsPlugin;

impl Plugin for HeroScriptsPlugin {
    fn build(&self, app: &mut App) {
        guacamole::frame::ensure(app);
        app.init_resource::<ScriptLog>()
            .add_systems(
                FixedUpdate,
                (
                    (step_scripts, apply_scripted_solid)
                        .chain()
                        .in_set(Frame::Scripts),
                    (advance_scripts, retire_clones, draw_clones)
                        .chain()
                        .in_set(Frame::Actors),
                    pick_gaits
                        .in_set(Frame::Locomotion)
                        .before(crate::hero::step_gaits),
                    pose_hands.in_set(Frame::Hands),
                )
                    .run_if(resource_exists::<ScriptRuntime>)
                    .run_if(resource_exists::<ScriptWorld>),
            )
            .add_systems(
                Update,
                (
                    set_asked_health.run_if(resource_exists::<AskedHealth>),
                    set_asked_experience.run_if(resource_exists::<AskedExperience>),
                ),
            );
        #[cfg(all(feature = "test-hooks", feature = "played-card-games"))]
        app.add_systems(Update, ask_card_quit.run_if(resource_exists::<ScriptWorld>));
        #[cfg(all(feature = "test-hooks", feature = "played-card-games"))]
        app.add_systems(
            Update,
            ask_card_starters
                .run_if(resource_exists::<ScriptWorld>)
                .run_if(resource_exists::<ScriptRuntime>),
        );
    }
}

/// A scripted walker's solid and scale are his scripts' alone (AH design
/// decision 5; AG.27, AG.170): while they run, his solid is built from the
/// `CollisionInfo` his actor holds once his setup has run, at his actor's
/// scale, again the step either changes ([`walkers::rebuilt`]), and that
/// scale is the one his drawn model stands at and his hands are posed at
/// ([`pose_hands`], AG.181: they stood at 1.0 while he was drawn at his
/// scripts' 1.2). A scale that isn't a uniform one (a script setting one
/// axis) leaves his solid and hands as they were and is drawn per axis
/// (openspec AS.444); a measured walker's solid and scale stay the
/// measured ones. Off his scripts (his join failing, or AH.151's fall-back)
/// nothing rebuilds them: he stands on what they last set.
pub(crate) fn apply_scripted_solid(
    world: Res<ScriptWorld>,
    runtime: Res<ScriptRuntime>,
    seam: AvianSeam,
    mut heroes: Query<(Entity, &mut HeroRun, &mut HeroBody)>,
    mut transforms: Query<&mut Transform>,
) {
    for (e, mut run, mut body) in &mut heroes {
        let held = match run.join {
            Join::Joined(m) if runtime.vm.set_up(m) => walkers::Held::SetUp,
            Join::Joined(_) => walkers::Held::BeforeSetup,
            Join::Off(_) => walkers::Held::Off,
            Join::Asked | Join::Requested | Join::Entering => continue,
        };
        if run.origin != Origin::Scripts {
            continue;
        }
        let Some(a) = world.actor(e.to_bits()) else {
            continue;
        };
        // His drawn model takes each axis his set-up scripts write (openspec
        // AS.444: Ninjini squeezed into her bottle); his solid and hands
        // stay at the uniform scale below.
        if held == walkers::Held::SetUp
            && let Some(root) = run.root
            && let Ok(mut t) = transforms.get_mut(root)
        {
            let want = guacamole::props::hero_drawn_scale(a.scale, run.scale);
            if t.scale != want {
                t.scale = want;
            }
        }
        // The bench's rule too (openspec AS.1872): the one function.
        let mut solid = walkers::HeroSolid {
            origin: run.origin,
            shape: run.shape,
            scale: run.scale,
        };
        let HeroBody { hero, exclude, .. } = &mut *body;
        let Some(taken) = walkers::take_scripts_solid(&mut solid, hero, a, held, &seam, exclude)
        else {
            continue;
        };
        let next = taken.rebuilt;
        if next.shape != taken.from.shape {
            info!(
                load_file = %run.load_file,
                width = next.shape.width,
                height = next.shape.height,
                length = next.shape.length,
                kind = ?next.shape.kind,
                "his scripts set his solid"
            );
        }
        run.shape = next.shape;
        if let Some(out) = taken.out
            && out != guac_motion::hero::PushOut::Clear
        {
            // A new solid can start inside a wall the last one only touched
            // (AG.289; stand-in ledger: `set-down`).
            info!(load_file = %run.load_file, ?out, "his solid set in a wall: taken out of it");
        }
        if (next.scale - run.scale).abs() < 1e-6 {
            continue;
        }
        info!(load_file = %run.load_file, from = run.scale, to = next.scale, "his scripts set his scale");
        run.scale = next.scale;
        if let Some(rig) = run.rig.as_mut() {
            rig.scale = next.scale;
        }
        if let Some(root) = run.root
            && let Ok(mut t) = transforms.get_mut(root)
        {
            t.scale = Vec3::splat(next.scale);
        }
    }
}

/// AH.62's test hook (`test-hooks` builds): a health asked for over `POST
/// /api/_test/tv/health`, set where the joined hero's scripts hold it in the
/// frame's `Update` (after its fixed steps, so the next frame's read it),
/// doing a bite's work as AH.11's `swap1` poked the original's hero to 200;
/// 0 a killing bite's (AH.26), with no death sequence: the TV's backstop
/// takes him out ([`crate::play::DEFEAT_BACKSTOP`]).
#[derive(Resource, Clone, Default)]
pub(crate) struct AskedHealth(pub(crate) Arc<Mutex<Option<i32>>>);

/// The most a health asked for may be: past any figure's full health at
/// the level cap (AH.2).
const HEALTH_ASKED_MAX: i32 = 99_999;

/// The route's body; its range is the route's to check.
#[derive(serde::Deserialize)]
struct HealthBody {
    health: i32,
}

/// `POST /api/_test/tv/health` (`{"health": 200}`): 202 with it kept for
/// the next frame; 400, keeping nothing, for a health outside 0 to 99,999
/// or any other body. Generic so a test needs no `AppState`.
pub(crate) fn health_routes<S: Clone + Send + Sync + 'static>(
    asked: &AskedHealth,
) -> axum::Router<S> {
    use axum::extract::rejection::JsonRejection;
    let asked = asked.0.clone();
    axum::Router::new().route(
        "/api/_test/tv/health",
        axum::routing::post(move |body: Result<axum::Json<HealthBody>, JsonRejection>| {
            let kept = match body {
                Ok(axum::Json(b)) if (0..=HEALTH_ASKED_MAX).contains(&b.health) => {
                    *asked.lock().unwrap_or_else(|e| e.into_inner()) = Some(b.health);
                    true
                }
                _ => false,
            };
            async move {
                if kept {
                    axum::http::StatusCode::ACCEPTED
                } else {
                    axum::http::StatusCode::BAD_REQUEST
                }
            }
        }),
    )
}

/// A played card game's quit asked over `POST /api/_test/tv/card_quit`
/// (openspec AS.367's first rung): a build with `test-hooks` and
/// `played-card-games` alone.
#[cfg(all(feature = "test-hooks", feature = "played-card-games"))]
static CARD_QUIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `POST /api/_test/tv/card_quit`: 202, the game quit through the board's
/// own confirm at the next step ([`guacamole::card_game::quit`]).
#[cfg(all(feature = "test-hooks", feature = "played-card-games"))]
pub(crate) fn card_quit_routes<S: Clone + Send + Sync + 'static>() -> axum::Router<S> {
    axum::Router::new().route(
        "/api/_test/tv/card_quit",
        axum::routing::post(|| async {
            CARD_QUIT.store(true, std::sync::atomic::Ordering::SeqCst);
            axum::http::StatusCode::ACCEPTED
        }),
    )
}

/// The quit [`card_quit_routes`] asked, handed to the run's card game.
#[cfg(all(feature = "test-hooks", feature = "played-card-games"))]
fn ask_card_quit(mut world: ResMut<ScriptWorld>) {
    if CARD_QUIT.swap(false, std::sync::atomic::Ordering::SeqCst) {
        info!("a card game's quit asked over the test hook");
        world.card_streams.ask_quit();
    }
}

/// The starter stones asked over `POST /api/_test/tv/card_starters`
/// (openspec AS.675): a build with `test-hooks` and
/// `played-card-games` alone.
#[cfg(all(feature = "test-hooks", feature = "played-card-games"))]
static CARD_STARTERS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `POST /api/_test/tv/card_starters`: 202, the starter stones collected
/// into the run's save at the next step through the scripts' own collection
/// write ([`guacamole::card_game::give_starter_stones`]). Stones only: no
/// game is counted won.
#[cfg(all(feature = "test-hooks", feature = "played-card-games"))]
pub(crate) fn card_starter_routes<S: Clone + Send + Sync + 'static>() -> axum::Router<S> {
    axum::Router::new().route(
        "/api/_test/tv/card_starters",
        axum::routing::post(|| async {
            CARD_STARTERS.store(true, std::sync::atomic::Ordering::SeqCst);
            axum::http::StatusCode::ACCEPTED
        }),
    )
}

/// The starter stones [`card_starter_routes`] asked, collected.
#[cfg(all(feature = "test-hooks", feature = "played-card-games"))]
fn ask_card_starters(
    mut commands: Commands,
    mut runtime: ResMut<ScriptRuntime>,
    mut world: ResMut<ScriptWorld>,
) {
    if !CARD_STARTERS.swap(false, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let ScriptRuntime { vm, generator, .. } = &mut *runtime;
    let mut spawn =
        |template: Value| -> Handle { commands.spawn(ScriptClone(template)).id().to_bits() };
    let mut engine = guacamole::script_engine::NoEngine;
    let mut host = WorldHost {
        world: &mut world,
        engine: &mut engine,
        generator,
        spawn: &mut spawn,
    };
    match guacamole::card_game::give_starter_stones(vm, &mut host) {
        Ok(true) => info!("the starter stones given over the test hook"),
        Ok(false) => warn!("the starter stones asked with no game systems running"),
        Err(h) => warn!(%h, "the starter stones' write stopped"),
    }
}

/// The health [`AskedHealth`] holds, set on the hero whose scripts joined;
/// with none joined it's dropped with a warning.
fn set_asked_health(
    asked: Res<AskedHealth>,
    runtime: Option<ResMut<ScriptRuntime>>,
    runs: Query<&HeroRun>,
) {
    let Some(health) = asked.0.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return;
    };
    let joined = runs.iter().find_map(|r| match r.join {
        Join::Joined(m) => Some(m),
        _ => None,
    });
    let set = match (joined, runtime) {
        (Some(minion), Some(mut rt)) => scripts::set_health(&mut rt.vm, minion, health),
        _ => false,
    };
    if set {
        info!(health, "his health set over the test hook");
    } else {
        warn!(
            health,
            "no hero whose scripts run to take the health asked for"
        );
    }
}

/// AH.26's experience hook (`test-hooks` builds): an experience asked for
/// over `POST /api/_test/tv/experience`, written into the joined hero's
/// figure's words in the frame's `Update` (the next step reads it back onto
/// his slot and his row, AH.23), as AH.11's oracle runs wrote a figure's at
/// a pause: what takes him to a level-up or the cap with orbs on the TV.
#[derive(Resource, Clone, Default)]
pub(crate) struct AskedExperience(pub(crate) Arc<Mutex<Option<u32>>>);

/// The most experience asked for: past the cap and the figure's two areas.
const EXPERIENCE_ASKED_MAX: u32 = 99_999;

#[derive(serde::Deserialize)]
struct ExperienceBody {
    xp: u32,
}

/// `POST /api/_test/tv/experience` (`{"xp": 999}`): 202 with it kept for
/// the next frame; 400, keeping nothing, for one past 99,999 or any other
/// body. Generic so a test needs no `AppState`.
pub(crate) fn experience_routes<S: Clone + Send + Sync + 'static>(
    asked: &AskedExperience,
) -> axum::Router<S> {
    use axum::extract::rejection::JsonRejection;
    let asked = asked.0.clone();
    axum::Router::new().route(
        "/api/_test/tv/experience",
        axum::routing::post(
            move |body: Result<axum::Json<ExperienceBody>, JsonRejection>| {
                let kept = match body {
                    Ok(axum::Json(b)) if b.xp <= EXPERIENCE_ASKED_MAX => {
                        *asked.lock().unwrap_or_else(|e| e.into_inner()) = Some(b.xp);
                        true
                    }
                    _ => false,
                };
                async move {
                    if kept {
                        axum::http::StatusCode::ACCEPTED
                    } else {
                        axum::http::StatusCode::BAD_REQUEST
                    }
                }
            },
        ),
    )
}

fn set_asked_experience(
    asked: Res<AskedExperience>,
    runtime: Option<ResMut<ScriptRuntime>>,
    source: Option<Res<ScriptSource>>,
    runs: Query<&HeroRun>,
) {
    let Some(xp) = asked.0.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return;
    };
    let data = runs.iter().find_map(|r| match (&r.join, r.figure) {
        (Join::Joined(_), Some((data, _))) => Some(data),
        _ => None,
    });
    let layout = source.as_deref().and_then(|s| s.layout.as_ref());
    let set = match (data, layout, runtime) {
        (Some(data), Some(layout), Some(mut rt)) => {
            figure::write_experience(&mut rt.vm, layout, data, xp)
        }
        _ => false,
    };
    if set {
        info!(xp, "his figure's experience set over the test hook");
    } else {
        warn!(
            xp,
            "no joined hero with his figure's words to take the experience asked for"
        );
    }
}

/// The heading the TV's view looked along as the step before left it
/// (the camera's scripts' or the chain's, openspec AG.28); 0 with none.
pub(crate) fn view_heading(cameras: &Query<&FollowCamera>) -> f32 {
    cameras.iter().next().map_or(0.0, |f| f.drawn.heading())
}

/// Where the activity rule (openspec AH.27, AG.7's rule as the headless
/// runs apply it) measures from as a step begins: the pivots of the heroes
/// in (a join asked, requested or beaming in isn't: [`Join::pending`]);
/// with none in, where the last one came off once the level has had one
/// (AH.280), else `start`, where the first stands from the level's first
/// frame ([`crate::level::Level::wakes_from`]). A level whose opening adds
/// him gives none: before he's in nothing wakes by its range (openspec
/// AS.3420: 206's opening adds him a step after the load, and its talker
/// 257 ft from the platform, woken by the start, wrote the state its
/// balloonist reads as the opening over before the opening held, so he
/// greeted twice). A take-off lets a step run before the portal's hold stops
/// the clock (the one his deactivation's clean-up ticks in: AH.224's beam,
/// AH.105's helper); measured from the start, it put everything past its
/// range from there to sleep, and a coin asleep for a step left the loot
/// for good. Each hero is measured from where
/// [`ScriptWorld::measured_from`] has him (openspec AS.284: where he is,
/// but held where he was last measured while an unposed camera's rig
/// carries him), given as his handle, his pivot and whether he's hung.
pub(crate) fn activity_from(
    world: &mut ScriptWorld,
    heroes: &[(Handle, Vec3, bool)],
    last_place: Option<Vec3>,
    start: Option<Vec3>,
) -> Vec<Vec3> {
    if !heroes.is_empty() {
        return heroes
            .iter()
            .map(|&(h, pivot, hung)| world.measured_from(h, pivot, hung))
            .collect();
    }
    last_place.or(start).into_iter().collect()
}

/// Whether a join asked or requested goes on this step: not while the
/// game's pause rests the portal (`waits`, [`scripts::join_waits`], openspec
/// AS.1320). An entry beam already running is the beams' own to hold.
fn join_moves(join: &Join, waits: bool) -> bool {
    matches!(join, Join::Asked | Join::Requested) && !waits
}

/// Steps a join's ask is held after it's first asked: none, but in a
/// `test-hooks` build `GUAC_TEST_JOIN_DELAY` (the as-pt29-cards review, to
/// meet the TV's give-back against a loot report's pause, openspec AS.1320).
fn join_delay() -> u64 {
    #[cfg(feature = "test-hooks")]
    {
        static DELAY: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        *DELAY.get_or_init(|| {
            std::env::var("GUAC_TEST_JOIN_DELAY")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0)
        })
    }
    #[cfg(not(feature = "test-hooks"))]
    {
        0
    }
}

/// The attack buttons a step's scripts read: a hero not joined, whose join
/// failed or whose script stopped reads none (`joined`, whether he's on them).
fn attack_buttons(joined: bool, held: [bool; 4]) -> [bool; 4] {
    if joined { held } else { [false; 4] }
}

/// The step's pads into the run: the attacks his (`joined`) alone
/// ([`attack_buttons`]), the accept the player's whoever he is (openspec
/// AS.368: the card loot's reports wait on it while the hero comes back in).
pub(crate) fn feed_pads(
    world: &mut ScriptWorld,
    stick: guac_motion::stick::Stick,
    rest: guacamole::script_engine::PadRest,
    held: [bool; 4],
    joined: bool,
    walking: bool,
) {
    world.read_pads([
        Pad {
            stick,
            actions: attack_buttons(joined, held),
            connected: walking,
        },
        Pad::default(),
    ]);
    // The rest of the walking pad as its attacks: his alone (openspec
    // AS.1840, the war machine's aim, punch and shockwave).
    world.read_pad_rest([
        if joined { rest } else { Default::default() },
        Default::default(),
    ]);
    world.hold_accept([held[0], false]);
    world.hold_cancel([held[2], false]);
}

/// One step of the run, before the hero's (the module docs).
pub(crate) fn step_scripts(
    mut commands: Commands,
    mut runtime: ResMut<ScriptRuntime>,
    mut world: ResMut<ScriptWorld>,
    source: Option<Res<ScriptSource>>,
    mut actions: ResMut<HeroActions>,
    input: Res<HeroInput>,
    pads: Res<LevelPads>,
    seam: AvianSeam,
    cameras: Query<&FollowCamera>,
    mut heroes: Query<(Entity, &'static mut HeroBody)>,
    mut runs: Query<(Entity, &mut HeroRun)>,
    mut steps: Option<ResMut<ScriptSteps>>,
    log: Res<ScriptLog>,
    mut earning: Option<ResMut<Earning>>,
    (level, real, mut camera, camera_placements, play, pad_rest): (
        Res<Level>,
        Res<Time<Real>>,
        ResMut<CameraScripts>,
        Option<Res<CameraPlacements>>,
        Option<Res<crate::play::Play>>,
        Option<Res<HeroRest>>,
    ),
    (mut story, choice, mut waited, mut asked_at): (
        Option<ResMut<crate::story::Story>>,
        Option<Res<crate::level_choice::LevelChoice>>,
        Local<bool>,
        Local<Option<(Entity, u64)>>,
    ),
) {
    let began = std::time::Instant::now();
    let standing: Vec<(Handle, Vec3, bool)> = heroes
        .iter()
        .filter(|(e, _)| runs.get(*e).ok().is_none_or(|(_, r)| !r.join.pending()))
        .map(|(e, b)| (e.to_bits(), b.hero.pivot, b.hero.hung))
        .collect();
    let from = activity_from(
        &mut world,
        &standing,
        play.as_deref().and_then(crate::play::Play::last_place),
        level.wakes_from(),
    );
    runtime.vm.set_activity(&world.activity_at(&from));
    let props = standing_props(&level, &world, source.as_deref());
    let held = actions.take();
    let settled = runs
        .iter()
        .next()
        .is_some_and(|(_, r)| matches!(r.join, Join::Joined(_)));
    let walking = pads.seat().and_then(|s| s.walking()).is_some();
    let view = view_heading(&cameras);
    let run = runs.iter_mut().next();
    let (hero, mut run) = match run {
        Some((e, r)) => (Some(e), Some(r)),
        None => (None, None),
    };
    let ran = runtime.steps;
    // A join waits out a pause that rests the portal (openspec AS.1320).
    let waits = scripts::join_waits(&runtime.vm);
    let pending = run
        .as_deref()
        .is_some_and(|r| matches!(r.join, Join::Asked | Join::Requested));
    if pending && waits != *waited {
        info!(
            waits,
            step = ran,
            "his join and the game's pause: it waits while the pause rests the portal"
        );
    }
    *waited = pending && waits;
    // The step his join was first asked on, for the test hooks' delay.
    let asked_on = match (hero, run.as_deref()) {
        (Some(e), Some(r)) if r.join == Join::Asked => {
            if asked_at.is_none_or(|(h, _)| h != e) {
                *asked_at = Some((e, ran));
            }
            asked_at.map(|(_, at)| at)
        }
        _ => {
            *asked_at = None;
            None
        }
    };
    let held_back = asked_on.is_some_and(|at| ran < at + join_delay());
    let ScriptRuntime {
        vm,
        generator,
        player_loop,
        entry_stopped,
        ..
    } = &mut *runtime;
    let mut spawn =
        |template: Value| -> Handle { commands.spawn(ScriptClone(template)).id().to_bits() };
    let mut engine = TvEngine::new(&mut heroes, &seam, view, &props);
    let mut stopped: Vec<Halt> = Vec::new();
    let mut off: Option<String> = None;
    // The frame's slides, once before any script this step (openspec
    // AH.19), as the original's scripts' updater begins.
    {
        let mut host = WorldHost {
            world: &mut world,
            engine: &mut engine,
            generator,
            spawn: &mut spawn,
        };
        match vm.slide(&mut host) {
            Ok(r) => stopped.extend(r.stopped),
            Err(h) => stopped.push(h),
        }
    }
    // His minion's entry begins at the step after his file's placements
    // joined, before anything of this step: AH.17's order. On a part with
    // the original's entry beam (openspec AH.224) the beam activates him as
    // its column lands, from this step on; on one without, he activates now.
    if let (Some(h), Some(r)) = (hero, run.as_deref_mut())
        && r.join == Join::Requested
        && join_moves(&r.join, waits)
    {
        let handle = h.to_bits();
        let mut host = WorldHost {
            world: &mut world,
            engine: &mut engine,
            generator,
            spawn: &mut spawn,
        };
        // His figure's saved hat into his slot before his spawn, as the
        // original's tag load holds his spawn for it (openspec AS.2686): his
        // spawn's own equip then hangs his and never the last figure's. A
        // load that doesn't finish within its steps lets him in all the same
        // ([`guacamole::treasure::wear_at_join`] puts it on him later); a stop
        // costs the hat alone.
        let hat_ready = match r.figure {
            Some((tag, _)) if r.hat_wait < guacamole::treasure::HAT_BEFORE_SPAWN_STEPS => {
                match guacamole::treasure::load_hat_before_spawn(vm, &mut host, tag) {
                    Ok(true) => true,
                    Ok(false) => {
                        r.hat_wait += 1;
                        false
                    }
                    Err(h) => {
                        warn!(%h, "his saved hat's load before his spawn stopped: he comes in, the hat later");
                        true
                    }
                }
            }
            Some(_) => {
                warn!(
                    steps = r.hat_wait,
                    "his saved hat didn't load before his spawn: he comes in, the hat later"
                );
                true
            }
            None => true,
        };
        if hat_ready {
            match scripts::join_enter(vm, &mut host, handle, entry_stopped.is_none()) {
                Ok(scripts::Entry::Activated(minion)) => {
                    info!(load_file = %r.load_file, ?minion, "his scripts run");
                    r.join = Join::Joined(minion);
                }
                Ok(scripts::Entry::Beam) => {
                    info!(load_file = %r.load_file, "his entry beam drops onto his spot");
                    r.join = Join::Entering;
                }
                Err(h) => off = Some(format!("his minion didn't activate: {h}")),
            }
        }
    }
    // The entry beams each step, as the portal manager's state machine runs
    // them (openspec AH.224): his activates him as its column lands, and runs
    // on after (his element's entry, the clean-up) until it's done.
    if entry_stopped.is_none() && scripts::entry_beam_count(vm).unwrap_or(0) > 0 {
        let waiting = match (hero, run.as_deref()) {
            (Some(h), Some(r)) if r.join == Join::Entering => Some(h.to_bits()),
            _ => None,
        };
        let mut host = WorldHost {
            world: &mut world,
            engine: &mut engine,
            generator,
            spawn: &mut spawn,
        };
        let beams = scripts::entry_beams(vm, &mut host, waiting);
        let r = run.as_deref_mut();
        match (beams, waiting, r) {
            (Ok(Some(minion)), _, Some(r)) => {
                info!(load_file = %r.load_file, ?minion, "his entry beam landed: his scripts run");
                r.join = Join::Joined(minion);
            }
            (Ok(_), ..) => {}
            // His beam stopping before it activated him (a member of his
            // element's entry nothing models): he comes in at once, as a part
            // without the beam has him, with no column.
            (Err(h), Some(waiting), Some(r)) => {
                warn!(%h, load_file = %r.load_file, "his entry beam stopped: he comes in without it");
                *entry_stopped = Some(h);
                match scripts::activate_without_beam(vm, &mut host, waiting) {
                    Ok(minion) => r.join = Join::Joined(minion),
                    Err(h) => off = Some(format!("his minion didn't activate: {h}")),
                }
            }
            (Err(h), ..) => {
                warn!(%h, "an entry beam stopped: the beams run no more in this run");
                *entry_stopped = Some(h);
                if let Err(h) = scripts::clear_entry_beams(vm, &mut host) {
                    warn!(%h, "and its clean-up stopped too");
                }
            }
        }
    }
    let files = source.as_ref().map(|s| &s.files);
    let asked = match (hero, run.as_deref()) {
        (Some(_), Some(r))
            if r.join == Join::Asked
                && ran >= INIT_STEPS
                && join_moves(&r.join, waits)
                && !held_back =>
        {
            Some(r.unit)
        }
        _ => None,
    };
    if let (Some(unit), Some(files)) = (asked, files) {
        let handles = world.handles().clone();
        // His palette on his minion's template: a walker's the one his
        // definition names (AG.27), Eruptor's the one named for him.
        if let Some(r) = run.as_deref()
            && let Some(palette) = &r.palette
            && let Some(template) = source
                .as_ref()
                .and_then(|s| s.walker(&r.load_file))
                .and_then(|w| w.template)
                .or_else(|| {
                    files
                        .placed
                        .iter()
                        .find(|p| p.obj.unit == unit && p.name == r.load_file)
                        .map(|p| p.obj)
                })
        {
            world.set_palette_of(template, palette);
        }
        if let Some(rigs) = run.as_deref().and_then(|r| r.rigs.as_ref()) {
            world.set_rigs(files, unit, rigs);
        }
        // What his scripts hang on his static spawns stands on their nodes
        // (openspec AS.661), not at their pivots.
        if let Some(nodes) = run.as_deref().and_then(|r| r.spawn_nodes.as_ref()) {
            let added = world.add_origin_nodes(nodes);
            info!(added, "his static spawns' attach nodes");
        }
        // The spawn archives' lightning, his among them once his emitters
        // are read (openspec AS.714): his bolt's and the level-up's ends.
        if let Some((emitters, _)) = level.emitters() {
            let named =
                guacamole::lightning::spawn_templates(emitters.values().map(|d| &*d.emitter));
            info!(lightning = named.len(), "the spawn archives' lightning");
            world.set_spawn_lightning(named);
        }
        let mut host = WorldHost {
            world: &mut world,
            engine: &mut engine,
            generator,
            spawn: &mut spawn,
        };
        // His figure's tag on the portal first, so his definition's first
        // tick finds it (AH.23).
        if let Some(r) = run.as_deref_mut() {
            let layout = source.as_ref().and_then(|s| s.layout.as_ref());
            let earner = earning
                .as_deref()
                .and_then(|e| e.slots.get(r.slot.as_usize()))
                .and_then(Option::as_ref);
            match (layout, earner) {
                (Some(layout), Some(e)) => {
                    match figure::put_on_portal(vm, &mut host, layout, &e.tag()) {
                        Ok(data) => {
                            info!(
                                slot = r.slot.display(),
                                xp = e.progress.xp,
                                gold = e.progress.gold,
                                "his figure's tag is on the portal"
                            );
                            r.figure = Some((data, e.progress.generation));
                        }
                        Err(h) => {
                            warn!(%h, "his figure's tag didn't go on the portal: his scripts see none")
                        }
                    }
                }
                (None, _) => {
                    info!("the extract lays out no figure's words: his scripts see no figure")
                }
                (_, None) => warn!(
                    slot = r.slot.display(),
                    "no figure stands in his slot: his scripts see none"
                ),
            }
        }
        match scripts::join_request(vm, &mut host, files, unit, &handles) {
            Ok(added) => {
                info!(
                    unit,
                    placements = added.len(),
                    "his file's placements joined"
                );
                if let Some(r) = run.as_deref_mut() {
                    r.join = Join::Requested;
                }
            }
            Err(h) => off = Some(format!("his file's placements didn't join: {h}")),
        }
    }
    let joined = run.as_deref().and_then(|r| match r.join {
        Join::Joined(m) => Some(m),
        _ => None,
    });
    // His last whole movement parameters, before this step's scripts run:
    // a fall-back's numbers if an attack swaps them out and stops.
    if let (Some(m), Some(r)) = (joined, run.as_deref_mut())
        && let Some(now) = Movement::read(vm, m)
    {
        r.movement = Some(now);
    }
    // The pads after the join, as the headless runs read them. The attack
    // buttons are his scripts' once they run, a walker's as Eruptor's
    // (hero-attacks' Which characters attack, openspec AU.1): a hero not
    // joined yet, or whose join failed or whose script stopped, reads none,
    // so nothing of his file the VM still ticks throws for him.
    let his = joined.is_some() && run.is_some();
    let rest = pad_rest.map(|r| r.0).unwrap_or_default();
    feed_pads(&mut world, input.0.stick, rest, held, his, walking);
    // What the run's log shows of the step: his attacks, as the run reads them.
    let held = attack_buttons(his, held);
    // The walk in the original's order (openspec AH.59, [`guacamole::frame`]):
    // his minion first, then the awake placements as they woke, the player
    // loop's slices (AH.20) in their placements' places, its stretches past
    // the clock once he'd joined before this step, the mover update last.
    // The title's part of the run's start, in the definition's place on the
    // run's first walk (openspec AS.130): what it counts is what the save
    // holds.
    let run_id = world.run();
    let definition = (ran == 0)
        .then(|| guacamole::story_save::definition(vm, &world))
        .flatten();
    if let Some(d) = definition {
        vm.native_first(d);
    }
    let changing = choice
        .as_deref()
        .is_some_and(crate::level_choice::LevelChoice::changing);
    let mut title = |vm: &mut guac_script::Vm, id, host: &mut dyn guac_script::Host| {
        if Some(id) == definition
            && let Some(story) = story.as_deref_mut()
        {
            crate::story::title(story, changing, vm, host, run_id);
        }
        Ok(())
    };
    let mut host = WorldHost {
        world: &mut world,
        engine: &mut engine,
        generator,
        spawn: &mut spawn,
    };
    match player_loop.walk_with(vm, &mut host, settled, &mut stopped, &mut title) {
        Ok(r) => stopped.extend(r.stopped),
        Err(h) => stopped.push(h),
    }
    // The heroes a hit's knock set going this step (openspec AS.1562).
    guacamole::knock::note_knocks(vm, &mut host);
    // A level's end where the host doesn't run the original's (openspec
    // AS.15): a listed cutscene skipped, the level end's level asked for.
    match guacamole::level_end::step(vm, &mut host) {
        Ok(Some(ended)) => info!(?ended, "the level's end"),
        Ok(None) => {}
        Err(h) => stopped.push(h),
    }
    // A puzzle lock's board, in a build that plays them (openspec AS.1690).
    if let Err(h) = guacamole::lock_puzzle::step(vm, &mut host) {
        stopped.push(h);
    }
    // A script's own `Change Level` (openspec AU.6): the hub's way on.
    guacamole::level_switch::step(vm, &mut world);
    world.end_step();
    scripts::add_scripted(vm, &mut world);
    // What his figure's words hold after the step, onto his slot's values
    // under the generation they were made from (AH.23).
    if let (Some(r), Some(layout), Some(earning)) = (
        run.as_deref(),
        source.as_ref().and_then(|s| s.layout.as_ref()),
        earning.as_deref_mut(),
    ) && let Some((data, generation)) = r.figure
        && let Some(mut values) = figure::read(vm, layout, data)
    {
        // The hat his figure wears as the scripts last said it (openspec
        // AS.2105): not in the words the layout reads, so the slot's own is
        // kept until a join or a yes reads it.
        values.hat = guacamole::treasure::saved_hat(&world, data).unwrap_or_else(|| {
            earning
                .slots
                .get(r.slot.as_usize())
                .and_then(Option::as_ref)
                .map_or(0, |e| e.hat)
        });
        // Off the portal under a scene's lock (openspec AS.112) his slot isn't
        // his: what his words hold is his own figure's all the same.
        let lifted = play
            .as_deref()
            .filter(|p| p.lifted())
            .and_then(crate::play::Play::hero_placement);
        match lifted {
            Some((_, _, placement)) => earning.earned_off(placement, values, generation),
            None => earning.earned(r.slot.as_usize(), values, generation),
        };
    }
    runtime.steps += 1;
    // The camera's scripts (openspec AG.28): theirs the view once a hero has
    // joined their run and they place the viewport, the chain's for good once
    // one of them stops in play, and from a hero's fall-back until the next
    // hero joins (AG.190, AG.211).
    let now = camera_state(
        &camera,
        &runtime,
        &mut world,
        camera_placements.as_deref().map_or(&[], |c| &c.0),
        joined.is_some(),
    );
    if now != *camera {
        match &now {
            CameraScripts::On => info!("the camera's scripts have the view"),
            CameraScripts::Stopped(why) => warn!(reason = %why, "the camera's scripts stopped"),
            CameraScripts::HeroOff(_) | CameraScripts::Idle(_) => {}
        }
        *camera = now;
    }
    for h in &stopped {
        warn!(%h, "a script stopped");
    }
    if let Some(m) = joined
        && let Some(h) = runtime.vm.stopped(m)
    {
        off = Some(format!("his script stopped: {h}"));
    }
    if let (Some(e), Some(r), Some(why)) = (hero, run.as_deref_mut(), off) {
        // His setup ran through when his minion's first tick did (STARTUP's);
        // a stop before that is the join's, after it the play's.
        let stage = match joined {
            Some(m) if runtime.vm.set_up(m) => Stage::Playing,
            _ => Stage::Joining,
        };
        // What he does now (AG.27; stand-in ledger: `walker`): Eruptor on
        // the measured numbers he carries; a walker whose script stopped in
        // play on the movement parameters his scripts had written into his
        // description (never his actor's engine numbers, 10,000 ft/s); one
        // whose join never completed keeps his card.
        // His last whole set when the stop's moment holds none (an attack
        // that swapped them for its own, then stopped).
        let movement = joined
            .and_then(|m| Movement::read(&runtime.vm, m))
            .or(r.movement);
        let fallback = match (walkers::fallback(r.origin, stage, &why), movement) {
            (Fallback::OnWhatTheySet, None) => Fallback::Card(format!(
                "{why}; his scripts had set no movement parameters to walk on"
            )),
            (f, _) => f,
        };
        match &fallback {
            Fallback::Stand => {
                warn!(load_file = %r.load_file, reason = %why, "he walks on the stand-in now; his attack buttons do nothing");
            }
            Fallback::OnWhatTheySet => {
                warn!(load_file = %r.load_file, reason = %why, "he walks on what his scripts had set now; his attack buttons do nothing");
                if let (Some(m), Ok((_, mut body))) = (movement, heroes.get_mut(e)) {
                    body.hero.set_tuning(m.tuning(r.shape.width));
                }
            }
            Fallback::Card(reason) => {
                warn!(load_file = %r.load_file, reason = %reason, "his scripts don't run: he keeps his card");
                commands.entity(e).insert(KeepsCard(reason.clone()));
            }
        }
        if matches!(fallback, Fallback::Stand | Fallback::OnWhatTheySet) {
            // His walk and facing the controller's alone from here (openspec
            // AH.151): the mover update would hand the engine, over his walk,
            // the velocity his stopped minion no longer keeps.
            world.hand_back_walk(e.to_bits());
            // And the view the TV's (openspec AG.190): nothing steps his
            // camera target once he's off the player loop's joined run, until
            // the next hero's scripts join it (AG.211).
            if *camera == CameraScripts::On {
                let reason =
                    format!("his scripts stopped, so nothing steps his camera target: {why}");
                warn!(load_file = %r.load_file, %reason, "the camera's scripts lose the view until a hero joins their run");
                world.hand_back_view_until_a_join();
                *camera = CameraScripts::HeroOff(reason);
            }
        }
        r.join = Join::Off(why);
        commands.entity(e).remove::<ScriptedHero>();
    }
    // The log's own count, on across the run's installs: a run installed
    // again (the level left and entered again) starts its steps from 1, and
    // a reader's `since` would skip them.
    let step = log.last() + 1;
    let mut entry = ScriptStep {
        step,
        actions: held,
        join: run.as_deref().map(|r| r.join.name()),
        stopped: stopped.iter().map(|h| h.to_string()).collect(),
        at_ms: real.elapsed().as_secs_f64() * 1e3,
        took_ms: began.elapsed().as_secs_f64() * 1e3,
        ..ScriptStep::default()
    };
    runtime.stopped.extend(stopped);
    if let Some(steps) = steps.as_deref_mut() {
        record(
            &world,
            hero.map(Entity::to_bits),
            settled,
            steps,
            &mut entry,
        );
    }
    log.push(entry);
}

/// The camera's scripts' state after a step (openspec AG.28): stopped for
/// good once the portal manager's camera frame, a player's camera target,
/// any stretch of the portal manager's (AG.191: its tick and the frame in
/// it stop with it) or a camera volume's or activator's script stops in
/// play (the view handed back to the TV's camera); driving once a hero has
/// joined their run and they place the viewport, from then on; idle, with
/// why, before that or with no camera system in the part. A hero falling
/// back hands the view back too ([`step_scripts`], AG.190), until the next
/// hero's scripts join and the camera's scripts write it again (AG.211:
/// [`ScriptWorld::hero_template`] gives it back); a take-off doesn't.
fn camera_state(
    now: &CameraScripts,
    runtime: &ScriptRuntime,
    world: &mut ScriptWorld,
    placements: &[Handle],
    joined: bool,
) -> CameraScripts {
    if let CameraScripts::Stopped(_) = now {
        return now.clone();
    }
    if runtime.player_loop.camera.is_none() {
        return CameraScripts::Idle("the level's part runs no camera system".to_owned());
    }
    let Some(pm) = scripts::portal_manager_placement(&runtime.vm, world) else {
        return CameraScripts::Idle("the level's part runs no portal manager".to_owned());
    };
    // The portal manager stopped by any stretch of its own (openspec
    // AG.191): its tick, the camera's frame in it, never runs again. A
    // stretch run apart puts its own stop back, so only another's stays.
    let stopped = runtime
        .player_loop
        .camera_stopped(&runtime.vm, pm)
        .map(|h| format!("the camera's frame stopped: {h}"))
        .or_else(|| {
            runtime
                .vm
                .stopped(pm)
                .map(|h| format!("the portal manager stopped, the camera's frame with it: {h}"))
        })
        .or_else(|| {
            placements
                .iter()
                .filter_map(|h| runtime.vm.placement_of(*h))
                .find_map(|id| runtime.vm.stopped(id))
                .map(|h| format!("a camera script stopped: {h}"))
        });
    if let Some(why) = stopped {
        world.hand_back_view();
        return CameraScripts::Stopped(why);
    }
    match now {
        CameraScripts::On => CameraScripts::On,
        _ if joined && world.viewport().scripted() => CameraScripts::On,
        idle => idle.clone(),
    }
}

/// What changed in `world` since the last step logged: the clips started on
/// `hero` (`settled` when he'd joined before this step), the clones made (an
/// attack's while a clip started once he'd joined plays) and the clones
/// taken off.
fn record(
    world: &ScriptWorld,
    hero: Option<Handle>,
    settled: bool,
    steps: &mut ScriptSteps,
    entry: &mut ScriptStep,
) {
    let sequences = world.sequences();
    // A clip played again while its copy plays starts that copy again
    // (openspec AH.184), which the list of sequences doesn't show.
    for i in world.started_since(steps.started) {
        let s = &sequences[i];
        if Some(s.actor) != hero {
            continue;
        }
        if let Some((_, slot)) = world.clip_of(s) {
            entry.started.push(Started {
                slot,
                length: s.length,
                rate: s.rate,
            });
            steps.playing.retain(|&(j, ..)| j != i);
            steps.playing.push((i, slot, settled));
        }
    }
    steps.started = world.start_count();
    let named = |h: Handle| -> Spawned {
        let a = world.actor(h);
        Spawned {
            name: a
                .and_then(|a| a.template)
                .and_then(|t| world.template(t))
                .map(|p| p.name.clone())
                .unwrap_or_default(),
            at: a.map_or([0.0; 3], |a| a.position.to_array()),
        }
    };
    // The clones walked this step: one taken off drops out at the step's
    // end, after this has seen it go (openspec AV.15).
    for c in world.walked_clones() {
        if steps.clones.insert(c) {
            entry.spawned.push(named(c));
            if steps.playing.iter().any(|&(.., settled)| settled) {
                steps.attacks.insert(c);
            }
        }
        if world.removed(c) && steps.gone.insert(c) {
            entry.gone.push(named(c));
        }
    }
}

/// The engine's frame after the hero's step: the sequences on and what the
/// scripts threw moved through the seam.
pub(crate) fn advance_scripts(
    time: Res<Time>,
    mut world: ResMut<ScriptWorld>,
    seam: AvianSeam,
    cameras: Query<&FollowCamera>,
    mut heroes: Query<(Entity, &'static mut HeroBody)>,
    steps: Option<ResMut<ScriptSteps>>,
    log: Res<ScriptLog>,
    (level, source): (Res<Level>, Option<Res<ScriptSource>>),
) {
    let began = std::time::Instant::now();
    let view = view_heading(&cameras);
    let props = standing_props(&level, &world, source.as_deref());
    let mut engine = TvEngine::new(&mut heroes, &seam, view, &props);
    world.advance(time.delta_secs(), &mut engine);
    let took = began.elapsed().as_secs_f64() * 1e3;
    if let Some(entry) = log.0.lock().unwrap_or_else(|e| e.into_inner()).back_mut() {
        entry.advance_ms = took;
    }
    // His clips that played out over this frame, onto this step's entry.
    let Some(mut steps) = steps else {
        return;
    };
    let sequences = world.sequences();
    let mut ended = Vec::new();
    steps.playing.retain(|&(i, slot, _)| {
        let over = sequences.get(i).is_none_or(|s| s.done || s.stopped);
        if over {
            ended.push(slot);
        }
        !over
    });
    if !ended.is_empty()
        && let Some(entry) = log.0.lock().unwrap_or_else(|e| e.into_inner()).back_mut()
    {
        entry.ended.extend(ended);
    }
}

/// What his scripts' locomotion left on him this step, for each hero whose
/// scripts run (openspec AH.49): his gaits' `picked`, and the step before's
/// weights kept for his pose's easing. With it, AG.30's picker is off for him
/// ([`crate::hero::step_gaits`]); with none (no locomotion of his scripts
/// weights anything on him, or they've stopped and he walks on AG.30's,
/// stand-in ledger: `locomotion`), it picks as before, from where the picks
/// left him (AH.198, [`HeroGaits::pick`]), a walker's on the walk and run
/// his own scripts define (AG.219, [`walkers::stand_in`]), where AG.27 gave
/// him none.
pub(crate) fn pick_gaits(
    world: Res<ScriptWorld>,
    runtime: Option<Res<ScriptRuntime>>,
    mut heroes: Query<(
        Entity,
        &HeroRun,
        &HeroBody,
        &mut HeroGaits,
        Has<ScriptedHero>,
    )>,
) {
    for (e, run, body, mut gaits, scripted) in &mut heroes {
        let own = |was: &Locomotion| {
            let (Some(rt), Some(palette), Some(rig)) = (&runtime, &run.palette, &run.rig) else {
                return None;
            };
            if run.origin != Origin::Scripts {
                return None;
            }
            let states = walkers::locomotion_states(&rt.vm, &world, e.to_bits())?;
            let own = walkers::stand_in(
                &states,
                palette,
                rig.clips.walk.as_ref().map(|c| (c, rig.clips.slots[0])),
                rig.clips.run.as_ref().map(|c| (c, rig.clips.slots[1])),
                *was.loops(),
            )?;
            info!(
                load_file = %run.load_file,
                walk = ?own.loops().walk,
                run = ?own.loops().run,
                gaits = ?own.gaits(),
                "AG.30's locomotion draws him on his scripts' walk and run"
            );
            Some(own)
        };
        let four = match (&run.palette, &run.rig) {
            (Some(p), Some(rig)) => rig.clips.four(p, &rig.model.idle.name),
            _ => guacamole::picks::Four::default(),
        };
        gaits.pick(
            scripted
                .then(|| {
                    guacamole::picks::Picked::read(&world, e.to_bits(), four, body.hero.gait_speed)
                })
                .flatten(),
            own,
        );
    }
}

/// His attach nodes posed by the clips on him as this step left them, his
/// locomotion's (his scripts' picks, else AG.30's; his idle alone
/// with neither) with his scripts' laid over, and what hangs from them set
/// there (the module docs; AH.50).
pub(crate) fn pose_hands(
    mut world: ResMut<ScriptWorld>,
    seam: AvianSeam,
    cameras: Query<&FollowCamera>,
    mut heroes: Query<(Entity, &'static mut HeroBody)>,
    runs: Query<(Entity, &HeroRun, Option<&HeroGaits>)>,
    (level, source): (Res<Level>, Option<Res<ScriptSource>>),
) {
    let mut posed = false;
    for (e, run, gaits) in &runs {
        let Some(rig) = &run.rig else {
            continue;
        };
        let base = match (gaits, &run.palette) {
            (Some(g), Some(palette)) if g.picked.is_some() => g
                .picked
                .as_ref()
                .map(|p| p.posed(&[], palette, (1.0, 0.0)))
                .unwrap_or_default(),
            (Some(g), _) => play::locomotion_clips(&rig.model, &rig.clips, g),
            (None, _) => vec![(&rig.model.idle, 0.0, 1.0)],
        };
        let over = match &run.palette {
            Some(p) => guacamole::hands::playing(&world, e.to_bits(), p),
            None => Vec::new(),
        };
        let nodes =
            guacamole::hands::posed(&rig.model.skeleton, &rig.nodes, &base, &over, rig.scale);
        world.name_nodes(e.to_bits(), &rig.nodes);
        world.set_nodes(e.to_bits(), nodes);
        posed = true;
    }
    if !posed {
        return;
    }
    let view = view_heading(&cameras);
    let props = standing_props(&level, &world, source.as_deref());
    let mut engine = TvEngine::new(&mut heroes, &seam, view, &props);
    world.place_hung(&mut engine);
}

/// A clone drawn: its model's parts hang under it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CloneDrawn {
    /// Whether it draws anything (a template with no model, or one the
    /// spawn part doesn't hold, draws nothing).
    pub(crate) draws: bool,
    /// Whether an attack of his made it (spawned while a clip his scripts
    /// started played on him).
    pub(crate) attack: bool,
}

/// Where a clone draws: as a prop's actor draws it
/// ([`guacamole::props::actor_transform`]: its place, its turn under the
/// turn of the actor it hangs on itself, openspec AS.443, and its scale).
pub(crate) fn clone_transform(a: &guacamole::script_engine::Actor) -> Transform {
    guacamole::props::actor_transform(a)
}

/// A clone's drawn part: a model segment's mesh on its material.
pub(crate) type ClonePart = (
    bevy::asset::Handle<Mesh>,
    bevy::asset::Handle<guacamole::character::CharacterMaterial>,
);

/// The parts a clone of `template` draws off `models` (the level's
/// [`Level::spawn_models`]), by its template's model's path: none for a
/// template with no model or one `models` lacks, nor for one
/// [`guacamole::props::UNDRAWN_SPAWNS`] names, whose model another
/// placement may share (level 214's cave rock lies on a pebble's model;
/// openspec AS.63).
pub(crate) fn clone_parts<'m>(
    template: Option<&guacamole::scripts::Placed>,
    models: &'m std::collections::HashMap<String, Vec<ClonePart>>,
) -> Option<&'m Vec<ClonePart>> {
    let template = template?;
    if guacamole::props::UNDRAWN_SPAWNS.contains(&template.name.as_str()) {
        return None;
    }
    models.get(template.model.as_deref()?)
}

/// Each clone the scripts made, drawn from its template's model off the
/// extract's spawn part while it's on: placed each step, eased between
/// steps, hidden once taken off or once what it hangs on is (openspec
/// AS.186: [`ScriptWorld::hangs_on_nothing`], chapter 1's outro Mabu's
/// beanies), drawn again if that's put back. One made before the level's
/// loaded (the start's scripts run from the part's link, openspec AG.60)
/// waits for its models.
pub(crate) fn draw_clones(
    mut commands: Commands,
    world: Res<ScriptWorld>,
    mut level: ResMut<Level>,
    steps: Option<Res<ScriptSteps>>,
    mut clones: Query<(
        Entity,
        &ScriptClone,
        Option<&CloneDrawn>,
        Option<&mut Transform>,
    )>,
) {
    for archive in card_models_owed(&world.card_streams, |a| level.card_asked(a)) {
        level.ask_card(archive);
    }
    let level = &*level;
    let Some(models) = level.spawn_models() else {
        return;
    };
    for (entity, _, drawn, transform) in &mut clones {
        let Some(actor) = world.actor(entity.to_bits()) else {
            continue;
        };
        let place = clone_transform(actor);
        let off = actor.removed || world.hangs_on_nothing(entity.to_bits());
        match (drawn, transform) {
            (None, _) => {
                let template = actor.template.and_then(|t| world.template(t));
                let path = template.and_then(|p| p.model.as_deref());
                let model = clone_parts(template, models);
                // A button icon draws the walking pad's prompt (AG.290).
                let icon = path.and_then(crate::button_prompt::icon_face);
                // A model whose effects draw nothing (its parts left out)
                // draws nothing here either.
                let draws = model.is_some_and(|parts| !parts.is_empty()) && !off;
                let attack = steps
                    .as_ref()
                    .is_some_and(|s| s.attacks.contains(&entity.to_bits()));
                commands.entity(entity).insert((
                    place,
                    TransformInterpolation,
                    if draws {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    },
                    CloneDrawn { draws, attack },
                ));
                if let (Some(parts), true) = (model, draws) {
                    if let Some(face) = icon {
                        commands
                            .entity(entity)
                            .insert(crate::button_prompt::ButtonPrompt(face));
                    }
                    for (mesh, material) in parts {
                        let mut part = commands.spawn((
                            Mesh3d(mesh.clone()),
                            MeshMaterial3d(material.clone()),
                            Transform::IDENTITY,
                            RenderLayers::layer(LEVEL_LAYER),
                            ChildOf(entity),
                        ));
                        if icon.is_some() {
                            part.insert(crate::button_prompt::PromptPart {
                                original: material.clone(),
                                shown: None,
                            });
                        }
                    }
                }
            }
            (Some(d), Some(mut t)) => {
                if off {
                    if d.draws {
                        commands
                            .entity(entity)
                            .insert((Visibility::Hidden, CloneDrawn { draws: false, ..*d }));
                        commands.entity(entity).despawn_related::<Children>();
                    }
                } else {
                    if *t != place {
                        *t = place;
                    }
                    let template = actor.template.and_then(|t| world.template(t));
                    if comes_back(d, clone_parts(template, models)) {
                        commands.entity(entity).remove::<CloneDrawn>();
                    }
                }
            }
            (Some(_), None) => {}
        }
    }
}

/// Clones out of the walks whose emitter hasn't been looked at yet
/// ([`crate::emitters::Looked`]): a clone made and taken off in one step
/// still fires the burst it owed, so it waits for its look.
#[derive(Resource, Debug, Default)]
pub(crate) struct RetireLater(Vec<Entity>);

/// Each clone entity the step's sweep changed set to match it (openspec
/// AV.15): one out of the walks sheds its parts, place and draw for a
/// [`RetiredClone`] once the emitters have looked at it (keeping
/// [`crate::emitters::Looked`], so a clone put back doesn't start a second
/// system); one walked again is a [`ScriptClone`] once more, which
/// [`draw_clones`] draws as new. Every clone taken off in a stay kept its
/// entity, transform and interpolation: 205's entities grew about a
/// thousand a minute and every frame's clone draw, tint and transform pass
/// walked them. With no emitters to look (a test app without them) one is
/// retired at once.
pub(crate) fn retire_clones(
    mut commands: Commands,
    world: Res<ScriptWorld>,
    looks: Option<Res<crate::emitters::ParticleReport>>,
    mut later: Local<RetireLater>,
    clones: Query<(&ScriptClone, Has<crate::emitters::Looked>)>,
    retired: Query<&RetiredClone>,
) {
    let waiting = std::mem::take(&mut later.0);
    let changed = world
        .walk_changes()
        .iter()
        .filter_map(|&h| Entity::try_from_bits(h));
    for e in changed.chain(waiting) {
        if world.walks(e.to_bits()) {
            if let Ok(r) = retired.get(e) {
                commands
                    .entity(e)
                    .remove::<RetiredClone>()
                    .insert(ScriptClone(r.0));
            }
        } else if let Ok((c, looked)) = clones.get(e) {
            if !looked && looks.is_some() {
                later.0.push(e);
                continue;
            }
            let template = c.0;
            commands.entity(e).despawn_related::<Children>();
            commands
                .entity(e)
                .insert(RetiredClone(template))
                .retain::<(RetiredClone, crate::emitters::Looked)>();
        }
    }
}

/// Each drawn clone that hangs on something put at its actor's place again
/// at the end of the step's hands (openspec AS.664): [`draw_clones`] places
/// it in [`Frame::Actors`], before this step's nodes are posed
/// ([`pose_hands`], `creatures::pose_creature_nodes`), so a clone hung on a
/// node stood where the node was a step before while what it hangs on stood
/// where this step left it, and a card's face, 0.06 off its stone, sank into
/// its stone as the stone turned. Run after them, it takes this step's.
pub(crate) fn place_hung_clones(
    world: Option<Res<ScriptWorld>>,
    mut clones: Query<(Entity, &CloneDrawn, &mut Transform), With<ScriptClone>>,
    heroes: Query<&HeroBody>,
) {
    let Some(world) = world else {
        return;
    };
    for (entity, drawn, mut t) in &mut clones {
        if !drawn.draws {
            continue;
        }
        let Some(actor) = world.actor(entity.to_bits()) else {
            continue;
        };
        if actor.attach == Value::Null {
            continue;
        }
        let mut place = clone_transform(actor);
        // Hung on a hero's node, it's drawn leaned with his body (openspec
        // AS.1124, `hands::leaned`).
        if let Some((owner, _)) = world.node_of(actor.attach)
            && let Some(body) = Entity::try_from_bits(owner).and_then(|e| heroes.get(e).ok())
            && body.hero.up != guac_motion::seam::Vec3::Y
        {
            let (at, turn) = guacamole::hands::leaned(
                place.translation,
                place.rotation,
                body.hero.pivot,
                body.hero.up,
            );
            place.translation = at;
            place.rotation = turn;
        }
        if *t != place {
            *t = place;
        }
    }
}

/// The card game archives joined to the run whose models the level hasn't
/// been asked for (openspec AS.531): a stream or a stone's deck or asset
/// joins as a script asks for it ([`guacamole::card_game::join_asked`]),
/// and its templates' clones draw off its models from then on, read as a
/// placed walker's are. Nothing joins on a run that plays no game, so a
/// level's load reads none of them.
pub(crate) fn card_models_owed(
    streams: &guacamole::card_game::CardStreams,
    asked: impl Fn(&str) -> bool,
) -> Vec<&'static str> {
    let mut owed: Vec<&'static str> = Vec::new();
    for (archive, _) in &streams.joined {
        if !asked(archive) && !owed.contains(archive) {
            owed.push(archive);
        }
    }
    owed
}

/// Whether a clone on again is to be drawn afresh: drawing nothing with
/// parts to draw, so it was taken off (an elemental wall's pool makes each
/// clone and takes it off at once, and a node's reset brings it back: the
/// AS.153 review). Losing its [`CloneDrawn`] sends it round [`draw_clones`]
/// as a new one.
fn comes_back(drawn: &CloneDrawn, parts: Option<&Vec<ClonePart>>) -> bool {
    !drawn.draws && parts.is_some_and(|p| !p.is_empty())
}

/// The hero's numbers as his scripts hold them (AH.24's report): his health
/// (`description.creature info.hp`) and full health (`player joined data`'s
/// `hp max`), and the behaviour his minion runs.
pub(crate) fn hero_numbers(vm: &guac_script::Vm, minion: PlacementId) -> HeroNumbers {
    let int = |v: Option<Value>| match v.map(|v| vm.value(v)) {
        Some(Value::Int(i)) => Some(i),
        Some(Value::Float(f)) => Some(f as i32),
        _ => None,
    };
    let description = vm.local(minion, "description");
    let creature = description.and_then(|d| vm.field(d, "creature info"));
    let joined = vm
        .local(minion, "my Minion Description")
        .and_then(|d| vm.field(d, "player joined data"));
    HeroNumbers {
        health: int(creature.and_then(|c| vm.field(c, "hp"))),
        health_max: int(joined.and_then(|j| vm.field(j, "hp max"))),
        behaviour: vm.behaviour(minion).map(str::to_owned),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub(crate) struct HeroNumbers {
    pub health: Option<i32>,
    pub health_max: Option<i32>,
    pub behaviour: Option<String>,
}

/// The clips the scripts play on the hero now, for his pose: each one's
/// palette slot, its time (seconds into it) and its rate (percent), oldest
/// first; his locomotion's aren't among them (openspec AH.49:
/// [`crate::script_engine::Sequence::laid_over`]).
pub(crate) fn playing_on(world: &ScriptWorld, hero: Handle) -> Vec<(u32, f32, f32)> {
    // His off the sequences index (openspec AV.15's review): every frame's
    // pose read this, and it walked every sequence the stay had started.
    world
        .sequences_on(hero)
        .into_iter()
        .map(|i| &world.sequences()[i])
        .filter(|s| s.actor == hero && s.plays() && s.laid_over())
        .filter_map(|s| world.clip_of(s).map(|(_, slot)| (slot, s.time, s.rate)))
        .collect()
}

/// The level's loot counts as its scripts hold them (AH.21's running count:
/// a break drops when its kind's count lands at or under the kind's rate).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LootShot {
    pub common: Option<f32>,
    pub uncommon: Option<f32>,
    pub rare: Option<f32>,
}

/// The loot counts' part of `/api/_test/tv` (openspec AQ.8).
#[derive(SystemParam)]
pub(crate) struct LootShots<'w> {
    runtime: Option<Res<'w, ScriptRuntime>>,
    world: Option<Res<'w, ScriptWorld>>,
}

impl LootShots<'_> {
    /// None until the level's loot data is made.
    pub(crate) fn shot(&self) -> Option<LootShot> {
        match (self.runtime.as_deref(), self.world.as_deref()) {
            (Some(rt), Some(w)) => {
                use guacamole::scripts::{Rarity, loot_index};
                let shot = LootShot {
                    common: loot_index(&rt.vm, w, Rarity::Common),
                    uncommon: loot_index(&rt.vm, w, Rarity::Uncommon),
                    rare: loot_index(&rt.vm, w, Rarity::Rare),
                };
                (shot != LootShot::default()).then_some(shot)
            }
            _ => None,
        }
    }
}

/// The run's part of `/api/_test/tv` (openspec AS.15, AS.51): whose level's
/// run it is, every script play mode has stopped in it (each with where and
/// on what), the level change a script asked for and the last requests that
/// changed no level, each as its text read.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct RunShot {
    pub level: String,
    pub chapter_1: bool,
    pub stopped: Vec<String>,
    pub level_change: Option<LevelChangeShot>,
    pub streams: Vec<Option<String>>,
    /// The TV's level end, once written: its string's name and, while it
    /// changes no level, why (AS.15's review).
    pub level_end: Option<LevelEndShot>,
    /// The level's interiors (AS.96): how dark they leave the screen, each
    /// controller's behaviour, and the warps landed, the last few.
    pub interiors: InteriorsShot,
    /// How many actors the game's pause lets rest, and who made the pause
    /// (AS.205).
    pub resting: usize,
    pub pausers: Vec<String>,
    /// The VM's sliders running, of its pool's [`guac_script::SLIDERS`]
    /// (openspec AS.920: a full pool stood a long card sitting still).
    pub sliders: usize,
    /// The cutscene in play, its scene, and whether a scene holds the
    /// players (openspec AS.1874's lane: a driver read none while the hub's
    /// own scene held him, the report had no field for it).
    pub cutscene: Option<CutsceneShot>,
    /// The last level a script asked for that the TV doesn't play, and how
    /// many asks it refused (openspec AS.1874).
    pub refused_level: Option<(String, u32)>,
}

/// The cutscene in play as [`RunShot`] reports it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct CutsceneShot {
    pub name: String,
    pub scene: Option<usize>,
    pub scenes: Option<usize>,
    pub holds: bool,
}

/// The interiors as [`RunShot`] reports them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct InteriorsShot {
    pub darkness: f32,
    pub controllers: Vec<(String, Option<String>)>,
    pub warps: Vec<WarpShot>,
}

/// A warp landed: where (metres), facing which way and the engine frame.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct WarpShot {
    pub at: [f32; 3],
    pub facing: f32,
    pub frame: u64,
}

/// How many warps [`InteriorsShot`] lists, the last last.
const WARPS_SHOWN: usize = 8;

/// The TV's level end as [`RunShot`] reports it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct LevelEndShot {
    pub string: Option<String>,
    pub unread: Option<String>,
}

/// A level change a script asked for, as [`RunShot`] reports it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct LevelChangeShot {
    pub name: String,
    pub text: String,
}

/// How many stops [`RunShot`] lists, the first first.
const STOPS_SHOWN: usize = 64;

/// The run's part of `/api/_test/tv`.
#[derive(SystemParam)]
pub(crate) struct RunShots<'w> {
    runtime: Option<Res<'w, ScriptRuntime>>,
    world: Option<Res<'w, ScriptWorld>>,
    source: Option<Res<'w, ScriptSource>>,
}

impl RunShots<'_> {
    /// None while no run is installed.
    pub(crate) fn shot(&self) -> Option<RunShot> {
        let (rt, w, s) = (
            self.runtime.as_deref()?,
            self.world.as_deref()?,
            self.source.as_deref()?,
        );
        Some(RunShot {
            level: s.level().to_owned(),
            chapter_1: s.chapter_1(),
            stopped: rt
                .stopped
                .iter()
                .take(STOPS_SHOWN)
                .map(|h| h.to_string())
                .collect(),
            level_change: w.level_change().map(|c| LevelChangeShot {
                name: c.name.clone(),
                text: c.text.clone(),
            }),
            streams: w.streams.iter().cloned().collect(),
            level_end: w.level_end().map(|e| LevelEndShot {
                string: e.string.clone(),
                unread: e.unread.as_ref().map(ToString::to_string),
            }),
            interiors: InteriorsShot {
                darkness: guacamole::interiors::darkness(&rt.vm, w),
                controllers: guacamole::interiors::states(&rt.vm, w),
                warps: w
                    .landed
                    .iter()
                    .rev()
                    .take(WARPS_SHOWN)
                    .rev()
                    .map(|l| WarpShot {
                        at: l.at.to_array(),
                        facing: l.facing,
                        frame: l.frame,
                    })
                    .collect(),
            },
            resting: w.resting_count(),
            pausers: w.pausers().into_iter().map(|h| w.name(h)).collect(),
            sliders: rt.vm.sliders_running(),
            cutscene: cutscene_shot(
                guacamole::level_end::scene_up(&rt.vm),
                guacamole::anchors::scene_holds(&rt.vm),
            ),
            refused_level: refused_shot(w.refused_level()),
        })
    }
}

/// [`RunShot::cutscene`]: the cutscene up and its scene, with whether a
/// scene holds the players; none outside a cutscene, whatever holds.
fn cutscene_shot(up: Option<guacamole::level_end::SceneUp>, holds: bool) -> Option<CutsceneShot> {
    up.map(|u| CutsceneShot {
        name: u.cutscene,
        scene: u.scene,
        scenes: u.scenes,
        holds,
    })
}

/// [`RunShot::refused_level`]: the level refused last and how many asks.
fn refused_shot(refused: Option<(&str, u32)>) -> Option<(String, u32)> {
    refused.map(|(n, k)| (n.to_owned(), k))
}

#[cfg(test)]
mod run_shot_tests {
    use super::*;

    fn shot(cutscene: Option<CutsceneShot>, refused_level: Option<(String, u32)>) -> RunShot {
        RunShot {
            level: "level_hub_2_stage_1".into(),
            chapter_1: false,
            stopped: Vec::new(),
            level_change: None,
            streams: Vec::new(),
            level_end: None,
            interiors: InteriorsShot {
                darkness: 0.0,
                controllers: Vec::new(),
                warps: Vec::new(),
            },
            resting: 0,
            pausers: Vec::new(),
            sliders: 0,
            cutscene,
            refused_level,
        }
    }

    /// openspec AS.1874's lane: the report names the cutscene up, its scene
    /// of how many and whether a scene holds the players, under the keys a
    /// TV driver reads (`run.cutscene.name`, `.scene`, `.scenes`, `.holds`);
    /// `null` outside one, even while a scene holds.
    #[test]
    fn the_run_report_names_the_cutscene_up_and_whether_it_holds() {
        let up = guacamole::level_end::SceneUp {
            cutscene: "Flynn - Exit".into(),
            scene: Some(1),
            scenes: Some(3),
        };
        let c = cutscene_shot(Some(up.clone()), true).expect("a cutscene up");
        assert_eq!(
            (c.name.as_str(), c.scene, c.scenes, c.holds),
            ("Flynn - Exit", Some(1), Some(3), true)
        );
        assert!(!cutscene_shot(Some(up), false).unwrap().holds);
        assert_eq!(cutscene_shot(None, true), None, "none up");
        let between = guacamole::level_end::SceneUp {
            cutscene: "Flynn - Exit".into(),
            scene: None,
            scenes: None,
        };
        let json = serde_json::to_value(shot(cutscene_shot(Some(between), false), None)).unwrap();
        assert_eq!(
            json["cutscene"],
            serde_json::json!({"name": "Flynn - Exit", "scene": null, "scenes": null, "holds": false})
        );
        let json = serde_json::to_value(shot(None, None)).unwrap();
        assert!(json["cutscene"].is_null());
    }

    /// openspec AS.1874: the report names the level refused last and how
    /// many asks it refused (`run.refused_level`, `[name, count]`); `null`
    /// while none was.
    #[test]
    fn the_run_report_names_the_level_refused_and_its_count() {
        assert_eq!(
            refused_shot(Some(("level_200", 2))),
            Some(("level_200".to_owned(), 2))
        );
        assert_eq!(refused_shot(None), None);
        let json = serde_json::to_value(shot(None, refused_shot(Some(("level_200", 2))))).unwrap();
        assert_eq!(json["refused_level"], serde_json::json!(["level_200", 2]));
        let json = serde_json::to_value(shot(None, None)).unwrap();
        assert!(json["refused_level"].is_null());
    }
}

#[cfg(test)]
mod camera_tests;

#[cfg(test)]
mod music_tests {
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::time::Duration;

    use bevy::prelude::*;
    use guac_formats::igz::Igz;
    use guac_formats::igz::builder::IgzBuilder;
    use guac_formats::script::builder::{El, Writer};
    use guac_formats::script::{Class, Graph};
    use guac_script::{Obj, Program, Role, Unit};
    use guacamole::scripts::{Files, Placed, ScriptRuntime};

    use super::{ScriptSource, install_from};

    const MUSIC: &str = "C:/tfb/Content/Levels/Level_213/Scripts/Music_Level_Controller.ai";

    /// openspec AS.2104's review: the level's unit is the last of the start
    /// order, never the highest unit holding a placement: a box's hat and
    /// the card game's streams link after the level, and the music, the
    /// walkers, the camera and the save's level name read the level by it.
    #[test]
    fn the_levels_unit_is_its_start_orders_not_the_highest_linked() {
        let program = Arc::new(Program::link(&[]).unwrap());
        let at = |unit| Obj { unit, index: 1 };
        let files = Files {
            placed: vec![
                Placed::named(at(0), "global", None, 4),
                Placed::named(at(2), "the level's", None, 4),
                Placed::named(at(5), "a hat's register", None, 4),
            ],
            ..Files::default()
        };
        let source = ScriptSource::of(program, files, vec![0, 1, 2]);
        assert_eq!(source.level_unit(), Some(2));
    }

    /// openspec AR.23, AR.30: an install over a part with no sounds yet
    /// while they're on their way (a first run's hand-off, its extraction
    /// short of the sounds stage's end) holds the placement running the
    /// level's music controller before its first tick, any level's; with
    /// none on their way (no extraction, or one past its sounds) it holds
    /// nothing, never waiting for good; one over a part whose book holds the
    /// level's sounds (a reinstall after they landed, or any later run)
    /// holds nothing.
    #[test]
    fn an_install_holds_the_levels_music_until_its_sounds_are_in() {
        use crate::extraction::{ExtractStatus, Extraction};
        let mut b = IgzBuilder::new();
        let actor;
        {
            let mut w = Writer::new(&mut b);
            actor = w.b.object(0, "tfbActorInfo", 0xF8);
            let count = w.variable("count", "ValueInfo", Some("IntMeasurement"));
            let (pre, _) = w.open(Class::PreScript, "PRESCRIPT");
            let (start, _) = w.open(Class::StartUp, "STARTUP");
            w.end_block(start);
            let (shut, _) = w.open(Class::ShutDown, "SHUTDOWN");
            w.end_block(shut);
            let (macros, _) = w.open(Class::MacroSection, "MACROS");
            w.end_block(macros);
            w.end_block(pre);
            let idle = w.behaviour("transitions");
            w.inc(&[El::Local(count)]);
            w.end_block(idle);
            w.end(MUSIC);
        }
        let bytes = b.build();
        let igz = Igz::parse(&bytes).unwrap();
        let graph = Graph::read(&igz).unwrap();
        let unit = Unit {
            name: "level",
            role: Role::Other,
            igz: &igz,
            graph: &graph,
        };
        let program = Arc::new(Program::link(&[unit]).unwrap());
        let obj = Obj {
            unit: 0,
            index: igz.object_at(actor).unwrap().0 as u32,
        };
        let files = Files {
            placed: vec![Placed::named(
                obj,
                "dynamic_sound_controller",
                Some(MUSIC),
                4,
            )],
            ..Files::default()
        };
        let mut source = ScriptSource::of(program, files, vec![0]);
        let held = |world: &mut World| {
            let h = world
                .resource::<guacamole::scripts::ScriptWorld>()
                .handles()[&obj];
            let vm = &world.resource::<ScriptRuntime>().vm;
            vm.is_suspended(vm.placement_of(h).expect("it runs"))
        };
        let extraction = |status| Extraction {
            status,
            ..Default::default()
        };
        let coming = || extraction(ExtractStatus::Sounds { done: 3, total: 69 });
        let mut world = World::new();
        world.insert_resource(coming());
        install_from(&mut world, &source);
        assert!(held(&mut world), "no sounds part yet, on their way: held");
        // Any level's, while they're on their way (AR.30).
        let mut other = World::new();
        other.insert_resource(coming());
        install_from(&mut other, &source.clone().of_level("level_214_tutotial_2"));
        assert!(held(&mut other), "level 214's held while coming");
        // None on their way: never held (AR.27).
        for status in [
            None,
            Some(ExtractStatus::Idle),
            Some(ExtractStatus::Interface { done: 0, total: 85 }),
            Some(ExtractStatus::Ready {
                intros: 0,
                ran: true,
            }),
        ] {
            let mut none = World::new();
            if let Some(status) = status.clone() {
                none.insert_resource(extraction(status));
            }
            install_from(&mut none, &source.clone().of_level("level_214_tutotial_2"));
            assert!(!held(&mut none), "{status:?}: nothing held");
        }
        let book = guac_sound::SoundBook::new([guac_ir::sound::Sounds {
            identity: guac_ir::DumpIdentity {
                title_id: "BLUS30968".into(),
                app_ver: "01.00".into(),
                manifest_hash: guac_ir::Sha256([1; 32]),
            },
            archive: "level/level_213_tutotial.bld".into(),
            sounds: Vec::new(),
            data: Vec::new(),
            refused: Vec::new(),
        }]);
        source.set_sounds(guacamole::sounds::SoundPart {
            book: Arc::new(book),
            stems: HashMap::from([(0, "level_213_tutotial".to_owned())]),
            missing: Vec::new(),
            read: Duration::ZERO,
        });
        install_from(&mut world, &source);
        assert!(!held(&mut world), "its sounds in: nothing held");
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use guac_formats::script::builder::{
        ATTACK_ARRIVAL_SLOT, ATTACK_BALL, ATTACK_HEALTH, ATTACK_HEALTH_MAX, ATTACK_HELPER,
        ATTACK_SECOND_SLOT, ATTACK_THROW_SLOT,
    };
    use guac_motion::parry::ParryWorld;
    use guac_motion::scenarios;
    use guac_script::{Generator, Mode, Vm};
    use guacamole::level_scripts;
    use guacamole::scripts::{headless_handles, headless_objects};

    use super::*;
    use crate::test_support::hero_scripts::{LEVEL, progression_rows, write_attack, write_smash};

    /// The card game archives joined to the run are owed their models once
    /// each (openspec AS.531), none already asked, none on a run that
    /// joined nothing.
    #[test]
    fn the_card_archives_joined_are_owed_their_models_once() {
        let mut streams = guacamole::card_game::CardStreams::default();
        assert!(card_models_owed(&streams, |_| false).is_empty());
        let board = guacamole::card_game::BOARD;
        let hand = guacamole::card_game::HAND_SELECT;
        streams.joined = vec![(hand, 3), (board, 5), (hand, 3)];
        assert_eq!(card_models_owed(&streams, |_| false), [hand, board]);
        assert_eq!(card_models_owed(&streams, |a| a == hand), [board]);
    }

    #[test]
    fn a_heros_scripts_read_his_buttons_while_hes_on_them() {
        let all = [true; 4];
        assert_eq!(attack_buttons(false, all), [false; 4], "no one joined");
        assert_eq!(attack_buttons(true, all), all);
    }

    /// AH.280's backstop: with no hero in, the activity rule measures from
    /// where the last one came off once the level has had one, never the
    /// level's start; with heroes in, from them alone.
    /// openspec AS.368: a hero not joined (coming back in after a card
    /// game, under his pirate's hold) reads no attack, but the player's
    /// accept reaches the run, which the card loot's reports wait on.
    #[test]
    fn the_players_accept_reaches_the_run_whoever_the_pad_walks() {
        let mut w = ScriptWorld::new(&Files::default(), &HashMap::new(), [0; 7]);
        let still = guac_motion::stick::Stick::new(0.0, 0.0);
        let south = [true, false, false, false];
        feed_pads(&mut w, still, Default::default(), [false; 4], false, true);
        feed_pads(&mut w, still, Default::default(), south, false, true);
        assert_eq!(
            w.pads_read(),
            ([false; 4], [true, false], [false, false]),
            "no attack for a hero not joined, the accept the player's"
        );
        feed_pads(&mut w, still, Default::default(), south, true, true);
        assert_eq!(
            w.pads_read(),
            (south, [true, false], [true, false]),
            "his once joined"
        );
    }

    /// openspec AS.1840: the walking pad's rest (its right stick, shoulders
    /// and clicks) reaches the scripts' first pad as its attacks do, his
    /// alone once joined; the second pad reads none.
    #[test]
    fn the_pads_rest_is_his_once_joined() {
        use guacamole::script_engine::PadRest;
        let mut w = ScriptWorld::new(&Files::default(), &HashMap::new(), [0; 7]);
        let still = guac_motion::stick::Stick::new(0.0, 0.0);
        let rest = PadRest {
            right: guac_motion::stick::Stick::new(1.0, -0.5),
            shoulders: [true, false, false, true],
            clicks: [false, true],
        };
        feed_pads(&mut w, still, rest, [false; 4], false, true);
        assert_eq!(
            w.rest_read(),
            [PadRest::default(); 2],
            "none before he joins"
        );
        feed_pads(&mut w, still, rest, [false; 4], true, true);
        assert_eq!(w.rest_read(), [rest, PadRest::default()], "his once joined");
    }

    /// openspec AS.1320: a join asked or requested goes on only while no
    /// pause rests the portal; an entry beam already running isn't held here.
    #[test]
    fn a_join_waits_out_a_pause_that_rests_the_portal() {
        for join in [Join::Asked, Join::Requested] {
            assert!(join_moves(&join, false), "{join:?} goes on unpaused");
            assert!(!join_moves(&join, true), "{join:?} waits under the rest");
        }
        for join in [Join::Entering, Join::Joined(0), Join::Off(String::new())] {
            assert!(!join_moves(&join, false), "{join:?} isn't a join's to move");
        }
    }

    /// openspec AS.670: the scripts' `accept button` is served off a pad only
    /// while its hero is joined (so no unassigned pad's press reaches the
    /// portal manager's join), never off the second pad, which the TV feeds
    /// nothing, and the d-pad and the others never.
    #[test]
    fn the_scripts_accept_is_served_only_for_a_joined_hero_on_the_first_pad() {
        use guacamole::script_engine::Button;
        let mut w = ScriptWorld::new(&Files::default(), &HashMap::new(), [0; 7]);
        let still = guac_motion::stick::Stick::new(0.0, 0.0);
        feed_pads(&mut w, still, Default::default(), [true; 4], false, true);
        assert!(!w.holds_named(0, Button::Accept), "not joined");
        feed_pads(&mut w, still, Default::default(), [true; 4], true, true);
        assert!(w.holds_named(0, Button::Accept), "joined");
        assert!(!w.holds_named(1, Button::Accept), "the second pad");
        for b in [
            Button::Cancel,
            Button::Start,
            Button::Select,
            Button::DpadUp,
            Button::DpadDown,
        ] {
            assert!(!w.holds_named(0, b), "{b:?}");
        }
    }

    #[test]
    fn with_no_hero_in_activity_measures_from_where_the_last_one_left() {
        let (him, left, start) = (
            Vec3::new(1.0, 2.0, 3.0),
            Vec3::new(30.0, 0.0, -6.0),
            Vec3::new(10.0, 43.0, -93.0),
        );
        let mut w = ScriptWorld::new(&Files::default(), &HashMap::new(), [0; 7]);
        let hero = [(7, him, false)];
        assert_eq!(activity_from(&mut w, &hero, Some(left), Some(start)), [him]);
        assert_eq!(activity_from(&mut w, &[], Some(left), Some(start)), [left]);
        assert_eq!(activity_from(&mut w, &[], None, Some(start)), [start]);
        // openspec AS.3420: before the first hero is in on a level whose
        // opening adds him, nowhere.
        assert!(activity_from(&mut w, &[], None, None).is_empty());
    }

    /// openspec AS.284: the TV's step measures each hero through
    /// [`ScriptWorld::measured_from`]: standing, from where he is, and
    /// carried by what the TV poses (a scene's rig, a sail's ship, a
    /// turret), from where it carries him, as before AS.284; only an
    /// unposed rig under him (the world's own test) holds him where he was
    /// last measured.
    #[test]
    fn the_tvs_activity_measures_a_carried_hero_where_hes_carried() {
        let mut w = ScriptWorld::new(&Files::default(), &HashMap::new(), [0; 7]);
        let (stood, carried) = (Vec3::new(146.8, 14.6, 252.0), Vec3::new(-14.7, 59.3, 35.7));
        assert_eq!(
            activity_from(&mut w, &[(7, stood, false)], None, None),
            [stood]
        );
        assert_eq!(
            activity_from(&mut w, &[(7, carried, true)], None, None),
            [carried]
        );
        assert_eq!(
            activity_from(&mut w, &[(7, carried, false)], None, None),
            [carried]
        );
    }

    /// A headless engine: heroes on the parry twin's open ground.
    struct Bench {
        heroes: HashMap<Handle, Hero>,
        world: ParryWorld,
    }

    impl Engine for Bench {
        fn hero(&mut self, h: Handle) -> Option<&mut Hero> {
            self.heroes.get_mut(&h)
        }
        fn heroes(&self) -> Vec<Handle> {
            self.heroes.keys().copied().collect()
        }
        fn seam(&self) -> &dyn PhysicsSeam {
            &self.world
        }
        fn view_heading(&self) -> f32 {
            0.0
        }
        fn pad(&self, _: usize) -> Pad {
            Pad::default()
        }
    }

    const HERO: Handle = 0x7000_0000;

    /// The synthetic part linked as the TV links it, run headless in strict
    /// mode with the TV's listing.
    struct Headless {
        vm: Vm,
        world: ScriptWorld,
        bench: Bench,
        generator: Generator,
        files: Files,
        fighter: u16,
        /// The level's file's unit.
        level: u16,
        next: Handle,
    }

    impl Headless {
        fn new() -> Self {
            Self::build(None)
        }

        /// AH.224's: the attack with the entry beam in its `global.bld`.
        fn with_entry() -> Self {
            Self::build_from(|dir| {
                crate::test_support::hero_scripts::write_attack_with_entry(dir);
                scripts::hero_config(Mode::Strict)
            })
        }

        /// AH.27's: the barrel at `at`, on the TV's listing.
        fn smash(at: [f32; 3]) -> Self {
            Self::build(Some(at))
        }

        fn build(barrel: Option<[f32; 3]>) -> Self {
            Self::build_from(|dir| match barrel {
                None => {
                    write_attack(dir);
                    scripts::hero_config(Mode::Strict)
                }
                Some(at) => {
                    write_smash(dir, at);
                    scripts::smash_config(Mode::Strict)
                }
            })
        }

        /// The run over the part `write` makes, on the config it returns.
        fn build_from(write: impl FnOnce(&std::path::Path) -> guac_script::Config) -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let config = write(tmp.path());
            let linked = level_scripts::load(tmp.path(), LEVEL).unwrap();
            let files = linked.placements;
            let handles = headless_handles(&files);
            let objects = headless_objects(&handles);
            let vm = scripts::init_chain(
                Arc::new(linked.program),
                &files,
                &handles,
                &linked.order,
                config,
            );
            let mut world = ScriptWorld::new(&files, &handles, objects);
            // His palette as the TV sets it from his: the throw half a
            // second, the second attack two.
            let template = files
                .placed
                .iter()
                .find(|p| p.name == "009_Eruptor")
                .unwrap()
                .obj;
            let mut lengths = vec![0.0; 40];
            lengths[ATTACK_ARRIVAL_SLOT as usize] = 0.1;
            lengths[ATTACK_THROW_SLOT as usize] = 0.5;
            lengths[ATTACK_SECOND_SLOT as usize] = 2.0;
            world.set_palette(template, lengths);
            let ground = scenarios::bodies(&scenarios::open_ground(), &[]);
            let parry = ParryWorld::new(&ground).unwrap();
            let hero = scenarios::eruptor(&parry, Vec3::new(0.0, 1.0, 0.0), 0.0);
            let fighter = linked
                .fighters
                .iter()
                .find(|(f, _)| f == "009_Eruptor")
                .unwrap()
                .1;
            Self {
                vm,
                world,
                bench: Bench {
                    heroes: HashMap::from([(HERO, hero)]),
                    world: parry,
                },
                generator: Generator::seeded(5489),
                files,
                fighter,
                level: *linked.order.last().unwrap(),
                next: objects[6].max(HERO) + 1,
            }
        }

        fn host<T>(&mut self, f: impl FnOnce(&mut Vm, &mut WorldHost<'_, '_>) -> T) -> T {
            let mut spawn = scripts::headless_spawner(self.next);
            let t = {
                let mut host = WorldHost {
                    world: &mut self.world,
                    engine: &mut self.bench,
                    generator: &mut self.generator,
                    spawn: &mut spawn,
                };
                f(&mut self.vm, &mut host)
            };
            self.next = spawn(Value::Null);
            t
        }

        /// One step as the TV's: the activity rule, the pads, every tick,
        /// the clones added, the hero's engine step, the engine's frame.
        fn step(&mut self, actions: [bool; 4]) {
            self.vm.set_activity(&self.world.activity(&mut self.bench));
            self.world.read_pads([
                Pad {
                    actions,
                    connected: true,
                    ..Pad::default()
                },
                Pad::default(),
            ]);
            let r = self.host(|vm, host| vm.step(host));
            self.world.end_step();
            scripts::add_scripted(&mut self.vm, &mut self.world);
            r.unwrap_or_else(|h| panic!("{h}"));
            let dt = 1.0 / 60.0;
            for hero in self.bench.heroes.values_mut() {
                hero.step_engine(&self.bench.world, dt, &[], &Default::default());
            }
            self.world.advance(dt, &mut self.bench);
        }

        fn join(&mut self) -> PlacementId {
            self.request();
            self.host(|vm, host| scripts::join_activate(vm, host, HERO))
                .unwrap_or_else(|h| panic!("{h}"))
        }

        /// The join's first half: his file's placements in, then a step for
        /// his definition's first tick.
        fn request(&mut self) {
            let files = self.files.clone();
            let unit = self.fighter;
            let handles = self.world.handles().clone();
            self.host(|vm, host| scripts::join_request(vm, host, &files, unit, &handles))
                .unwrap_or_else(|h| panic!("{h}"));
            self.step([false; 4]);
        }
    }

    /// AH.224 on a synthetic part: the TV's join makes his entry beam (the
    /// part's `Portal - Init Minion Enter Effect`, no element forced), whose
    /// first tick drops the column onto his spot with his minion not in yet,
    /// whose second activates him there, the activator, and whose third
    /// leaves no beam. On the part without the beam, or with the beam asked
    /// off (a run whose beam stopped before), he activates at once.
    #[test]
    fn his_join_runs_the_entry_beam_and_activates_him_as_it_lands() {
        use guac_formats::script::builder::{ENTRY_COLUMN, ENTRY_ELEMENT};
        use guacamole::scripts::Entry;
        let mut run = Headless::with_entry();
        run.step([false; 4]);
        run.step([false; 4]);
        run.request();
        let entry = run
            .host(|vm, host| scripts::join_enter(vm, host, HERO, true))
            .unwrap_or_else(|h| panic!("{h}"));
        assert_eq!(entry, Entry::Beam);
        assert_eq!(scripts::entry_beam_count(&mut run.vm), Some(1));
        let g = run.vm.program().global_named(ENTRY_ELEMENT).unwrap();
        assert_eq!(run.vm.global(g), Some(Value::Int(-1)), "no element forced");
        let columns = |run: &Headless| -> Vec<Vec3> {
            let program = run.vm.program_arc();
            run.world
                .clones()
                .into_iter()
                .filter_map(|h| run.world.actor(h))
                .filter(|a| a.template.and_then(|t| program.name_of(t)) == Some(ENTRY_COLUMN))
                .map(|a| a.position)
                .collect()
        };
        assert!(columns(&run).is_empty());
        // The beam's first tick: the column on his spot, his minion not in.
        let first = run
            .host(|vm, host| scripts::entry_beams(vm, host, Some(HERO)))
            .unwrap_or_else(|h| panic!("{h}"));
        assert_eq!(first, None);
        let pivot = run.bench.heroes[&HERO].pivot;
        assert_eq!(columns(&run), vec![pivot], "the column on his spot");
        assert!(run.world.actor(HERO).is_none(), "his minion not in yet");
        run.step([false; 4]);
        // Its second: his minion activated there.
        let minion = run
            .host(|vm, host| scripts::entry_beams(vm, host, Some(HERO)))
            .unwrap_or_else(|h| panic!("{h}"))
            .expect("the beam activated him");
        assert!(run.vm.is_activator(minion));
        assert_eq!(run.world.actor(HERO).map(|a| a.position), Some(pivot));
        run.step([false; 4]);
        let third = run
            .host(|vm, host| scripts::entry_beams(vm, host, None))
            .unwrap_or_else(|h| panic!("{h}"));
        assert_eq!(third, None);
        assert_eq!(
            scripts::entry_beam_count(&mut run.vm),
            Some(0),
            "the beam done"
        );
        // No beam in the part: at once.
        let mut plain = Headless::new();
        plain.step([false; 4]);
        plain.step([false; 4]);
        plain.request();
        let entry = plain
            .host(|vm, host| scripts::join_enter(vm, host, HERO, true))
            .unwrap_or_else(|h| panic!("{h}"));
        assert!(matches!(entry, Entry::Activated(_)), "{entry:?}");
        assert_eq!(scripts::entry_beam_count(&mut plain.vm), None);
        // The beam asked off: at once, and none made.
        let mut off = Headless::with_entry();
        off.step([false; 4]);
        off.step([false; 4]);
        off.request();
        let entry = off
            .host(|vm, host| scripts::join_enter(vm, host, HERO, false))
            .unwrap_or_else(|h| panic!("{h}"));
        assert!(matches!(entry, Entry::Activated(_)), "{entry:?}");
        assert_eq!(scripts::entry_beam_count(&mut off.vm), Some(0));
        assert!(columns(&off).is_empty());
    }

    /// AH.224: a hero taken off while his entry beam runs takes the beam
    /// with him (`Portal - Entry Effect Clean Up`), so nothing activates his
    /// minion after he's gone.
    #[test]
    fn a_hero_taken_off_before_his_beam_lands_leaves_none_to_activate_him() {
        let mut run = Headless::with_entry();
        run.step([false; 4]);
        run.step([false; 4]);
        run.request();
        run.host(|vm, host| scripts::join_enter(vm, host, HERO, true))
            .unwrap_or_else(|h| panic!("{h}"));
        run.host(|vm, host| scripts::entry_beams(vm, host, Some(HERO)))
            .unwrap_or_else(|h| panic!("{h}"));
        let files = run.files.clone();
        let unit = run.fighter;
        let gone = run.host(|vm, host| scripts::join_deactivate(vm, host, &files, unit, HERO));
        assert!(!gone.minion);
        assert_eq!(gone.halted, None);
        assert_eq!(scripts::entry_beam_count(&mut run.vm), Some(0));
        for _ in 0..5 {
            run.step([false; 4]);
            let m = run
                .host(|vm, host| scripts::entry_beams(vm, host, Some(HERO)))
                .unwrap_or_else(|h| panic!("{h}"));
            assert_eq!(m, None);
        }
        assert!(run.world.actor(HERO).is_none(), "never activated");
    }

    /// AH.23 headless on the synthetic fight: his figure's tag on the
    /// portal before his join, in strict mode on the TV's listing, holding
    /// 999 experience and 4,321 gold; his second attack's award (a point,
    /// through `Game - Award Experience`, as an orb pays) lands in its words
    /// as the scripts wrote it, the thousandth point.
    #[test]
    fn the_synthetic_fights_award_lands_in_his_figures_words() {
        use guacamole::figure::{Layout, Tag, Values};
        let mut run = Headless::new();
        run.step([false; 4]);
        run.step([false; 4]);
        let layout = Layout::of(&progression_rows()).unwrap();
        let tag = Tag {
            toy_id: 9,
            subtype: 0,
            serial: 1,
            values: Values {
                xp: 999,
                gold: 4_321,
                playtime_secs: 60,
                hat: 0,
            },
        };
        let data = run
            .host(|vm, host| figure::put_on_portal(vm, host, &layout, &tag))
            .unwrap_or_else(|h| panic!("{h}"));
        assert_eq!(figure::read(&run.vm, &layout, data), Some(tag.values));
        // Sized by the part's `Save - Set up Tag Data Fields`, a word for
        // every four bytes of the portal's regions: AH.11's live 44.
        let area = run.vm.field(data, "save data area").unwrap();
        assert_eq!(run.vm.set(area).map(<[Value]>::len), Some(44));
        // The slot `Portal - Enter Object` marks entered, as its links.
        let entered = |vm: &mut guac_script::Vm| {
            let g = vm.program().global_named("portal control data").unwrap();
            let pcd = vm.global(g).unwrap();
            let slot = vm
                .field(pcd, "loaded objects")
                .and_then(|s| vm.set(s).and_then(|e| e.first().copied()))
                .unwrap();
            vm.field(slot, "entered").map(|v| vm.value(v))
        };
        assert_eq!(entered(&mut run.vm), Some(Value::Int(0)), "not before");
        run.join();
        assert_eq!(entered(&mut run.vm), Some(Value::Int(1)), "at his join");
        run.step([false; 4]);
        run.step([false, true, false, false]);
        let after = figure::read(&run.vm, &layout, data).unwrap();
        assert_eq!(
            after,
            Values {
                xp: 1_000,
                ..tag.values
            },
            "the award in his words"
        );
    }

    /// AH.62's hook: a health from 0 (AH.26: a killing bite's work) to
    /// 99,999 is kept for the next frame; anything else is a 400 and keeps
    /// nothing.
    #[tokio::test]
    async fn the_health_hook_keeps_a_health_in_range_and_refuses_the_rest() {
        use tower::ServiceExt;
        let asked = AskedHealth::default();
        let routes = health_routes::<()>(&asked);
        for (body, status, kept) in [
            (r#"{"health":200}"#, 202, Some(200)),
            (r#"{"health":1}"#, 202, Some(1)),
            (r#"{"health":0}"#, 202, Some(0)),
            (r#"{"health":-1}"#, 400, None),
            (r#"{"health":100000}"#, 400, None),
            (r#"{"hp":200}"#, 400, None),
            ("200", 400, None),
        ] {
            *asked.0.lock().unwrap() = None;
            let response = routes
                .clone()
                .oneshot(
                    axum::http::Request::post("/api/_test/tv/health")
                        .header("content-type", "application/json")
                        .body(axum::body::Body::from(body))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), status, "{body}");
            assert_eq!(*asked.0.lock().unwrap(), kept, "{body}");
        }
    }

    /// AH.26's experience hook: 0 to 99,999 kept for the next frame;
    /// anything else a 400 keeping nothing.
    #[tokio::test]
    async fn the_experience_hook_keeps_one_in_range_and_refuses_the_rest() {
        use tower::ServiceExt;
        let asked = AskedExperience::default();
        let routes = experience_routes::<()>(&asked);
        for (body, status, kept) in [
            (r#"{"xp":999}"#, 202, Some(999)),
            (r#"{"xp":0}"#, 202, Some(0)),
            (r#"{"xp":99999}"#, 202, Some(99_999)),
            (r#"{"xp":100000}"#, 400, None),
            (r#"{"xp":-1}"#, 400, None),
            (r#"{"health":200}"#, 400, None),
        ] {
            *asked.0.lock().unwrap() = None;
            let response = routes
                .clone()
                .oneshot(
                    axum::http::Request::post("/api/_test/tv/experience")
                        .header("content-type", "application/json")
                        .body(axum::body::Body::from(body))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), status, "{body}");
            assert_eq!(*asked.0.lock().unwrap(), kept, "{body}");
        }
    }

    /// The synthetic attack the e2e suite throws with runs through the
    /// TV's join and listing in strict mode: his minion joins with his
    /// health and full health set, starts slot 6 on him and spawns his
    /// helper, unmoved; a press
    /// of his first attack starts
    /// slot 20 on him and spawns the ball over him, which flies up and on
    /// at 40 ft/s, falls by its 200 ft/s² onto the ground and is gone the
    /// step after it touches; his second attack starts slot 32.
    #[test]
    fn the_synthetic_attack_throws_through_the_join() {
        let mut run = Headless::new();
        run.step([false; 4]);
        run.step([false; 4]);
        let minion = run.join();
        for _ in 0..3 {
            run.step([false; 4]);
        }
        let numbers = hero_numbers(&run.vm, minion);
        assert_eq!(
            (numbers.health, numbers.health_max),
            (Some(ATTACK_HEALTH), Some(ATTACK_HEALTH_MAX))
        );
        assert_eq!(numbers.behaviour.as_deref(), Some("default"));
        let pivot = run.bench.heroes[&HERO].pivot;
        let helpers: Vec<_> = run
            .world
            .clones()
            .into_iter()
            .filter(|&c| c != HERO)
            .filter_map(|c| run.world.actor(c))
            .map(|a| {
                let name = a.template.and_then(|t| run.world.template(t));
                (name.map(|p| p.name.clone()), a.position, a.launched)
            })
            .collect();
        assert_eq!(
            helpers,
            [(Some(ATTACK_HELPER.to_owned()), pivot, false)],
            "his helper at his pivot"
        );
        // Held a step: one throw.
        let before = run.world.clones().len();
        run.step([true, false, false, false]);
        let slots: Vec<u32> = run
            .world
            .sequences()
            .iter()
            .filter(|q| q.actor == HERO)
            .filter_map(|q| run.world.clip_of(q).map(|(_, s)| s))
            .collect();
        assert_eq!(
            slots,
            [ATTACK_ARRIVAL_SLOT as u32, ATTACK_THROW_SLOT as u32],
            "his arrival's slot, then his throw's"
        );
        let new: Vec<Handle> = run.world.clones().into_iter().skip(before).collect();
        assert_eq!(new.len(), 1, "one ball");
        let ball = new[0];
        let a = run.world.actor(ball).unwrap();
        let name = a
            .template
            .and_then(|t| run.world.template(t))
            .map(|p| p.name.clone());
        assert_eq!(name.as_deref(), Some(ATTACK_BALL));
        assert!(a.launched, "sent flying");
        let up = (a.position.y - pivot.y) / guacamole::script_engine::METRES_PER_FOOT;
        assert!(up > 4.0 && up < 6.0, "{up} ft over his pivot");
        // Holding on throws no more; it lands and is gone.
        let mut gone = None;
        for k in 0..120 {
            run.step([true, false, false, false]);
            if run.world.removed(ball) {
                gone = Some(k);
                break;
            }
        }
        let a = run.world.actor(ball).unwrap();
        assert!(gone.is_some(), "it never landed: {:?}", a.position);
        let across = Vec3::new(a.position.x - pivot.x, 0.0, a.position.z - pivot.z).length();
        assert!(across > 1.0, "{across} m ahead");
        assert_eq!(
            run.world.clones().len(),
            before + 1,
            "held, no second throw"
        );
        // The second attack's press: its slot.
        run.step([false; 4]);
        run.step([false, true, false, false]);
        let last = run.world.sequences().last().unwrap();
        assert_eq!(
            run.world.clip_of(last).map(|(_, s)| s),
            Some(ATTACK_SECOND_SLOT as u32)
        );
    }

    /// The scripts' log over a copy started again (openspec AH.184): his
    /// throw pressed again while its clip plays is refused, nothing logged;
    /// pressed in its clip's last two frames it starts that copy again,
    /// which the log reads as his throw started once more, and the copy is
    /// one entry among the clips it logs as ended when they play out.
    #[test]
    fn a_throw_started_again_is_logged_started_and_kept_once() {
        let throw = ATTACK_THROW_SLOT as u32;
        let mut run = Headless::new();
        run.step([false; 4]);
        run.step([false; 4]);
        run.join();
        let mut steps = ScriptSteps::default();
        let log = |run: &Headless, steps: &mut ScriptSteps| -> Vec<u32> {
            let mut entry = ScriptStep::default();
            record(&run.world, Some(HERO), true, steps, &mut entry);
            entry.started.iter().map(|s| s.slot).collect()
        };
        for _ in 0..3 {
            run.step([false; 4]);
        }
        log(&run, &mut steps);
        run.step([true, false, false, false]);
        assert_eq!(log(&run, &mut steps), [throw]);
        let copy = |run: &Headless| {
            let at: Vec<usize> = (0..run.world.sequences().len())
                .filter(|&i| {
                    let s = &run.world.sequences()[i];
                    s.actor == HERO && run.world.clip_of(s).is_some_and(|(_, x)| x == throw)
                })
                .collect();
            assert_eq!(at.len(), 1, "one copy of his throw");
            at[0]
        };
        let i = copy(&run);
        let n = run.world.sequences().len();
        // Pressed again with time left: refused.
        run.step([false; 4]);
        run.step([true, false, false, false]);
        assert_eq!(log(&run, &mut steps), Vec::<u32>::new(), "refused");
        let mut k = 0;
        while run.world.sequences()[i].time_remaining() > 0.0 {
            run.step([false; 4]);
            assert_eq!(log(&run, &mut steps), Vec::<u32>::new());
            k += 1;
            assert!(k < 60, "his throw never reached its end");
        }
        // In its last two frames: started again, the one copy.
        run.step([true, false, false, false]);
        assert_eq!(log(&run, &mut steps), [throw], "started again");
        assert_eq!(copy(&run), i);
        assert_eq!(run.world.sequences().len(), n, "no new copy");
        assert_eq!(
            steps.playing.iter().filter(|&&(j, ..)| j == i).count(),
            1,
            "kept once, so ended once"
        );
    }

    // ---- AH.27: the breakables on the TV's listing ------------------------

    /// The TV's install (openspec AH.27): the run on the TV's listing, the
    /// level's placements given their palettes by the model each names
    /// (the far barrel's), none for one that names no model, the run's
    /// listing the breakables' (the setup ticks, not inert).
    #[test]
    fn the_tvs_install_gives_the_levels_placements_their_palettes() {
        use guac_formats::script::builder::{
            SMASH_BARREL, SMASH_FAR, SMASH_FAR_MODEL, SMASH_SETUP,
        };
        let tmp = tempfile::tempdir().unwrap();
        write_smash(tmp.path(), BARREL_AT);
        let linked = level_scripts::load(tmp.path(), LEVEL).unwrap();
        let level = *linked.order.last().unwrap();
        let obj = |name: &str| {
            linked
                .placements
                .placed
                .iter()
                .find(|p| p.name == name && p.obj.unit == level)
                .unwrap()
                .obj
        };
        let (far, near, setup) = (obj(SMASH_FAR), obj(SMASH_BARREL), obj(SMASH_SETUP));
        let mut world = World::new();
        install(
            &mut world,
            Part {
                program: Arc::new(linked.program),
                files: linked.placements,
                order: linked.order,
                fighters: linked.fighters,
                streams: Vec::new(),
                stream_ids: Vec::new(),
                card_streams: Default::default(),
                walkers: Vec::new(),
                left_out: Vec::new(),
                layout: None,
                // Slot 1 an additive clip whose entry loops (openspec
                // AS.442: a person's look, a talk).
                palettes: vec![guacamole::level_scripts::ScriptPalette {
                    owner: SMASH_FAR_MODEL.to_owned(),
                    lengths: vec![0.0, 0.5],
                    infos: vec![
                        Default::default(),
                        scripts::ClipInfo {
                            looping: true,
                            ..scripts::ClipInfo::of(true, false, false)
                        },
                    ],
                    names: vec![String::new(), "Far_Look.ma".into()],
                }],
                card_palettes: Vec::new(),
                sounds: None,
                interface: None,
                level: LEVEL.to_owned(),
                levels: Vec::new(),
                extract: None,
                interface_keys: Vec::new(),
            },
        );
        let w = world.resource::<ScriptWorld>();
        assert_eq!(w.level(), Some(LEVEL), "whose own people its are (AS.176)");
        assert_eq!(w.palette(far), Some(&[0.0, 0.5][..]));
        assert_eq!(w.palette(near), None);
        // Its kinds, loops and names as the headless runs set them (AS.442:
        // the TV set the lengths alone, so its additive clips read base).
        let info = w.clip_info(far, 1);
        assert_eq!(
            (info.kind, info.looping),
            (scripts::ClipInfo::ADDITIVE, true)
        );
        assert_eq!(w.clip_name(far, 1), Some("Far_Look.ma"));
        assert_eq!(w.clip_name(far, 0), None);
        let rt = world.resource::<ScriptRuntime>();
        let h = w.handles()[&setup];
        assert!(!rt.vm.inert().contains(&h), "the setup runs");
    }

    /// openspec AS.157, the au-ship-parts review: the TV's install with a
    /// stream linked after the level gives the stream's placements their
    /// palettes as it gives the level's (the ship's engines turn on their
    /// own clips), lists the scripts they name, and hands the run the
    /// stream's unit and part id for its start.
    #[test]
    fn the_tvs_install_gives_a_streams_placements_their_palettes() {
        use guac_formats::script::builder::{SMASH_FAR, SMASH_FAR_MODEL, SMASH_SETUP};
        let tmp = tempfile::tempdir().unwrap();
        write_smash(tmp.path(), BARREL_AT);
        let stream = "ship_part_900".to_owned();
        let to = tmp.path().join(guac_extract::levels::script_path(&stream));
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(
            tmp.path().join(guac_extract::levels::script_path(LEVEL)),
            to,
        )
        .unwrap();
        let linked =
            level_scripts::load_with_streams(tmp.path(), LEVEL, std::slice::from_ref(&stream))
                .unwrap();
        let [unit] = linked.streams[..] else {
            panic!("{:?}", linked.streams)
        };
        let placed = |name: &str| {
            linked
                .placements
                .placed
                .iter()
                .find(|p| p.name == name && p.obj.unit == unit)
                .unwrap()
                .clone()
        };
        let far = placed(SMASH_FAR).obj;
        let script = placed(SMASH_SETUP).script.expect("the setup's script");
        let mut world = World::new();
        install(
            &mut world,
            Part {
                program: Arc::new(linked.program),
                files: linked.placements,
                order: linked.order,
                fighters: linked.fighters,
                streams: linked.streams,
                stream_ids: linked.stream_ids,
                card_streams: linked.card_streams,
                walkers: Vec::new(),
                left_out: Vec::new(),
                layout: None,
                palettes: vec![guacamole::level_scripts::ScriptPalette {
                    owner: SMASH_FAR_MODEL.to_owned(),
                    lengths: vec![0.0, 0.5],
                    infos: vec![Default::default(); 2],
                    names: vec![String::new(); 2],
                }],
                card_palettes: Vec::new(),
                sounds: None,
                interface: None,
                level: LEVEL.to_owned(),
                levels: Vec::new(),
                extract: None,
                interface_keys: Vec::new(),
            },
        );
        let w = world.resource::<ScriptWorld>();
        assert_eq!(w.palette(far), Some(&[0.0, 0.5][..]), "the stream's");
        assert_eq!(w.ship_parts.units, [unit]);
        assert_eq!(w.ship_parts.ids, [900]);
        let rt = world.resource::<ScriptRuntime>();
        assert!(
            rt.vm
                .config()
                .whitelist
                .lists("the stream's setup", &script),
            "{script}"
        );
    }

    /// openspec AS.483: the TV's install gives a card game stream's
    /// placements the card game's palettes, each slot's length, kind, loop
    /// and name as a level's (the board times its flips by them), and the
    /// level's own placements none of them; without the card palettes the
    /// stream's hold none.
    #[test]
    fn the_tvs_install_gives_the_card_streams_placements_their_palettes() {
        use guac_formats::script::builder::{SMASH_FAR, SMASH_FAR_MODEL};
        let install_with = |card_palettes: Vec<guacamole::level_scripts::ScriptPalette>| {
            let tmp = tempfile::tempdir().unwrap();
            write_smash(tmp.path(), BARREL_AT);
            let stream = "ship_part_900".to_owned();
            let to = tmp.path().join(guac_extract::levels::script_path(&stream));
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(
                tmp.path().join(guac_extract::levels::script_path(LEVEL)),
                to,
            )
            .unwrap();
            let linked =
                level_scripts::load_with_streams(tmp.path(), LEVEL, std::slice::from_ref(&stream))
                    .unwrap();
            let [unit] = linked.streams[..] else {
                panic!("{:?}", linked.streams)
            };
            let far_in = |u: u16| {
                linked
                    .placements
                    .placed
                    .iter()
                    .find(|p| p.name == SMASH_FAR && p.obj.unit == u)
                    .unwrap()
                    .obj
            };
            let (card_far, level_far) = (far_in(unit), far_in(unit - 1));
            let mut world = World::new();
            install(
                &mut world,
                Part {
                    program: Arc::new(linked.program),
                    files: linked.placements,
                    order: linked.order,
                    fighters: linked.fighters,
                    // The stream linked as the board, not as a ship part.
                    streams: Vec::new(),
                    stream_ids: Vec::new(),
                    card_streams: guacamole::card_game::CardStreams::linked(
                        &[guacamole::card_game::BOARD],
                        &[unit],
                    ),
                    walkers: Vec::new(),
                    left_out: Vec::new(),
                    layout: None,
                    palettes: Vec::new(),
                    card_palettes,
                    sounds: None,
                    interface: None,
                    level: LEVEL.to_owned(),
                    levels: Vec::new(),
                    extract: None,
                    interface_keys: Vec::new(),
                },
            );
            (world, card_far, level_far)
        };
        let (world, card_far, level_far) =
            install_with(vec![guacamole::level_scripts::ScriptPalette {
                owner: SMASH_FAR_MODEL.to_owned(),
                lengths: vec![0.0, 0.5],
                infos: vec![
                    Default::default(),
                    scripts::ClipInfo {
                        looping: true,
                        ..scripts::ClipInfo::of(true, false, false)
                    },
                ],
                names: vec![String::new(), "Flip.ma".into()],
            }]);
        let w = world.resource::<ScriptWorld>();
        assert_eq!(w.palette(card_far), Some(&[0.0, 0.5][..]), "the board's");
        assert!(w.clip_info(card_far, 1).looping);
        assert_eq!(w.clip_name(card_far, 1), Some("Flip.ma"));
        assert_eq!(w.palette(level_far), None, "the level's own: none");
        let (world, card_far, _) = install_with(Vec::new());
        let w = world.resource::<ScriptWorld>();
        assert_eq!(w.palette(card_far), None, "without the part");
    }

    /// The TV's install with the interface's part (openspec AT.9, the
    /// review's): the run's members registered as the model's (`value set`
    /// a set reference on the host, a sprite's `width` the host's), the
    /// world holding a copy of the part's model, and leaving the level
    /// installing a fresh copy again, what the last run made in it gone;
    /// without the part the members stay the earlier tables' cells and the
    /// world holds none.
    #[test]
    fn the_tvs_install_holds_the_interfaces_model_only_with_its_part() {
        use guac_interface::Model;
        use guac_interface::keeper::BASES;
        use guac_ir::interface::{Content, Matrix, Template};
        use guac_script::{Kind, MemberId, Obj, Place};
        let tmp = tempfile::tempdir().unwrap();
        write_smash(tmp.path(), BARREL_AT);
        let template = Template {
            name: "Generic_Container".into(),
            object: 7,
            properties: (1 << 16) | 3,
            flags: 0,
            position: [0, 0],
            z_depth: 0.0,
            priority: 0.0,
            width: 237.0,
            height: 96.0,
            scale: [100.0; 3],
            color: [0x80, 0x80, 0x80, 0xFF],
            replace_color: [0x80, 0x80, 0x80, 0],
            num_value: 0,
            depth: 0.0,
            init_matrix: Matrix::default(),
            matrix: Matrix::default(),
            content: Content::Container,
            string: None,
        };
        let box_obj = Obj { unit: 1, index: 7 };
        let mut model = Model::new(BASES);
        model.add_template(Some(box_obj), &template, Value::Null);
        let part = guacamole::interface_host::InterfacePart {
            keeper: guac_interface::Keeper::new(model),
            read: Vec::new(),
            missing: Vec::new(),
            refused: Vec::new(),
            took: std::time::Duration::ZERO,
        };
        let sprites = part.templates();
        let installed = |interface: Option<guacamole::interface_host::InterfacePart>| {
            let linked = level_scripts::load(tmp.path(), LEVEL).unwrap();
            let mut world = World::new();
            install(
                &mut world,
                Part {
                    program: Arc::new(linked.program),
                    files: linked.placements,
                    order: linked.order,
                    fighters: linked.fighters,
                    streams: Vec::new(),
                    stream_ids: Vec::new(),
                    card_streams: Default::default(),
                    walkers: Vec::new(),
                    left_out: Vec::new(),
                    layout: None,
                    palettes: Vec::new(),
                    card_palettes: Vec::new(),
                    sounds: None,
                    interface,
                    level: LEVEL.to_owned(),
                    levels: Vec::new(),
                    extract: None,
                    interface_keys: Vec::new(),
                },
            );
            world
        };
        let member = |world: &World, ns: &str, name: &str| {
            let rt = world.resource::<ScriptRuntime>();
            rt.vm
                .config()
                .members
                .get(MemberId::named(ns, name))
                .map(|(spec, place)| (spec.kind, place))
        };
        let mut world = installed(Some(part));
        assert_eq!(
            member(&world, "stringconverter", "value set"),
            Some((Kind::SetRef, Place::Host))
        );
        assert_eq!(
            member(&world, "spriteinfo", "width"),
            Some((Kind::Float, Place::Host))
        );
        let held = world.resource::<ScriptWorld>().interface().unwrap();
        assert_eq!(held.model().len(), sprites);
        // A run's clone in its model, then the level left.
        let mut grown = held.clone();
        assert!(
            grown
                .spawn(Value::Object(box_obj), None, None, Value::Null)
                .is_some()
        );
        world.resource_mut::<ScriptWorld>().set_interface(grown);
        reinstall(&mut world);
        let again = world.resource::<ScriptWorld>().interface().unwrap();
        assert_eq!(again.model().len(), sprites, "a fresh copy");
        assert!(again.instances().is_empty());
        // Without the part: the cells, no model.
        let world = installed(None);
        assert!(world.resource::<ScriptWorld>().interface().is_none());
        assert_ne!(
            member(&world, "stringconverter", "value set").map(|(k, _)| k),
            Some(Kind::SetRef)
        );
        assert_ne!(
            member(&world, "spriteinfo", "width"),
            Some((Kind::Float, Place::Host))
        );
    }

    /// Where the synthetic barrel stands: 3 m ahead of the headless hero
    /// along his facing, on the open ground, inside the ball's arc.
    const BARREL_AT: [f32; 3] = [0.0, 0.0, 3.0];

    impl Headless {
        /// A file placement's handle by its name, in the level's file.
        fn placed(&self, name: &str) -> (Obj, Handle) {
            let p = self
                .files
                .placed
                .iter()
                .find(|p| p.name == name && p.obj.unit == self.level)
                .unwrap_or_else(|| panic!("no {name}"));
            (p.obj, self.world.handles()[&p.obj])
        }

        /// The clones made so far whose template is named `name`.
        fn clones_named(&self, name: &str) -> Vec<Handle> {
            self.world
                .clones()
                .into_iter()
                .filter(|&c| self.world.name(c) == name)
                .collect()
        }

        /// The init chain's two steps, his figure's tag holding `values`,
        /// then the join and a step: his figure's tag data.
        fn joined_holding(&mut self, layout: &Layout, values: figure::Values) -> Value {
            self.step([false; 4]);
            self.step([false; 4]);
            let tag = figure::Tag {
                toy_id: 9,
                subtype: 0,
                serial: 1,
                values,
            };
            let data = self
                .host(|vm, host| figure::put_on_portal(vm, host, layout, &tag))
                .unwrap_or_else(|h| panic!("{h}"));
            self.join();
            self.step([false; 4]);
            data
        }
    }

    /// AH.27 headless on the synthetic breakable, in strict mode on the
    /// TV's listing: a press throws the ball, which takes the barrel off
    /// where it meets it, high over the ground (not on the floor past it),
    /// and goes with it; a coin comes out where the barrel stood, touches
    /// him beside it and pays its gold into his figure's words, the barrel
    /// never broken twice.
    #[test]
    fn a_throw_breaks_the_synthetic_barrel_and_its_coin_pays_his_figure() {
        use guac_formats::script::builder::{ATTACK_BALL, SMASH_BARREL, SMASH_COIN, SMASH_GOLD};
        let mut run = Headless::smash(BARREL_AT);
        let layout = Layout::of(&progression_rows()).unwrap();
        let start = figure::Values {
            xp: 10,
            gold: 5,
            playtime_secs: 0,
            hat: 0,
        };
        let data = run.joined_holding(&layout, start);
        let (barrel_obj, barrel) = run.placed(SMASH_BARREL);
        assert!(!run.world.taken_off(barrel_obj));
        run.step([true, false, false, false]);
        let ball = *run.clones_named(ATTACK_BALL).first().expect("the ball");
        let mut broke = None;
        for k in 0..60 {
            run.step([false; 4]);
            if run.world.taken_off(barrel_obj) {
                broke = Some(k);
                break;
            }
        }
        let broke = broke.expect("the barrel broke");
        assert!(run.world.removed(barrel));
        assert!(run.world.removed(ball), "the ball with it");
        let at = run.world.actor(ball).unwrap().position;
        let barrel_at = Vec3::from_array(BARREL_AT);
        assert!(at.y > 0.3, "met it over the ground: {at}");
        assert!(
            (at - barrel_at).with_y(0.0).length() < 1.5,
            "where the barrel stands: {at}"
        );
        let coins = run.clones_named(SMASH_COIN);
        assert_eq!(coins.len(), 1, "one coin, at step {broke}");
        let coin = run.world.actor(coins[0]).unwrap().position;
        assert!(coin.distance(barrel_at) < 1e-4, "where it stood: {coin}");
        for _ in 0..5 {
            run.step([false; 4]);
        }
        assert!(run.world.removed(coins[0]), "taken");
        assert_eq!(
            figure::read(&run.vm, &layout, data),
            Some(figure::Values {
                gold: start.gold + SMASH_GOLD as u32,
                ..start
            }),
            "its gold in his words"
        );
        // A second throw finds nothing to break.
        for _ in 0..40 {
            run.step([false; 4]);
        }
        run.step([true, false, false, false]);
        for _ in 0..60 {
            run.step([false; 4]);
        }
        assert_eq!(run.clones_named(SMASH_COIN).len(), 1, "no second coin");
        assert_eq!(run.clones_named(ATTACK_BALL).len(), 2);
    }

    /// AS.63: a clone draws its template's model's parts by path, unless
    /// `props::UNDRAWN_SPAWNS` names its template (a pebble whose model a
    /// placement of the level shares draws nothing) or it has no template,
    /// no model or one the level lacks.
    #[test]
    fn a_clone_draws_its_templates_model_unless_named_left_out() {
        let parts = vec![(
            bevy::asset::Handle::<Mesh>::default(),
            bevy::asset::Handle::default(),
        )];
        let models = std::collections::HashMap::from([("pebble.mdl".to_owned(), parts)]);
        let template = |name: &str, model: Option<&str>| {
            let mut p = scripts::Placed::named(Obj { unit: 4, index: 7 }, name, None, 5);
            p.model = model.map(str::to_owned);
            p
        };
        let rock = template("Cave_effects_rock", Some("pebble.mdl"));
        assert_eq!(clone_parts(Some(&rock), &models).map(Vec::len), Some(1));
        let pebble = template(guacamole::props::UNDRAWN_SPAWNS[0], Some("pebble.mdl"));
        assert!(clone_parts(Some(&pebble), &models).is_none());
        assert!(clone_parts(Some(&template("bare", None)), &models).is_none());
        assert!(clone_parts(Some(&template("other", Some("x.mdl"))), &models).is_none());
        assert!(clone_parts(None, &models).is_none());
    }

    /// The AS.153 review: a clone drawing nothing with parts to draw was
    /// taken off, so it's drawn afresh; one drawing, or with nothing to
    /// draw, stays as it is.
    #[test]
    fn a_clone_back_from_a_pool_is_drawn_afresh() {
        let part = (
            bevy::asset::Handle::default(),
            bevy::asset::Handle::default(),
        );
        let some = vec![part];
        let none = Vec::new();
        let drawn = |draws| CloneDrawn {
            draws,
            attack: false,
        };
        assert!(comes_back(&drawn(false), Some(&some)));
        assert!(!comes_back(&drawn(true), Some(&some)));
        assert!(!comes_back(&drawn(false), Some(&none)));
        assert!(!comes_back(&drawn(false), None));
    }

    /// openspec AS.531: the clone draw asks the level for a joined card
    /// archive's models, a level with nothing loaded included (the read
    /// waits for it), and asks nothing on a run that joined none.
    #[test]
    fn the_clone_draw_asks_for_a_joined_card_archives_models() {
        use bevy::ecs::system::RunSystemOnce;
        let tmp = tempfile::tempdir().unwrap();
        write_attack(tmp.path());
        let files = level_scripts::load(tmp.path(), LEVEL).unwrap().placements;
        let handles = headless_handles(&files);
        let board = guacamole::card_game::BOARD;
        let mut app = App::new();
        app.insert_resource(ScriptWorld::new(
            &files,
            &handles,
            headless_objects(&handles),
        ))
        .insert_resource(Level::new(false));
        app.world_mut().run_system_once(draw_clones).unwrap();
        assert!(!app.world().resource::<Level>().card_asked(board));
        app.world_mut()
            .resource_mut::<ScriptWorld>()
            .card_streams
            .joined
            .push((board, 4));
        app.world_mut().run_system_once(draw_clones).unwrap();
        assert!(app.world().resource::<Level>().card_asked(board));
    }

    /// openspec AS.664: a drawn clone hung on something is put at its
    /// actor's place by the hands' pass, this step's; one hanging on nothing
    /// and one drawing nothing are left as they are.
    #[test]
    fn a_hung_clone_takes_this_steps_place() {
        use bevy::ecs::system::RunSystemOnce;
        let tmp = tempfile::tempdir().unwrap();
        write_attack(tmp.path());
        let files = level_scripts::load(tmp.path(), LEVEL).unwrap().placements;
        let mut app = App::new();
        let hung = app.world_mut().spawn(ScriptClone(Value::Null)).id();
        let loose = app.world_mut().spawn(ScriptClone(Value::Null)).id();
        let mut handles = headless_handles(&files);
        handles.insert(files.placed[0].obj, hung.to_bits());
        handles.insert(files.placed[1].obj, loose.to_bits());
        let owner = handles[&files.placed[2].obj];
        let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        assert!(world.hang(hung.to_bits(), owner, 0));
        let drawn = CloneDrawn {
            draws: true,
            attack: false,
        };
        let stale = Transform::from_xyz(9.0, 9.0, 9.0);
        app.world_mut().entity_mut(hung).insert((drawn, stale));
        app.world_mut().entity_mut(loose).insert((drawn, stale));
        let want = clone_transform(world.actor(hung.to_bits()).unwrap());
        assert_ne!(want, stale);
        app.insert_resource(world);
        app.world_mut().run_system_once(place_hung_clones).unwrap();
        assert_eq!(*app.world().get::<Transform>(hung).unwrap(), want);
        assert_eq!(*app.world().get::<Transform>(loose).unwrap(), stale);
        app.world_mut().entity_mut(hung).insert((
            CloneDrawn {
                draws: false,
                attack: false,
            },
            stale,
        ));
        app.world_mut().run_system_once(place_hung_clones).unwrap();
        assert_eq!(*app.world().get::<Transform>(hung).unwrap(), stale);
    }

    /// openspec AV.15: a clone taken off sheds its entity's draw at the
    /// step's sweep, once the emitters have looked at it (a burst it owed
    /// still fires), keeping its handle and its look; put back on, it's a
    /// script clone again, drawn afresh. On the base each kept its
    /// transform, interpolation and parts for the rest of the stay.
    #[test]
    fn a_clone_taken_off_retires_its_entity_and_wakes_put_back() {
        let tmp = tempfile::tempdir().unwrap();
        write_attack(tmp.path());
        let files = level_scripts::load(tmp.path(), LEVEL).unwrap().placements;
        let mut app = App::new();
        let clone = app
            .world_mut()
            .spawn((ScriptClone(Value::Int(3)), Transform::IDENTITY))
            .id();
        let part = app.world_mut().spawn(ChildOf(clone)).id();
        let mut handles = headless_handles(&files);
        let obj = files.placed[0].obj;
        handles.insert(obj, clone.to_bits());
        let world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        app.insert_resource(world)
            .init_resource::<crate::emitters::ParticleReport>();
        let retire = app.world_mut().register_system(retire_clones);
        let step = |app: &mut App| {
            app.world_mut()
                .resource_mut::<ScriptWorld>()
                .advance(1.0 / 60.0, &mut guacamole::script_engine::NoEngine);
            app.world_mut().run_system(retire).unwrap();
        };
        step(&mut app);
        assert!(app.world().get::<ScriptClone>(clone).is_some(), "on");
        assert!(app.world_mut().resource_mut::<ScriptWorld>().take_off(obj));
        step(&mut app);
        // Not looked at yet: it waits, still a clone.
        assert!(app.world().get::<ScriptClone>(clone).is_some(), "waits");
        app.world_mut()
            .entity_mut(clone)
            .insert(crate::emitters::Looked);
        app.world_mut().run_system(retire).unwrap();
        let e = app.world().entity(clone);
        assert!(e.get::<ScriptClone>().is_none() && e.get::<Transform>().is_none());
        assert_eq!(e.get::<RetiredClone>().map(|r| r.0), Some(Value::Int(3)));
        assert!(e.contains::<crate::emitters::Looked>(), "its look kept");
        assert!(app.world().get_entity(part).is_err(), "its parts gone");
        // Put back on, as a pool's reset does: a clone again.
        assert!(app.world_mut().resource_mut::<ScriptWorld>().put_back(obj));
        step(&mut app);
        let e = app.world().entity(clone);
        assert_eq!(e.get::<ScriptClone>().map(|c| c.0), Some(Value::Int(3)));
        assert!(e.get::<RetiredClone>().is_none());
    }

    /// openspec AS.1124: a clone hung on a hero's node is drawn leaned with
    /// him on a slope, about his pivot; upright, where the scripts hold it.
    #[test]
    fn a_clone_on_a_heros_node_is_drawn_leaned_with_him() {
        use bevy::ecs::system::RunSystemOnce;
        let tmp = tempfile::tempdir().unwrap();
        write_attack(tmp.path());
        let files = level_scripts::load(tmp.path(), LEVEL).unwrap().placements;
        let mut app = App::new();
        let hung = app.world_mut().spawn(ScriptClone(Value::Null)).id();
        let pivot = Vec3::new(1.0, 2.0, 3.0);
        let hero = Hero::new(
            guac_motion::tuning::eruptor_solid(),
            guac_motion::tuning::Tuning::ERUPTOR,
            pivot,
            0.0,
        );
        let body = app
            .world_mut()
            .spawn(crate::hero::HeroBody {
                hero,
                exclude: Vec::new(),
                before: pivot,
            })
            .id();
        let mut handles = headless_handles(&files);
        handles.insert(files.placed[0].obj, hung.to_bits());
        let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        world.set_nodes(
            body.to_bits(),
            vec![guacamole::script_engine::NodePose::at(Vec3::new(
                0.0, 1.5, 0.0,
            ))],
        );
        assert!(world.hang(hung.to_bits(), body.to_bits(), 0));
        let drawn = CloneDrawn {
            draws: true,
            attack: false,
        };
        app.world_mut()
            .entity_mut(hung)
            .insert((drawn, Transform::default()));
        let held = clone_transform(world.actor(hung.to_bits()).unwrap());
        app.insert_resource(world);
        app.world_mut().run_system_once(place_hung_clones).unwrap();
        assert_eq!(
            *app.world().get::<Transform>(hung).unwrap(),
            held,
            "upright"
        );
        let lean = Quat::from_rotation_x(31f32.to_radians());
        app.world_mut()
            .get_mut::<crate::hero::HeroBody>(body)
            .unwrap()
            .hero
            .up = lean * Vec3::Y;
        app.world_mut().run_system_once(place_hung_clones).unwrap();
        let t = *app.world().get::<Transform>(hung).unwrap();
        let want = pivot + lean * (held.translation - pivot);
        assert!(t.translation.distance(want) < 1e-5, "{t:?} for {want}");
        assert!(t.rotation.angle_between(lean * held.rotation) < 1e-3);
    }

    /// AG.60: a clone the scripts make before the level's loaded (the
    /// start's, run from the part's link) isn't settled as drawing nothing:
    /// it waits, undecided, for the level's models.
    #[test]
    fn a_clone_made_before_the_level_loads_waits_for_its_models() {
        use bevy::ecs::system::RunSystemOnce;
        let tmp = tempfile::tempdir().unwrap();
        write_attack(tmp.path());
        let files = level_scripts::load(tmp.path(), LEVEL).unwrap().placements;
        let mut app = App::new();
        let clone = app.world_mut().spawn(ScriptClone(Value::Null)).id();
        // Its actor: a placement's, answering for the clone's entity.
        let mut handles = headless_handles(&files);
        handles.insert(files.placed[0].obj, clone.to_bits());
        let world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        assert!(world.actor(clone.to_bits()).is_some());
        app.insert_resource(world)
            .insert_resource(Level::new(false));
        app.world_mut().run_system_once(draw_clones).unwrap();
        assert!(app.world().entity(clone).get::<CloneDrawn>().is_none());
    }
}
