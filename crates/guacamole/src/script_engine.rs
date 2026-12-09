//! The engine Giants' scripts reach for the actors they move (openspec
//! AH.17, design decisions 4, 5 and 21): an actor's place, turn, scale,
//! velocity, movement numbers and solid as the original's members read and
//! write them, the objects its members hand back (an actor's orientation,
//! its ground, an attach node, a clip of its palette, a sequence playing,
//! a pad's button), and the [`Engine`] the host asks for what the TV's
//! entities own: a hero's controller state (guac-motion's [`Hero`]), the
//! physics seam's rays and casts, the camera's view and the pads.
//!
//! Units are the members' as the original registers them (aj-vm's live
//! member table): distances and speeds in feet, angles in degrees, scales in
//! percent; the engine keeps metres and converts at the member, as the
//! original's getters do (× 3.2808399). Headings face (sin θ, 0, cos θ)
//! (AF.9); a pitch is up from the ground's plane.

use std::collections::HashMap;

use guac_motion::hero::Hero;
use guac_motion::seam::{BodyId, PhysicsSeam, Quat, Vec3};
use guac_motion::stick::Stick;
use guac_script::{Handle, Obj, Value};

/// Feet in a metre, as the original's distance members convert (aj-vm:
/// `√(d² + FLT_MIN) × 3.2808399`, a foot's 0.3048 m inverted).
pub const FEET_PER_METRE: f32 = 1.0 / METRES_PER_FOOT;
/// A foot in metres: what a displacement's feet move.
pub const METRES_PER_FOOT: f32 = 0.3048;

/// An attach node as the embedder poses it (openspec AH.50, AH.60): its
/// place (metres) and its turn, both in its actor's own frame (+Z his
/// facing). What hangs from it stands there turned so.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodePose {
    pub at: Vec3,
    pub turn: Quat,
}

impl NodePose {
    /// A node at `at`, turned as its actor is.
    pub fn at(at: Vec3) -> Self {
        Self {
            at,
            turn: Quat::IDENTITY,
        }
    }
}

/// The angles the original keeps for a turn (its tilt, heading and roll, as
/// [`guac_motion::solid::euler`] composes them), degrees, the heading in
/// [0, 360).
pub fn angles_of(q: Quat) -> Angles {
    let (heading, x, roll) = q.normalize().to_euler(bevy::math::EulerRot::YXZ);
    Angles {
        facing: heading.to_degrees().rem_euclid(360.0),
        tilt: -x.to_degrees(),
        roll: roll.to_degrees(),
    }
}

/// An actor's turn as the original keeps it, degrees.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Angles {
    pub facing: f32,
    pub tilt: f32,
    pub roll: f32,
}

/// `ActorPhysics`: an actor's movement numbers, as its `ActorParameters`
/// hold them and the scripts write them (feet, degrees, percent).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Physics {
    pub ground_max_speed: f32,
    pub ground_acceleration: f32,
    pub ground_deceleration: f32,
    pub ground_turn_rate: f32,
    pub air_max_speed: f32,
    pub air_acceleration: f32,
    pub air_deceleration: f32,
    pub air_turn_rate: f32,
    pub gravity_max_speed: f32,
    pub gravity_acceleration: f32,
    pub jump_max_speed: f32,
    pub jump_acceleration: f32,
    pub jump_initial_speed: f32,
    pub move_type: i32,
    pub tilts_with_ground: i32,
    /// Percent.
    pub time_scale: f32,
}

/// `CollisionInfo`: an actor's solid as the scripts read and write it
/// (feet, pounds, percent; the shape by its enum: none, box, capsule,
/// sphere, cylinder, mesh).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Solid {
    pub width: f32,
    pub length: f32,
    pub height: f32,
    /// Metres, as its file's `_transform` keeps it; the `local * offset`
    /// members read and write it in feet (the original's getter multiplies
    /// by 3.28084, its setter by 0.3048).
    pub offset: [f32; 3],
    pub weight: f32,
    pub rebound: f32,
    pub interacts_with_actors: i32,
    pub interacts_with_level_mesh: i32,
    pub acts_as_actor_surface: i32,
    pub shape: i32,
    /// Its own turn, degrees `[tilt, heading, roll]`: its file's
    /// `_transform` angles until a script turns it through its collision
    /// volume's `orientation` (openspec AG.170: four characters' setups tip
    /// theirs 90° onto its side; `Set Actor Collision Settings`).
    pub angles: [f32; 3],
}

impl Solid {
    /// The solid its shape's enum names; none for a number past the enum.
    pub fn kind(&self) -> guac_motion::solid::SolidKind {
        use guac_motion::solid::SolidKind;
        match self.shape {
            1 => SolidKind::Box,
            2 => SolidKind::Capsule,
            3 => SolidKind::Sphere,
            4 => SolidKind::Cylinder,
            5 => SolidKind::Mesh,
            _ => SolidKind::None,
        }
    }

    /// What the original builds its shape from, before a scale: its kind,
    /// sizes, offset and own turn.
    pub fn info(&self) -> guac_motion::solid::SolidInfo {
        guac_motion::solid::SolidInfo {
            kind: self.kind(),
            offset: self.offset,
            rotation: self.angles,
            width: self.width,
            height: self.height,
            length: self.length,
        }
    }
}

/// A placed light (`tfbLightInfo`, openspec AH.65): what the scripts read
/// and write through `lightinfo`'s members, as its file holds it until they
/// do. A clone of one (the point-light manager's pool) starts from its
/// template's and goes back to it on a reset.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    /// RGBA as stored, as a tint is.
    pub diffuse: u32,
    pub ambient: u32,
    pub specular: u32,
    pub multiplier: f32,
    /// Constant, linear and quadratic.
    pub attenuation: [f32; 3],
    /// Feet above what it hangs from: the vertical offset the point-light
    /// manager writes (its `V Offset`).
    pub lift: f32,
}

/// Every actor the scripts reach by handle (openspec AV.15): a lookup
/// answers any of them, live or taken off, but a walk over them (`iter`,
/// `values`, `iter_mut`) meets the live ones and those taken off since the
/// last [`Actors::sweep`]. A clone a remove took off stays answerable (a
/// script's handle to it reads its members, an elemental wall's reset puts
/// its pooled clone back), but every per-step scan walked it for the rest of
/// the stay: 700 a minute on 205, the step's time 6.1 to 10.3 ms over 30
/// minutes headless.
#[derive(Debug, Clone, Default)]
pub struct Actors {
    live: HashMap<Handle, Actor>,
    /// Clones swept out of the walks.
    gone: HashMap<Handle, Actor>,
    /// File placements swept out: as few as the files place, so a list of
    /// the placements that answers taken off ones too walks these alone
    /// ([`Actors::placed`]).
    gone_placed: HashMap<Handle, Actor>,
    /// Every swept out one's handle, in order: each is taken off (a write
    /// that puts one back on goes through [`Actors::get_mut`], which walks it
    /// again first), so with the live ones taken off this step they are the
    /// scripts' `actorinfo.removed` ([`Actors::removed`]).
    gone_keys: std::collections::BTreeSet<Handle>,
    /// Swept out ones walked again since the last sweep.
    back: Vec<Handle>,
    /// What the last sweep changed: those it took out of the walks and those
    /// that came back to them before it ([`Actors::changed`]).
    changed: Vec<Handle>,
}

impl Actors {
    pub fn get(&self, h: &Handle) -> Option<&Actor> {
        self.live
            .get(h)
            .or_else(|| self.gone.get(h))
            .or_else(|| self.gone_placed.get(h))
    }

    fn take_gone(&mut self, h: &Handle) -> Option<Actor> {
        let a = self.gone.remove(h).or_else(|| self.gone_placed.remove(h));
        if a.is_some() {
            self.gone_keys.remove(h);
        }
        a
    }

    /// Every actor taken off, in handle order: the swept ones and the live
    /// ones taken off this step, without walking the live table's gone.
    pub fn removed(&self) -> Vec<Handle> {
        let mut now: Vec<Handle> = self
            .live
            .iter()
            .filter(|(_, a)| a.removed)
            .map(|(h, _)| *h)
            .collect();
        now.sort_unstable();
        let mut out = Vec::with_capacity(now.len() + self.gone_keys.len());
        let (mut a, mut b) = (now.into_iter().peekable(), self.gone_keys.iter().peekable());
        loop {
            match (a.peek(), b.peek()) {
                (Some(x), Some(y)) if x <= *y => out.push(a.next().unwrap()),
                (_, Some(_)) => out.push(*b.next().unwrap()),
                (Some(_), None) => out.push(a.next().unwrap()),
                (None, None) => break,
            }
        }
        out
    }

    /// The actor under `h`, one swept out walked again until the next sweep
    /// (a write may put it back on).
    pub fn get_mut(&mut self, h: &Handle) -> Option<&mut Actor> {
        if let Some(a) = self.take_gone(h) {
            self.live.insert(*h, a);
            self.back.push(*h);
        }
        self.live.get_mut(h)
    }

    pub fn insert(&mut self, h: Handle, a: Actor) -> Option<Actor> {
        let old = self.take_gone(&h);
        if old.is_some() {
            self.back.push(h);
        }
        self.live.insert(h, a).or(old)
    }

    /// Whether a step walks `h` ([`Actors::iter`]).
    pub fn walks(&self, h: &Handle) -> bool {
        self.live.contains_key(h)
    }

    /// The handles the last sweep took out of the walks and those walked
    /// again before it, in no order and with repeats: what an embedder that
    /// keeps something per walked actor (the TV's clone entities) looks at
    /// again, reading [`Actors::walks`] for where each stands now.
    pub fn changed(&self) -> &[Handle] {
        &self.changed
    }

    pub fn remove(&mut self, h: &Handle) -> Option<Actor> {
        self.live.remove(h).or_else(|| self.take_gone(h))
    }

    pub fn contains_key(&self, h: &Handle) -> bool {
        self.live.contains_key(h) || self.gone.contains_key(h) || self.gone_placed.contains_key(h)
    }

    /// Every actor, swept out or not.
    pub fn len(&self) -> usize {
        self.live.len() + self.gone.len() + self.gone_placed.len()
    }

    pub fn is_empty(&self) -> bool {
        self.live.is_empty() && self.gone.is_empty() && self.gone_placed.is_empty()
    }

    pub fn clear(&mut self) {
        self.live.clear();
        self.gone.clear();
        self.gone_placed.clear();
        self.gone_keys.clear();
        self.back.clear();
        self.changed.clear();
    }

    pub fn extend(&mut self, actors: impl IntoIterator<Item = (Handle, Actor)>) {
        for (h, a) in actors {
            self.insert(h, a);
        }
    }

    /// The actors a step walks: live, or taken off since the last sweep.
    pub fn iter(&self) -> std::collections::hash_map::Iter<'_, Handle, Actor> {
        self.live.iter()
    }

    pub fn iter_mut(&mut self) -> std::collections::hash_map::IterMut<'_, Handle, Actor> {
        self.live.iter_mut()
    }

    pub fn values(&self) -> std::collections::hash_map::Values<'_, Handle, Actor> {
        self.live.values()
    }

    /// Every actor, those swept out too: what a test or a report that
    /// counts the clones ever made reads.
    pub fn all(&self) -> impl Iterator<Item = (&Handle, &Actor)> {
        self.live
            .iter()
            .chain(self.gone.iter())
            .chain(self.gone_placed.iter())
    }

    /// The walked actors and the file placements swept out: what a list of
    /// placements that answers taken off ones too walks, at a cost the
    /// clones made in a stay don't grow.
    pub fn placed(&self) -> impl Iterator<Item = (&Handle, &Actor)> {
        self.live.iter().chain(self.gone_placed.iter())
    }

    /// How many a step walks ([`Actors::iter`]).
    pub fn walked(&self) -> usize {
        self.live.len()
    }

    /// The actors a remove took off out of the step's walks, once a step
    /// (at its end, [`crate::scripts::ScriptWorld::advance`]): a lookup
    /// still answers each.
    pub fn sweep(&mut self) {
        let off: Vec<Handle> = self
            .live
            .iter()
            .filter(|(_, a)| a.removed)
            .map(|(h, _)| *h)
            .collect();
        self.changed = std::mem::take(&mut self.back);
        for h in off {
            if let Some(a) = self.live.remove(&h) {
                self.gone_keys.insert(h);
                match a.obj {
                    Some(_) => self.gone_placed.insert(h, a),
                    None => self.gone.insert(h, a),
                };
                self.changed.push(h);
            }
        }
    }
}

impl std::ops::Index<&Handle> for Actors {
    type Output = Actor;
    fn index(&self, h: &Handle) -> &Actor {
        self.get(h).expect("no actor under the handle")
    }
}

impl<'a> IntoIterator for &'a Actors {
    type Item = (&'a Handle, &'a Actor);
    type IntoIter = std::collections::hash_map::Iter<'a, Handle, Actor>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut Actors {
    type Item = (&'a Handle, &'a mut Actor);
    type IntoIter = std::collections::hash_map::IterMut<'a, Handle, Actor>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

/// An actor the scripts reach: a placement of a loaded file or a clone a
/// script made. A hero's place, turn and velocity are his controller's
/// ([`Engine::hero`]) and never kept here (design decision 21: no copy).
#[derive(Debug, Clone, PartialEq)]
pub struct Actor {
    /// Its object in a file; a clone has none.
    pub obj: Option<Obj>,
    /// The template a clone copies, by its file object.
    pub template: Option<Obj>,
    pub id: i32,
    /// `placement.deactivation buffer`, feet: its file's and its now.
    pub buffer_loaded: f32,
    pub buffer: f32,
    /// `placement.activation range`, feet.
    pub range: f32,
    pub waypoints: Vec<Value>,
    pub removed: bool,
    /// Metres, the level's frame.
    pub position: Vec3,
    /// Where it was placed or spawned (`abstractplacement.origin`).
    pub origin: Vec3,
    /// How it was turned there: what its origin's orientation reads
    /// (openspec AS.1123: level 205's card house door turned itself from
    /// its origin's facing, which read 0 for its placed 44°, so it snapped
    /// 44° and swung open past its frame).
    pub origin_angles: Angles,
    /// A reference's own point (`placementreference.remembered`), kept on
    /// the actor it names; its place until a script moves it.
    pub remembered: Option<Vec3>,
    pub angles: Angles,
    /// Percent per axis.
    pub scale: [f32; 3],
    pub tint: u32,
    /// Ft/s: `actorinfo.velocity`.
    pub velocity: Vec3,
    pub physics: Physics,
    pub solid: Solid,
    /// What it hangs from (`abstractplacement.attach node`): it follows that
    /// object's place while set.
    pub attach: Value,
    /// Where it hangs from that: its offset from the node's place (or the
    /// actor's pivot) in the node's frame (the actor's facing), metres;
    /// none as it's hung, a script's write to its place setting it (openspec
    /// AH.226: the cannon's prompt hung on the cannon 15 ft over it,
    /// Norticus' turban 0.5 ft from his head's node).
    pub hung: Vec3,
    /// The facing of the actor it hangs on as it was last placed there: what
    /// it turned through since is its own turn too (openspec AU.37).
    pub hung_facing: Option<f32>,
    /// The turn of the actor it hangs on itself (not a node of it, not a
    /// hero), as that actor is drawn: what it's drawn turned by, its own
    /// turn on top, the turn it keeps being relative to that actor's as a
    /// script reads it (openspec AS.76) (openspec AS.443: the ship's
    /// masthead, roof and engine, hung on the ship by `Ships.ai`). None
    /// while it hangs on nothing, a node, a ground or a hero.
    pub carried: Option<Quat>,
    /// A script wrote its facing, tilt or roll (not a relative turn) since
    /// it was hung where it hangs: that turn is the one it's drawn by, not
    /// laid over its carrier's (the as-ship-scenes review, AS.443: the
    /// hub's talk button, turned toward the camera each tick, drew turned
    /// away by its person's facing).
    pub turned: bool,
    /// Which of its facing, tilt and roll ([`Actor::FACING`], [`Actor::TILT`],
    /// [`Actor::ROLL`]) a script wrote since it was hung: hung on a node,
    /// those hold as written and the rest go with the node (openspec AS.445:
    /// a turret's ball aimed each step; the as-turrets review: level 201's
    /// crane baskets, whose scripts write their sway's tilt alone and turn
    /// with their cranes).
    pub turned_axes: u8,
    /// The facing a script last wrote (openspec AS.1325): hung on a tilted
    /// node with its facing alone written, the turn drawn and read is
    /// [`Actor::held_on_turn`]'s, whose facing isn't this one, so each placing
    /// turns from this and never from the turn the last placing left.
    pub written_facing: f32,
    /// The roll a script last wrote (openspec AS.2052), kept for
    /// [`Actor::held_on_turn`] as [`Actor::written_facing`] is: the other
    /// side's blade marks write a roll of 180 beside their facing.
    pub written_roll: f32,
    /// `actorinfo.controller`.
    pub controller: Value,
    /// Its clones, made from it as a template, in the order made.
    pub clones: Vec<Handle>,
    /// A clone's template as a value (`abstractplacement.parent`).
    pub parent: Value,
    /// The placement whose script spawned a clone
    /// (`abstractplacement.activator`, openspec AG.60); nothing for a file's
    /// placement, which answers itself.
    pub activator: Value,
    /// Set going by a script's velocity: the engine moves it each frame
    /// under its own gravity ([`crate::scripts::ScriptWorld::advance`]).
    pub launched: bool,
    /// What its solid touched in the level over the engine's last move:
    /// each contact's point, its normal out of the surface and its
    /// triangle's material (`collisioninfo.environment contacts`).
    pub contacts: Vec<Contact>,
    /// An UNMANAGED placement of a loaded file: the engine wakes and sleeps
    /// it by the activity rule ([`crate::scripts::ScriptWorld::activity`]).
    pub managed: bool,
    /// Awake (the activity rule's ACTIVE); a clone always is.
    pub active: bool,
    /// The engine moves it as a creature walks (openspec AH.18): its
    /// controller body, steered or carried by its scripts' velocity.
    pub walker: Option<Box<Walker>>,
    /// A light placement's or its clone's values (openspec AH.65).
    pub light: Option<Light>,
}

/// A creature the engine moves (openspec AH.18): guac-motion's controller
/// body under it, and what the scripts last asked of the engine's own
/// steering this tick (`move to`, `move from`, `turn to`).
#[derive(Debug, Clone, PartialEq)]
pub struct Walker {
    /// Made in the engine's first frame with a solid, again when its
    /// scripts change it.
    pub body: Option<Hero>,
    pub aim: guac_motion::steer::Aim,
    /// Which waypoint of a path it's walking to (`move to` along a path).
    pub along: usize,
    /// Its way round a wall to a hero it chases (openspec AS.1543).
    pub way: WayRound,
}

/// A walker's way round what stands between it and a hero its scripts
/// `move to` (openspec AS.1543, [`guac_motion::route`]): the hero asked for
/// this tick, how many steps it has stood pressed with no straight line to
/// him (counting up to a search; held under 0 after a search found none),
/// and the way it walks, found for where he stood (while it has one,
/// `pressed` counts the steps it stands still on it).
/// Stand-in ledger: `creature-paths`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WayRound {
    pub chase: Option<Handle>,
    pub pressed: i32,
    pub route: Option<Box<Route>>,
    /// Its search for a way, going on over steps
    /// ([`guac_motion::route::Search`]).
    pub search: Option<Box<guac_motion::route::Search>>,
}

/// A way found ([`WayRound`]): its waypoints, the next one, where the hero
/// stood and the steps walked on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub points: Vec<guac_motion::seam::Vec3>,
    pub next: usize,
    pub to: guac_motion::seam::Vec3,
    pub age: u32,
}

/// An actor the engine doesn't walk as a creature, steered by a script's
/// `move to` or `move from` (openspec AS.52: a cutscene's actors, chapter
/// 1's outro's Mabu; AS.68: the Tree Rex's homing charge, the bomb's
/// countdown numbers): what the scripts last asked of its steering this
/// tick and which waypoint of a path it's walking to. Its walk is the
/// actor's own velocity (`actorinfo.velocity`), which a script's write
/// sets as the engine's velocity model would take it. No body is under
/// it, so nothing it meets stops it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SceneWalk {
    pub aim: guac_motion::steer::Aim,
    pub along: usize,
    /// A hero walked by his own script, not a scene (AU.9: Sunburn's
    /// teleport), and how fast he's got to, ft/s: his controller carries
    /// him, so what stops a walk stops him.
    pub own: bool,
    pub speed: f32,
    /// A scene's jump in flight (openspec AS.187: `Cutscene Sequence - Jump
    /// to Waypoint` launches its actor up the arc it computes, its shape
    /// off): from a velocity written with a rise until one of nothing, the
    /// actor flies on its velocity under its own gravity, nothing steering
    /// or standing it.
    pub jump: bool,
}

/// A contact the engine reports: a point, the normal out of the surface
/// and the triangle's collision material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    pub point: Vec3,
    pub normal: Vec3,
    pub material: Option<u8>,
    /// What it touched in the seam.
    pub body: BodyId,
}

impl Actor {
    /// [`Actor::turned_axes`]' bits.
    pub const FACING: u8 = 1;
    pub const TILT: u8 = 2;
    pub const ROLL: u8 = 4;

    /// `node`'s turn with the axes a script wrote held as written
    /// ([`Actor::turned_axes`]).
    pub fn held_on(&self, node: Angles) -> Angles {
        let keep = |bit: u8, own: f32, theirs: f32| match self.turned_axes & bit {
            0 => theirs,
            _ => own,
        };
        Angles {
            facing: keep(Self::FACING, self.angles.facing, node.facing),
            tilt: keep(Self::TILT, self.angles.tilt, node.tilt),
            roll: keep(Self::ROLL, self.angles.roll, node.roll),
        }
    }

    /// [`Actor::held_on`] for a node turned `node`, its facing alone
    /// written while the node is tilted or rolled (openspec AS.1140: a
    /// card stone's blade marks, each hung on the stone's node with its
    /// facing written for its edge): that facing is a turn in the node's own
    /// plane, so the mark tilts with the stone; read as three angles, a mark
    /// at 90 took the stone's tilt about its own turned axis and stood out of
    /// the stone's plane. A node level, or other axes written (a crane's
    /// basket, its tilt), [`Actor::held_on`] as before, to the bit. The
    /// facing turned is the one the script wrote ([`Actor::written_facing`],
    /// openspec AS.1325): taken from the turn the last placing left, a side
    /// mark on a picked stone, whose node sways under its focus clip, added
    /// each step's error to the next and swung 17 degrees each way.
    ///
    /// A roll written beside the facing (openspec AS.2052: the other side's
    /// marks, flipped over by a roll of 180) is a turn about the mark's own
    /// forward after its facing, in the node's plane too: through
    /// [`Actor::held_on`] the node's tilt went about each mark's turned axis
    /// and a presented stone's side marks leaned off its sides.
    pub fn held_on_turn(&self, node: Quat) -> Angles {
        let n = angles_of(node);
        let level = n.tilt.abs() < 1e-3 && n.roll.abs() < 1e-3;
        let in_plane = self.turned_axes & Self::FACING != 0 && self.turned_axes & Self::TILT == 0;
        if !in_plane || level {
            return self.held_on(n);
        }
        let mut own = Quat::from_rotation_y((self.written_facing - n.facing).to_radians());
        if self.turned_axes & Self::ROLL != 0 {
            own *= guac_motion::solid::euler([0.0, 0.0, self.written_roll]);
        }
        angles_of(node * own)
    }

    /// Whether this clone stands in the world as something a hero meets
    /// and stands on (openspec AS.168): its collision a shape (box,
    /// capsule, sphere or cylinder), solid to actors and an actor surface,
    /// as the original's engine reads a `CollisionInfo` (level 201's bridge
    /// planks, its landing pod; no character's clone is one on the disc).
    /// A placed actor's solid is its prop's ([`crate::props::actor_body`]),
    /// a creature's its controller's.
    pub fn stands_for_actors(&self) -> bool {
        self.template.is_some()
            && self.walker.is_none()
            && (1..=4).contains(&self.solid.shape)
            && self.solid.interacts_with_actors != 0
            && self.solid.acts_as_actor_surface != 0
    }

    /// An actor with nothing set: at the origin, unturned, unit scale.
    pub fn blank() -> Actor {
        Actor {
            obj: None,
            template: None,
            id: 0,
            buffer_loaded: 0.0,
            buffer: 0.0,
            range: 0.0,
            waypoints: Vec::new(),
            removed: false,
            position: Vec3::ZERO,
            origin: Vec3::ZERO,
            origin_angles: Angles::default(),
            remembered: None,
            angles: Angles::default(),
            scale: [100.0; 3],
            tint: 0x8080_80FF,
            velocity: Vec3::ZERO,
            physics: Physics {
                time_scale: 100.0,
                ..Physics::default()
            },
            solid: Solid::default(),
            attach: Value::Null,
            hung: Vec3::ZERO,
            hung_facing: None,
            carried: None,
            turned: false,
            turned_axes: 0,
            written_facing: 0.0,
            written_roll: 0.0,
            controller: Value::Null,
            clones: Vec::new(),
            parent: Value::Null,
            activator: Value::Null,
            launched: false,
            contacts: Vec::new(),
            managed: false,
            active: true,
            walker: None,
            light: None,
        }
    }

    /// Its solid as the original builds it at its scale, if it has one
    /// that stops anything.
    ///
    /// Its own turn is left out, as it was before AG.170 read it (openspec
    /// AG.244: whether the scripts' tests between two actors turn it).
    pub fn havok(&self) -> Option<guac_motion::solid::HavokSolid> {
        guac_motion::solid::SolidInfo {
            rotation: [0.0; 3],
            ..self.solid.info()
        }
        .havok(self.scale)
    }
}

/// The unit vector a heading and a pitch point along (degrees; a pitch up
/// from the ground's plane): (cos p sin h, sin p, cos p cos h).
pub fn direction(heading: f32, pitch: f32) -> Vec3 {
    let (sh, ch) = heading.to_radians().sin_cos();
    let (sp, cp) = pitch.to_radians().sin_cos();
    Vec3::new(cp * sh, sp, cp * ch)
}

/// A vector's heading across the ground, degrees, as `atan2(x, z)` (the
/// original's `× 57.29578`); 0 with no across part.
pub fn heading_of(v: Vec3) -> f32 {
    v.x.atan2(v.z) * 57.295_78
}

/// A vector's pitch up from the ground's plane, degrees.
pub fn pitch_of(v: Vec3) -> f32 {
    let across = v.x.hypot(v.z);
    v.y.atan2(across) * 57.295_78
}

/// `system.normalized angle`'s write, the original's (openspec AG.172): the
/// remainder by 360 with the sign of what's written (exact, C's `fmodf`,
/// which Rust's `%` is), less 360 over 180 and plus 360 at or under -180.
/// It lands in (-180, 180], one already there unchanged, so a target
/// straight behind reads +180 and `Movement - Face and Move` turns him the
/// positive way: AG.12's 12 ties within 3.1e-5° of 180° all turn as the
/// oracle's did on this rule, 5 on the [-180, 180) one it replaces. The
/// remainder has to be exact too: `rem_euclid`'s trip through +360 moves a
/// value already in range by an ulp, which on this boundary turns 2 of the
/// 12 the wrong way. The setter at 0x0a3200, read as an aid, does the same.
pub fn normalized(degrees: f32) -> f32 {
    let d = degrees % 360.0;
    if d > 180.0 {
        d - 360.0
    } else if d <= -180.0 {
        d + 360.0
    } else {
        d
    }
}

/// A host object a member hands back: an actor's facet, an attach node, a
/// clip, a sequence, a pad's part, the ray caster's points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Object {
    /// A facet of an actor: the object a member like
    /// `matrixmeasurement.orientation` or `actorinfo.movement` returns.
    Facet(Handle, Facet),
    /// An actor's attach node by its index in `actorinfo.attach nodes`.
    Node(Handle, u32),
    /// Slot `slot` of a template's animation palette.
    Clip {
        template: Obj,
        slot: u32,
    },
    /// A started sequence, by its index in the host's list.
    Sequence(u32),
    /// An actor's environment contact, by its index.
    Contact(Handle, u32),
    /// Where an actor was placed or spawned.
    Origin(Handle),
    /// The point a reference to an actor keeps.
    Remembered(Handle),
    /// The point a reference naming nothing keeps on itself, by the VM's
    /// cell for the reference (openspec AH.20: an orb's delayed spawn).
    RememberedRef(u32),
    /// The point a reference to an actor keeps, by the actor and the VM's
    /// cell for the reference: each reference its own (openspec AG.28).
    RememberedVia(Handle, u32),
    /// A waypoint a script made by growing a set of them, by its index in
    /// the world's list (openspec AH.20: an orb's landing point).
    Waypoint(u32),
    /// A file waypoint's turn, `matrixmeasurement.orientation` on it
    /// (openspec AG.60: a push block lays its track's waypoints and faces
    /// along the first).
    PointTurn(Obj),
    /// `system.absolute zero`: the world's origin.
    AbsoluteZero,
    /// A contact's normal, as a vector.
    Normal(Normal),
    /// A pad as the scripts reach it (`scriptcontroller.controller 1`,
    /// `physical controller 1`): its index, 0 for the first.
    Controller(u8),
    /// The inactive controller: no input ever.
    Inactive,
    /// A pad's button by its action number (1-4) or a named one.
    Button(u8, Button),
    /// A pad's left stick (`main stick`).
    Stick(u8),
    /// A pad's right stick (`scriptcontroller.alt stick`, openspec AS.1840):
    /// the war machine's aim on the PS3.
    AltStick(u8),
    /// A pad as a standard controller (`scriptcontroller.360 / ps`): where
    /// its shoulders are read by name.
    Standard(u8),
    /// A pad as the Wii's remote (`scriptcontroller.wii`): the PS3 has
    /// none, so its buttons are never down.
    Wii(u8),
    /// `system.ray cast`, its start point and its end point.
    RayCast,
    RayStart,
    RayEnd,
    /// `viewportinfo.default`: the gameplay camera.
    Viewport,
    /// `viewportinfo.alternate viewport`: the second camera layer
    /// (openspec AS.364).
    AlternateViewport,
    /// Its view converter (openspec AG.28), the point that converter
    /// projects, and the container sprite the picture fills.
    ViewConverter,
    ConverterPoint,
    ContainerSprite,
    /// `redoctaneperipheralsystemobject.portal`.
    Portal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Facet {
    Orientation,
    Scale,
    Movement,
    Collision,
    /// Its solid's own turn, its collision volume's `orientation` (openspec
    /// AG.170).
    SolidTurn,
    Velocity,
    /// The ground under it: a contact with a type and a normal, and a
    /// point a measurement can be taken from.
    Ground,
}

/// What a `contactinfo.normal` vector is the normal of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Normal {
    /// The ground under an actor.
    Ground(Handle),
    /// An actor's environment contact, by its index.
    Contact(Handle, u32),
    /// The ray caster's contact.
    Ray,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    Action(u8),
    Accept,
    Cancel,
    Alt,
    Pause,
    Start,
    Select,
    DpadLeft,
    DpadRight,
    DpadUp,
    DpadDown,
    /// The standard controller's shoulders by name (openspec AS.1840),
    /// [`PadRest::shoulders`]' order: L1, R1, L2, R2.
    Shoulder(u8),
    /// The Wii remote's `button 1` and `button 2`: never down on the PS3.
    Wii(u8),
}

/// The tag in a handle's top bits that marks a host object: Bevy's entity
/// bits keep their generation in the high word, which never reaches it.
pub const OBJECT_TAG: u64 = 1 << 62;

/// The host's objects, each made once and handed out under one handle, so
/// a script comparing two reads of one sees the same object.
#[derive(Debug, Clone, Default)]
pub struct Objects {
    list: Vec<Object>,
    index: HashMap<Object, u32>,
}

impl Objects {
    /// `object`'s handle, made on first use.
    pub fn handle(&mut self, object: Object) -> Handle {
        let i = *self.index.entry(object).or_insert_with(|| {
            self.list.push(object);
            (self.list.len() - 1) as u32
        });
        OBJECT_TAG | u64::from(i)
    }

    pub fn value(&mut self, object: Object) -> Value {
        Value::Entity(self.handle(object))
    }

    /// The object a handle names, if it's one of the host's.
    pub fn get(&self, h: Handle) -> Option<Object> {
        if h & OBJECT_TAG == 0 {
            return None;
        }
        self.list.get((h & !OBJECT_TAG) as usize).copied()
    }
}

/// Which sequences a reader of one actor's, or of those still running, has
/// to look at (openspec AV.15). A sequence's handle is its place in the
/// list, so none leaves it; but a stay starts about a thousand a minute
/// (every clip and sound) and every pose, sound limit and locomotion read
/// walked them all. Per actor this keeps, of each template, the latest copy
/// and any older one still running (what "the last clip he played", "the
/// latest copy of this clip on him" and "his whole clip playing" read);
/// and the list of those not yet done or stopped. Sequences pushed since
/// the last [`SeqIndex::catch_up`] are read off the list's tail.
#[derive(Debug, Clone, Default)]
pub struct SeqIndex {
    indexed: usize,
    by_actor: HashMap<Handle, Vec<u32>>,
    running: Vec<u32>,
}

impl SeqIndex {
    fn add(&mut self, seqs: &[Sequence], i: usize) {
        let s = &seqs[i];
        let list = self.by_actor.entry(s.actor).or_default();
        // An older copy of the template that's done or stopped goes: `i` is
        // later. A later one stays, whatever it is: `i` may be an old copy
        // started again ([`SeqIndex::restarted`]).
        list.retain(|&j| {
            let o = &seqs[j as usize];
            j as usize >= i
                || (o.actor == s.actor && (o.template != s.template || !(o.done || o.stopped)))
        });
        let at = i as u32;
        if let Err(k) = list.binary_search(&at) {
            list.insert(k, at);
        }
    }

    /// The sequences pushed since the last catch-up, indexed.
    pub fn catch_up(&mut self, seqs: &[Sequence]) {
        for i in self.indexed..seqs.len() {
            self.add(seqs, i);
            self.running.push(i as u32);
        }
        self.indexed = seqs.len();
    }

    /// Sequence `i` started again, on `from` before, perhaps on another
    /// actor now. Off `from`, his latest copy of its template is an older
    /// one again, which a later copy may have pruned: it's found again, a
    /// walk back from `i` that a stopped copy played on another actor alone
    /// pays (the review's differential test).
    pub fn restarted(&mut self, seqs: &[Sequence], i: usize, from: Handle) {
        if i >= self.indexed {
            return;
        }
        self.add(seqs, i);
        if !self.running.contains(&(i as u32)) {
            self.running.push(i as u32);
        }
        let t = seqs[i].template;
        if from != seqs[i].actor {
            let list = self.by_actor.entry(from).or_default();
            // His latest copy the list holds; past `i`, `i` wasn't his
            // latest and nothing changes. Else his latest is the last one
            // between that and `i`, if any.
            let held = list
                .iter()
                .map(|&j| j as usize)
                .filter(|&j| seqs[j].actor == from && seqs[j].template == t)
                .max();
            if held.is_some_and(|j| j > i) {
                return;
            }
            let after = held.map_or(0, |j| j + 1);
            if let Some(j) = (after..i)
                .rev()
                .find(|&j| seqs[j].actor == from && seqs[j].template == t)
            {
                let at = j as u32;
                if let Err(k) = list.binary_search(&at) {
                    list.insert(k, at);
                }
            }
        }
    }

    /// Those done or stopped out of the running list.
    pub fn settle(&mut self, seqs: &[Sequence]) {
        self.running.retain(|&i| {
            let s = &seqs[i as usize];
            !s.done && !s.stopped
        });
    }

    /// `actor`'s, in the order started: every one a reader of his could
    /// find (the module's rule above).
    pub fn on(&self, seqs: &[Sequence], actor: Handle) -> Vec<usize> {
        let mut out: Vec<usize> = self
            .by_actor
            .get(&actor)
            .into_iter()
            .flatten()
            .map(|&i| i as usize)
            .filter(|&i| seqs[i].actor == actor)
            .collect();
        out.extend((self.indexed..seqs.len()).filter(|&i| seqs[i].actor == actor));
        out
    }

    /// Those not done or stopped, in the order started.
    pub fn running(&self, seqs: &[Sequence]) -> Vec<usize> {
        let mut out: Vec<usize> = self
            .running
            .iter()
            .map(|&i| i as usize)
            .filter(|&i| !seqs[i].done && !seqs[i].stopped)
            .collect();
        out.sort_unstable();
        out.extend((self.indexed..seqs.len()).filter(|&i| !seqs[i].done && !seqs[i].stopped));
        out
    }

    /// The running list's length: what a step advances.
    pub fn running_count(&self) -> usize {
        self.running.len()
    }
}

/// A sequence a script started: a clip of an actor's palette (or a sound,
/// which plays nothing here), its time and its rate. A clip's is its copy
/// on the actor: one per clip and actor while it plays, which a play of the
/// clip again hands back and a stop of the clip stops (openspec AH.184,
/// [`Sequence::refuses_restart`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Sequence {
    /// The actor it plays on.
    pub actor: Handle,
    /// What was started: a clip or another object (a sound).
    pub template: Value,
    /// Its length at 100 %, seconds; 0 for what has none (a sound).
    pub length: f32,
    /// Seconds into it.
    pub time: f32,
    /// Percent.
    pub rate: f32,
    pub looping: bool,
    pub stopped: bool,
    /// Whether it has played to its end.
    pub done: bool,
    /// `animationinfo.blend percent`: the weight the engine blends it by,
    /// its clip's when it started (100 unless a script wrote the clip's).
    pub blend: f32,
    /// `animationinfo.type` of its clip (`ClipInfo`'s kinds): 0 base, 1
    /// partial, 2 additive.
    pub kind: u8,
    /// Its clip's layered bit when it started: a script sets it on the clip,
    /// never on a sequence (openspec AH.49).
    pub layered: bool,
    /// `sequence.allow restart`: whether a play of its clip while it still
    /// plays starts it again (openspec AH.184), its clip's when it started
    /// (no clip on the disc has it, no script sets it on one).
    pub allow_restart: bool,
    /// `sequence.playback mode` 1, ping pong (openspec AU.53): at its end it
    /// plays back to its start, as a slider does (guac-script's crate docs,
    /// Slides). A life mage's death pose is the one the disc sets.
    pub ping_pong: bool,
    /// On a ping pong's way back.
    pub back: bool,
}

/// What a script reads of a sequence with this little left (seconds of
/// play, at 100 %) is nothing: its last two frames (openspec AH.55). The
/// original's sequence answers its remaining time only past
/// `rate × 0.01 × 0.033333335` of clip time, so a wait on a clip's end ends
/// two frames before the clip does: AH.55's Chompies leave a windup with
/// 0.0333 s still on its control, never more, and Eruptor's guard drops two
/// records before his eruption's clip leaves (AH.9).
pub const DONE_MARGIN: f32 = 0.033_333_335;

impl Sequence {
    /// `animationinfo.is layered`: its layered bit, or a partial or additive
    /// clip, as the original's getter reads the flags (AH.49).
    pub fn is_layered(&self) -> bool {
        self.layered || self.kind != 0
    }

    /// A base clip with its layered bit set: one of the clips a locomotion
    /// blends by weight (AH.49: `global.bld`'s locomotion script sets the
    /// bit on each of its idle, walk, run and fall before it plays them).
    /// The engine poses these together by their weights, and lays every
    /// other clip but an additive one over them.
    pub fn weighted(&self) -> bool {
        self.kind == 0 && self.layered
    }

    /// A clip laid over the weighted ones, joint by joint, as AH.50
    /// measured his throws over his idle: any not [`Sequence::weighted`]
    /// but an additive one (his leans, which nothing draws yet).
    pub fn laid_over(&self) -> bool {
        !self.weighted() && self.kind != 2
    }

    /// Still playing a clip: not played out, not stopped, with a length.
    pub fn plays(&self) -> bool {
        !self.done && !self.stopped && self.length > 0.0
    }

    /// Whether a play of its clip on its actor is refused (openspec AH.184):
    /// while it still has time left by the [`DONE_MARGIN`] rule, unless its
    /// `allow restart` is set. The original's play hands back the actor's
    /// copy of the clip (aj-vm's 0x68e2c, read as an aid), and its engine
    /// won't start an animation already playing on the actor whose sequence
    /// has more left than that margin and no restart flag (0x118d28,
    /// through 0x36a160), so the play fails and its block is skipped; in a
    /// pass's last two frames, or with the flag, it starts again.
    pub fn refuses_restart(&self) -> bool {
        self.plays() && !self.allow_restart && self.left() > 0.0
    }

    /// Started again from its start. What a script wrote on it (its rate,
    /// weight, looping) it keeps, as the original's copy does.
    pub fn restart(&mut self) {
        self.time = 0.0;
        self.done = false;
        self.stopped = false;
        self.back = false;
    }

    /// What's left of it in its own time, seconds at 100 %, as a script
    /// reads it: none once it's within [`DONE_MARGIN`] of its end at its
    /// rate.
    fn left(&self) -> f32 {
        if self.length <= 0.0 || self.done || self.stopped {
            return 0.0;
        }
        // What's left of this pass: a ping pong's way back runs to its start.
        let left = match self.back {
            true => self.time,
            false => self.length - self.time,
        };
        if left <= self.rate * 0.01 * DONE_MARGIN {
            0.0
        } else {
            left
        }
    }

    /// `sequence.percent remaining`: what's left of it, percent.
    pub fn percent_remaining(&self) -> f32 {
        if self.length <= 0.0 {
            return 0.0;
        }
        100.0 * self.left() / self.length
    }

    /// A playing looping sound's time left, as its script reads it: this
    /// pass's without the [`DONE_MARGIN`] rule, the next pass's at the wrap,
    /// so never none while it loops (openspec AS.824). The margin is the
    /// original's for an animation's sequence (AH.55, AH.184); read on a
    /// sound, Ninjini's hover saw none at each wrap and started a second
    /// copy that nothing stopped (stand-in ledger `sound-loop-left`).
    pub fn sound_loop_remaining(&self) -> f32 {
        let rate = self.rate * 0.01;
        if rate <= 0.0 || !self.plays() {
            return 0.0;
        }
        let left = self.length - self.time;
        let left = if left <= rate * DONE_MARGIN {
            left.max(0.0) + self.length
        } else {
            left
        };
        left / rate
    }

    /// `sequence.time remaining`: seconds left at its rate.
    pub fn time_remaining(&self) -> f32 {
        let rate = self.rate * 0.01;
        if rate <= 0.0 {
            return 0.0;
        }
        self.left() / rate
    }

    /// One frame of `dt` seconds: on by its rate, done at its end unless it
    /// loops.
    pub fn advance(&mut self, dt: f32) {
        if self.done || self.stopped {
            return;
        }
        if self.length <= 0.0 {
            self.done = true;
            return;
        }
        let step = dt * self.rate * 0.01;
        if self.ping_pong {
            // Out to its end, back to its start, there done unless it loops.
            if !self.back {
                self.time += step;
                if self.time >= self.length {
                    self.back = true;
                    self.time = (2.0 * self.length - self.time).max(0.0);
                }
            } else {
                self.time -= step;
                if self.time <= 0.0 {
                    if self.looping {
                        self.back = false;
                        self.time = (-self.time).min(self.length);
                    } else {
                        self.time = 0.0;
                        self.done = true;
                    }
                }
            }
            return;
        }
        self.time += step;
        if self.time >= self.length {
            if self.looping {
                self.time = self.time.rem_euclid(self.length);
            } else {
                self.time = self.length;
                self.done = true;
            }
        }
    }
}

/// A pad as a step reads it: its stick and which buttons are down, by the
/// action each fires (pad-input's The face buttons attack: the bottom
/// position action 1, the left and both right shoulders action 2).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pad {
    pub stick: Stick,
    /// Actions 1-4 held.
    pub actions: [bool; 4],
    pub connected: bool,
}

/// The rest of a pad as a step reads it (openspec AS.1840), apart from
/// [`Pad`] since only the war machine's scripts read it: the right stick,
/// the shoulders held by name and the sticks' clicks.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PadRest {
    /// The right stick, raw: x right, y forward, each -1 to 1.
    pub right: Stick,
    /// L1, R1, L2, R2 held (`crate::pad::SHOULDERS`' order).
    pub shoulders: [bool; 4],
    /// The left and the right stick clicked down.
    pub clicks: [bool; 2],
}

/// What the scripts reach that the TV's entities own (design decision 21:
/// the host reads and writes them where they live): a hero's controller,
/// the seam's queries, the camera and the pads.
pub trait Engine {
    /// The hero whose actor runs under `h`, if one does.
    fn hero(&mut self, h: Handle) -> Option<&mut Hero>;
    /// Every hero's handle.
    fn heroes(&self) -> Vec<Handle>;
    /// The physics seam: the level and the props.
    fn seam(&self) -> &dyn PhysicsSeam;
    /// The heading the gameplay camera's view looked along the frame before.
    fn view_heading(&self) -> f32;
    /// Whether [`Engine::view_heading`] stands for the viewport's turn over
    /// what the camera's scripts write (openspec AG.28): a headless run
    /// steering the stick by a recorded camera's view, a test double. The
    /// TV's never does: there the scripts' camera is the view.
    fn holds_view(&self) -> bool {
        false
    }
    /// Pad `n` (0 for the first) as this step reads it.
    fn pad(&self, n: usize) -> Pad;
    /// The body in the seam an actor's solid is, a creature's or a prop's;
    /// none by default.
    fn body(&self, _actor: Handle) -> Option<BodyId> {
        None
    }
    /// The actor a body in the seam is, if any: the level's own is none.
    fn actor_of(&self, _body: BodyId) -> Option<Handle> {
        None
    }
}

/// An engine with nothing in it: no hero, no solid, the view along 0°, no
/// pad (AH.16's runs, which reach none of them).
pub struct NoEngine;

/// An engine that answers for the heroes alone, each as his controller
/// holds him this frame (no solid, no view, no pad): what a draw outside the
/// scripts' step reads a hero's place and nodes by, since his actor in the
/// script world keeps the place he joined at (the as-208-crossing review:
/// Flameslinger's bowstring ended where he joined).
pub struct HeroesOnly(pub HashMap<Handle, Hero>);

impl Engine for HeroesOnly {
    fn hero(&mut self, h: Handle) -> Option<&mut Hero> {
        self.0.get_mut(&h)
    }
    fn heroes(&self) -> Vec<Handle> {
        self.0.keys().copied().collect()
    }
    fn seam(&self) -> &dyn PhysicsSeam {
        &NoSeam
    }
    fn view_heading(&self) -> f32 {
        0.0
    }
    fn pad(&self, _: usize) -> Pad {
        Pad::default()
    }
}

struct NoSeam;

impl PhysicsSeam for NoSeam {
    fn cast(
        &self,
        _: &guac_motion::seam::Shape,
        _: guac_motion::seam::Pose,
        _: Vec3,
        _: f32,
        _: &[guac_motion::seam::BodyId],
    ) -> Option<guac_motion::seam::Cast> {
        None
    }
    fn contacts(
        &self,
        _: &guac_motion::seam::Shape,
        _: guac_motion::seam::Pose,
        _: f32,
        _: &[guac_motion::seam::BodyId],
    ) -> Vec<guac_motion::seam::ContactPlane> {
        Vec::new()
    }
    fn ray(
        &self,
        _: Vec3,
        _: Vec3,
        _: f32,
        _: &[guac_motion::seam::BodyId],
    ) -> Option<guac_motion::seam::RayHit> {
        None
    }
    fn overlaps(
        &self,
        _: &guac_motion::seam::Shape,
        _: guac_motion::seam::Pose,
        _: &[guac_motion::seam::BodyId],
    ) -> Vec<guac_motion::seam::BodyId> {
        Vec::new()
    }
}

impl Engine for NoEngine {
    fn hero(&mut self, _: Handle) -> Option<&mut Hero> {
        None
    }
    fn heroes(&self) -> Vec<Handle> {
        Vec::new()
    }
    fn seam(&self) -> &dyn PhysicsSeam {
        &NoSeam
    }
    fn view_heading(&self) -> f32 {
        0.0
    }
    fn pad(&self, _: usize) -> Pad {
        Pad::default()
    }
}

#[cfg(test)]
mod tests {

    /// openspec AS.1140: a blade mark hung on a tilted stone's node, its
    /// facing alone written for its edge, lies in the stone's plane at every
    /// facing (its up the stone's up); on a level node, or with its tilt
    /// written (a crane's basket), [`Actor::held_on`] to the bit.
    #[test]
    fn a_mark_on_a_tilted_node_turns_in_its_plane() {
        let drawn = |g: Angles| guac_motion::solid::euler([g.tilt, g.facing, g.roll]);
        let stone = guac_motion::solid::euler([-30.0, 0.0, 0.0]);
        for facing in [0.0f32, 90.0, 180.0, 270.0] {
            let mut mark = Actor::blank();
            mark.angles.facing = facing;
            mark.written_facing = facing;
            mark.turned_axes = Actor::FACING;
            let q = drawn(mark.held_on_turn(stone));
            let up = q * Vec3::Y;
            assert!(up.distance(stone * Vec3::Y) < 1e-4, "{facing}: up {up}");
            // Its own forward is the stone's turned by its facing.
            let want = stone * (Quat::from_rotation_y(facing.to_radians()) * Vec3::Z);
            assert!((q * Vec3::Z).distance(want) < 1e-4, "{facing}");
        }
        let level = guac_motion::solid::euler([0.0, 40.0, 0.0]);
        let mut basket = Actor::blank();
        basket.angles.tilt = 12.0;
        basket.turned_axes = Actor::TILT;
        for node in [stone, level] {
            assert_eq!(basket.held_on_turn(node), basket.held_on(angles_of(node)));
        }
        let mut mark = Actor::blank();
        mark.angles.facing = 90.0;
        mark.written_facing = 90.0;
        mark.turned_axes = Actor::FACING;
        assert_eq!(mark.held_on_turn(level), mark.held_on(angles_of(level)));
    }

    /// openspec AS.2052 (point 22 of chotchki's 2026-12-04 playtest, capture
    /// `2026-12-05T04-17-00.811Z-pad`: the other side's picked stone, its
    /// edge marks leaning off its sides): both sides' marks on a tilted
    /// stone lie in its plane at every facing, the player's (facing alone
    /// written) and the other side's (a roll of 180 written beside it,
    /// flipped over: its up the stone's down); on a level node either is
    /// [`Actor::held_on`] to within a float's error.
    #[test]
    fn both_sides_marks_on_a_tilted_stone_lie_in_its_plane() {
        let drawn = |g: Angles| guac_motion::solid::euler([g.tilt, g.facing, g.roll]);
        // The presented stone's -20 and the raised one's -30, and a sway.
        for stone in [[-20.0f32, 0.0, 0.0], [-30.0, 0.0, 0.0], [-27.0, 0.2, 5.0]] {
            let stone = guac_motion::solid::euler(stone);
            for (roll, flip) in [(None, 1.0f32), (Some(180.0f32), -1.0), (Some(-180.0), -1.0)] {
                for facing in [0.0f32, 90.0, 180.0, 270.0] {
                    let mut mark = Actor::blank();
                    mark.angles.facing = facing;
                    mark.written_facing = facing;
                    mark.turned_axes = Actor::FACING;
                    if let Some(r) = roll {
                        mark.angles.roll = r;
                        mark.written_roll = r;
                        mark.turned_axes |= Actor::ROLL;
                    }
                    let q = drawn(mark.held_on_turn(stone));
                    let up = q * Vec3::Y;
                    assert!(
                        up.distance(stone * Vec3::Y * flip) < 1e-4,
                        "{facing} roll {roll:?}: up {up}"
                    );
                    let n = angles_of(stone);
                    let want =
                        stone * (Quat::from_rotation_y((facing - n.facing).to_radians()) * Vec3::Z);
                    assert!(
                        (q * Vec3::Z).distance(want) < 1e-4,
                        "{facing} roll {roll:?}: forward {}",
                        q * Vec3::Z
                    );
                }
            }
        }
        let level = guac_motion::solid::euler([0.0, 40.0, 0.0]);
        let mut mark = Actor::blank();
        mark.angles = Angles {
            facing: 90.0,
            tilt: 0.0,
            roll: 180.0,
        };
        mark.written_facing = 90.0;
        mark.written_roll = 180.0;
        mark.turned_axes = Actor::FACING | Actor::ROLL;
        assert_eq!(mark.held_on_turn(level), mark.held_on(angles_of(level)));
    }

    use super::*;

    #[test]
    fn a_heading_and_a_pitch_point_where_the_original_faces() {
        let d = direction(90.0, 0.0);
        assert!((d - Vec3::X).length() < 1e-6, "{d}");
        let d = direction(0.0, 0.0);
        assert!((d - Vec3::Z).length() < 1e-6, "{d}");
        let d = direction(0.0, 90.0);
        assert!((d - Vec3::Y).length() < 1e-6, "{d}");
        let v = direction(250.0, 63.6) * 58.6;
        assert!((normalized(heading_of(v)) - normalized(250.0)).abs() < 1e-3);
        assert!((pitch_of(v) - 63.6).abs() < 1e-3);
    }

    /// AG.172: (-180, 180], the original's write: straight behind either
    /// way reads +180, and a value already in range comes back to the bit
    /// (through +360 and back, AG.12's -75.00033 came back -75.000336).
    #[test]
    fn a_normalized_angle_lands_in_minus_180_to_180() {
        assert_eq!(normalized(190.0), -170.0);
        assert_eq!(normalized(-190.0), 170.0);
        assert_eq!(normalized(180.0), 180.0);
        assert_eq!(normalized(-180.0), 180.0);
        assert_eq!(normalized(540.0), 180.0);
        assert_eq!(normalized(-540.0), 180.0);
        assert_eq!(normalized(15.0), 15.0);
        assert_eq!(normalized(375.0), 15.0);
        assert_eq!(normalized(-345.0), 15.0);
        for x in [-75.00033_f32, -179.99998, 179.99998, -1e-6, 104.99966] {
            assert_eq!(normalized(x).to_bits(), x.to_bits(), "{x} unchanged");
        }
    }

    #[test]
    fn an_object_keeps_one_handle() {
        let mut o = Objects::default();
        let a = o.handle(Object::Viewport);
        let b = o.handle(Object::RayCast);
        assert_ne!(a, b);
        assert_eq!(o.handle(Object::Viewport), a);
        assert_eq!(o.get(a), Some(Object::Viewport));
        assert_eq!(o.get(7), None);
        assert!(a & OBJECT_TAG != 0);
    }

    #[test]
    fn a_sequence_plays_at_its_rate_and_ends_unless_it_loops() {
        let mut s = Sequence {
            actor: 1,
            template: Value::Null,
            length: 0.5,
            time: 0.0,
            rate: 150.0,
            looping: false,
            stopped: false,
            done: false,
            blend: 100.0,
            kind: 0,
            layered: false,
            allow_restart: false,
            ping_pong: false,
            back: false,
        };
        assert_eq!(s.percent_remaining(), 100.0);
        assert!((s.time_remaining() - 0.5 / 1.5).abs() < 1e-6);
        // Four frames at 1/60 s and 150 %: 0.1 s of a 0.5 s clip.
        for _ in 0..4 {
            s.advance(1.0 / 60.0);
        }
        assert!(
            (s.percent_remaining() - 80.0).abs() < 1e-3,
            "{}",
            s.percent_remaining()
        );
        for _ in 0..16 {
            s.advance(1.0 / 60.0);
        }
        assert!(s.done);
        assert_eq!(s.percent_remaining(), 0.0);
        let mut l = Sequence {
            looping: true,
            done: false,
            time: 0.0,
            ..s.clone()
        };
        for _ in 0..30 {
            l.advance(1.0 / 60.0);
        }
        assert!(!l.done);
        assert!(l.time < l.length);
    }

    /// openspec AU.53: a clip set to ping pong plays out to its end, back
    /// to its start and is done there, each pass read as what's left of
    /// it; looping, it goes out again; one way it ends at its end as ever.
    #[test]
    fn a_ping_pong_clip_comes_back_and_ends_at_its_start() {
        let mut s = Sequence {
            actor: 1,
            template: Value::Null,
            length: 0.5,
            time: 0.0,
            rate: 100.0,
            looping: false,
            stopped: false,
            done: false,
            blend: 100.0,
            kind: 0,
            layered: false,
            allow_restart: false,
            ping_pong: true,
            back: false,
        };
        // 0.4 s out: 0.1 s of the way out left.
        for _ in 0..24 {
            s.advance(1.0 / 60.0);
        }
        assert!(!s.back && (s.time - 0.4).abs() < 1e-4, "{}", s.time);
        assert!((s.percent_remaining() - 20.0).abs() < 1e-2);
        // 0.2 s on: past its end and 0.1 s back.
        for _ in 0..12 {
            s.advance(1.0 / 60.0);
        }
        assert!(s.back && !s.done, "on its way back");
        assert!((s.time - 0.4).abs() < 1e-4, "{}", s.time);
        assert!((s.percent_remaining() - 80.0).abs() < 1e-2);
        for _ in 0..30 {
            s.advance(1.0 / 60.0);
        }
        assert!(s.done && s.time == 0.0, "done at its start: {}", s.time);
        // Looping, it goes out again from its start.
        let mut l = Sequence {
            looping: true,
            done: false,
            back: false,
            time: 0.0,
            ..s.clone()
        };
        for _ in 0..66 {
            l.advance(1.0 / 60.0);
        }
        assert!(!l.done && !l.back, "out again");
        assert!((l.time - 0.1).abs() < 1e-3, "{}", l.time);
        // Restarted, it's on its way out.
        l.back = true;
        l.restart();
        assert!(!l.back);
    }

    /// AH.55: a script reads a sequence's time left until its last two
    /// frames, then nothing: the Chompy's windup (11 frames at 30 a second,
    /// 1/3 s) reads 0.05 s three frames from its end and nothing two from
    /// it, so a wait on it ends after 18 frames of 20, its recovery (0.567
    /// s) after 32 of 34 and its notice (0.767 s) after 45 of 46, AH.10's
    /// and AH.55's recordings' counts; at 150 % the margin is still two
    /// frames of play (Eruptor's throw, 0.5 s: 18 of 20), and mid-clip
    /// nothing changes (his 84 % at the throw's fourth frame).
    #[test]
    fn a_sequence_reads_nothing_left_in_its_last_two_frames() {
        let at = |length: f32, rate: f32| Sequence {
            actor: 1,
            template: Value::Null,
            length,
            time: 0.0,
            rate,
            looping: false,
            stopped: false,
            done: false,
            blend: 100.0,
            kind: 0,
            layered: false,
            allow_restart: false,
            ping_pong: false,
            back: false,
        };
        // The frame a wait on its end sees it over, and what each frame
        // before reads.
        let over = |mut s: Sequence| -> (u32, Vec<f32>) {
            let mut read = Vec::new();
            for k in 1..=200u32 {
                s.advance(1.0 / 60.0);
                read.push(s.time_remaining());
                if s.time_remaining() <= 0.0 {
                    assert!(!s.done, "seen over before it's done");
                    assert_eq!(s.percent_remaining(), 0.0);
                    return (k, read);
                }
            }
            panic!("never over");
        };
        let (windup, read) = over(at(1.0 / 3.0, 100.0));
        assert_eq!(windup, 18);
        assert!((read[16] - 0.05).abs() < 1e-5, "{read:?}");
        assert_eq!(over(at(0.566_666_66, 100.0)).0, 32);
        assert_eq!(over(at(0.766_666_65, 100.0)).0, 45);
        assert_eq!(over(at(0.5, 150.0)).0, 18);
        // Mid-clip, as before: 85 % then 80 % at 150 %.
        let mut throw = at(0.5, 150.0);
        let percents: Vec<f32> = (0..4)
            .map(|_| {
                throw.advance(1.0 / 60.0);
                throw.percent_remaining()
            })
            .collect();
        assert!((percents[2] - 85.0).abs() < 1e-3 && (percents[3] - 80.0).abs() < 1e-3);
        // A rate of 0 leaves it playing nothing: no time left to read.
        assert_eq!(at(1.0, 0.0).time_remaining(), 0.0);
    }
}
