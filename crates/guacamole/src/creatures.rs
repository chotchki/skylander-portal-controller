//! The first fight's creatures on the TV (openspec AH.25, design decisions
//! 1 and 6; creatures' Chapter 1's first fight): the four Chompies and
//! Norticus run from their own scripts once the dev entry lists the fight
//! ([`crate::dev_entry`]), the engine walking them ([`ScriptWorld::walk`],
//! AH.18). This is what the TV adds around them:
//!
//! - Bodies ([`place_bodies`]): each hero's solid and each awake creature's
//!   as a kinematic body in Avian's world, on its own entity (the hero's,
//!   the placement's), where the step left it, as the headless runs keep
//!   theirs in parry's world (`Bench::place_bodies`): so the hero's sweep
//!   meets a Chompy, a Chompy's lunge stops on him, a lava ball bursts on
//!   one, and the scripts' engine maps each body to its actor
//!   ([`ScriptWorld::embodied`]). A creature asleep or taken off leaves the
//!   world at the step's end, as a hero's body does with his entity. The
//!   hero's own queries pass his body ([`HeroBody::exclude`]).
//! - Drawing ([`draw_creatures`], [`pose_creatures`]): each awake
//!   creature whose script runs, and each of a hub's people whose script
//!   runs, unwalked (openspec AU.28: Flynn and Cali,
//!   [`guacamole::scripts::HUB_PEOPLE`]), on its model off the level's
//!   props part ([`guacamole::creature_models`]: the Chompies' and
//!   Norticus', Flynn's and Cali's), in the level's lights as the hero is,
//!   once every pipeline it draws with is compiled (the census's creatures
//!   table holds chapter 1's; another's keys are asked for as it's first
//!   wanted); at its actor's
//!   place, facing and scale after each step, eased between steps; posed
//!   by its idle with the clips its scripts play on it laid over, by the
//!   level's palettes part's slots (stand-in ledger: `creature-pose`);
//!   in its tint as its scripts leave it ([`tint_creatures`], AH.67's rule
//!   since AH.139: a beaten Chompy's death fades its alpha to nothing over
//!   its last steps). Taken off or asleep, it goes. The clones of the
//!   level's skinned templates (openspec AG.150, AS.63's rule,
//!   [`guacamole::props::clones_draw`]: chapter 1's push blocks' tortoises
//!   and cannon top, level 214's Chompy pods and enemy gate lock) are drawn
//!   and posed the same way while they're on, whether their script runs or
//!   not (a pod has none), turned by all three of their angles as the
//!   static clones are. So is a placement with no script of its own while
//!   something hangs on it (openspec AS.371: the chain pull's chain, a
//!   template's own actor its peg drives, the galleon on its node 0), by
//!   the clips the peg plays on it, holding the last one's end.
//! - The report (`/api/_test/tv`'s `creatures`): each creature's behaviour,
//!   health and place, what the fight woke past its own (design decision
//!   6, listed once each), what the scripts have spawned that's still on,
//!   and the experience orbs out (AH.20's control) with their worth.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use avian3d::prelude::{Collider, Position, RigidBody, Rotation};
use bevy::camera::visibility::RenderLayers;
use bevy::ecs::system::SystemParam;
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::prelude::*;
use bevy_transform_interpolation::prelude::TransformInterpolation;
use guac_ir::Model;
use guac_ir::clip::Clip;
use guac_ir::nodes::AttachNodes;
use guac_ir::palette::Palette;
use guac_motion::seam::{Body, BodyId, BodyKind, Collider as SeamCollider, Pose};
use guac_motion::solid::HavokSolid;
use guac_script::{Handle, Value};
use guacamole::character::{CharacterMaterial, reference_material, remaster, spawn_character};
use guacamole::frame::Frame;
use guacamole::level_scene::hero_scene;
use guacamole::scripts::{ScriptRuntime, ScriptWorld};
use serde::Serialize;
use tracing::warn;

use crate::hero::HeroBody;
use crate::level::{LEVEL_LAYER, Level, LevelSystems, LitAlso};
use crate::physics::{PreparedBody, SeamBody};
use crate::warm::Warm;

/// The body ids the heroes' and the creatures' solids take: this plus a
/// count, clear of the level's meshes' and the props' ids
/// ([`guacamole::props::PROP_BODIES`] up, by object index).
pub(crate) const ACTOR_BODIES: u32 = 1 << 21;

/// The bodies the TV keeps for actors: each one's id, and the solid it was
/// made with (a script changing a creature's solid makes it again).
#[derive(Resource, Debug, Default)]
pub(crate) struct Embodied {
    ids: HashMap<Handle, BodyId>,
    solids: HashMap<Handle, HavokSolid>,
}

impl Embodied {
    fn id(&mut self, h: Handle) -> BodyId {
        let next = BodyId(ACTOR_BODIES + self.ids.len() as u32);
        *self.ids.entry(h).or_insert(next)
    }

    /// The actor body `id` was made for (the watch's read, AS.756).
    pub(crate) fn whose(&self, id: BodyId) -> Option<Handle> {
        self.ids.iter().find(|(_, b)| **b == id).map(|(h, _)| *h)
    }
}

/// Each hero's and each awake creature's body where the step left it (the
/// module docs), the scripts' engine told which body is whose.
pub(crate) fn place_bodies(
    mut commands: Commands,
    world: Option<ResMut<ScriptWorld>>,
    mut heroes: Query<(Entity, &mut HeroBody)>,
    mut poses: Query<(&SeamBody, &mut Position, &mut Rotation)>,
    mut kept: ResMut<Embodied>,
    entities: Query<(), With<Transform>>,
) {
    let mut wanted: Vec<(Handle, HavokSolid, Pose)> = Vec::new();
    for (e, mut body) in &mut heroes {
        let h = e.to_bits();
        let solid = *body.hero.solid();
        let pose = solid.pose(Pose::new(body.hero.pivot, body.hero.rotation()));
        let id = kept.id(h);
        if !body.exclude.contains(&id) {
            body.exclude.push(id);
        }
        // Hung on a rig or in a turret he has no body (openspec AS.115):
        // what a turret fires starts inside him.
        if !body.hero.hung {
            wanted.push((h, solid, pose));
        }
    }
    if let Some(world) = world.as_deref() {
        wanted.extend(world.creature_bodies());
    }
    let mut placed: Vec<(Handle, BodyId)> = Vec::new();
    for (h, solid, pose) in wanted {
        let Some(e) = Entity::try_from_bits(h) else {
            continue;
        };
        let id = kept.id(h);
        let moved = kept.solids.get(&h) == Some(&solid)
            && poses.get_mut(e).is_ok_and(|(b, mut p, mut r)| {
                if b.id != id {
                    return false;
                }
                if p.0 != pose.position {
                    p.0 = pose.position;
                }
                if r.0 != pose.rotation {
                    r.0 = pose.rotation;
                }
                true
            });
        if !moved {
            let body = Body {
                id,
                kind: BodyKind::Kinematic,
                pose,
                collider: SeamCollider::Convex(solid.in_world()),
            };
            match PreparedBody::new(&body) {
                Ok(prepared) => {
                    let Ok(mut entity) = commands.get_entity(e) else {
                        continue;
                    };
                    // Avian reads a collider's scale off its entity's
                    // transform: a placement's has none, so an unscaled one.
                    if entities.get(e).is_err() {
                        entity.insert(Transform::default());
                    }
                    prepared.insert_on(&mut entity);
                    kept.solids.insert(h, solid);
                }
                Err(why) => {
                    warn!(%why, "an actor's solid can't be a body: it stays out of the world");
                    continue;
                }
            }
        }
        placed.push((h, id));
    }
    // What has no body now (asleep, taken off, gone) leaves the world.
    let gone: Vec<Handle> = kept
        .solids
        .keys()
        .filter(|h| !placed.iter().any(|(p, _)| p == *h))
        .copied()
        .collect();
    for h in gone {
        kept.solids.remove(&h);
        if let Some(e) = Entity::try_from_bits(h)
            && let Ok(mut entity) = commands.get_entity(e)
        {
            entity.try_remove::<(SeamBody, RigidBody, Collider, Position, Rotation)>();
        }
    }
    placed.sort_unstable();
    if let Some(mut world) = world
        && world.embodied != placed
    {
        world.embodied = placed;
    }
}

/// The creatures' plugin: [`place_bodies`] at the step's end, after the
/// hands are posed, as the headless runs place theirs, and each drawn
/// creature placed there too; drawing and posing them once the frame's
/// steps have run.
pub(crate) struct CreaturesPlugin;

impl Plugin for CreaturesPlugin {
    fn build(&self, app: &mut App) {
        guacamole::frame::ensure(app);
        app.init_resource::<Embodied>()
            .init_resource::<DrawnCreatures>()
            .add_systems(
                FixedUpdate,
                (
                    pose_creature_nodes,
                    place_bodies,
                    place_creatures,
                    crate::hero_scripts::place_hung_clones,
                )
                    .chain()
                    .in_set(Frame::Hands)
                    .after(crate::hero_scripts::pose_hands),
            )
            .add_systems(
                Update,
                (give_rest_nodes, draw_creatures, pose_creatures)
                    .chain()
                    .after(LevelSystems)
                    .run_if(resource_exists::<ScriptWorld>),
            )
            .add_systems(
                PostUpdate,
                tint_creatures
                    .run_if(resource_exists::<ScriptWorld>)
                    .in_set(crate::tints::TintSystems),
            );
    }
}

/// A creature drawn: its actor, its model, palette and attach list, its
/// joints and the materials the level lights for it.
#[derive(Component, Debug)]
pub(crate) struct DrawnCreature {
    pub(crate) actor: Handle,
    /// Its model's path, as placements name it: its face's key (openspec
    /// AS.820, [`guacamole::mouths::Mouths::face`]).
    path: String,
    model: Arc<Model>,
    palette: Option<Arc<Palette>>,
    nodes: Option<Arc<AttachNodes>>,
    joints: Vec<Entity>,
    /// Its drawn parts, each on one of `lit` or a tinted copy of it.
    segments: Vec<Entity>,
    lit: Vec<bevy::asset::Handle<CharacterMaterial>>,
    /// The TV's clock when it was drawn, for its idle.
    since: Duration,
}

impl DrawnCreature {
    /// Its skeleton's joints, by entity (openspec AS.680: the stage frames
    /// it by where they're posed).
    #[cfg(feature = "test-hooks")]
    pub(crate) fn joints(&self) -> &[Entity] {
        &self.joints
    }
}

/// Each drawn creature's root, by its actor.
#[derive(Resource, Debug, Default)]
pub(crate) struct DrawnCreatures(pub(crate) HashMap<Handle, Entity>);

/// Where a creature's actor stands, as its drawn root takes it: its pivot,
/// its facing turned about the vertical, its scale. A clone (AG.150) turns
/// by all three of its angles, as the static clones do.
fn placed(a: &guacamole::script_engine::Actor) -> Transform {
    if a.obj.is_none() {
        return crate::hero_scripts::clone_transform(a);
    }
    Transform {
        translation: a.position,
        rotation: a.carried.unwrap_or(Quat::IDENTITY)
            * Quat::from_rotation_y(a.angles.facing.to_radians()),
        scale: Vec3::from_array(a.scale) / 100.0,
    }
}

/// The clips `c`'s scripts play on it out of its palette, each with the time
/// it poses at, oldest first: a clip past one Havok block the block playing
/// and the time within it (openspec AS.78: an animator camera's rig, whose
/// node the shot's view hangs on, rides its clip to its end), which with no
/// clip on it holds the last one's pose (AS.141, [`guacamole::hands::held`]).
fn playing_clips<'c>(
    c: &'c DrawnCreature,
    world: &ScriptWorld,
) -> Vec<(&'c guac_ir::clip::Clip, f64)> {
    match &c.palette {
        Some(p) => guacamole::hands::posing(world, c.actor, p),
        None => Vec::new(),
    }
}

/// What a drawn creature's or skinned clone's other clips are laid over
/// ([`guacamole::picks::under_clips`]): what its locomotion on the VM weights
/// on it, else its idle at `seconds`.
fn base_clips<'c>(
    c: &'c DrawnCreature,
    world: &ScriptWorld,
    seconds: f64,
) -> Vec<(&'c guac_ir::clip::Clip, f64, f64)> {
    guacamole::picks::under_clips(world, c.actor, c.palette.as_deref(), &c.model.idle, seconds)
}

/// A drawn creature's or skinned clone's attach nodes as [`pose_creatures`]
/// poses its model (openspec AH.138): [`base_clips`] at `seconds` with the
/// clips its scripts play laid over it, each node on its joint, in the frame
/// [`ScriptWorld::set_nodes`] takes (its own, +Z its facing) at its scale,
/// its tilt and roll taken (a clone turns by all three, AG.150). None
/// without an attach list.
pub(crate) fn creature_nodes(
    c: &DrawnCreature,
    actor: &guacamole::script_engine::Actor,
    world: &ScriptWorld,
    seconds: f64,
) -> Option<Vec<guacamole::script_engine::NodePose>> {
    let nodes = c.nodes.as_deref()?;
    let over = playing_clips(c, world);
    let base = base_clips(c, world, seconds);
    let posed = guacamole::hands::posed(&c.model.skeleton, nodes, &base, &over, 1.0);
    let own = node_frame(actor);
    let scale = Vec3::from_array(actor.scale) / 100.0;
    Some(
        posed
            .into_iter()
            .map(|n| guacamole::script_engine::NodePose {
                at: own * (n.at * scale),
                turn: own * n.turn,
            })
            .collect(),
    )
}

/// The turn [`creature_nodes`] lays a model's posed nodes in: what's drawn
/// ([`placed`]'s rotation) past the facing the scripts read its nodes by,
/// which for one hung on an actor itself is that actor's facing and its own
/// (openspec AS.76, AS.443: the ship's engine, whose oars ride its nodes).
fn node_frame(actor: &guacamole::script_engine::Actor) -> Quat {
    Quat::from_rotation_y(read_facing(actor).to_radians()).inverse() * placed(actor).rotation
}

/// The facing the scripts read `actor`'s nodes by, degrees
/// ([`ScriptWorld`]'s, AS.76): its own, on top of the facing of the actor
/// it hangs on itself.
fn read_facing(actor: &guacamole::script_engine::Actor) -> f32 {
    let carried = actor
        .carried
        .map_or(0.0, |q| guacamole::script_engine::angles_of(q).facing);
    carried + actor.angles.facing
}

/// What hangs on a drawn creature's or skinned clone's node rides it
/// (openspec AH.138: Norticus' turban on his node 2): each one something
/// hangs on posed by [`creature_nodes`], its idle on the TV's clock since it
/// was drawn, then what hangs from them set there. Only those something
/// hangs on are posed, so the rest cost nothing.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pose_creature_nodes(
    world: Option<ResMut<ScriptWorld>>,
    time: Res<Time>,
    drawn: Res<DrawnCreatures>,
    creatures: Query<&DrawnCreature>,
    seam: crate::physics::AvianSeam,
    cameras: Query<&crate::hero::FollowCamera>,
    mut heroes: Query<(Entity, &'static mut HeroBody)>,
    (level, source): (Res<Level>, Option<Res<crate::hero_scripts::ScriptSource>>),
) {
    let Some(mut world) = world else {
        return;
    };
    let mut posed = false;
    for h in world.hung_on() {
        let Some(c) = drawn.0.get(&h).and_then(|&e| creatures.get(e).ok()) else {
            continue;
        };
        let Some(actor) = world.actor(h) else {
            continue;
        };
        let seconds = time.elapsed().saturating_sub(c.since).as_secs_f64();
        if let Some(nodes) = creature_nodes(c, actor, &world, seconds) {
            world.set_nodes(h, nodes);
            posed = true;
        }
    }
    if !posed {
        return;
    }
    let view = crate::hero_scripts::view_heading(&cameras);
    let props = crate::hero_scripts::standing_props(&level, &world, source.as_deref());
    let mut engine = crate::hero_scripts::TvEngine::new(&mut heroes, &seam, view, &props);
    world.place_hung(&mut engine);
}

/// The level's skinned models' attach nodes at their idles' first poses,
/// given to the scripts once the level's loaded (openspec AS.1150,
/// [`ScriptWorld::set_rest_nodes`]): where a clone of one stands its nodes
/// in the step it's spawned, before [`pose_creature_nodes`] poses it.
fn give_rest_nodes(mut world: ResMut<ScriptWorld>, level: Res<Level>) {
    if world.has_rest_nodes() {
        return;
    }
    let rest: HashMap<String, Vec<guacamole::script_engine::NodePose>> = level
        .creature_models()
        .iter()
        .filter_map(|c| {
            let nodes = c.nodes.as_deref()?;
            Some((
                c.path.clone(),
                guacamole::hands::rest(&c.model.skeleton, nodes, &c.model.idle),
            ))
        })
        .collect();
    if !rest.is_empty() {
        world.set_rest_nodes(rest);
    }
}

/// Each drawn creature at its actor's place as the step left it, eased
/// between steps.
pub(crate) fn place_creatures(
    world: Option<Res<ScriptWorld>>,
    mut drawn: Query<(&DrawnCreature, &mut Transform)>,
) {
    let Some(world) = world else {
        return;
    };
    for (c, mut t) in &mut drawn {
        if let Some(a) = world.actor(c.actor) {
            let want = placed(a);
            if *t != want {
                *t = want;
            }
        }
    }
}

/// What [`draw_creatures`] spawns with.
#[derive(SystemParam)]
pub(crate) struct CreatureSpawner<'w, 's> {
    commands: Commands<'w, 's>,
    meshes: ResMut<'w, Assets<Mesh>>,
    bindposes: ResMut<'w, Assets<SkinnedMeshInverseBindposes>>,
    materials: ResMut<'w, Assets<CharacterMaterial>>,
    time: Res<'w, Time>,
}

/// The clones whose template's model the level draws skinned (openspec
/// AG.150, AS.63: `holds` says whether the level holds a creature model at
/// a path), but a template `props::UNDRAWN_SPAWNS` names, a hero's own
/// (the clone a join makes of his placement is him, drawn as him: openspec
/// AS.710, [`ScriptWorld::unwalked_clones`]), the creatures the
/// engine walks left to [`ScriptWorld::creatures`], and one hanging on an
/// actor taken off (AS.186, [`ScriptWorld::hangs_on_nothing`]): drawn as a
/// creature is.
pub(crate) fn skinned_clones(world: &ScriptWorld, holds: impl Fn(&str) -> bool) -> Vec<Handle> {
    world
        .unwalked_clones()
        .into_iter()
        .filter(|&h| !world.hangs_on_nothing(h))
        .filter(|&h| {
            world.actor(h).is_some_and(|a| {
                a.template.and_then(|t| world.template(t)).is_some_and(|p| {
                    !guacamole::props::UNDRAWN_SPAWNS.contains(&p.name.as_str())
                        && p.model.as_deref().is_some_and(&holds)
                })
            })
        })
        .collect()
}

/// What [`draw_creatures`] draws, each with its model's path: the walked
/// creatures, the people and the other placements of a skinned model the
/// level `holds` whose script `runs` (AS.512), the skinned clones the
/// level `holds` models for, and a scriptless placement something hangs on
/// (openspec AS.371: the chain pull's chain, so its clips pose the node the
/// galleon rides), each while it's on.
pub(crate) fn wanted(
    world: &ScriptWorld,
    runs: impl Fn(Handle) -> bool,
    holds: impl Fn(&str) -> bool,
) -> Vec<(Handle, String)> {
    let clones = skinned_clones(world, &holds);
    // A placement of a skinned model whose script runs, neither walked nor
    // one of the people (openspec AS.512: a hub stage's docked
    // `LandingPod`, the base its script builds onto it drawn with it).
    let placed = world.scripted_placements().into_iter().filter(|h| {
        world
            .actor(*h)
            .and_then(|a| a.obj)
            .and_then(|o| world.template(o))
            .and_then(|p| p.model.as_deref())
            .is_some_and(&holds)
    });
    // A person with no script draws without one running (openspec AS.1211:
    // level 208's closing robot stands in its first shots before anything
    // hangs it on the war suit).
    let people = world.people();
    let scriptless_people: Vec<Handle> = people
        .iter()
        .copied()
        .filter(|h| world.scriptless(*h))
        .collect();
    let mut seen = std::collections::HashSet::new();
    world
        .walked_creatures()
        .into_iter()
        .chain(people)
        .chain(placed)
        .filter(|h| runs(*h))
        .chain(scriptless_people)
        .chain(clones)
        .chain(world.scriptless_hung_on())
        .filter(|h| seen.insert(*h))
        .filter_map(|h| {
            let a = world.actor(h)?;
            if a.removed || !a.active {
                return None;
            }
            let path = a
                .obj
                .or(a.template)
                .and_then(|o| world.template(o))?
                .model
                .clone()?;
            Some((h, path))
        })
        .collect()
}

/// Each awake creature whose script runs and each skinned clone that's on
/// drawn on its model, once its keys are compiled (asked for if they
/// aren't); each taken off, asleep or gone from the run let go (the module
/// docs).
fn draw_creatures(
    world: Res<ScriptWorld>,
    runtime: Option<Res<ScriptRuntime>>,
    mut level: ResMut<Level>,
    mut warm: ResMut<Warm>,
    mut drawn: ResMut<DrawnCreatures>,
    roots: Query<&DrawnCreature>,
    mut s: CreatureSpawner,
) {
    let Some(runtime) = runtime else {
        return;
    };
    let vm = &runtime.vm;
    let inert = vm.inert();
    let wanted = wanted(
        &world,
        |h| vm.placement_of(h).is_some() && !inert.contains(&h),
        |path| level.creature(path).is_some(),
    );
    // Let go of what's no longer wanted.
    let gone: Vec<Handle> = drawn
        .0
        .keys()
        .filter(|h| !wanted.iter().any(|(w, _)| w == *h))
        .copied()
        .collect();
    for h in gone {
        if let Some(root) = drawn.0.remove(&h) {
            if let Ok(c) = roots.get(root) {
                level.forget(&c.lit);
            }
            s.commands.entity(root).despawn();
        }
    }
    let Some((lights, fog)) = level.lighting().map(|(l, f)| (l.clone(), f)) else {
        return;
    };
    let scene = hero_scene(&lights, &fog, Mat4::IDENTITY);
    for (h, path) in wanted {
        if drawn.0.contains_key(&h) {
            continue;
        }
        let Some((creature, images)) = level.creature(&path) else {
            continue;
        };
        let (model, palette, nodes) = (
            creature.model.clone(),
            creature.palette.clone(),
            creature.nodes.clone(),
        );
        let keys = match guacamole::character::warm::level_keys(&model, &crate::play::key_scene()) {
            Ok(k) => k,
            Err(why) => {
                warn!(%path, %why, "a creature's model has no keys: it isn't drawn");
                continue;
            }
        };
        if !warm.covers(keys.iter().map(|(k, _)| k)) {
            warm.ask_hero(&model, &keys, Arc::new(crate::play::key_scene()));
            continue;
        }
        let texture = |t: &guac_ir::model::TextureSlot, m: &guac_ir::model::Material| {
            let key = (
                t.texture.clone(),
                remaster::samples_srgb(m, t.role),
                t.sampler,
            );
            images
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, h)| h.clone())
                .unwrap_or_default()
        };
        let mut colour = Vec::with_capacity(model.materials.len());
        let mut lit = Vec::with_capacity(model.materials.len());
        let mut failed = None;
        let order = guacamole::character::part_order(&model);
        for (k, m) in model.materials.iter().enumerate() {
            let made = CharacterMaterial::from_ir(m, &scene, |t| texture(t, m))
                .map(|mut c| {
                    c.depth_bias = order[k];
                    c
                })
                .map_err(|e| e.to_string())
                .and_then(|c| {
                    reference_material(m)
                        .map(|r| (c, r))
                        .map_err(|e| e.to_string())
                });
            match made {
                Ok((material, reference)) => {
                    let handle = s.materials.add(material);
                    lit.push(LitAlso {
                        material: handle.clone(),
                        reference,
                        alpha: m.states.alpha_test.unwrap_or(0.0),
                    });
                    colour.push(handle);
                }
                Err(why) => {
                    failed = Some(format!("material {}: {why}", m.name));
                    break;
                }
            }
        }
        if let Some(why) = failed {
            warn!(%path, %why, "a creature's material didn't build: it isn't drawn");
            continue;
        }
        let at = world.actor(h).map(placed).unwrap_or_default();
        let body = match spawn_character(
            &mut s.commands,
            &model,
            Transform::IDENTITY,
            0.0,
            &mut s.meshes,
            &mut s.bindposes,
            &colour,
        ) {
            Ok(b) => b,
            Err(why) => {
                warn!(%path, %why, "a creature's model didn't spawn: it isn't drawn");
                continue;
            }
        };
        let layer = RenderLayers::layer(LEVEL_LAYER);
        for e in &body.segments {
            s.commands.entity(*e).insert(layer.clone());
        }
        let handles: Vec<_> = lit.iter().map(|l| l.material.clone()).collect();
        level.light_also(lit, &mut s.materials);
        let root = s
            .commands
            .spawn((
                Name::new(format!("creature {}", world.name(h))),
                at,
                TransformInterpolation,
                Visibility::default(),
                DrawnCreature {
                    actor: h,
                    path: path.clone(),
                    model,
                    palette,
                    nodes,
                    joints: body.joints,
                    segments: body.segments.clone(),
                    lit: handles,
                    since: s.time.elapsed(),
                },
            ))
            .id();
        s.commands.entity(body.root).insert(ChildOf(root));
        drawn.0.insert(h, root);
    }
}

/// Each drawn creature's tint onto its parts as the scripts' world holds it
/// (openspec AH.139, AH.67's rule, `crate::tints`): a beaten Chompy's death
/// takes its alpha from 255 to 0 over the last steps before its going, so it
/// fades out, blending while under full.
fn tint_creatures(
    mut commands: Commands,
    world: Res<ScriptWorld>,
    runtime: Option<Res<guacamole::scripts::ScriptRuntime>>,
    creatures: Query<(Entity, &DrawnCreature, Option<&CreatureWash>)>,
    mut parts: Query<(
        &mut MeshMaterial3d<CharacterMaterial>,
        Option<&crate::tints::TintedPart>,
    )>,
    mut materials: ResMut<Assets<CharacterMaterial>>,
) {
    for (root, c, was) in &creatures {
        let Some(tint) = world.actor(c.actor).map(|a| a.tint) else {
            continue;
        };
        // Its replace colour as its scripts write it (openspec AS.611: a
        // bitten Chompy's or elf's red hit flash, a kill's white).
        let wash = runtime
            .as_deref()
            .and_then(|r| guacamole::props::actor_wash(&r.vm, c.actor));
        for &part in &c.segments {
            crate::tints::wash_part(part, tint, wash, &mut commands, &mut parts, &mut materials);
        }
        let laid = CreatureWash {
            percent: wash.map_or(0, |w| (w[3] * 100.0).round() as u8),
            step: runtime.as_deref().map_or(0, |r| r.steps),
        };
        if was != Some(&laid) {
            commands.entity(root).insert(laid);
        }
    }
}

/// The wash [`tint_creatures`] last laid on a drawn creature's parts, in
/// whole percent (0 for none), and the scripts' step it was read at:
/// `/api/_test/tv`'s creature `drawn_wash` and `drawn_step` (openspec
/// AS.634: a hit flash timed off what was drawn, as the hero's
/// `play::HeroWash`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CreatureWash {
    pub(crate) percent: u8,
    pub(crate) step: u64,
}

/// Each drawn creature posed: [`base_clips`] on the TV's clock since it was
/// drawn, with the clips its scripts play on it laid over, oldest first,
/// each at its time out of its palette.
fn pose_creatures(
    world: Res<ScriptWorld>,
    time: Res<Time>,
    level: Res<Level>,
    creatures: Query<&DrawnCreature>,
    mut transforms: Query<&mut Transform, Without<DrawnCreature>>,
) {
    let mouths = level.mouths();
    for c in &creatures {
        let seconds = time.elapsed().saturating_sub(c.since).as_secs_f64();
        let over = playing_clips(c, &world);
        let base = base_clips(c, &world, seconds);
        let mouth = mouths.map(|m| mouth_of(m, &world, c)).unwrap_or_default();
        let pose = guacamole::character::mesh::blended_over_mouth(&c.model, &base, &over, &mouth);
        for (joint, p) in c.joints.iter().zip(pose) {
            if let Ok(mut t) = transforms.get_mut(*joint)
                && *t != p
            {
                *t = p;
            }
        }
    }
}

/// The mouth shapes `c` says its line with now (openspec AS.820), each by
/// its weight: none when its model has no face or no line with a stream
/// plays on it.
fn mouth_of<'m>(
    mouths: &'m guacamole::mouths::Mouths,
    world: &ScriptWorld,
    c: &DrawnCreature,
) -> Vec<(&'m guac_ir::clip::Clip, f32)> {
    let Some(face) = mouths.face(&c.path) else {
        return Vec::new();
    };
    match mouths.speaking(world, c.actor) {
        Some(s) => face.iter().zip(s.weights).collect(),
        None => Vec::new(),
    }
}

/// A creature as `/api/_test/tv` reports it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct CreatureShot {
    pub name: String,
    /// The behaviour its script is in; none before it starts.
    pub behaviour: Option<String>,
    /// `description.creature info.hp` as its scripts hold it (a synthetic
    /// creature's own `health` where it has no description).
    pub health: Option<f32>,
    /// Its pivot, metres, and its facing, degrees.
    pub position: [f32; 3],
    pub facing: f32,
    /// Awake by the activity rule, and taken off.
    pub awake: bool,
    pub gone: bool,
    /// Its body in Avian's world, while it has one.
    pub body: bool,
    /// The wash the TV last laid on its drawn parts and the step it was
    /// read at ([`CreatureWash`]); none while it isn't drawn.
    pub drawn_wash: Option<u8>,
    pub drawn_step: Option<u64>,
    #[serde(skip)]
    pub handle: Handle,
}

/// What the scripts spawned that's still on: its template's name, where,
/// and whether the TV draws it now (openspec AS.63: a static clone's parts,
/// or a skinned one as a creature is).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct SpawnShot {
    pub name: String,
    pub at: [f32; 3],
    /// Its facing, degrees (openspec AU.37: what hangs on a hero turns with
    /// him).
    pub facing: f32,
    /// How it's drawn turned, `[tilt, facing, roll]` degrees: its own turn
    /// under that of the actor it hangs on itself (openspec AS.443).
    pub turn: [f32; 3],
    /// What it hangs on (the actor, or the actor whose node), by name, and
    /// whether that or what it hangs on was taken off (openspec AS.443,
    /// AS.186's [`ScriptWorld::hangs_on_nothing`]).
    pub hung_on: Option<String>,
    pub on_nothing: bool,
    /// Whether the TV draws anything of it now (openspec AS.716): it holds
    /// parts for it ([`Self::parts`]), its actor's tint alpha is over 0 and
    /// no axis of its own scale is 0 ([`shows`]). Not whether the camera
    /// sees it, nor a fade its model's own tracks make; a clone hung on a
    /// parent at scale 0 still draws at its own scale, so reads drawn.
    pub drawn: bool,
    /// Whether the TV has parts up for it: a static clone's model's parts,
    /// or a skinned one drawn as a creature is (what `drawn` read before
    /// AS.716, alpha 0 and scale 0 included).
    pub parts: bool,
    /// Its tint's alpha as the scripts leave it, 0 to 255.
    pub alpha: u8,
    /// Its scale, percent per axis.
    pub scale: [f32; 3],
    /// Its template's model, by path, if it names one (openspec AS.531:
    /// what a card game's clones draw with, read off the art part).
    pub model: Option<String>,
    /// The behaviour its script runs, if it runs one (the card game's
    /// manager is a clone: openspec AS.367).
    pub behaviour: Option<String>,
    /// The clips its scripts play on it, by name (openspec AS.461: a
    /// scene's Flynn and Cali are clones).
    pub clips: Vec<guacamole::scripts::ClipPlay>,
    #[serde(skip)]
    pub handle: Handle,
}

/// A placement off the whitelist a whitelisted script woke (design
/// decision 6): it stays inert.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct WokenShot {
    pub name: String,
    pub by: String,
}

/// An experience orb out in the level: where, its worth, and whether it's
/// still coming down, down or flying in to whoever took it (AH.281).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct OrbShot {
    pub at: [f32; 3],
    pub worth: i32,
    pub state: guacamole::scripts::OrbState,
}

/// The creatures' part of `/api/_test/tv`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub(crate) struct CreaturesReport {
    pub creatures: Vec<CreatureShot>,
    pub woken: Vec<WokenShot>,
    /// What the run's listed scripts reached off the list, a line a pair,
    /// each excused by its level's box or not (openspec AV.1,
    /// [`guacamole::off_list::lines`]): a capture's note of what was inert
    /// around it.
    pub off_list: Vec<String>,
    pub spawned: Vec<SpawnShot>,
    /// The orbs out (openspec AH.20's control), for a driver to walk to.
    pub orbs: Vec<OrbShot>,
    /// How many of them the TV keeps (openspec AH.61, `crate::orbs`), each
    /// drawn by its own emitter's glow since AH.350 took AH.61's star off.
    pub orbs_drawn: usize,
    /// How many creatures and skinned clones the TV draws now (openspec
    /// AS.54: a level's encounter drawn as chapter 1's fight is).
    pub drawn: usize,
    /// The people ([`ScriptWorld::people`]) whose script runs, each as a
    /// creature's reported, with whether it draws now (openspec AU.34).
    pub people: Vec<PersonShot>,
    /// The other placements of a model and a script of their own that
    /// runs, neither walked nor one of the people
    /// ([`ScriptWorld::scripted_placements`], openspec AS.512), each with
    /// whether it draws now: what a driver aims a pinned camera at.
    pub placed: Vec<PersonShot>,
    /// Each drawn creature a line with a stream plays on now (openspec
    /// AS.820): the line, how far into it, its shapes' weights, the shape
    /// weighed most and whether its model has a face to move.
    pub mouths: Vec<MouthShot>,
    /// The cutscene up and its scene, by name (openspec AS.461).
    pub scene: Option<guacamole::level_end::SceneUp>,
    /// Every body in Avian's world within [`BODIES_NEAR`] of a hero but
    /// the level's own (openspec AS.901), nearest first: what a driver
    /// reads when something unseen holds him off.
    pub bodies: Vec<BodyShot>,
}

/// How far from a hero [`CreaturesReport::bodies`] reaches, metres, from
/// his pivot to the nearest point of a body's box.
const BODIES_NEAR: f32 = 8.0;

/// A body in Avian's world as `/api/_test/tv` reports it (openspec
/// AS.901): its seam id and kind, the actor it rides on by name (none for a
/// prop's own entity), the box Avian's queries see it in (centre and full
/// size, metres) and its entity's scale.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct BodyShot {
    pub id: u32,
    pub kind: String,
    pub actor: Option<String>,
    pub centre: [f32; 3],
    pub size: [f32; 3],
    pub scale: Option<[f32; 3]>,
}

/// One body as [`bodies_near`] reads it: its entity, seam body, the box
/// Avian holds it in and its entity's scale.
type BodyRead<'a> = (
    Entity,
    &'a SeamBody,
    &'a avian3d::prelude::ColliderAabb,
    Option<Vec3>,
);

/// [`CreaturesReport::bodies`] off `bodies`: each not static within
/// [`BODIES_NEAR`] of one of `heroes`, nearest first.
fn bodies_near<'a>(
    heroes: &[Vec3],
    bodies: impl Iterator<Item = BodyRead<'a>>,
    world: &ScriptWorld,
) -> Vec<BodyShot> {
    let mut out: Vec<(f32, BodyShot)> = bodies
        .filter(|(_, b, ..)| b.kind != BodyKind::Static)
        .filter_map(|(e, b, aabb, scale)| {
            let near = heroes
                .iter()
                .map(|h| h.clamp(aabb.min, aabb.max).distance(*h))
                .fold(f32::INFINITY, f32::min);
            let h = e.to_bits();
            (near <= BODIES_NEAR).then(|| {
                (
                    near,
                    BodyShot {
                        id: b.id.0,
                        kind: format!("{:?}", b.kind),
                        actor: world.actor(h).map(|_| world.name(h)),
                        centre: aabb.center().to_array(),
                        size: aabb.size().to_array(),
                        scale: scale.map(|s| s.to_array()),
                    },
                )
            })
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, s)| s).collect()
}

/// A speaker as `/api/_test/tv` reports him (openspec AS.820).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct MouthShot {
    pub name: String,
    pub line: Option<String>,
    pub seconds: f32,
    pub weights: Vec<f32>,
    /// The shape weighed most, by its place in the set (`_A`, `_E`, `_FV`,
    /// `_L`, `_MBP`, `_O`, `_S`, `_TH`, `_UWQ`); none for a closed mouth.
    pub shape: Option<usize>,
    pub face: bool,
    /// Where the first joint his face's shapes move stands (the jaw on the
    /// disc's sets), metres: what a driver aims a pinned camera at.
    pub jaw: Option<[f32; 3]>,
    /// How far that joint is drawn turned off the pose his clips give him
    /// with no line, degrees: the mouth on the TV's drawn model.
    pub jaw_turn: Option<f32>,
}

/// One of the people as `/api/_test/tv` reports it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct PersonShot {
    #[serde(flatten)]
    pub at: CreatureShot,
    pub drawn: bool,
    /// The clips the TV poses it by now, what they're laid over first, by
    /// name: none for its reference pose (openspec AS.180: a model with no
    /// idle of its own stood so, arms out, until it rested on its slot 0).
    pub posed: Vec<String>,
    /// The clips its scripts play on it, by name (openspec AS.461).
    pub clips: Vec<guacamole::scripts::ClipPlay>,
    #[serde(skip)]
    pub handle: Handle,
}

/// The clips a drawn creature is posed by, by name, what they're laid over
/// first ([`base_clips`], then [`playing_clips`]): none where it stands in
/// its reference pose, its idle holding no track and nothing over it.
fn posed_names(base: &[(&Clip, f64, f64)], over: &[(&Clip, f64)]) -> Vec<String> {
    base.iter()
        .map(|c| c.0)
        .chain(over.iter().map(|c| c.0))
        .filter(|c| !c.tracks.is_empty())
        .map(|c| c.name.clone())
        .collect()
}

/// The creatures' part of `/api/_test/tv` (openspec AQ.8).
#[derive(SystemParam)]
pub(crate) struct CreatureShots<'w, 's> {
    runtime: Option<Res<'w, ScriptRuntime>>,
    world: Option<Res<'w, ScriptWorld>>,
    orbs: Option<Res<'w, crate::orbs::DrawnOrbs>>,
    drawn: Option<Res<'w, DrawnCreatures>>,
    clones: Query<'w, 's, (Entity, &'static crate::hero_scripts::CloneDrawn)>,
    creatures: Query<'w, 's, &'static DrawnCreature>,
    washes: Query<'w, 's, &'static CreatureWash>,
    time: Res<'w, Time>,
    level: Option<Res<'w, Level>>,
    globals: Query<'w, 's, &'static GlobalTransform>,
    locals: Query<'w, 's, &'static Transform>,
    heroes: Query<'w, 's, &'static HeroBody>,
    bodies: Query<
        'w,
        's,
        (
            Entity,
            &'static SeamBody,
            &'static avian3d::prelude::ColliderAabb,
        ),
    >,
}

impl CreatureShots<'_, '_> {
    /// None until the run is made.
    pub(crate) fn shot(&self) -> Option<CreaturesReport> {
        let (rt, world) = (self.runtime.as_deref()?, self.world.as_deref()?);
        let mut out = CreaturesReport {
            orbs_drawn: self.orbs.as_ref().map_or(0, |d| d.0.len()),
            drawn: self.drawn.as_ref().map_or(0, |d| d.0.len()),
            ..report(&rt.vm, world)
        };
        if let Some(level) = self.level.as_deref().and_then(Level::name) {
            out.off_list = guacamole::off_list::lines(&rt.vm, level);
        }
        let heroes: Vec<Vec3> = self.heroes.iter().map(|h| h.hero.pivot).collect();
        out.bodies = bodies_near(
            &heroes,
            self.bodies
                .iter()
                .map(|(e, b, aabb)| (e, b, aabb, self.locals.get(e).ok().map(|t| t.scale))),
            world,
        );
        for c in &mut out.creatures {
            let laid = self
                .drawn
                .as_ref()
                .and_then(|d| d.0.get(&c.handle))
                .and_then(|&e| self.washes.get(e).ok());
            c.drawn_wash = laid.map(|w| w.percent);
            c.drawn_step = laid.map(|w| w.step);
        }
        for s in &mut out.spawned {
            s.parts = self
                .drawn
                .as_ref()
                .is_some_and(|d| d.0.contains_key(&s.handle))
                || Entity::try_from_bits(s.handle)
                    .and_then(|e| self.clones.get(e).ok())
                    .is_some_and(|(_, c)| c.draws);
            s.drawn = shows(s.parts, s.alpha, s.scale);
        }
        if let Some(m) = self.level.as_deref().and_then(Level::mouths) {
            for c in &self.creatures {
                if let Some(sp) = m.speaking(world, c.actor) {
                    let face = m.face(&c.path);
                    let joint = face
                        .and_then(|f| f.first())
                        .and_then(|shape| shape.tracks.first())
                        .map(|t| usize::from(t.joint));
                    let jaw = joint
                        .and_then(|j| c.joints.get(j))
                        .and_then(|&e| self.globals.get(e).ok())
                        .map(|g| g.translation().to_array());
                    let jaw_turn = joint.and_then(|j| {
                        let drawn = self.locals.get(*c.joints.get(j)?).ok()?;
                        let seconds = self.time.elapsed().saturating_sub(c.since).as_secs_f64();
                        let base = base_clips(c, world, seconds);
                        let over = playing_clips(c, world);
                        let still =
                            guacamole::character::mesh::blended_over(&c.model, &base, &over);
                        Some(
                            drawn
                                .rotation
                                .angle_between(still.get(j)?.rotation)
                                .to_degrees(),
                        )
                    });
                    out.mouths.push(MouthShot {
                        name: world.name(c.actor),
                        line: sp.line.clone(),
                        seconds: sp.seconds,
                        shape: sp.shape(),
                        weights: sp.weights,
                        face: face.is_some(),
                        jaw,
                        jaw_turn,
                    });
                }
            }
            out.mouths.sort_by(|a, b| a.name.cmp(&b.name));
        }
        for p in out.people.iter_mut().chain(out.placed.iter_mut()) {
            let drawn = self
                .drawn
                .as_ref()
                .and_then(|d| d.0.get(&p.handle))
                .and_then(|&e| self.creatures.get(e).ok());
            p.drawn = drawn.is_some();
            if let Some(c) = drawn {
                let seconds = self.time.elapsed().saturating_sub(c.since).as_secs_f64();
                let base = base_clips(c, world, seconds);
                let over = playing_clips(c, world);
                p.posed = posed_names(&base, &over);
            }
        }
        Some(out)
    }
}

/// Whether a clone the TV has `parts` up for puts anything on the screen
/// (openspec AS.716): its parts draw at its tint's `alpha`
/// ([`crate::tints`], blended under 255) and its `scale` (percent per axis,
/// [`guacamole::props::actor_transform`]), so at alpha 0 or flat on an axis
/// they draw nothing.
pub(crate) fn shows(parts: bool, alpha: u8, scale: [f32; 3]) -> bool {
    parts && alpha > 0 && scale.iter().all(|&s| s != 0.0)
}

/// Every creature the engine walks (taken off ones too), the placements
/// the fight woke past its own, and each clone still on, off `vm` and
/// `world` as the step left them.
pub(crate) fn report(vm: &guac_script::Vm, world: &ScriptWorld) -> CreaturesReport {
    let shot = |h: Handle| {
        let a = world.actor(h)?;
        let id = vm.placement_of(h);
        Some(CreatureShot {
            name: world.name(h),
            behaviour: id.and_then(|id| vm.behaviour(id)).map(str::to_owned),
            health: id.and_then(|id| health(vm, id)),
            position: a.position.to_array(),
            facing: a.angles.facing.rem_euclid(360.0),
            awake: a.active,
            gone: a.removed,
            body: world.embodied.iter().any(|(e, _)| *e == h),
            drawn_wash: None,
            drawn_step: None,
            handle: h,
        })
    };
    let creatures = world.creatures().into_iter().filter_map(shot).collect();
    let inert = vm.inert();
    let person = |handle: Handle| {
        Some(PersonShot {
            at: shot(handle)?,
            drawn: false,
            posed: Vec::new(),
            clips: world.clips_on(handle),
            handle,
        })
    };
    let runs = |h: &Handle| vm.placement_of(*h).is_some() && !inert.contains(h);
    let people = world
        .people()
        .into_iter()
        .filter(runs)
        .filter_map(person)
        .collect();
    let placed = world
        .scripted_placements()
        .into_iter()
        .filter(runs)
        .filter(|h| {
            world
                .actor(*h)
                .and_then(|a| a.obj)
                .and_then(|o| world.template(o))
                .is_some_and(|p| p.model.is_some())
        })
        .filter_map(person)
        .collect();
    let woken = world
        .woken
        .iter()
        .map(|w| WokenShot {
            name: w.name.clone(),
            by: w.by.clone(),
        })
        .collect();
    let spawned = world
        .clones()
        .into_iter()
        .filter(|&c| !world.removed(c))
        .filter_map(|c| {
            let a = world.actor(c)?;
            let turn =
                guacamole::script_engine::angles_of(guacamole::props::actor_transform(a).rotation);
            let hung_on = world
                .node_owner(a.attach)
                .or_else(|| match a.attach {
                    guac_script::Value::Entity(o) if world.actor(o).is_some() => Some(o),
                    _ => None,
                })
                .map(|o| world.name(o));
            Some(SpawnShot {
                name: world.name(c),
                at: a.position.to_array(),
                facing: a.angles.facing,
                turn: [turn.tilt, turn.facing, turn.roll],
                hung_on,
                on_nothing: world.hangs_on_nothing(c),
                drawn: false,
                parts: false,
                alpha: (a.tint & 0xFF) as u8,
                scale: a.scale,
                model: a
                    .template
                    .and_then(|t| world.template(t))
                    .and_then(|p| p.model.clone()),
                behaviour: vm
                    .placement_of(c)
                    .and_then(|id| vm.behaviour(id))
                    .map(str::to_owned),
                clips: world.clips_on(c),
                handle: c,
            })
        })
        .collect();
    let orbs = guacamole::scripts::orbs(vm, world)
        .into_iter()
        .map(|o| OrbShot {
            at: o.at.to_array(),
            worth: o.worth,
            state: o.state,
        })
        .collect();
    CreaturesReport {
        creatures,
        woken,
        off_list: Vec::new(),
        spawned,
        orbs,
        orbs_drawn: 0,
        drawn: 0,
        people,
        placed,
        mouths: Vec::new(),
        scene: guacamole::level_end::scene_up(vm),
        bodies: Vec::new(),
    }
}

/// A creature's health as its scripts hold it: `description.creature
/// info.hp`, else a local `health` (a synthetic creature's).
fn health(vm: &guac_script::Vm, id: guac_script::PlacementId) -> Option<f32> {
    let number = |v: Value| match v {
        Value::Int(i) => Some(i as f32),
        Value::Float(f) => Some(f),
        _ => None,
    };
    let described = vm
        .local(id, "description")
        .map(|v| vm.value(v))
        .and_then(|d| vm.field(d, "creature info").map(|v| vm.value(v)))
        .and_then(|c| vm.field(c, "hp").map(|v| vm.value(v)))
        .and_then(number);
    described.or_else(|| vm.local(id, "health").map(|v| vm.value(v)).and_then(number))
}

#[cfg(test)]
mod tests {
    use bevy::input::gamepad::GamepadButton;
    use guac_formats::script::builder::{
        ATTACK_BALL, FIGHT_BATTLE, FIGHT_CREATURE, FIGHT_HEALTH, FIGHT_XP,
    };
    use guacamole::scripts::ScriptWorld;

    use super::*;

    /// openspec AS.443: a skinned clone hung on an actor itself (the ship's
    /// engine) lays its posed nodes in the frame that, turned by the facing
    /// the scripts read its nodes by (the ship's and its own, AS.76), lands
    /// them where it's drawn: the oars ride the engine as the engine rides
    /// the ship.
    #[test]
    fn a_clone_hung_on_an_actor_poses_its_nodes_where_its_drawn() {
        let mut a = guacamole::script_engine::Actor::blank();
        a.angles.facing = 15.0;
        a.carried = Some(guac_motion::solid::euler([-4.0, 261.0, 1.0]));
        let read = read_facing(&a);
        let carried = guacamole::script_engine::angles_of(a.carried.unwrap()).facing;
        assert!((read - (carried + 15.0)).abs() < 1e-3, "{read}");
        let lands = Quat::from_rotation_y(read.to_radians()) * node_frame(&a);
        assert!(lands.dot(placed(&a).rotation).abs() > 1.0 - 1e-6);
        assert!(
            placed(&a)
                .rotation
                .dot(a.carried.unwrap() * Quat::from_rotation_y(15f32.to_radians()))
                .abs()
                > 1.0 - 1e-6,
            "drawn under the ship's turn"
        );
    }
    use crate::dev_entry::{Anchor, Asked, Plan};
    use crate::hero_scripts::ScriptSource;
    use crate::test_support::play::{CREATURE_AT, fight_app, until};
    use crate::test_support::test_pad;

    fn start() -> Asked {
        Asked {
            plan: Plan::of(Anchor::Start),
            seed: None,
            interior: None,
            heading: None,
            distance: None,
        }
    }

    fn creature(app: &App) -> Handle {
        let w = app.world();
        let level = w.resource::<ScriptSource>().level_unit().unwrap();
        w.resource::<ScriptWorld>()
            .placed_in(level, FIGHT_CREATURE)
            .expect("the creature's placement")
    }

    fn shot(app: &App) -> CreaturesReport {
        let w = app.world();
        report(
            &w.resource::<ScriptRuntime>().vm,
            w.resource::<ScriptWorld>(),
        )
    }

    /// The seam body on `h`'s entity, if it has one.
    fn body(app: &mut App, h: Handle) -> Option<BodyId> {
        let e = Entity::try_from_bits(h).unwrap();
        app.world_mut()
            .query::<&SeamBody>()
            .get(app.world(), e)
            .ok()
            .map(|b| b.id)
    }

    fn hero_entity(app: &App) -> Entity {
        app.world().resource::<crate::play::Play>().hero().unwrap()
    }

    /// openspec AV.1: what the run's listed scripts reached off the list is
    /// in the report a capture writes, a line a pair, with what excuses it
    /// or that nothing does.
    #[test]
    fn a_reach_off_the_list_is_in_the_report_a_capture_writes() {
        use bevy::ecs::system::RunSystemOnce;
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = fight_app(tmp.path(), Some(start()));
        until(&mut app, "the run made", |a| {
            a.world().get_resource::<ScriptRuntime>().is_some()
        });
        let lines = |app: &mut App| {
            app.world_mut()
                .run_system_once(|s: CreatureShots| s.shot())
                .unwrap()
                .expect("the run's made")
                .off_list
        };
        assert!(lines(&mut app).is_empty(), "{:?}", lines(&mut app));
        // A placement no listing names, woken by the fight's creature.
        let c = creature(&app);
        let off = 0x7fff_0000_0001;
        {
            let mut rt = app.world_mut().resource_mut::<ScriptRuntime>();
            rt.vm.set_whitelist(guac_script::Whitelist::only(&[], &[]));
            rt.vm.add(off, "AV1_Unlisted", 0);
            assert!(rt.vm.is_inert_handle(off));
            rt.vm.note_woken(c, off);
        }
        let got = lines(&mut app);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].contains("woken AV1_Unlisted ("), "{got:?}");
        assert!(got[0].ends_with("NOT EXCUSED"), "{got:?}");
    }

    /// openspec AS.115: a hero hung on a rig or in a turret has no body in
    /// Avian's world (a turret's shot starts inside him), and let go he has
    /// his body back.
    #[test]
    fn a_hung_hero_has_no_body_until_hes_let_go() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = fight_app(tmp.path(), Some(start()));
        let e = hero_entity(&app);
        let h = e.to_bits();
        let bodied = |app: &App| {
            app.world()
                .get::<SeamBody>(Entity::try_from_bits(h).unwrap())
                .is_some()
        };
        until(&mut app, "his body", |a| bodied(a));
        app.world_mut().get_mut::<HeroBody>(e).unwrap().hero.hung = true;
        until(&mut app, "no body hung", |a| !bodied(a));
        app.world_mut().get_mut::<HeroBody>(e).unwrap().hero.hung = false;
        until(&mut app, "his body back", |a| bodied(a));
    }

    /// openspec AS.901: a creature drawn at 250 % on its own entity (as a
    /// script clone is, its entity's `Transform` at its scale) stands in
    /// Avian's world at its solid's size at that scale, once: its box as
    /// wide as the seam's own body for it, not 2.5 times that.
    #[test]
    fn a_scaled_creatures_body_is_its_solid_at_its_scale_once() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = fight_app(tmp.path(), Some(start()));
        let c = creature(&app);
        let e = Entity::try_from_bits(c).unwrap();
        until(&mut app, "its body", |a| {
            a.world().get::<SeamBody>(e).is_some()
        });
        // Drawn at its scale first, so its `GlobalTransform` is scaled by the
        // time its scripts' scale makes its body again (a clone's order).
        app.world_mut()
            .entity_mut(e)
            .insert(Transform::from_scale(Vec3::splat(2.5)));
        until(&mut app, "its entity scaled", |a| {
            a.world()
                .get::<GlobalTransform>(e)
                .is_some_and(|g| (g.scale().x - 2.5).abs() < 1e-4)
        });
        assert!(
            app.world_mut()
                .resource_mut::<ScriptWorld>()
                .set_scale(c, [250.0; 3])
        );
        let own = app
            .world()
            .resource::<ScriptWorld>()
            .actor(c)
            .and_then(|a| a.havok())
            .expect("its solid");
        let wide = |app: &App| {
            app.world()
                .get::<avian3d::prelude::ColliderAabb>(e)
                .map(|b| b.size().x)
        };
        let want = match own.in_world() {
            guac_motion::seam::Shape::Capsule { radius, .. }
            | guac_motion::seam::Shape::Sphere { radius } => 2.0 * radius,
            other => panic!("{other:?}"),
        };
        until(&mut app, "its body at 250 %", |a| {
            wide(a).is_some_and(|w| w > 1.5 * want / 2.5)
        });
        for _ in 0..4 {
            app.update();
        }
        let w = wide(&app).unwrap();
        assert!((w - want).abs() < 0.05, "{w} against its solid's {want}");
    }

    /// AH.25: with the entry asked, the synthetic encounter's creature (a
    /// first fight's placement) runs from its script on the TV, `idle`
    /// until its 30th tick and `battle` after, its health its script's; the
    /// engine walks it, standing on the floor where it was placed; it and
    /// the hero are bodies in Avian's world on their own entities, the
    /// scripts' engine maps each body to its actor, and the hero's own
    /// queries pass his.
    #[test]
    fn the_encounters_creature_runs_walks_and_is_a_body_with_the_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = fight_app(tmp.path(), Some(start()));
        let c = creature(&app);
        let ticked = |app: &App| {
            let vm = &app.world().resource::<ScriptRuntime>().vm;
            vm.placement_of(c)
                .and_then(|id| vm.behaviour(id))
                .map(str::to_owned)
        };
        until(&mut app, "the creature in battle", |a| {
            ticked(a).as_deref() == Some("battle")
        });
        assert!(app.world().resource::<ScriptRuntime>().steps >= FIGHT_BATTLE as u64);
        let report = shot(&app);
        let mine: Vec<_> = report
            .creatures
            .iter()
            .filter(|s| s.name == FIGHT_CREATURE)
            .collect();
        assert_eq!(mine.len(), 1, "{report:?}");
        let s = mine[0];
        assert_eq!(s.behaviour.as_deref(), Some("battle"));
        assert_eq!(s.health, Some(FIGHT_HEALTH as f32));
        assert!(s.awake && !s.gone && s.body, "{s:?}");
        let at = Vec3::from_array(s.position);
        assert!(
            at.with_y(0.0)
                .distance(Vec3::from_array(CREATURE_AT).with_y(0.0))
                < 0.01
        );
        assert!((at.y - CREATURE_AT[1]).abs() < 0.1, "on the floor: {at}");
        let creature_body = body(&mut app, c).expect("its body");
        let hero = hero_entity(&app);
        let hero_body = body(&mut app, hero.to_bits()).expect("his body");
        assert!(creature_body.0 >= ACTOR_BODIES && hero_body.0 >= ACTOR_BODIES);
        assert_ne!(creature_body, hero_body);
        let embodied = app.world().resource::<ScriptWorld>().embodied.clone();
        assert!(embodied.contains(&(c, creature_body)), "{embodied:?}");
        assert!(
            embodied.contains(&(hero.to_bits(), hero_body)),
            "{embodied:?}"
        );
        assert!(
            app.world()
                .entity(hero)
                .get::<HeroBody>()
                .unwrap()
                .exclude
                .contains(&hero_body),
            "his own sweeps pass his body"
        );
    }

    /// Without an entry the TV's listing runs the first fight's placements
    /// all the same (openspec AH.28: AH.8's route from the level's start
    /// reaches them): the synthetic creature, awake in its 160 ft range,
    /// ticks, an engine walks it and it stands as a body, as with AH.25's
    /// entry; the hero's body is there too.
    #[test]
    fn without_the_entry_the_first_fights_creature_runs() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = fight_app(tmp.path(), None);
        for _ in 0..40 {
            app.update();
        }
        let c = creature(&app);
        let w = app.world();
        let vm = &w.resource::<ScriptRuntime>().vm;
        assert!(!vm.inert().contains(&c), "listed");
        assert!(
            vm.placement_of(c).and_then(|id| vm.behaviour(id)).is_some(),
            "it ticks"
        );
        assert!(!w.resource::<ScriptWorld>().creatures().is_empty());
        assert!(body(&mut app, c).is_some());
        let hero = hero_entity(&app).to_bits();
        assert!(body(&mut app, hero).is_some());
    }

    /// AH.25: the awake creature is drawn on its model off the level's
    /// props part in the level's layer, at its actor's place, posed by its
    /// reference pose until its script starts its battle slot, then by
    /// that clip out of the level's palettes part; beaten, it goes.
    #[test]
    fn an_awake_creature_is_drawn_and_posed_by_the_clips_its_scripts_play() {
        use crate::test_support::play::BATTLE_TOP;
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, pad) = fight_app(tmp.path(), Some(start()));
        let c = creature(&app);
        until(&mut app, "the creature drawn", |a| {
            a.world().resource::<DrawnCreatures>().0.contains_key(&c)
        });
        let root = app.world().resource::<DrawnCreatures>().0[&c];
        let joints = app
            .world()
            .get::<DrawnCreature>(root)
            .unwrap()
            .joints
            .clone();
        assert_eq!(joints.len(), 2);
        let top = |app: &App| *app.world().get::<Transform>(joints[1]).unwrap();
        app.update();
        let at = app.world().get::<Transform>(root).unwrap().translation;
        let actor = app
            .world()
            .resource::<ScriptWorld>()
            .actor(c)
            .unwrap()
            .position;
        assert!(at.distance(actor) < 0.05, "{at} against {actor}");
        let segments: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<Mesh3d>>()
            .iter(app.world())
            .filter(|e| {
                app.world()
                    .get::<ChildOf>(*e)
                    .and_then(|p| app.world().get::<ChildOf>(p.parent()))
                    .is_some_and(|p| p.parent() == root)
            })
            .collect();
        assert_eq!(segments.len(), 1, "its one segment");
        assert_eq!(
            app.world().get::<RenderLayers>(segments[0]),
            Some(&RenderLayers::layer(LEVEL_LAYER))
        );
        let before = top(&app);
        if ticked_to_battle(&app) {
            panic!("in battle before it was looked at");
        }
        assert!(before.translation.distance(Vec3::Y) < 1e-4, "{before:?}");
        until(&mut app, "its battle clip", |a| {
            top(a).translation.distance(Vec3::from_array(BATTLE_TOP)) < 1e-4
        });
        test_pad::press(&mut app, pad, GamepadButton::South);
        until(&mut app, "it beaten and let go", |a| {
            !a.world().resource::<DrawnCreatures>().0.contains_key(&c)
        });
        assert!(app.world().get_entity(root).is_err(), "its root despawned");
    }

    /// AH.139: a drawn creature's tint as its scripts leave it reaches its
    /// parts: under full alpha each draws on a copy of its lit material
    /// carrying the tint and blending by it (the Chompy's opaque parts fade),
    /// back at full the copy draws opaque and neutral, and the lit material
    /// itself is never touched.
    #[test]
    fn a_creatures_tint_and_alpha_reach_what_draws_it() {
        use crate::tints::{TintedPart, tint_of};
        use guac_ir::model::Blend;
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = fight_app(tmp.path(), Some(start()));
        let c = creature(&app);
        until(&mut app, "the creature drawn", |a| {
            a.world().resource::<DrawnCreatures>().0.contains_key(&c)
        });
        let root = app.world().resource::<DrawnCreatures>().0[&c];
        let (segments, lit) = {
            let d = app.world().get::<DrawnCreature>(root).unwrap();
            (d.segments.clone(), d.lit.clone())
        };
        assert_eq!(segments.len(), 1, "its one segment");
        let part = segments[0];
        let drawn = |app: &App| {
            let h = &app
                .world()
                .get::<MeshMaterial3d<CharacterMaterial>>(part)
                .unwrap()
                .0;
            app.world()
                .resource::<Assets<CharacterMaterial>>()
                .get(h)
                .unwrap()
                .clone()
        };
        let lit_before = app
            .world()
            .resource::<Assets<CharacterMaterial>>()
            .get(&lit[0])
            .unwrap()
            .clone();
        assert_eq!(lit_before.key.states.blend, Blend::Opaque);
        app.update();
        assert!(
            app.world().get::<TintedPart>(part).is_none(),
            "neutral: on its lit material"
        );
        let set = |app: &mut App, packed: u32| {
            assert!(
                app.world_mut()
                    .resource_mut::<ScriptWorld>()
                    .set_tint(c, packed)
            );
            app.update();
        };
        // A beaten Chompy's fade, a quarter way out.
        set(&mut app, 0x8080_80C0);
        assert_eq!(
            app.world().get::<TintedPart>(part).map(|t| &t.shared),
            Some(&lit[0])
        );
        let fading = drawn(&app);
        assert_eq!(fading.uniform.placement_tint, tint_of(0x8080_80C0));
        assert_eq!(fading.key.states.blend, Blend::Alpha);
        set(&mut app, 0x8080_8001);
        assert_eq!(drawn(&app).uniform.placement_tint.w, 1.0 / 255.0);
        // Full again: opaque and neutral on its copy.
        set(&mut app, 0x8080_80FF);
        let back = drawn(&app);
        assert_eq!(back.key.states.blend, Blend::Opaque);
        assert_eq!(back.uniform.placement_tint, tint_of(0x8080_80FF));
        let lit_after = app
            .world()
            .resource::<Assets<CharacterMaterial>>()
            .get(&lit[0])
            .unwrap()
            .clone();
        assert_eq!(lit_after.key, lit_before.key);
        assert_eq!(
            lit_after.uniform.placement_tint,
            lit_before.uniform.placement_tint
        );
        // openspec AS.611: its hit flash, the red its scripts write at 100
        // and slide to 0, lands on its copy's replace term and goes with it.
        let flash = |app: &mut App, percent: i32| {
            let mut rt = app
                .world_mut()
                .resource_mut::<guacamole::scripts::ScriptRuntime>();
            let at = Some(guac_script::Value::Entity(c));
            rt.vm.set_value_cell(
                at,
                guac_script::MemberId::named("actorinfo", "replace color"),
                guac_script::Value::Color(0xFF00_00FF),
            );
            rt.vm.set_value_cell(
                at,
                guac_script::MemberId::named("actorinfo", "replace color percentage"),
                guac_script::Value::Int(percent),
            );
            app.update();
        };
        // openspec AS.634: the test view's read of what was laid.
        let laid = |app: &App| app.world().get::<CreatureWash>(root).map(|w| w.percent);
        flash(&mut app, 100);
        assert_eq!(
            drawn(&app).uniform.replace,
            bevy::math::Vec4::new(1.0, 0.0, 0.0, 1.0),
            "flashed red"
        );
        assert_eq!(laid(&app), Some(100));
        flash(&mut app, 25);
        assert_eq!(drawn(&app).uniform.replace.w, 0.25);
        assert_eq!(laid(&app), Some(25));
        flash(&mut app, 0);
        assert_eq!(
            drawn(&app).uniform.replace,
            lit_before.uniform.replace,
            "the scene's again"
        );
        assert_eq!(laid(&app), Some(0));
    }

    /// AG.150: the clone of a level's skinned template (AS.63's rule: a
    /// push block's tortoise), made once by its spawner's script where the
    /// template stands, is drawn on the template's model in the level's
    /// layer, at its actor's place, turned as the spawner faced it and
    /// tilted as the template is (a clone turns by all three angles), posed
    /// by its reference pose until its own script starts its slot, then by
    /// that clip out of the level's palettes part.
    #[test]
    fn a_skinned_clone_is_drawn_and_posed_by_a_clip_its_script_starts() {
        use guac_formats::script::builder::{FIGHT_ART_FACING, FIGHT_ART_PLAY, FIGHT_ART_TILT};

        use crate::test_support::play::{ART_AT, ART_TOP, fight_app_with_art};
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = fight_app_with_art(tmp.path(), None);
        until(&mut app, "the art drawn", |a| {
            art(a)
                .first()
                .is_some_and(|h| a.world().resource::<DrawnCreatures>().0.contains_key(h))
        });
        let clones = art(&app);
        assert_eq!(clones.len(), 1, "cloned once");
        let h = clones[0];
        let ticks = |app: &App| {
            let vm = &app.world().resource::<ScriptRuntime>().vm;
            match vm.placement_of(h).and_then(|id| vm.local(id, "ticks")) {
                Some(Value::Int(n)) => n,
                _ => 0,
            }
        };
        assert!(
            ticks(&app) < FIGHT_ART_PLAY,
            "its slot started before it was looked at"
        );
        let root = app.world().resource::<DrawnCreatures>().0[&h];
        let joints = app
            .world()
            .get::<DrawnCreature>(root)
            .unwrap()
            .joints
            .clone();
        assert_eq!(joints.len(), 2);
        let top = |app: &App| *app.world().get::<Transform>(joints[1]).unwrap();
        app.update();
        let t = *app.world().get::<Transform>(root).unwrap();
        assert!(
            t.translation.distance(Vec3::from_array(ART_AT)) < 0.05,
            "{t:?}"
        );
        let facing = Quat::from_rotation_y((FIGHT_ART_FACING as f32).to_radians());
        let forward = t.rotation * Vec3::Z;
        assert!(
            forward.with_y(0.0).angle_between(facing * Vec3::Z) < 1e-3,
            "faced as spawned: {t:?}"
        );
        assert!(
            (t.rotation.angle_between(facing) - FIGHT_ART_TILT.to_radians()).abs() < 1e-3,
            "tilted as its template: {t:?}"
        );
        let segments = app
            .world_mut()
            .query_filtered::<Entity, With<Mesh3d>>()
            .iter(app.world())
            .filter(|e| {
                app.world()
                    .get::<ChildOf>(*e)
                    .and_then(|p| app.world().get::<ChildOf>(p.parent()))
                    .is_some_and(|p| p.parent() == root)
            })
            .collect::<Vec<_>>();
        assert_eq!(segments.len(), 1, "its one segment");
        assert_eq!(
            app.world().get::<RenderLayers>(segments[0]),
            Some(&RenderLayers::layer(LEVEL_LAYER))
        );
        if ticks(&app) < FIGHT_ART_PLAY {
            let before = top(&app);
            assert!(before.translation.distance(Vec3::Y) < 1e-4, "{before:?}");
        }
        until(&mut app, "its clip", |a| {
            top(a).translation.distance(Vec3::from_array(ART_TOP)) < 1e-4
        });
        assert!(ticks(&app) >= FIGHT_ART_PLAY, "posed by its script's clip");
        // openspec AS.442, AS.461: the report names the clip its script
        // plays, which its palettes part marks looping, so past its 1 s end
        // it goes round again, still posing it, where it ended before.
        let clips = |app: &App| {
            shot(app)
                .spawned
                .into_iter()
                .find(|s| s.handle == h)
                .map(|s| s.clips)
                .unwrap_or_default()
        };
        let now = clips(&app);
        assert_eq!(now.len(), 1, "{now:?}");
        assert_eq!(now[0].name.as_deref(), Some("MadeUp_Tortoise.ma"));
        assert!(now[0].looping && now[0].length == 1.0, "{now:?}");
        until(&mut app, "past half its length", |a| {
            clips(a).first().is_some_and(|c| c.time > 0.5)
        });
        until(&mut app, "round again", |a| {
            clips(a).first().is_some_and(|c| c.time < 0.5)
        });
        assert!(top(&app).translation.distance(Vec3::from_array(ART_TOP)) < 1e-4);
    }

    /// AH.138: what hangs on a drawn creature's node rides its joint: hung
    /// on the creature's node 0 (its top joint, a quarter metre along it),
    /// it stands where the creature's reference pose holds that, then where
    /// its battle clip does, as the creature walks. AH.226's: hung on the
    /// skinned clone's node 0, it stands where the clone's clip holds its
    /// top, turned as the clone is drawn (its tilt taken), as its own
    /// clip plays.
    #[test]
    fn what_hangs_on_a_creatures_or_skinned_clones_node_rides_its_joint() {
        use guac_formats::script::builder::{FIGHT_ART_PLAY, FIGHT_ART_SPAWNER};

        use crate::test_support::play::{ART_TOP, BATTLE_TOP, NODE_UP, fight_app_with_art};
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = fight_app_with_art(tmp.path(), Some(start()));
        let c = creature(&app);
        let hung = {
            let w = app.world();
            let level = w.resource::<ScriptSource>().level_unit().unwrap();
            w.resource::<ScriptWorld>()
                .placed_in(level, FIGHT_ART_SPAWNER)
                .expect("the spawner")
        };
        until(&mut app, "the creature drawn", |a| {
            a.world().resource::<DrawnCreatures>().0.contains_key(&c)
        });
        assert!(
            app.world_mut()
                .resource_mut::<ScriptWorld>()
                .hang(hung, c, 0)
        );
        // Where node 0 is on the drawn model with its top at `top`: over the
        // pivot at the actor's scale, turned as drawn.
        let node = |app: &App, owner: Handle, top: [f32; 3]| {
            let a = app
                .world()
                .resource::<ScriptWorld>()
                .actor(owner)
                .unwrap()
                .clone();
            placed(&a).transform_point(Vec3::from_array(top) + Vec3::Y * NODE_UP)
        };
        let at = |app: &App| {
            app.world()
                .resource::<ScriptWorld>()
                .actor(hung)
                .unwrap()
                .position
        };
        app.update();
        if !ticked_to_battle(&app) {
            let want = node(&app, c, [0.0, 1.0, 0.0]);
            assert!(at(&app).distance(want) < 1e-4, "{} want {want}", at(&app));
        }
        until(&mut app, "on the battle clip's top", |a| {
            at(a).distance(node(a, c, BATTLE_TOP)) < 1e-4
        });
        assert!(ticked_to_battle(&app), "posed by its battle clip");
        // On the art clone's node, turned and tilted as it's drawn.
        let art = until_art(&mut app);
        assert!(
            app.world_mut()
                .resource_mut::<ScriptWorld>()
                .hang(hung, art, 0)
        );
        until(&mut app, "on the art's clip's top", |a| {
            at(a).distance(node(a, art, ART_TOP)) < 1e-4
        });
        let ticks = {
            let vm = &app.world().resource::<ScriptRuntime>().vm;
            match vm.placement_of(art).and_then(|id| vm.local(id, "ticks")) {
                Some(Value::Int(n)) => n,
                _ => 0,
            }
        };
        assert!(ticks >= FIGHT_ART_PLAY, "posed by its script's clip");
        let a = app
            .world()
            .resource::<ScriptWorld>()
            .actor(art)
            .unwrap()
            .clone();
        assert!(a.angles.tilt.abs() > 1.0, "a tilted clone: {:?}", a.angles);
    }

    /// The skinned clones the level holds models for of the template
    /// named `name`.
    fn skinned_of(app: &App, name: &str) -> Vec<Handle> {
        let level = app.world().resource::<Level>();
        let world = app.world().resource::<ScriptWorld>();
        skinned_clones(world, |p| level.creature(p).is_some())
            .into_iter()
            .filter(|&h| world.name(h) == name)
            .collect()
    }

    /// The art piece's skinned clones.
    fn art(app: &App) -> Vec<Handle> {
        skinned_of(app, guac_formats::script::builder::FIGHT_ART)
    }

    /// openspec AS.716: `/api/_test/tv`'s `drawn` for a clone is what's on
    /// the screen, not that the TV holds parts for it: the skinned art,
    /// drawn, reads drawn at its tint's alpha; at alpha 0 (Sprocket's turret
    /// before AS.690, Oil Blazer's roller on 2.0) or flat on an axis it
    /// reads undrawn with its parts still up, and back at full it reads
    /// drawn again.
    #[test]
    fn a_clone_at_alpha_0_or_scale_0_reads_undrawn() {
        use bevy::ecs::system::RunSystemOnce;

        use crate::test_support::play::fight_app_with_art;
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = fight_app_with_art(tmp.path(), None);
        until(&mut app, "the art drawn", |a| {
            art(a)
                .first()
                .is_some_and(|h| a.world().resource::<DrawnCreatures>().0.contains_key(h))
        });
        let h = art(&app)[0];
        let read = |app: &mut App| {
            let out = app
                .world_mut()
                .run_system_once(|s: CreatureShots| s.shot())
                .unwrap()
                .expect("the run's made");
            let s = out
                .spawned
                .into_iter()
                .find(|s| s.handle == h)
                .expect("listed");
            (s.drawn, s.parts, s.alpha, s.scale)
        };
        let scale = app
            .world()
            .resource::<ScriptWorld>()
            .actor(h)
            .unwrap()
            .scale;
        assert_eq!(read(&mut app), (true, true, 255, scale));
        fn world(app: &mut App) -> Mut<'_, ScriptWorld> {
            app.world_mut().resource_mut::<ScriptWorld>()
        }
        assert!(world(&mut app).set_tint(h, 0x8080_8000));
        assert_eq!(read(&mut app), (false, true, 0, scale), "at alpha 0");
        assert!(world(&mut app).set_tint(h, 0x8080_8001));
        assert_eq!(read(&mut app), (true, true, 1, scale), "at alpha 1");
        let flat = [scale[0], 0.0, scale[2]];
        assert!(world(&mut app).set_scale(h, flat));
        assert_eq!(read(&mut app), (false, true, 1, flat), "flat");
        let mirrored = [-scale[0], scale[1], scale[2]];
        assert!(world(&mut app).set_scale(h, mirrored));
        assert!(read(&mut app).0, "mirrored still draws");
    }

    /// AS.63: a skinned clone no script runs (the pod the spawner clones
    /// beside the art, as 214's Chompy spawners clone theirs) is drawn on its
    /// template's model while it's on, at its actor's place, posed by its
    /// reference pose; it has no placement in the run.
    #[test]
    fn a_skinned_clone_no_script_runs_is_drawn() {
        use guac_formats::script::builder::FIGHT_POD;

        use crate::test_support::play::{ART_AT, fight_app_with_art};
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = fight_app_with_art(tmp.path(), None);
        until(&mut app, "the pod drawn", |a| {
            skinned_of(a, FIGHT_POD)
                .first()
                .is_some_and(|h| a.world().resource::<DrawnCreatures>().0.contains_key(h))
        });
        let pods = skinned_of(&app, FIGHT_POD);
        assert_eq!(pods.len(), 1, "cloned once");
        let pod = pods[0];
        let vm = &app.world().resource::<ScriptRuntime>().vm;
        assert!(vm.placement_of(pod).is_none(), "no script runs it");
        let root = app.world().resource::<DrawnCreatures>().0[&pod];
        let t = *app.world().get::<Transform>(root).unwrap();
        assert!(
            t.translation.distance(Vec3::from_array(ART_AT)) < 1e-4,
            "{t:?}"
        );
    }

    /// openspec AS.901: the test hooks' bodies round a hero: each body that
    /// isn't static within 8 m of his pivot (to its box's nearest point),
    /// nearest first, with its kind, its box as Avian's queries see it and
    /// its entity's scale; a farther one and the level's static ones left
    /// out.
    #[test]
    fn the_bodies_near_a_hero_are_read_at_the_size_avians_queries_see() {
        use bevy::ecs::system::SystemState;
        use bevy::time::TimeUpdateStrategy;
        use guac_motion::seam::{Body, Shape};
        use guacamole::scripts::{Files, headless_handles, headless_objects};
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, crate::physics::SeamPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                1.0 / 64.0,
            )));
        app.finish();
        app.cleanup();
        let ball = |id, kind, x: f32| Body {
            id: BodyId(id),
            kind,
            pose: Pose::at(Vec3::new(x, 1.0, 0.0)),
            collider: SeamCollider::Convex(Shape::Sphere { radius: 1.0 }),
        };
        let mut commands = app.world_mut().commands();
        let spawn = crate::test_support::physics::spawn_body;
        let near = spawn(&mut commands, &ball(1, BodyKind::Kinematic, 3.0)).unwrap();
        commands
            .entity(near)
            .insert(Transform::from_scale(Vec3::splat(2.5)));
        spawn(&mut commands, &ball(2, BodyKind::Sensor, -6.0)).unwrap();
        spawn(&mut commands, &ball(3, BodyKind::Kinematic, 20.0)).unwrap();
        spawn(&mut commands, &ball(4, BodyKind::Static, 2.0)).unwrap();
        app.world_mut().flush();
        app.update();
        app.update();
        let files = Files::default();
        let handles = headless_handles(&files);
        let world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        let mut state = SystemState::<(
            Query<(Entity, &SeamBody, &avian3d::prelude::ColliderAabb)>,
            Query<&Transform>,
        )>::new(app.world_mut());
        let (bodies, locals) = state.get(app.world()).unwrap();
        let read = bodies_near(
            &[Vec3::ZERO],
            bodies
                .iter()
                .map(|(e, b, aabb)| (e, b, aabb, locals.get(e).ok().map(|t| t.scale))),
            &world,
        );
        let ids: Vec<u32> = read.iter().map(|b| b.id).collect();
        assert_eq!(ids, [1, 2], "{read:?}");
        assert_eq!(read[0].kind, "Kinematic");
        assert_eq!(read[1].kind, "Sensor");
        assert_eq!(read[0].scale, Some([2.5; 3]));
        assert_eq!(read[0].actor, None);
        // Its own 2 m across, its entity's scale not laid on it.
        for k in 0..3 {
            assert!((read[0].size[k] - 2.0).abs() < 0.05, "{:?}", read[0]);
        }
        assert!((read[0].centre[0] - 3.0).abs() < 1e-3, "{:?}", read[0]);
    }

    /// openspec AS.371: a placement with no script something hangs on (the
    /// chain pull's chain, the galleon on its node 0) is drawn on its model;
    /// nothing hanging on it, or taken off, it isn't.
    #[test]
    fn a_scriptless_placement_something_hangs_on_is_drawn() {
        use guacamole::scripts::{Files, Placed, headless_handles, headless_objects};
        let chain = guac_script::Obj { unit: 5, index: 1 };
        let boat = guac_script::Obj { unit: 5, index: 2 };
        let files = Files {
            placed: vec![
                Placed {
                    model: Some("C:/m/TitanChain.mdl".into()),
                    ..Placed::named(chain, "Titan_Chain", None, 5)
                },
                Placed::named(boat, "Titan_Chain_Boat", None, 4),
            ],
            ..Files::default()
        };
        let handles = headless_handles(&files);
        let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        let (c, b) = (handles[&chain], handles[&boat]);
        assert!(
            wanted(&world, |_| false, |_| true).is_empty(),
            "nothing on it"
        );
        assert!(world.hang(b, c, 0));
        assert_eq!(
            wanted(&world, |_| false, |_| true),
            [(c, "C:/m/TitanChain.mdl".to_owned())]
        );
        assert!(world.take_off(chain));
        assert!(wanted(&world, |_| false, |_| true).is_empty(), "taken off");
    }

    /// openspec AS.1211: a level's own person with no script (208's closing
    /// robot) is drawn though no script of its runs, once, even hung on;
    /// on another level, or taken off, it isn't.
    #[test]
    fn a_scriptless_person_is_drawn_without_a_script_running() {
        use guacamole::scripts::{Files, Placed, headless_handles, headless_objects};
        let suit = guac_script::Obj { unit: 5, index: 1 };
        let robot = guac_script::Obj { unit: 5, index: 2 };
        let files = Files {
            placed: vec![
                Placed {
                    model: Some("C:/m/Suit.mdl".into()),
                    ..Placed::named(suit, "GiantRobot", None, 4)
                },
                Placed {
                    model: Some("C:/m/Robot.mdl".into()),
                    ..Placed::named(robot, "NPC_AI_Closing", None, 4)
                },
            ],
            ..Files::default()
        };
        let handles = headless_handles(&files);
        let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        let (s, r) = (handles[&suit], handles[&robot]);
        world.set_level("level_201");
        assert!(wanted(&world, |_| false, |_| true).is_empty(), "201's");
        world.set_level("level_208_ice");
        let mut got = wanted(&world, |_| false, |_| true);
        got.sort();
        let mut want = vec![
            (s, "C:/m/Suit.mdl".to_owned()),
            (r, "C:/m/Robot.mdl".to_owned()),
        ];
        want.sort();
        assert_eq!(got, want);
        // Hung on the suit, the suit is drawn once.
        assert!(world.hang(r, s, 0));
        assert_eq!(wanted(&world, |_| false, |_| true).len(), 2);
        assert!(world.take_off(robot));
        assert!(
            !wanted(&world, |_| false, |_| true)
                .iter()
                .any(|(h, _)| *h == r),
            "taken off"
        );
    }

    /// openspec AS.512: a placement of a skinned model with a script of its
    /// own, neither walked nor one of the people (a hub stage's docked
    /// `LandingPod`), is drawn while its script runs; not while it doesn't,
    /// not when the level holds no skinned model for it, not without a
    /// script.
    #[test]
    fn a_scripted_skinned_placement_is_drawn_while_its_script_runs() {
        use guacamole::scripts::{Files, Placed, headless_handles, headless_objects};
        let pod = guac_script::Obj { unit: 5, index: 1 };
        let crate_ = guac_script::Obj { unit: 5, index: 2 };
        let model = "C:/m/Landing_Pod.mdl";
        let files = Files {
            placed: vec![
                Placed {
                    model: Some(model.into()),
                    ..Placed::named(pod, "LandingPod", Some("C:/x/LandingPod.ai"), 4)
                },
                Placed {
                    model: Some("C:/m/crate.mdl".into()),
                    ..Placed::named(crate_, "crate", None, 4)
                },
            ],
            ..Files::default()
        };
        let handles = headless_handles(&files);
        let world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        let p = handles[&pod];
        let skinned = |m: &str| m == model;
        assert_eq!(
            wanted(&world, |h| h == p, skinned),
            [(p, model.to_owned())],
            "its script runs"
        );
        assert!(wanted(&world, |_| false, skinned).is_empty(), "it doesn't");
        assert!(
            wanted(&world, |_| true, |_| false).is_empty(),
            "no skinned model held"
        );
    }

    /// openspec AS.857: the TV's posing step moves a speaker's mouth. A line
    /// whose stream weighs a one-shape face (its jaw, the creature's `top`
    /// joint, turned a quarter about x) plays on the drawn creature: while
    /// it plays the drawn jaw turns off the pose his clips give him, by the
    /// stream's weight at the line's own time; under Start's pause the
    /// line's time and the jaw hold; once the line is over the jaw is back
    /// where his clips put it, and a creature with no line never moves.
    #[test]
    fn a_line_turns_its_speakers_jaw_and_none_leaves_it() {
        use guac_ir::clip::{Clip, RotationTrack, Track, VecTrack};
        use guac_ir::lips::{Face, Line, Lips, Track as Weight, Visemes};
        use guac_ir::sound::{Audio, DataHome, DataRef, Sound, SoundData, Sounds};
        use guac_script::Obj;
        const STEM: &str = "level_mouth";
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, pad) = fight_app(tmp.path(), Some(start()));
        let c = creature(&app);
        until(&mut app, "the creature drawn", |a| {
            a.world().resource::<DrawnCreatures>().0.contains_key(&c)
        });
        let root = app.world().resource::<DrawnCreatures>().0[&c];
        let (path, jaw) = {
            let d = app.world().get::<DrawnCreature>(root).unwrap();
            (d.path.clone(), d.joints[1])
        };
        let identity = guac_ir::DumpIdentity {
            title_id: "BLUS30968".into(),
            app_ver: "01.00".into(),
            manifest_hash: guac_ir::Sha256([0; 32]),
        };
        let h = std::f32::consts::FRAC_1_SQRT_2;
        let open = Clip {
            name: "Test_A.ma".into(),
            duration: 0.0,
            frame_duration: 1.0 / 30.0,
            frames: 1,
            tracks: vec![Track {
                joint: 1,
                translation: VecTrack {
                    constant: [0.0, 1.0, 0.0],
                    spline: None,
                },
                rotation: RotationTrack::Constant([h, 0.0, 0.0, h]),
                scale: VecTrack {
                    constant: [1.0; 3],
                    spline: None,
                },
            }],
        };
        // Two seconds, its one shape's weight rising from 0 to 1.
        let lips = Lips {
            identity: identity.clone(),
            level: STEM.into(),
            lines: vec![Line {
                home: DataHome::Pack,
                object: 5,
                name: Some("vo_test_001".into()),
                visemes: Visemes {
                    frames: 49,
                    frame_time: 1.0 / 24.0,
                    blocks: vec![vec![Weight::Spline {
                        degree: 1,
                        knots: vec![0, 0, 48, 48],
                        points: vec![0.0, 1.0],
                    }]],
                },
            }],
            global: Vec::new(),
            faces: vec![Face {
                owner: path,
                shapes: vec![open],
            }],
            refused: Vec::new(),
        };
        app.world_mut()
            .resource_mut::<Level>()
            .set_mouths(Some(Arc::new(guacamole::mouths::Mouths::new(lips))));
        let sound = Sound {
            object: 900,
            name: Some("vo_test_001".into()),
            data: DataRef::Here(DataHome::Pack, 5),
            flags: 0x4000_0000,
            properties: 0,
            playback_mode: 0,
            playback_percent: 100.0,
            volume_percent: 80.0,
            volume_randomness_percent: 0.0,
            pitch_randomness_percent: 0.0,
            pan_percent: 0.0,
            attenuation_distance_full: 1.0,
            attenuation_distance_silent: 150.0,
            rumble_duration: 2.0,
            reverb_amount: 0.0,
            reverb_randomness_percent: 0.0,
            filter_percent: 0.0,
            filter_randomness_percent: 0.0,
            filter_attenuation_distance_minimum: 1.0,
            filter_attenuation_distance_maximum: 200.0,
            filter_maximum_percent: 100.0,
            sample_rate_reduction: 0.0,
        };
        let book = guac_sound::SoundBook::new([Sounds {
            identity,
            archive: format!("level/{STEM}.bld"),
            sounds: vec![sound],
            data: vec![SoundData {
                home: DataHome::Pack,
                object: 5,
                name: Some("vo_test_001.wav".into()),
                raw_duration: 2.0,
                streamed: None,
                lip_sync: true,
                audio: Some(Audio {
                    file: "audio/sounds/0011223344556677.mp3".into(),
                    rate: 48_000,
                    channels: 1,
                    samples: 96_000,
                    loop_points: None,
                }),
            }],
            refused: Vec::new(),
        }]);
        let unit = app.world().resource::<ScriptSource>().level_unit().unwrap();
        app.world_mut()
            .resource_mut::<ScriptWorld>()
            .set_sounds(Arc::new(book), HashMap::from([(unit, STEM.to_owned())]));
        // How far the drawn jaw stands off the pose his clips give him now,
        // degrees, and the line's time on him.
        let turn = |app: &mut App| {
            app.update();
            let w = app.world();
            let d = w.get::<DrawnCreature>(root).unwrap();
            let world = w.resource::<ScriptWorld>();
            let seconds = w
                .resource::<Time>()
                .elapsed()
                .saturating_sub(d.since)
                .as_secs_f64();
            let still = guacamole::character::mesh::blended_over(
                &d.model,
                &base_clips(d, world, seconds),
                &playing_clips(d, world),
            );
            let drawn = w.get::<Transform>(jaw).unwrap().rotation;
            let said = w
                .resource::<Level>()
                .mouths()
                .and_then(|m| m.speaking(world, c))
                .map(|s| s.seconds);
            (drawn.angle_between(still[1].rotation).to_degrees(), said)
        };
        for _ in 0..5 {
            assert!(turn(&mut app).0 < 0.01, "no line, no turn");
        }
        let copy = app
            .world_mut()
            .resource_mut::<ScriptWorld>()
            .play_sound_on(Obj { unit, index: 900 }, c);
        assert!(copy.is_some(), "the line starts on him");
        let mut most = 0.0f32;
        let (mut said, mut tries) = (None, 0);
        while said.is_none_or(|t: f32| t < 1.0) {
            tries += 1;
            assert!(tries < 2_000, "the line never got a second in");
            let (deg, t) = turn(&mut app);
            assert!(t.is_some(), "he speaks until the line's end");
            most = most.max(deg);
            said = t;
        }
        // A second in, the shape weighs about half: about 45 degrees.
        assert!(
            (30.0..60.0).contains(&most),
            "the jaw turned {most} degrees by a second into the line"
        );
        test_pad::press(&mut app, pad, GamepadButton::Start);
        let (held, at) = turn(&mut app);
        for _ in 0..10 {
            let (deg, t) = turn(&mut app);
            assert_eq!(t, at, "Start's pause holds the line's time");
            assert!((deg - held).abs() < 1e-3, "and the jaw: {deg} {held}");
        }
        test_pad::press(&mut app, pad, GamepadButton::Start);
        let mut tries = 0;
        loop {
            tries += 1;
            assert!(tries < 4_000, "the line never ended");
            if turn(&mut app).1.is_none() {
                break;
            }
        }
        for _ in 0..5 {
            assert!(turn(&mut app).0 < 0.01, "the line over, the jaw is back");
        }
        // Said again and stopped halfway, as a scene's skip stops its
        // lines: the jaw is back on the next frame.
        let again = app
            .world_mut()
            .resource_mut::<ScriptWorld>()
            .play_sound_on(Obj { unit, index: 900 }, c);
        assert!(again.is_some());
        let mut tries = 0;
        while turn(&mut app).1.is_none_or(|t| t < 0.5) {
            tries += 1;
            assert!(tries < 2_000, "the second line never got going");
        }
        assert!(turn(&mut app).0 > 10.0, "his mouth open again");
        for s in app
            .world_mut()
            .resource_mut::<ScriptWorld>()
            .sequences_mut()
            .iter_mut()
            .filter(|s| s.actor == c && s.plays() && s.length > 1.9)
        {
            s.stopped = true;
        }
        let (deg, said) = turn(&mut app);
        assert_eq!(said, None, "a stopped line says nothing");
        assert!(deg < 0.01, "and leaves his jaw at once: {deg}");
    }

    /// openspec AS.512 (the as-mouths lane): `placed` reports the drawing
    /// rule's other placements, a model's whose script runs, and never a
    /// walked creature or a scriptless or modelless placement.
    #[test]
    fn the_report_lists_a_scripted_placement_of_a_model_with_its_place() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = fight_app(tmp.path(), Some(start()));
        until(&mut app, "the creature walked", |a| {
            !shot(a).creatures.is_empty()
        });
        let c = creature(&app);
        let r = shot(&app);
        let w = app.world().resource::<ScriptWorld>();
        assert!(
            r.placed.iter().all(|p| p.handle != c),
            "a walker isn't placed"
        );
        for p in &r.placed {
            let a = w.actor(p.handle).unwrap();
            assert_eq!(p.at.position, a.position.to_array());
            assert!(w.template(a.obj.unwrap()).unwrap().model.is_some());
        }
        let runs = |h: &Handle| {
            let vm = &app.world().resource::<ScriptRuntime>().vm;
            vm.placement_of(*h).is_some() && !vm.inert().contains(h)
        };
        let want: Vec<Handle> = w
            .scripted_placements()
            .into_iter()
            .filter(runs)
            .filter(|h| {
                w.template(w.actor(*h).unwrap().obj.unwrap())
                    .unwrap()
                    .model
                    .is_some()
            })
            .collect();
        assert_eq!(r.placed.iter().map(|p| p.handle).collect::<Vec<_>>(), want);
    }

    /// openspec AS.180: a person is reported posed by the clips the TV
    /// poses it by, what they're laid over first; one in its reference
    /// pose (an idle holding no track, nothing over it) by none.
    #[test]
    fn a_persons_pose_is_reported_by_its_clips() {
        use guac_ir::clip::{RotationTrack, Track, VecTrack};
        let track = || Track {
            joint: 0,
            translation: VecTrack {
                constant: [0.0; 3],
                spline: None,
            },
            rotation: RotationTrack::Constant([0.0, 0.0, 0.0, 1.0]),
            scale: VecTrack {
                constant: [1.0; 3],
                spline: None,
            },
        };
        let clip = |name: &str, tracks: bool| Clip {
            name: name.into(),
            duration: 1.0,
            frame_duration: 1.0 / 30.0,
            frames: 31,
            tracks: if tracks { vec![track()] } else { Vec::new() },
        };
        let (idle, talk, bind) = (clip("Idle00", true), clip("Talk", true), clip("", false));
        assert_eq!(
            posed_names(&[(&idle, 0.5, 1.0)], &[(&talk, 0.1)]),
            ["Idle00", "Talk"]
        );
        assert!(
            posed_names(&[(&bind, 0.5, 1.0)], &[]).is_empty(),
            "its reference pose"
        );
        assert_eq!(posed_names(&[(&bind, 0.5, 1.0)], &[(&talk, 0.1)]), ["Talk"]);
    }

    /// openspec AS.186: a clone hung on an actor taken off is drawn nowhere
    /// (chapter 1's outro takes its Mabu off with their beanies on them):
    /// a static one hidden with its parts gone, a skinned one let go; put
    /// back, he wears them again, both drawn.
    #[test]
    fn a_clone_hung_on_an_actor_taken_off_is_drawn_nowhere() {
        use guac_formats::script::builder::ATTACK_HELPER;
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, _) = crate::test_support::play::fight_app_with_art(tmp.path(), Some(start()));
        let c = creature(&app);
        let obj = app
            .world()
            .resource::<ScriptWorld>()
            .actor(c)
            .unwrap()
            .obj
            .unwrap();
        let art = until_art(&mut app);
        let helper = {
            let w = app.world().resource::<ScriptWorld>();
            w.clones()
                .into_iter()
                .find(|&h| w.name(h) == ATTACK_HELPER)
                .expect("his helper, a static clone")
        };
        let e = Entity::try_from_bits(helper).unwrap();
        let drawn = |app: &App| {
            let d = app
                .world()
                .entity(e)
                .get::<crate::hero_scripts::CloneDrawn>()
                .is_some_and(|d| d.draws);
            let shown = app.world().entity(e).get::<Visibility>() != Some(&Visibility::Hidden);
            let skinned = app
                .world()
                .resource::<DrawnCreatures>()
                .0
                .contains_key(&art);
            (d && shown, skinned)
        };
        until(&mut app, "the helper drawn", |a| drawn(a).0);
        {
            let mut w = app.world_mut().resource_mut::<ScriptWorld>();
            assert!(w.hang(helper, c, 0) && w.hang(art, c, 0));
        }
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(drawn(&app), (true, true), "worn");
        assert!(app.world_mut().resource_mut::<ScriptWorld>().take_off(obj));
        until(&mut app, "neither drawn", |a| drawn(a) == (false, false));
        assert!(
            app.world()
                .entity(e)
                .get::<Children>()
                .is_none_or(|c| c.is_empty()),
            "its parts gone"
        );
        assert!(app.world_mut().resource_mut::<ScriptWorld>().put_back(obj));
        until(&mut app, "both drawn again", |a| drawn(a) == (true, true));
    }

    /// The art clone, once it's drawn.
    fn until_art(app: &mut App) -> Handle {
        until(app, "the art drawn", |a| {
            art(a)
                .first()
                .is_some_and(|h| a.world().resource::<DrawnCreatures>().0.contains_key(h))
        });
        art(app)[0]
    }

    fn ticked_to_battle(app: &App) -> bool {
        let c = creature(app);
        let vm = &app.world().resource::<ScriptRuntime>().vm;
        vm.placement_of(c).and_then(|id| vm.behaviour(id)) == Some("battle")
    }

    /// AH.25 on the TV: Eruptor's synthetic throw comes down on the
    /// creature 3.2 m ahead, stopping on its body, and the creature's
    /// script (the break the ball asks for) awards its experience through
    /// `Game - Award Experience` into his figure's words, read back onto his
    /// slot; the creature and the ball are taken off, and its body leaves
    /// the world.
    #[test]
    fn a_throw_beats_the_synthetic_creature_and_its_experience_reaches_his_figure() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, pad) = fight_app(tmp.path(), Some(start()));
        let c = creature(&app);
        assert!(body(&mut app, c).is_some());
        let xp = |app: &App| {
            app.world().resource::<crate::progress::Earning>().slots[0]
                .as_ref()
                .unwrap()
                .progress
                .xp
        };
        assert_eq!(xp(&app), 0);
        test_pad::press(&mut app, pad, GamepadButton::South);
        until(&mut app, "the creature beaten", |a| {
            a.world().resource::<ScriptWorld>().removed(c)
        });
        let world = app.world().resource::<ScriptWorld>();
        let ball = world
            .clones()
            .into_iter()
            .find(|&b| world.name(b) == ATTACK_BALL)
            .expect("the ball");
        assert!(world.removed(ball), "the ball went with it");
        let met = world.actor(ball).unwrap().position;
        let at = Vec3::from_array(CREATURE_AT);
        assert!(
            met.with_y(0.0).distance(at.with_y(0.0)) < 1.0,
            "on its body, short of the floor past it: {met}"
        );
        assert!(met.y > CREATURE_AT[1] + 0.1, "over the floor: {met}");
        app.update();
        assert_eq!(xp(&app), FIGHT_XP as u32);
        let report = shot(&app);
        let s = report
            .creatures
            .iter()
            .find(|s| s.name == FIGHT_CREATURE)
            .unwrap();
        assert!(s.gone && !s.body, "{s:?}");
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(body(&mut app, c), None, "its body left the world");
    }
}
