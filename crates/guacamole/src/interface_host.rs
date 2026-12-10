//! The original's interface on the run (openspec AT.9, design decisions 1
//! and 10): the model the run holds, loaded at its install off the
//! extract's interface part and the level's sprites part, and the host's
//! side of forwarding the interface's members to it. What a member does is
//! `guac-interface`'s ([`guac_interface::Keeper`]); the host only decides
//! what goes there:
//!
//! - every one of the interface's 64 members, but `spritematrixmeasurement.id`
//!   on what isn't a sprite (an actor's, a placement's `_ID`), which the
//!   host answers as before;
//! - the gameplay viewport's `container sprite`, the model's `RT Viewport
//!   0` (the camera's framing reads its screen size, AG.28: the model
//!   answers 1280 by 720 as the host's own container did), and its `title
//!   safe zone`, the model's title-safe info;
//! - any member on one of the keeper's objects (a sprite, a string, a
//!   converter, a sprite's scale, an initial matrix);
//! - a spawn of a sprite template or a sprite (an instance, not an actor)
//!   and a remove of a sprite.
//!
//! A run holds a model only when its part loaded: [`with_interface`]
//! registers the members then, and a run without keeps the earlier tables'
//! value cells, as before AT.9.
//!
//! What the model draws reaches the TV by name (openspec AS.99): the TV
//! draws its own HUD and screens, so most of the model's sprites stay
//! unseen, and [`DRAWN_SPRITES`] lists the templates whose clones it draws
//! as the model lays them out, [`ScriptWorld::drawn_sprites`]. The next
//! script sprite joins by its template's name.

use std::path::Path;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use guac_extract::intros::IrFormat;
use guac_interface::Keeper;
use guac_interface::draw::Entry;
use guac_interface::load::{self, Imports, Keys};
use guac_interface::sprite::State;
use guac_ir::interface::{Interface, RECORD};
use guac_script::{Access, Answer, Config, HostFault, MemberId, Value, members};

use crate::script_engine::Object;
use crate::script_members::Member;
use crate::scripts::ScriptWorld;

/// `viewportinfo.title safe zone`, hashed once: [`ScriptWorld::to_interface`]
/// asks it of nearly every member access a run holding the model makes.
static TITLE_SAFE_ZONE: LazyLock<MemberId> =
    LazyLock::new(|| MemberId::named("viewportinfo", "title safe zone"));

/// `system.object namer`, hashed once for the same reason (openspec AS.268).
static OBJECT_NAMER: LazyLock<MemberId> =
    LazyLock::new(|| MemberId::named("system", "object namer"));

/// The model's view of the objects the run holds: their names, for
/// `nameextractor.name checksum` (openspec AS.268).
struct Names<'a>(&'a ScriptWorld);

impl guac_interface::World for Names<'_> {
    fn name_of(&self, value: Value) -> Option<String> {
        self.0.name_of_value(value)
    }
}

/// The sprite templates whose clones the TV draws over a level (openspec
/// AS.99), by name: a carried bomb's countdown numbers, and the mark level
/// 209's enemy war machine puts up while its wind-up is open to the war
/// machine's punch (openspec AS.1845, `209_AttackIndicatorScript.ai`: the
/// PS3's own, the pad type the TV answers).
pub const DRAWN_SPRITES: [&str; 2] = ["Bomb_Counter", "AttackButton_Sprite_PS3"];

/// The sprite templates whose whole box the TV draws as the model lays it
/// out (openspec AS.1930): a timer's clock face (`UI - Create Timer` hangs
/// it, its two hands and the time's digits on a titled box), so the box it
/// hangs on and all hung under that are drawn with it.
pub const DRAWN_BOXES: [&str; 1] = ["ClockFrame"];

/// The boxes [`DRAWN_BOXES`]' awake sprites hang on, in `model`.
fn drawn_boxes(model: &guac_interface::Model) -> Vec<guac_interface::sprite::SpriteId> {
    (0..model.len() as u32)
        .map(guac_interface::sprite::SpriteId)
        .filter_map(|id| {
            let s = model.sprite(id);
            (s.state == State::Awake && DRAWN_BOXES.contains(&s.name.as_str()))
                .then_some(s.parent)
                .flatten()
        })
        .collect()
}

/// Sprites a drawn box holds that the TV leaves out: the box's blur pane,
/// a mask for the blur the original lays under it, which drawn as an image
/// is a grey square of noise over the digits (stand-in ledger: `ui-blur`).
pub const UNDRAWN_IN_BOXES: [&str; 1] = ["UI_Blurbox_Warp"];

/// The button-icon models the TV draws where the model lays them out, by
/// file name (openspec AS.1984): a gesture's prompt (`UI_Controller_Prompt`'s
/// `PS3Controller`) hangs the disc's pad icon on it. The model holds no image
/// for it and the disc's icon names a PlayStation button, so the TV draws
/// its own button prompt over the rect instead (stand-in ledger:
/// `button-prompt`).
pub const DRAWN_ICONS: [&str; 1] = ["ButtonIcons_HD_ps3.mdl"];

/// Whether `path` (a model's build path) is one of [`DRAWN_ICONS`].
pub fn is_drawn_icon(path: &str) -> bool {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    DRAWN_ICONS.iter().any(|i| i.eq_ignore_ascii_case(file))
}

/// One button icon the model lays out this frame ([`DRAWN_ICONS`]), in frame
/// pixels (1280 by 720).
#[derive(Debug, Clone, PartialEq)]
pub struct IconQuad {
    /// The sprite's name (its template's).
    pub sprite: String,
    /// The model's file name.
    pub model: String,
    /// Left, top, right, bottom.
    pub rect: [f32; 4],
}

/// Whether sprite `id` is drawn: a [`DRAWN_SPRITES`] template's, or one of
/// `boxes` or hung (at any depth) under one, but [`UNDRAWN_IN_BOXES`].
fn drawn(
    model: &guac_interface::Model,
    boxes: &[guac_interface::sprite::SpriteId],
    id: guac_interface::sprite::SpriteId,
) -> bool {
    let name = model.sprite(id).name.as_str();
    if DRAWN_SPRITES.contains(&name) {
        return true;
    }
    if UNDRAWN_IN_BOXES.contains(&name) {
        return false;
    }
    let mut at = Some(id);
    // A hang is a tree; the bound only guards a loop the model shouldn't hold.
    for _ in 0..64 {
        match at {
            Some(a) if boxes.contains(&a) => return true,
            Some(a) => at = model.sprite(a).parent,
            None => return false,
        }
    }
    false
}

/// One image of a listed sprite this frame, in frame pixels (1280 by 720,
/// the model's frame): a glyph off its font's atlas or a piece of art.
#[derive(Debug, Clone, PartialEq)]
pub struct SpriteQuad {
    /// Its template's name.
    pub sprite: String,
    /// `textures/<sha256>.ktx2`.
    pub image: String,
    /// Left, top, right, bottom.
    pub rect: [f32; 4],
    /// The image's corner at the rectangle's top-left, then bottom-right.
    pub uv: [f32; 4],
    /// Its corners, top-left, top-right, bottom-right, bottom-left, along
    /// the sprite's turned axes: a clock's hand turns (openspec AS.1930).
    pub corners: [[f32; 2]; 4],
    /// Its colour: a glyph's its sprite's as the letter's tints it, 0x80 a
    /// channel at full in the letter's bytes.
    pub colour: [u8; 4],
    /// The sprite's `numeric value`.
    pub value: f32,
    /// An art sprite's whole image (one of the extract's interface images,
    /// stored bottom row first), not a glyph off a font's atlas (whose `uv`
    /// addresses the rows as stored): openspec AS.2135.
    pub art: bool,
}

/// `config` with the interface's members on the host, which hands them to
/// the model it holds (`members::INTERFACE`, over the earlier tables'
/// cells): only for a run whose world holds one.
pub fn with_interface(mut config: Config) -> Config {
    members::register(&mut config.members, members::INTERFACE);
    members::register(&mut config.members, members::VIEWPORT_INTERFACE);
    members::register(&mut config.members, members::NAMER_INTERFACE);
    config
}

/// The model a run starts from, as the level's load reads it: every
/// template, font and string of the linked archives the extract holds an
/// interface record for, what didn't load and what reading took. Each
/// install starts its run from a copy.
#[derive(Debug, Clone)]
pub struct InterfacePart {
    pub keeper: Keeper,
    /// The archives read, by unit, and those the extract held no record
    /// for, with why.
    pub read: Vec<(u16, String)>,
    pub missing: Vec<(String, String)>,
    /// What the loader couldn't resolve, by archive.
    pub refused: Vec<(String, String)>,
    pub took: Duration,
}

impl InterfacePart {
    pub fn templates(&self) -> usize {
        self.keeper.model().len()
    }
}

/// A glyph's colour: its sprite's times its letter's, 0x80 a letter's channel
/// at full, the sprite's alpha.
fn tinted(sprite: [u8; 4], letter: [u8; 4]) -> [u8; 4] {
    let channel = |c: usize| (u32::from(sprite[c]) * u32::from(letter[c]) / 0x80).min(255) as u8;
    [channel(0), channel(1), channel(2), sprite[3]]
}

/// The interface record a unit's file has in the extract: the extract-wide
/// part's for an archive's `scripts/<stem>.igz`, the level's sprites part
/// for its `levels/<level>/script.igz`.
pub fn record_path(ir: IrFormat, unit: &str) -> Option<String> {
    let ext = match ir {
        IrFormat::Ron => "ron",
        IrFormat::Postcard => "postcard",
    };
    let script_dir = format!("{}/", guac_extract::scripts::SCRIPT_DIR);
    if let Some(stem) = unit
        .strip_prefix(&script_dir)
        .and_then(|r| r.strip_suffix(".igz"))
        .filter(|s| !s.is_empty() && !s.contains('/'))
    {
        return Some(format!(
            "{}/{stem}.v{RECORD}.{ext}",
            guac_extract::interface::DIR
        ));
    }
    let level_dir = format!("{}/", guac_extract::levels::LEVEL_DIR);
    let (level, file) = unit.strip_prefix(&level_dir)?.split_once('/')?;
    (file == format!("{}.igz", guac_extract::levels::SCRIPT) && !level.is_empty())
        .then(|| guac_extract::interface::level_path(ir, level))
}

/// One interface record off the extract at `dir`, in `ir`'s format.
pub fn read_record(dir: &Path, ir: IrFormat, rel: &str) -> Result<Interface, String> {
    let bytes = std::fs::read(dir.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
    match ir {
        IrFormat::Ron => std::str::from_utf8(&bytes)
            .map_err(|e| e.to_string())
            .and_then(|t| guac_ir::from_ron(t).map_err(|e| e.to_string())),
        IrFormat::Postcard => guac_ir::from_postcard(&bytes).map_err(|e| e.to_string()),
    }
    .map_err(|e| format!("{rel}: {e}"))
}

/// The model for `units` (the linked program's, by their files in the
/// extract at `dir`), each with its file's `keys`: `None` when the extract
/// holds no record for `global.bld`, the interface part not in yet (a first
/// run hands chapter 1 over before it reads, AT.26), so the run keeps its
/// cells.
pub fn load(
    dir: &Path,
    ir: IrFormat,
    units: &[String],
    keys: &[Keys],
    imports: Option<&Imports>,
) -> Option<InterfacePart> {
    let started = Instant::now();
    let mut records = Vec::new();
    let mut missing = Vec::new();
    for k in keys {
        let Some(name) = units.get(usize::from(k.unit)) else {
            continue;
        };
        let Some(rel) = record_path(ir, name) else {
            continue;
        };
        if !dir.join(&rel).is_file() {
            missing.push((name.clone(), format!("{rel}: not in the extract")));
            continue;
        }
        match read_record(dir, ir, &rel) {
            Ok(r) => records.push((k, r)),
            Err(why) => missing.push((name.clone(), why)),
        }
    }
    if !records
        .iter()
        .any(|(_, r)| r.archive == guac_interface::load::GLOBAL)
    {
        return None;
    }
    let pairs: Vec<(&Keys, &Interface)> = records.iter().map(|(k, r)| (*k, r)).collect();
    let loaded = load::load(&pairs, imports);
    Some(InterfacePart {
        keeper: loaded.keeper,
        read: records
            .iter()
            .map(|(k, r)| (k.unit, r.archive.clone()))
            .collect(),
        missing,
        refused: loaded.refused,
        took: started.elapsed(),
    })
}

/// A record's strings into the model, nothing else of it (openspec AS.877):
/// what the disc harness gives a card archive's strings by (the TV's load
/// has the board's off the interface part, which holds
/// `character/cardgame_streaming.bld`). Each `StringInfo` of `keys` paired
/// with the record's string at its place; none when the counts differ. How
/// many.
pub fn add_strings(keeper: &mut Keeper, keys: &Keys, record: &Interface) -> usize {
    if keys.strings.len() != record.strings.len() {
        return 0;
    }
    for (&object, s) in keys.strings.iter().zip(&record.strings) {
        keeper.model_mut().add_file_string(
            guac_script::Obj {
                unit: keys.unit,
                index: object,
            },
            &s.text,
            guac_interface::Str {
                units: Vec::new(),
                flags: s.flags as u32,
                integer_digits: s.integer_digits,
                decimal_digits: s.decimal_digits,
            },
        );
    }
    keys.strings.len()
}

/// The English text of the file string `obj` (a `StringInfo` of one of
/// `units`, whose strings `keys` hold), off its file's record in the extract
/// at `dir` (openspec AS.15, found at its review): how a run without the
/// model, its part landing after the level's load as a first run's does
/// (AT.26), reads its level end's string. Why not, when it can't.
pub fn file_text(
    dir: &Path,
    ir: IrFormat,
    units: &[String],
    keys: &[Keys],
    obj: guac_script::Obj,
) -> Result<String, String> {
    let unit = units
        .get(usize::from(obj.unit))
        .ok_or_else(|| format!("no unit {}", obj.unit))?;
    let rel = record_path(ir, unit).ok_or_else(|| format!("{unit} has no interface record"))?;
    let k = keys
        .iter()
        .find(|k| k.unit == obj.unit)
        .ok_or_else(|| format!("{unit}'s strings weren't read"))?;
    let at = k
        .strings
        .iter()
        .position(|&o| o == obj.index)
        .ok_or_else(|| format!("object {} isn't one of {unit}'s strings", obj.index))?;
    if !dir.join(&rel).is_file() {
        return Err(format!("{rel}: not in the extract yet"));
    }
    let r = read_record(dir, ir, &rel)?;
    if r.strings.len() != k.strings.len() {
        return Err(format!(
            "{rel}: {} strings for {} StringInfos",
            r.strings.len(),
            k.strings.len()
        ));
    }
    Ok(r.strings[at].text.clone())
}

/// The level's load's line for the part: what it read, or why the run
/// keeps its cells.
pub fn log(part: Option<&InterfacePart>) {
    match part {
        Some(p) => {
            tracing::info!(
                archives = p.read.len(),
                templates = p.templates(),
                missing = p.missing.len(),
                refused = p.refused.len(),
                took_ms = p.took.as_millis() as u64,
                "the interface's model loaded: its members are the model's"
            );
            let (faults, card_game) = faults(p.missing.iter().chain(&p.refused));
            for (archive, why) in faults {
                tracing::warn!(%archive, reason = %why, "an interface record didn't load whole");
            }
            if card_game > 0 {
                tracing::debug!(
                    archives = card_game,
                    "the card game's archives keep their records in its own part, none here"
                );
            }
        }
        None => tracing::warn!(
            "no interface part in the extract yet: the run keeps the interface's members as cells"
        ),
    }
}

/// An archive's absence from a part split by whether it's a fault: the card
/// game's archives ([`crate::card_game::owns`]) have no record in the
/// interface part nor a sounds file by design (openspec AS.1126: 164 of a
/// 20-minute session's 524 WARNs), so they're counted, the rest returned.
pub fn faults<'a>(
    missing: impl IntoIterator<Item = &'a (String, String)>,
) -> (Vec<&'a (String, String)>, usize) {
    let mut card_game = 0;
    let faults = missing
        .into_iter()
        .filter(|(archive, _)| {
            let ours = crate::card_game::owns(archive);
            card_game += usize::from(ours);
            !ours
        })
        .collect();
    (faults, card_game)
}

impl ScriptWorld {
    /// The model the scripts write from here on (openspec AT.9): the run's
    /// config should register [`with_interface`]'s members.
    pub fn set_interface(&mut self, keeper: Keeper) {
        self.interface = Some(keeper);
    }

    /// The model the run holds: none on a run installed before the
    /// extract held the interface part, whose members are cells.
    pub fn interface(&self) -> Option<&Keeper> {
        self.interface.as_ref()
    }

    /// One frame of the model's layout: what a sprite's `screen location`
    /// reads off (openspec AS.76).
    pub fn lay_out_interface(&mut self) {
        if let Some(k) = &mut self.interface {
            k.model_mut().lay_out(&guac_interface::NoWorld);
        }
    }

    /// A clone of a [`DRAWN_SPRITES`] template stands in the model.
    pub fn draws_sprites(&self) -> bool {
        self.interface.as_ref().is_some_and(|k| {
            k.instances().into_iter().any(|id| {
                let s = k.model().sprite(id);
                s.state == State::Awake
                    && (DRAWN_SPRITES.contains(&s.name.as_str())
                        || DRAWN_BOXES.contains(&s.name.as_str()))
            })
        })
    }

    /// An awake sprite on a [`DRAWN_ICONS`] model stands in the model.
    pub fn draws_icons(&self) -> bool {
        self.interface.as_ref().is_some_and(|k| {
            k.instances().into_iter().any(|id| {
                let s = k.model().sprite(id);
                s.state == State::Awake
                    && matches!(&s.content, guac_ir::interface::Content::Model(Some(p)) if is_drawn_icon(p))
            })
        })
    }

    /// One frame of the model's layout and the [`DRAWN_ICONS`] models in it,
    /// each the rect the model puts it over, in the order the model draws.
    pub fn drawn_icons(&mut self) -> Vec<IconQuad> {
        if !self.draws_icons() {
            return Vec::new();
        }
        let Some(keeper) = &mut self.interface else {
            return Vec::new();
        };
        let model = keeper.model_mut();
        let frame = model.lay_out(&guac_interface::NoWorld);
        model
            .draw_list(&frame)
            .iter()
            .filter_map(|e| match e {
                Entry::Model {
                    sprite,
                    path: Some(path),
                    rect,
                } if is_drawn_icon(path) => Some(IconQuad {
                    sprite: model.sprite(*sprite).name.clone(),
                    model: path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned(),
                    rect: *rect,
                }),
                _ => None,
            })
            .collect()
    }

    /// One frame of the model's layout and the listed sprites' images in it
    /// (the module docs), in the order the model draws them. A kind of
    /// sprite nothing here draws yet adds nothing.
    pub fn drawn_sprites(&mut self) -> Vec<SpriteQuad> {
        if !self.draws_sprites() {
            return Vec::new();
        }
        let Some(keeper) = &mut self.interface else {
            return Vec::new();
        };
        let model = keeper.model_mut();
        let frame = model.lay_out(&guac_interface::NoWorld);
        let list = model.draw_list(&frame);
        let boxes = drawn_boxes(model);
        let quad = |e: &Entry| {
            let s = model.sprite(e.sprite());
            let (image, rect, corners, uv, colour, art) = match e {
                Entry::Glyph {
                    atlas,
                    rect,
                    corners,
                    uv,
                    letter,
                    paint,
                    ..
                } => (
                    atlas.clone(),
                    *rect,
                    *corners,
                    *uv,
                    tinted(paint.color, *letter),
                    false,
                ),
                Entry::Art {
                    texture: Some(texture),
                    rect,
                    corners,
                    uv,
                    paint,
                    ..
                } => (texture.clone(), *rect, *corners, *uv, paint.color, true),
                _ => return None,
            };
            drawn(model, &boxes, e.sprite()).then(|| SpriteQuad {
                sprite: s.name.clone(),
                image,
                rect,
                corners,
                uv,
                colour,
                value: s.numeric_value,
                art,
            })
        };
        list.iter().filter_map(quad).collect()
    }

    /// Whether `at` goes to the model (the module docs).
    pub(crate) fn to_interface(&self, at: &Access) -> bool {
        let Some(k) = &self.interface else {
            return false;
        };
        let held = at.receiver.is_some_and(|r| k.holds(r));
        // The one global name extractor, whoever asks.
        if at.member == *OBJECT_NAMER {
            return true;
        }
        // The viewport's container (`RT Viewport 0`) and title-safe info
        // are the model's.
        if self.members.get(&at.member) == Some(&Member::Container) || at.member == *TITLE_SAFE_ZONE
        {
            return at.receiver.and_then(|r| self.handle(r)) == Some(self.viewport);
        }
        if !k.is_member(at.member) {
            return held;
        }
        match self.members.get(&at.member) {
            // The camera's framing reads the container's size (AG.28).
            Some(Member::ScreenWidth | Member::ScreenHeight) => {
                let container = at
                    .receiver
                    .and_then(|r| self.handle(r))
                    .and_then(|h| self.objs.get(h));
                container != Some(Object::ContainerSprite)
            }
            // An actor's or a placement's `_ID` stays the host's.
            Some(Member::Id) => held,
            _ => true,
        }
    }

    /// An object's name as a script's name extractor reads it (openspec
    /// AS.268): a placement's own, a clone's its template's; none for
    /// anything the file doesn't name.
    pub fn name_of_value(&self, v: Value) -> Option<String> {
        // An attach node by its own name (openspec AS.2105).
        if let Some((owner, i)) = self.node_of(v) {
            return self.node_names.get(&owner)?.get(i as usize)?.clone();
        }
        let a = self.handle(v).and_then(|h| self.actors.get(&h));
        let obj = match (a, v) {
            (Some(a), _) => a.obj.or(a.template),
            (None, Value::Object(o)) => Some(o),
            _ => None,
        }?;
        // A placement by its file's name, else any object by the linked
        // files' (a text key, a definition, an enemy type).
        self.templates
            .get(&obj)
            .map(|p| p.name.clone())
            .or_else(|| self.program.as_ref()?.name_of(obj).map(str::to_owned))
    }

    /// The words of every text sprite the model holds at or under
    /// `container`, in the model's order, blank ones left out (openspec
    /// AS.877): what a script's message box shows, its string the disc's,
    /// read here and never kept. A sprite whose string the model doesn't
    /// hold reads none (never its object's name). Empty with no model or no
    /// such sprite.
    pub fn texts_under(&self, container: Value) -> Vec<String> {
        let Some(model) = self.interface.as_ref().map(Keeper::model) else {
            return Vec::new();
        };
        let Some(root) = model.sprite_of(container) else {
            return Vec::new();
        };
        let under = |mut id: guac_interface::SpriteId| {
            // The model's tree is shallow; the cap only guards a loop.
            for _ in 0..64 {
                if id == root {
                    return true;
                }
                match model.sprite(id).parent {
                    Some(p) => id = p,
                    None => return false,
                }
            }
            false
        };
        model
            .active()
            .iter()
            .filter(|&&id| {
                let s = model.sprite(id);
                s.has_text() && model.string(s.text).is_some() && under(id)
            })
            .filter_map(|&id| model.text_units(id, &Names(self)))
            .map(|u| String::from_utf16_lossy(&u))
            .filter(|s| !s.trim().is_empty())
            .collect()
    }

    /// Hands the world the linked program, whose names the extractor reads.
    pub fn set_program(&mut self, program: std::sync::Arc<guac_script::Program>) {
        self.program = Some(program);
    }

    /// Runs `f` on the model with a world that names the objects the run
    /// holds. The keeper is out of `self` for the call, so the world can
    /// read the rest of it.
    fn with_names<T>(
        &mut self,
        f: impl FnOnce(&mut Keeper, &dyn guac_interface::World) -> Result<T, HostFault>,
    ) -> Result<T, HostFault> {
        let mut k = self.interface.take().ok_or(HostFault::Unmodelled)?;
        let r = f(&mut k, &Names(self));
        self.interface = Some(k);
        r
    }

    pub(crate) fn interface_get(&mut self, at: &Access) -> Result<Value, HostFault> {
        let container = self.members.get(&at.member) == Some(&Member::Container);
        if container {
            let k = self.interface.as_mut().ok_or(HostFault::Unmodelled)?;
            return Ok(k.container());
        }
        self.with_names(|k, w| k.get(at, w))
    }

    pub(crate) fn interface_set(&mut self, at: &Access, v: Value) -> Result<(), HostFault> {
        self.with_names(|k, w| k.set(at, v, w))
    }

    pub(crate) fn interface_reset(&mut self, at: &Access) -> Result<(), HostFault> {
        self.with_names(|k, w| k.reset(at, w))
    }

    pub(crate) fn interface_elements(&mut self, at: &Access) -> Result<Vec<Value>, HostFault> {
        self.with_names(|k, w| k.elements(at, w))
    }

    /// A set reference written: the model's copy when it's the
    /// interface's, else none kept.
    pub(crate) fn set_elements(&mut self, at: &Access, e: &[Value]) -> Result<(), HostFault> {
        if !self.to_interface(at) {
            return Err(HostFault::Nothing);
        }
        let k = self.interface.as_mut().ok_or(HostFault::Unmodelled)?;
        k.set_elements(at, e)
    }

    /// A set reference about to be read: the set the model changed it to.
    pub(crate) fn set_ref(&mut self, at: &Access) -> Option<Vec<Value>> {
        if !self.to_interface(at) {
            return None;
        }
        self.interface
            .as_mut()?
            .set_ref(at, &guac_interface::NoWorld)
    }

    /// A spawn of one of the model's templates or sprites: an instance,
    /// spawned by `spawner`.
    pub(crate) fn spawn_sprite(
        &mut self,
        template: Value,
        at: Option<Value>,
        facing: Option<f32>,
        spawner: guac_script::Handle,
    ) -> Option<Answer> {
        let k = self.interface.as_mut()?;
        let clone = k.spawn(template, at, facing, Value::Entity(spawner))?;
        Some(Answer::Run {
            receiver: Some(clone),
            result: Some(clone),
        })
    }

    /// A remove taking one of the model's sprites off: false, and the
    /// host's to handle, for anything else.
    pub(crate) fn remove_sprite(&mut self, v: Option<Value>) -> bool {
        match (&mut self.interface, v) {
            (Some(k), Some(v)) => k.remove(v),
            _ => false,
        }
    }

    /// Whether `v` is one of the model's sprites, taken off: a tell on it
    /// skips its block, as on an actor taken off.
    pub(crate) fn sprite_removed(&self, v: Value) -> bool {
        self.interface.as_ref().is_some_and(|k| k.removed(v))
    }
}

#[cfg(test)]
mod tests {
    /// openspec AS.1126: the card game's archives missing from the level's
    /// interface part are counted, not warned; anything else still is.
    #[test]
    fn the_card_games_missing_records_are_by_design() {
        let missing: Vec<(String, String)> = [
            "scripts/cardgame_card_000.igz",
            "scripts/cardgame_2dsprites_streamed.igz",
            "cardgame_deck_006",
            "levels/ship_part_000/script.igz",
            "scripts/a_level_thing.igz",
        ]
        .into_iter()
        .map(|a| (a.to_owned(), "not in the extract".to_owned()))
        .collect();
        let (faults, card_game) = super::faults(&missing);
        assert_eq!(card_game, 3);
        let named: Vec<&str> = faults.iter().map(|(a, _)| a.as_str()).collect();
        assert_eq!(
            named,
            [
                "levels/ship_part_000/script.igz",
                "scripts/a_level_thing.igz"
            ]
        );
        assert!(!crate::card_game::owns("cardgame_streamingx"));
        assert!(crate::card_game::owns("character/CARDGAME_STREAMING.bld"));
    }

    /// AS.99: a glyph takes its letter's colour over its sprite's, 0x80 a
    /// letter's channel at full, and its sprite's alpha.
    #[test]
    fn a_glyph_tints_its_sprites_colour_by_its_letters() {
        let sprite = [200, 100, 50, 70];
        assert_eq!(tinted(sprite, guac_interface::LETTER), sprite);
        assert_eq!(tinted(sprite, [0x40, 0, 0xFF, 0xFF]), [100, 0, 99, 70]);
    }

    use std::collections::HashMap;

    use guac_formats::script::Class;
    use guac_interface::Model;
    use guac_interface::keeper::BASES;
    use guac_ir::interface::{Content, Matrix, Template};
    use guac_script::{Handle, MemberId, Obj, OpCall};

    use super::*;
    use crate::script_engine::NoEngine;
    use crate::scripts::{Files, Placed};

    const BOX: Obj = Obj { unit: 1, index: 7 };
    const GRUNT: Obj = Obj { unit: 2, index: 3 };

    fn container() -> Template {
        Template {
            name: "Generic_Container".into(),
            object: BOX.index,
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
        }
    }

    /// A world over one actor placement, with the model holding one
    /// container template when `held`.
    fn world(held: bool) -> (ScriptWorld, Handle) {
        let files = Files {
            placed: vec![Placed {
                id: 41,
                ..Placed::named(GRUNT, "Grunt", None, 4)
            }],
            ids: HashMap::from([(GRUNT, 41)]),
            ..Files::default()
        };
        let handles = HashMap::from([(GRUNT, 0x20)]);
        let mut w = ScriptWorld::new(&files, &handles, [0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36]);
        if held {
            let mut m = Model::new(BASES);
            m.add_template(Some(BOX), &container(), Value::Null);
            w.set_interface(Keeper::new(m));
        }
        (w, 0x20)
    }

    /// AS.877: a message box's words are its text sprites' under it, read
    /// off the model: a text clone attached under the box's clone (at any
    /// depth) is read, one elsewhere or blank isn't, and a value that names
    /// no sprite, or a world with no model, reads none.
    #[test]
    fn a_boxs_words_are_its_text_sprites_under_it() {
        let text = |name: &str| Template {
            name: name.into(),
            properties: guac_interface::sprite::props::VISIBLE
                | (1 << 3)
                | guac_interface::sprite::kind::TEXT,
            content: Content::Container,
            ..container()
        };
        let (mut w, _) = world(true);
        let k = w.interface.as_mut().unwrap();
        let m = k.model_mut();
        let line = m.add_file_string(
            Obj { unit: 1, index: 50 },
            "Stones go on squares",
            guac_interface::Str::default(),
        );
        let elsewhere = m.add_file_string(
            Obj { unit: 1, index: 51 },
            "Not in the box",
            guac_interface::Str::default(),
        );
        let blank = m.add_file_string(
            Obj { unit: 1, index: 52 },
            "  ",
            guac_interface::Str::default(),
        );
        let boxed = m.sprite_of(Value::Object(BOX)).unwrap();
        let in_box = m.add_template(None, &text("Line"), line);
        let out = m.add_template(None, &text("Other"), elsewhere);
        let empty = m.add_template(None, &text("Blank"), blank);
        let frame = m.add_template(None, &container(), Value::Null);
        let b = m.spawn(boxed);
        let f = m.spawn(frame);
        let t = m.spawn(in_box);
        let o = m.spawn(out);
        let e = m.spawn(empty);
        m.attach(f, Some(b));
        m.attach(t, Some(f));
        m.attach(e, Some(b));
        let _ = o;
        // A text sprite whose string the model doesn't hold (a card
        // archive's, before its strings are in) reads none, not its name.
        let unheld = m.add_template(None, &text("Unheld"), Value::Object(GRUNT));
        let u = m.spawn(unheld);
        m.attach(u, Some(b));
        let bv = m.value_of(b);
        assert_eq!(w.texts_under(bv), vec!["Stones go on squares".to_owned()]);
        let fv = w.interface.as_ref().unwrap().model().value_of(f);
        assert_eq!(w.texts_under(fv), vec!["Stones go on squares".to_owned()]);
        assert!(w.texts_under(Value::Int(3)).is_empty());
        let (bare, _) = world(false);
        assert!(bare.texts_under(bv).is_empty());
    }

    /// AS.877: a record's strings go into the model paired with its file's
    /// `StringInfo`s, and none when the counts differ.
    #[test]
    fn a_records_strings_pair_with_its_files_strings() {
        let s = |text: &str| guac_ir::interface::Str {
            text: text.into(),
            flags: 0,
            integer_digits: 0,
            decimal_digits: 0,
        };
        let record = Interface {
            identity: guac_ir::DumpIdentity {
                title_id: "BLUS30968".into(),
                app_ver: "01.00".into(),
                manifest_hash: guac_ir::Sha256([1; 32]),
            },
            archive: "card.bld".into(),
            templates: Vec::new(),
            fonts: Vec::new(),
            strings: vec![s("First"), s("Second")],
            refused: Vec::new(),
        };
        let keys = Keys {
            unit: 9,
            strings: vec![40, 41],
            ..Keys::default()
        };
        let (mut w, _) = world(true);
        let k = w.interface.as_mut().unwrap();
        assert_eq!(add_strings(k, &keys, &record), 2);
        let at = |index| Value::Object(Obj { unit: 9, index });
        assert_eq!(w.text_of(at(41)).as_deref(), Some("Second"));
        assert_eq!(w.text_of(at(40)).as_deref(), Some("First"));
        let short = Keys {
            unit: 10,
            strings: vec![40],
            ..Keys::default()
        };
        let k = w.interface.as_mut().unwrap();
        assert_eq!(add_strings(k, &short, &record), 0);
        assert_eq!(
            w.text_of(Value::Object(Obj {
                unit: 10,
                index: 40
            })),
            None
        );
    }

    fn at(receiver: Option<Value>, ns: &str, name: &str) -> Access {
        Access {
            placement: 0x20,
            receiver,
            member: MemberId::named(ns, name),
            other_point: None,
            via: None,
            op: None,
        }
    }

    fn spawn_call(template: Value) -> OpCall {
        OpCall {
            placement: 0x20,
            receiver: Value::Entity(0x20),
            class: Class::Spawn,
            operands: vec![("_LHS", Some(template))],
            words: Vec::new(),
            sets: Vec::new(),
        }
    }

    /// A clone of a sprite template is the model's instance, not an actor;
    /// its members land in the model; an actor's `_ID` and the viewport's
    /// container size stay the host's; a remove takes the instance off.
    #[test]
    fn the_host_forwards_the_interface_to_the_model_it_holds() {
        let (mut w, grunt) = world(true);
        let asked = std::cell::Cell::new(0);
        let mut spawner = |_| {
            asked.set(asked.get() + 1);
            0x100 + asked.get()
        };
        let clone = match w.op(&spawn_call(Value::Object(BOX)), &mut spawner, &mut NoEngine) {
            Ok(Answer::Run {
                result: Some(c), ..
            }) => c,
            other => panic!("{other:?}"),
        };
        assert!(w.interface().unwrap().holds(clone));
        assert!(w.clones().is_empty(), "no actor made for it");
        assert_eq!(asked.get(), 0, "no handle asked for");
        w.set(
            &at(Some(clone), "spriteinfo", "width"),
            Value::Float(12.0),
            &mut NoEngine,
        )
        .unwrap();
        let k = w.interface().unwrap();
        let id = k.model().sprite_of(clone).unwrap();
        assert_eq!(k.model().sprite(id).size[0], 12.0);
        assert_eq!(
            w.get(&at(Some(clone), "spriteinfo", "width"), &mut NoEngine),
            Ok(Value::Float(12.0))
        );
        // The host's own.
        assert_eq!(
            w.get(
                &at(Some(Value::Entity(grunt)), "spritematrixmeasurement", "id"),
                &mut NoEngine
            ),
            Ok(Value::Int(41))
        );
        // The viewport's container is the model's, the screen's size.
        let viewport = w
            .get(&at(None, "viewportinfo", "default"), &mut NoEngine)
            .unwrap();
        let container = w
            .get(
                &at(Some(viewport), "viewportinfo", "container sprite"),
                &mut NoEngine,
            )
            .unwrap();
        assert_eq!(container, w.interface().unwrap().container());
        for (name, size) in [
            ("screen width", crate::viewport::SCREEN_WIDTH),
            ("screen height", crate::viewport::SCREEN_HEIGHT),
        ] {
            assert_eq!(
                w.get(&at(Some(container), "spriteinfo", name), &mut NoEngine),
                Ok(Value::Float(size))
            );
        }
        // The class's own set reads through the host.
        assert_eq!(
            w.elements(&at(None, "spriteinfo", "active"), &mut NoEngine),
            Ok(vec![container, clone])
        );
        let remove = OpCall {
            class: Class::Remove,
            ..spawn_call(clone)
        };
        assert_eq!(w.op(&remove, &mut spawner, &mut NoEngine), Ok(Answer::Done));
        assert!(w.interface().unwrap().removed(clone));
        let tell = OpCall {
            class: Class::Control,
            ..spawn_call(clone)
        };
        assert_eq!(w.op(&tell, &mut spawner, &mut NoEngine), Ok(Answer::Skip));
    }

    /// openspec AS.268: `[system.object namer]` is the model's one name
    /// extractor, the placement a script tells it is named by what the run's
    /// file calls it, and `name checksum` reads that name's FNV-1a (a clone
    /// by its template's); with nothing told, or an object the file doesn't
    /// name, it reads 0.
    #[test]
    fn the_object_namer_reads_a_placements_name_checksum() {
        let (mut w, grunt) = world(true);
        let namer = w
            .get(&at(None, "system", "object namer"), &mut NoEngine)
            .unwrap();
        assert_eq!(
            namer,
            w.interface()
                .unwrap()
                .model()
                .singleton(guac_interface::model::singleton::NAME_EXTRACTOR)
        );
        let checksum = |w: &mut ScriptWorld| {
            w.get(
                &at(Some(namer), "nameextractor", "name checksum"),
                &mut NoEngine,
            )
        };
        assert_eq!(checksum(&mut w), Ok(Value::Int(0)), "nothing told");
        w.set(
            &at(Some(namer), "nameextractor", "object to name"),
            Value::Entity(grunt),
            &mut NoEngine,
        )
        .unwrap();
        let want = guac_formats::fnv1a32(b"Grunt") as i32;
        assert_ne!(want, 0);
        assert_eq!(checksum(&mut w), Ok(Value::Int(want)));
        // By its file object too, and a stranger by nothing.
        w.set(
            &at(Some(namer), "nameextractor", "object to name"),
            Value::Object(GRUNT),
            &mut NoEngine,
        )
        .unwrap();
        assert_eq!(checksum(&mut w), Ok(Value::Int(want)));
        w.set(
            &at(Some(namer), "nameextractor", "object to name"),
            Value::Entity(0x999),
            &mut NoEngine,
        )
        .unwrap();
        assert_eq!(checksum(&mut w), Err(HostFault::Nothing), "an unnamed one");
        // A clone of the placement's template is named by it.
        let clone = match w.op(
            &spawn_call(Value::Object(GRUNT)),
            &mut |_| 0x200,
            &mut NoEngine,
        ) {
            Ok(Answer::Run {
                result: Some(c), ..
            }) => c,
            other => panic!("{other:?}"),
        };
        assert_eq!(clone, Value::Entity(0x200));
        w.set(
            &at(Some(namer), "nameextractor", "object to name"),
            clone,
            &mut NoEngine,
        )
        .unwrap();
        assert_eq!(checksum(&mut w), Ok(Value::Int(want)), "a clone");
        // Without the model the namer stays a cell, as before.
        let (mut bare, _) = world(false);
        assert_eq!(
            bare.get(&at(None, "system", "object namer"), &mut NoEngine),
            Err(HostFault::Unmodelled)
        );
    }

    /// openspec AS.269: a placement told it is woken anew takes its file's
    /// turns where it stands, its place left where it slept (the
    /// au-name-checksum review: put back too, a pushed block stood at its
    /// file's place two steps before its STARTUP took it back); a hung one,
    /// a taken-off one and a clone stay as they are. Its file's collision
    /// sizes come back with the turns (AS.2081).
    #[test]
    fn a_placement_made_anew_takes_its_files_turns_where_it_stands() {
        let (mut w, grunt) = world(false);
        let file = w.template(GRUNT).unwrap().clone();
        let moved = |w: &mut ScriptWorld| {
            let a = w.actors.get_mut(&grunt).unwrap();
            a.position = bevy::math::Vec3::new(9.0, 8.0, 7.0);
            a.angles.facing = 177.0;
            a.angles.roll = 5.0;
        };
        moved(&mut w);
        assert_ne!([9.0, 8.0, 7.0], file.position);
        w.made_anew(grunt);
        let a = w.actor(grunt).unwrap();
        assert_eq!(a.position.to_array(), [9.0, 8.0, 7.0], "where it slept");
        assert_eq!(
            [a.angles.tilt, a.angles.facing, a.angles.roll],
            file.rotation
        );
        // Its file's collision sizes too (openspec AS.2081: a spike gate
        // narrows its own each STARTUP), the rest of its solid as written.
        w.templates.get_mut(&GRUNT).unwrap().solid = Some(crate::script_engine::Solid {
            width: 30.0,
            length: 5.0,
            height: 15.0,
            ..Default::default()
        });
        {
            let s = &mut w.actors.get_mut(&grunt).unwrap().solid;
            (s.width, s.length, s.height, s.weight) = (26.25, 1.25, 9.0, 7.0);
        }
        w.made_anew(grunt);
        let s = &w.actor(grunt).unwrap().solid;
        assert_eq!([s.width, s.length, s.height], [30.0, 5.0, 15.0]);
        assert_eq!(s.weight, 7.0, "the rest as written");
        // Hung on a node: where the node carries it.
        moved(&mut w);
        w.actors.get_mut(&grunt).unwrap().attach = Value::Entity(0x99);
        w.made_anew(grunt);
        assert_eq!(w.actor(grunt).unwrap().angles.facing, 177.0);
        // Taken off.
        w.actors.get_mut(&grunt).unwrap().attach = Value::Null;
        w.actors.get_mut(&grunt).unwrap().removed = true;
        w.made_anew(grunt);
        assert_eq!(w.actor(grunt).unwrap().angles.facing, 177.0);
        // A clone: no file placement of its own.
        let clone = match w.op(
            &spawn_call(Value::Object(GRUNT)),
            &mut |_| 0x200,
            &mut NoEngine,
        ) {
            Ok(Answer::Run {
                result: Some(Value::Entity(c)),
                ..
            }) => c,
            other => panic!("{other:?}"),
        };
        w.actors.get_mut(&clone).unwrap().angles.facing = 33.0;
        w.made_anew(clone);
        assert_eq!(w.actor(clone).unwrap().angles.facing, 33.0);
    }

    /// Without a model the host is as before AT.9: a sprite template's clone
    /// a blank actor, an interface member the host doesn't answer refused.
    #[test]
    fn a_world_without_the_model_keeps_its_actors() {
        let (mut w, _) = world(false);
        let mut spawner = |_| 0x200;
        let clone = match w.op(&spawn_call(Value::Object(BOX)), &mut spawner, &mut NoEngine) {
            Ok(Answer::Run {
                result: Some(c), ..
            }) => c,
            other => panic!("{other:?}"),
        };
        assert_eq!(clone, Value::Entity(0x200));
        assert_eq!(w.clones(), vec![0x200]);
        assert_eq!(
            w.get(&at(Some(clone), "spriteinfo", "width"), &mut NoEngine),
            Err(HostFault::Unmodelled)
        );
    }

    /// The level's load's read of the part (the review of AT.9): no model
    /// until `global.bld`'s record is in, whatever else is (a first run
    /// hands chapter 1 over before the part reads, AT.40); with it, every
    /// record the extract holds under its unit, each template in the model
    /// beside the viewport's container, and each unit whose record is
    /// absent or won't read named with why.
    #[test]
    fn a_part_loads_once_globals_record_is_in_and_names_what_it_lacks() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir_all(dir.join(guac_extract::interface::DIR)).unwrap();
        let identity = guac_ir::DumpIdentity {
            title_id: "BLUS30968".into(),
            app_ver: "01.00".into(),
            manifest_hash: guac_ir::Sha256([0; 32]),
        };
        let record = |archive: &str, templates: Vec<Template>| Interface {
            identity: identity.clone(),
            archive: archive.into(),
            templates,
            fonts: Vec::new(),
            strings: Vec::new(),
            refused: Vec::new(),
        };
        let write = |unit: &str, r: &Interface| {
            let rel = record_path(IrFormat::Ron, unit).unwrap();
            std::fs::write(dir.join(rel), guac_ir::to_ron(r).unwrap()).unwrap();
        };
        let units: Vec<String> = [
            "scripts/global.igz",
            "scripts/009_eruptor.igz",
            "scripts/010_hotdog.igz",
            "levels/level_213_tutotial/script.igz",
        ]
        .map(String::from)
        .to_vec();
        let keys: Vec<Keys> = (0..units.len() as u16)
            .map(|unit| Keys {
                unit,
                ..Keys::default()
            })
            .collect();
        let grunt = Template {
            name: "Generic_Text".into(),
            object: 3,
            ..container()
        };
        write(
            &units[1],
            &record("characters/009_eruptor.bld", vec![grunt]),
        );
        assert!(
            load(dir, IrFormat::Ron, &units, &keys, None).is_none(),
            "no model before global's record"
        );
        write(&units[0], &record(load::GLOBAL, vec![container()]));
        let rel = record_path(IrFormat::Ron, &units[2]).unwrap();
        std::fs::write(dir.join(rel), "not a record").unwrap();
        let part = load(dir, IrFormat::Ron, &units, &keys, None).expect("the model");
        assert_eq!(
            part.read,
            [
                (0, load::GLOBAL.to_owned()),
                (1, "characters/009_eruptor.bld".to_owned())
            ]
        );
        assert_eq!(
            part.templates(),
            3,
            "two templates and the viewport's container"
        );
        let missing: Vec<&str> = part.missing.iter().map(|(u, _)| u.as_str()).collect();
        assert_eq!(missing, [units[2].as_str(), units[3].as_str()]);
        assert!(part.missing[1].1.contains("not in the extract"));
        let model = part.keeper.model();
        assert!(
            model
                .sprite_of(Value::Object(Obj { unit: 0, index: 7 }))
                .is_some()
        );
        assert!(
            model
                .sprite_of(Value::Object(Obj { unit: 1, index: 3 }))
                .is_some()
        );
    }

    /// AS.15's review: a file string's English text read off its record
    /// once the part is in, by the string's place among its unit's
    /// `StringInfo`s; why not before the record lands, for an object that
    /// isn't one of the unit's strings, or a record whose strings don't
    /// pair with them.
    #[test]
    fn a_file_strings_text_reads_off_its_record_once_its_in() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir_all(dir.join(guac_extract::interface::DIR)).unwrap();
        let units: Vec<String> = ["scripts/bootstrap.igz", "scripts/global.igz"]
            .map(String::from)
            .to_vec();
        let keys = vec![Keys {
            unit: 1,
            strings: vec![40, 52, 77],
            ..Keys::default()
        }];
        let at = |index| Obj { unit: 1, index };
        let read = |obj| file_text(dir, IrFormat::Ron, &units, &keys, obj);
        assert!(read(at(52)).unwrap_err().contains("not in the extract yet"));
        let text = |t: &str| guac_ir::interface::Str {
            text: t.into(),
            flags: 0,
            integer_digits: 0,
            decimal_digits: 0,
        };
        let mut record = Interface {
            identity: guac_ir::DumpIdentity {
                title_id: "BLUS30968".into(),
                app_ver: "01.00".into(),
                manifest_hash: guac_ir::Sha256([0; 32]),
            },
            archive: load::GLOBAL.into(),
            templates: Vec::new(),
            fonts: Vec::new(),
            strings: vec![text("Some_Item"), text("Level_214_Tutotial_2"), text("")],
            refused: Vec::new(),
        };
        let rel = record_path(IrFormat::Ron, &units[1]).unwrap();
        std::fs::write(dir.join(&rel), guac_ir::to_ron(&record).unwrap()).unwrap();
        assert_eq!(read(at(52)).as_deref(), Ok("Level_214_Tutotial_2"));
        assert_eq!(read(at(77)).as_deref(), Ok(""));
        assert!(read(at(53)).is_err(), "not one of its strings");
        assert!(
            read(Obj { unit: 0, index: 52 }).is_err(),
            "its unit's strings unread"
        );
        record.strings.pop();
        std::fs::write(dir.join(&rel), guac_ir::to_ron(&record).unwrap()).unwrap();
        assert!(read(at(52)).unwrap_err().contains("2 strings for 3"));
    }

    #[test]
    fn a_units_record_is_its_archives_or_its_levels() {
        assert_eq!(
            record_path(IrFormat::Ron, "scripts/global.igz").as_deref(),
            Some("interface/global.v2.ron")
        );
        assert_eq!(
            record_path(IrFormat::Postcard, "scripts/009_eruptor.igz").as_deref(),
            Some("interface/009_eruptor.v2.postcard")
        );
        assert_eq!(
            record_path(IrFormat::Ron, "levels/level_213_tutotial/script.igz").as_deref(),
            Some("levels/level_213_tutotial/sprites.v2.ron")
        );
        assert_eq!(record_path(IrFormat::Ron, "scripts/a/b.igz"), None);
        assert_eq!(record_path(IrFormat::Ron, "elsewhere.igz"), None);
    }
}
