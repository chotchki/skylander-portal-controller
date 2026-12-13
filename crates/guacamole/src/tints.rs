//! A placement's tint on what the scripts spawn (openspec AH.67): each
//! clone's `placement.tint` as the scripts leave it, drawn on its parts.
//!
//! The shader takes a placement tint already (the character-shading spec's
//! tints: four times it and the material's, neutral at 128, its alpha times
//! the part's), but a spawn model's parts share one material a model
//! (`Level::spawn_models`), so a clone the scripts tint draws on copies of
//! its parts' materials, one a part, its tint in the copy's uniform: each
//! colour channel's ratio to neutral raised to 2.2, since the original
//! multiplies stored values (`remaster::tint_in_light`). The eruption's
//! lava is the case on the disc (AH.54's recordings): each blob's alpha
//! from 0 to 255 over 0.25 s as it comes, then its colour down to (34, 20,
//! 20) over 0.5 s once the eruption's going black. Its parts are opaque on
//! the disc, and the oracle's frames show the blobs coming in see through,
//! so while a tint's alpha is under full an opaque part blends by it
//! ([`StateKey::faded`]): the census holds those keys too
//! (`props::faded_keys`), so the start's pass has compiled them.
//!
//! On the drawing side: [`tint_clones`] runs in `PostUpdate` on what the
//! last step left, a copy kept while its clone lives (its parts go with the
//! clone) and rewritten only when the tint or its shared material's numbers
//! (a relight) moved. A clone left neutral draws on the shared material. A
//! creature's parts take its tint the same way ([`wash_part`], openspec
//! AH.139): a beaten Chompy's death takes its alpha from 255 to nothing over
//! the 0.18 s before its going, so it fades out where it fell.

use bevy::math::Vec4;
use bevy::prelude::*;
use guacamole::character::key::StateKey;
use guacamole::character::{CharacterMaterial, remaster};
use guacamole::scripts::{ScriptClone, ScriptWorld};

use crate::hero_scripts::CloneDrawn;

/// A placement's tint as the scripts start one: grey 128, alpha 255.
pub(crate) const NEUTRAL: u32 = 0x8080_80FF;

/// A clone's part drawing on a material of its own: the shared one it was
/// spawned with, which the copy follows.
#[derive(Component, Debug, Clone, PartialEq)]
pub(crate) struct TintedPart {
    pub(crate) shared: Handle<CharacterMaterial>,
}

/// A packed tint (RGBA, red in the high byte, as the scripts hold one) as
/// the uniform takes it: in linear light, each colour channel's ratio to
/// neutral raised to 2.2, alpha as stored ([`remaster::tint_in_light`]).
pub(crate) fn tint_of(packed: u32) -> Vec4 {
    Vec4::from_array(remaster::tint_in_light(packed.to_be_bytes()))
}

/// The states `shared`'s part draws with at the tint's alpha: its own at
/// full, faded under it.
pub(crate) fn states_at(shared: StateKey, packed: u32) -> StateKey {
    if packed & 0xFF < 0xFF {
        shared.faded()
    } else {
        shared
    }
}

/// A copy of `shared` carrying `packed` as its placement tint, on the states
/// its alpha gives ([`states_at`]). Only a colour pass's part fades: a warp
/// (openspec AG.24, the level-up's ring as its clone comes and goes) draws
/// the frame behind it whatever its tint, opaque as Bevy's transmissive
/// phase wants, so its states (its pipeline) stay its own.
pub(crate) fn tinted(shared: &CharacterMaterial, packed: u32) -> CharacterMaterial {
    let mut m = shared.clone();
    m.uniform.placement_tint = tint_of(packed);
    if shared.key.pass == guacamole::character::key::Pass::Colour {
        m.key.states = states_at(shared.key.states, packed);
    }
    m
}

/// [`tinted`], its replace term `wash` where there is one.
pub(crate) fn washed(
    shared: &CharacterMaterial,
    packed: u32,
    wash: Option<[f32; 4]>,
) -> CharacterMaterial {
    let mut m = tinted(shared, packed);
    if let Some(w) = wash {
        m.uniform.replace = Vec4::from_array(w);
    }
    m
}

/// Whether `copy` draws as `want`: its numbers and its key.
fn same(copy: &CharacterMaterial, want: &CharacterMaterial) -> bool {
    copy.uniform == want.uniform && copy.key == want.key
}

pub(crate) struct CloneTintsPlugin;

/// The systems that lay a tint on drawn parts (the clones' and the
/// creatures'): after the level's glow masks are made, so a part a tint
/// fades the frame it comes up still gets its shared material's mask.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct TintSystems;

impl Plugin for CloneTintsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            (tint_clones, wash_placed)
                .run_if(resource_exists::<ScriptWorld>)
                .in_set(TintSystems),
        );
    }
}

/// Each drawn clone's tint onto its parts, as the scripts' world holds it,
/// and its own replace colour (openspec AS.590: a beaten hero's death
/// washes all that hangs on him with him, Hot Head's hand grills; AS.611:
/// a lone clone's too, a Chompy's armour flashing as it's bitten).
pub(crate) fn tint_clones(
    commands: Commands,
    world: Res<ScriptWorld>,
    runtime: Option<Res<guacamole::scripts::ScriptRuntime>>,
    clones: Query<(Entity, &CloneDrawn, &Children), With<ScriptClone>>,
    parts: Query<(&mut MeshMaterial3d<CharacterMaterial>, Option<&TintedPart>)>,
    materials: ResMut<Assets<CharacterMaterial>>,
) {
    tint_parts(
        |clone| {
            guacamole::props::clone_tint(&world, runtime.as_deref().map(|r| &r.vm), clone.to_bits())
        },
        commands,
        clones,
        parts,
        materials,
    );
}

/// Each drawn clone's tint and wash (`tint_of_clone`) onto its parts
/// ([`wash_part`]).
fn tint_parts(
    tint_of_clone: impl Fn(Entity) -> Option<(u32, Option<[f32; 4]>)>,
    mut commands: Commands,
    clones: Query<(Entity, &CloneDrawn, &Children), With<ScriptClone>>,
    mut parts: Query<(&mut MeshMaterial3d<CharacterMaterial>, Option<&TintedPart>)>,
    mut materials: ResMut<Assets<CharacterMaterial>>,
) {
    for (clone, drawn, children) in &clones {
        if !drawn.draws {
            continue;
        }
        let Some((tint, wash)) = tint_of_clone(clone) else {
            continue;
        };
        for &part in children {
            wash_part(part, tint, wash, &mut commands, &mut parts, &mut materials);
        }
    }
}

/// Each drawn placement's tint and its own replace colour onto its parts,
/// as a clone's are laid ([`wash_part`]; openspec AS.631: a barrel, a pot or
/// a crate flashing as it's hit, the FireBlaster; AS.2995: the tint the
/// scripts leave on a placement, as on a clone: level 205's push blocks
/// darkened, 208's ghost green and see-through at 200, 209's arch and tunnel
/// darkened as their clone parts are, 210's skies cross-fading at a post).
/// A part never tinted or washed stays on its model's shared material; one
/// that was goes back to neutral on its copy once its tint and wash are.
#[allow(clippy::too_many_arguments)]
fn wash_placed(
    mut commands: Commands,
    level: Option<Res<crate::level::Level>>,
    world: Res<ScriptWorld>,
    runtime: Option<Res<guacamole::scripts::ScriptRuntime>>,
    source: Option<Res<crate::hero_scripts::ScriptSource>>,
    children: Query<&Children>,
    mut parts: Query<(&mut MeshMaterial3d<CharacterMaterial>, Option<&TintedPart>)>,
    mut materials: ResMut<Assets<CharacterMaterial>>,
) {
    let (Some(level), Some(runtime), Some(unit)) = (
        level,
        runtime,
        source
            .as_deref()
            .and_then(crate::hero_scripts::ScriptSource::level_unit),
    ) else {
        return;
    };
    lay_placed(
        &level.prop_draws(),
        |object| {
            world
                .handles()
                .get(&guac_script::Obj {
                    unit,
                    index: object,
                })
                .copied()
        },
        placed_tint(&world, &runtime.vm),
        &children,
        &mut commands,
        &mut parts,
        &mut materials,
    );
}

/// A placement's tint and wash as [`wash_placed`] lays them: its actor's
/// own, as a clone's ([`guacamole::props::clone_tint`], openspec AS.2995).
fn placed_tint<'a>(
    world: &'a ScriptWorld,
    vm: &'a guac_script::Vm,
) -> impl Fn(guac_script::Handle) -> Option<(u32, Option<[f32; 4]>)> + 'a {
    move |h| guacamole::props::clone_tint(world, Some(vm), h)
}

/// [`wash_placed`]'s lay: each draw's parts tinted and washed by its
/// placement's own tint and replace colour, the placement found by its
/// object (`actor_of`) and both read off it (`tint_of`); a draw with no
/// actor is left as it is.
fn lay_placed(
    draws: &[(u32, Entity)],
    actor_of: impl Fn(u32) -> Option<guac_script::Handle>,
    tint_of: impl Fn(guac_script::Handle) -> Option<(u32, Option<[f32; 4]>)>,
    children: &Query<&Children>,
    commands: &mut Commands,
    parts: &mut Query<(&mut MeshMaterial3d<CharacterMaterial>, Option<&TintedPart>)>,
    materials: &mut Assets<CharacterMaterial>,
) {
    for &(object, draw) in draws {
        let Some(h) = actor_of(object) else {
            continue;
        };
        let Some((tint, wash)) = tint_of(h) else {
            continue;
        };
        for &part in children.get(draw).map(|c| &**c).unwrap_or_default() {
            wash_part(part, tint, wash, commands, parts, materials);
        }
    }
}

/// [`wash_part`] with no wash: `tint` onto a drawn part, a tinted part on a
/// copy of its shared material carrying it, made the first time it isn't
/// neutral and rewritten when it or the shared one's numbers move; a
/// neutral part never tinted stays on the shared one. The tests' since
/// creatures and clones lay their wash with it (openspec AS.611).
#[cfg(test)]
pub(crate) fn tint_part(
    part: Entity,
    tint: u32,
    commands: &mut Commands,
    parts: &mut Query<(&mut MeshMaterial3d<CharacterMaterial>, Option<&TintedPart>)>,
    materials: &mut Assets<CharacterMaterial>,
) {
    wash_part(part, tint, None, commands, parts, materials);
}

/// A part's tint (AH.67: a clone's parts, AH.139: a creature's) with the
/// actor's replace colour over it (openspec AS.590,
/// [`guacamole::props::replace_wash`]): the copy's replace term the wash's
/// while there is one, the shared material's (the scene's) otherwise.
pub(crate) fn wash_part(
    part: Entity,
    tint: u32,
    wash: Option<[f32; 4]>,
    commands: &mut Commands,
    parts: &mut Query<(&mut MeshMaterial3d<CharacterMaterial>, Option<&TintedPart>)>,
    materials: &mut Assets<CharacterMaterial>,
) {
    let Ok((mut material, tinted_part)) = parts.get_mut(part) else {
        return;
    };
    let shared = match tinted_part {
        Some(t) => t.shared.clone(),
        None if tint == NEUTRAL && wash.is_none() => return,
        None => material.0.clone(),
    };
    let Some(want) = materials.get(&shared).map(|m| washed(m, tint, wash)) else {
        return;
    };
    if tinted_part.is_none() {
        material.0 = materials.add(want);
        commands.entity(part).insert(TintedPart { shared });
    } else if materials.get(&material.0).is_none_or(|m| !same(m, &want))
        && let Some(mut copy) = materials.get_mut(&material.0)
    {
        *copy = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use guac_ir::model::Blend;
    use guacamole::character::key::{MaterialKey, Pass, ShaderKey};
    use guacamole::character::material::CharacterTextures;

    /// The lava's part as the disc has it: opaque, depth written, its own
    /// colour map, neutral tints.
    fn lava() -> CharacterMaterial {
        let key = MaterialKey {
            shader: ShaderKey::new(0, 0).unwrap(),
            states: StateKey::OPAQUE,
            pass: Pass::Colour,
        };
        let ir = guac_ir::shading::Material::new();
        let textures = CharacterTextures {
            colour: Some(Handle::default()),
            ..CharacterTextures::default()
        };
        CharacterMaterial::new(key, &ir, &guac_ir::shading::Scene::new(), 0.0, textures).unwrap()
    }

    /// openspec AS.631: a placement's own replace colour reaches its drawn
    /// parts, on a copy of their shared material, and goes back to neutral
    /// once its percent's at 0; a draw with no actor, or one never washed,
    /// stays on the shared material.
    #[test]
    fn a_placements_wash_reaches_its_drawn_parts() {
        use std::sync::{Arc, Mutex};
        let mut app = App::new();
        app.init_resource::<Assets<CharacterMaterial>>();
        let shared = app
            .world_mut()
            .resource_mut::<Assets<CharacterMaterial>>()
            .add(lava());
        let spawn = |app: &mut App| {
            let draw = app.world_mut().spawn_empty().id();
            let part = app
                .world_mut()
                .spawn((MeshMaterial3d(shared.clone()), ChildOf(draw)))
                .id();
            (draw, part)
        };
        let (barrel, part) = spawn(&mut app);
        let (unscripted, other) = spawn(&mut app);
        let wash: Arc<Mutex<Option<[f32; 4]>>> = Arc::new(Mutex::new(Some([1.0, 0.0, 0.0, 0.75])));
        let w = wash.clone();
        let draws = vec![(7, barrel), (8, unscripted)];
        app.add_systems(
            Update,
            move |mut commands: Commands,
                  children: Query<&Children>,
                  mut parts: Query<(
                &mut MeshMaterial3d<CharacterMaterial>,
                Option<&TintedPart>,
            )>,
                  mut materials: ResMut<Assets<CharacterMaterial>>| {
                let now = *w.lock().unwrap();
                lay_placed(
                    &draws,
                    |o| (o == 7).then_some(0x77),
                    |h| (h == 0x77).then_some((NEUTRAL, now)),
                    &children,
                    &mut commands,
                    &mut parts,
                    &mut materials,
                );
            },
        );
        let drawn = |app: &App, e: Entity| {
            let h = &app
                .world()
                .get::<MeshMaterial3d<CharacterMaterial>>(e)
                .unwrap()
                .0;
            app.world()
                .resource::<Assets<CharacterMaterial>>()
                .get(h)
                .unwrap()
                .uniform
                .replace
        };
        app.update();
        assert!(app.world().get::<TintedPart>(part).is_some(), "on a copy");
        assert_eq!(drawn(&app, part), Vec4::new(1.0, 0.0, 0.0, 0.75));
        assert!(
            app.world().get::<TintedPart>(other).is_none(),
            "no actor, untouched"
        );
        assert_eq!(drawn(&app, other), lava().uniform.replace);
        *wash.lock().unwrap() = None;
        app.update();
        assert_eq!(
            drawn(&app, part),
            lava().uniform.replace,
            "back to the shared one's"
        );
    }

    /// openspec AS.2995: a placement's own tint reaches its drawn parts as a
    /// clone's does: its colour in light (level 205's push blocks at 464646),
    /// a fade under full alpha blending the opaque part (208's ghost at 200),
    /// and back on the shared numbers once neutral again.
    #[test]
    fn a_placements_tint_reaches_its_drawn_parts() {
        use std::sync::{Arc, Mutex};
        let mut app = App::new();
        app.init_resource::<Assets<CharacterMaterial>>();
        let shared = app
            .world_mut()
            .resource_mut::<Assets<CharacterMaterial>>()
            .add(lava());
        let draw = app.world_mut().spawn_empty().id();
        let part = app
            .world_mut()
            .spawn((MeshMaterial3d(shared.clone()), ChildOf(draw)))
            .id();
        let tint = Arc::new(Mutex::new(0x4646_46FF_u32));
        let t = tint.clone();
        app.add_systems(
            Update,
            move |mut commands: Commands,
                  children: Query<&Children>,
                  mut parts: Query<(
                &mut MeshMaterial3d<CharacterMaterial>,
                Option<&TintedPart>,
            )>,
                  mut materials: ResMut<Assets<CharacterMaterial>>| {
                let now = *t.lock().unwrap();
                lay_placed(
                    &[(7, draw)],
                    |_| Some(0x77),
                    |_| Some((now, None)),
                    &children,
                    &mut commands,
                    &mut parts,
                    &mut materials,
                );
            },
        );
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
        app.update();
        let dark = drawn(&app);
        assert_eq!(dark.uniform.placement_tint, tint_of(0x4646_46FF));
        assert_eq!(dark.key.states, StateKey::OPAQUE, "full alpha stays opaque");
        *tint.lock().unwrap() = 0x55FF_7FC8;
        app.update();
        let ghost = drawn(&app);
        assert_eq!(ghost.uniform.placement_tint, tint_of(0x55FF_7FC8));
        assert_eq!(ghost.key.states.blend, Blend::Alpha, "faded");
        *tint.lock().unwrap() = NEUTRAL;
        app.update();
        let back = drawn(&app);
        assert!(same(&back, &lava()), "back on the shared numbers");
    }

    /// openspec AS.2996: what [`wash_placed`] lays is the tint the scripts
    /// left on the placement's actor in the run's world (205's push block at
    /// 464646), not the neutral one the props' path draws with.
    #[test]
    fn wash_placed_lays_the_tint_the_scripts_left() {
        use guac_formats::igz::Igz;
        use guac_formats::script::{Graph, builder};
        use guacamole::scripts::{Files, Placed, headless_handles, headless_objects};
        let block = guac_script::Obj { unit: 0, index: 7 };
        let files = Files {
            placed: vec![Placed::named(block, "Block01", None, 4)],
            ..Files::default()
        };
        let handles = headless_handles(&files);
        let h = handles[&block];
        let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        assert!(world.set_tint(h, 0x4646_46FF));
        let bytes = builder::ui_containers();
        let igz = Igz::parse(&bytes).unwrap();
        let graph = Graph::read(&igz).unwrap();
        let unit = guac_script::Unit {
            name: "global",
            role: guac_script::Role::Other,
            igz: &igz,
            graph: &graph,
        };
        let program = std::sync::Arc::new(guac_script::Program::link(&[unit]).unwrap());
        let vm = guac_script::Vm::new(program, guac_script::Config::new(guac_script::Mode::Strict));
        let mut app = App::new();
        app.init_resource::<Assets<CharacterMaterial>>();
        let shared = app
            .world_mut()
            .resource_mut::<Assets<CharacterMaterial>>()
            .add(lava());
        let draw = app.world_mut().spawn_empty().id();
        let part = app
            .world_mut()
            .spawn((MeshMaterial3d(shared.clone()), ChildOf(draw)))
            .id();
        app.insert_resource(world);
        app.add_systems(
            Update,
            move |mut commands: Commands,
                  world: Res<ScriptWorld>,
                  children: Query<&Children>,
                  mut parts: Query<(
                &mut MeshMaterial3d<CharacterMaterial>,
                Option<&TintedPart>,
            )>,
                  mut materials: ResMut<Assets<CharacterMaterial>>| {
                lay_placed(
                    &[(block.index, draw)],
                    |o| (o == block.index).then_some(h),
                    placed_tint(&world, &vm),
                    &children,
                    &mut commands,
                    &mut parts,
                    &mut materials,
                );
            },
        );
        app.update();
        let m = &app
            .world()
            .get::<MeshMaterial3d<CharacterMaterial>>(part)
            .unwrap()
            .0;
        let drawn = app
            .world()
            .resource::<Assets<CharacterMaterial>>()
            .get(m)
            .unwrap()
            .clone();
        assert_eq!(drawn.uniform.placement_tint, tint_of(0x4646_46FF));
    }

    /// AG.24: the level-up's ring, a warp, keeps its states (its
    /// pipeline, the census's) under a fading tint; its tint still lands.
    #[test]
    fn a_warps_copy_keeps_its_states_under_a_fade() {
        let mut ring = lava();
        ring.key.pass = Pass::Warp;
        let fading = tinted(&ring, 0x8080_8053);
        assert_eq!(fading.key, ring.key, "unfaded");
        assert_eq!(fading.uniform.placement_tint.w, 83.0 / 255.0);
        let mut grass = lava();
        grass.key.pass = Pass::Grass;
        assert_eq!(tinted(&grass, 0x8080_8053).key, grass.key);
    }

    #[test]
    fn a_tint_reaches_the_uniform_in_light_and_fades_an_opaque_part() {
        let shared = lava();
        assert_eq!(
            tint_of(NEUTRAL),
            Vec4::new(128.0, 128.0, 128.0, 255.0) / 255.0
        );
        // AH.54's first blob five records in: alpha 83, the part blends.
        let coming = tinted(&shared, 0x8080_8053);
        assert_eq!(
            coming.uniform.placement_tint,
            Vec4::new(128.0, 128.0, 128.0, 83.0) / 255.0
        );
        assert_eq!(coming.key.states.blend, Blend::Alpha);
        assert!(coming.key.states.depth_write, "its own depth write kept");
        // Going black: full alpha, opaque again, the colour down in light.
        let black = tinted(&shared, 0x2214_14FF);
        assert_eq!(black.key.states, StateKey::OPAQUE);
        assert_eq!(
            black.uniform.placement_tint,
            Vec4::from_array(remaster::tint_in_light([34, 20, 20, 255]))
        );
        assert!(black.uniform.placement_tint.x < 0.25 * 34.0 / 255.0);
        // Everything else is the shared material's.
        let mut back = black.clone();
        back.uniform.placement_tint = shared.uniform.placement_tint;
        assert!(same(&back, &shared));
        // A part that blends already keeps its own blend.
        let mut added = shared.clone();
        added.key.states.blend = Blend::Additive;
        assert_eq!(
            tinted(&added, 0x8080_8000).key.states.blend,
            Blend::Additive
        );
    }

    /// The tints a test hands the parts, by clone.
    #[derive(Resource, Default)]
    struct Tints(std::collections::HashMap<Entity, (u32, Option<[f32; 4]>)>);

    fn tint_from_test(
        tints: Res<Tints>,
        commands: Commands,
        clones: Query<(Entity, &CloneDrawn, &Children), With<ScriptClone>>,
        parts: Query<(&mut MeshMaterial3d<CharacterMaterial>, Option<&TintedPart>)>,
        materials: ResMut<Assets<CharacterMaterial>>,
    ) {
        tint_parts(
            |e| tints.0.get(&e).copied(),
            commands,
            clones,
            parts,
            materials,
        );
    }

    /// A clone's tint as the scripts leave it reaches what draws its parts:
    /// a neutral one on the shared material, a tinted one on a copy of its
    /// own carrying the tint and faded while its alpha's under full, kept
    /// and rewritten as the tint moves; the shared material untouched, and a
    /// clone that draws nothing left alone.
    #[test]
    fn a_clones_tint_and_alpha_reach_what_draws_its_parts() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<CharacterMaterial>>()
            .init_resource::<Tints>()
            .add_systems(PostUpdate, tint_from_test);
        let shared = app
            .world_mut()
            .resource_mut::<Assets<CharacterMaterial>>()
            .add(lava());
        let mut spawn = |draws: bool| {
            let clone = app
                .world_mut()
                .spawn((
                    ScriptClone(guac_script::Value::Int(1)),
                    CloneDrawn {
                        draws,
                        attack: true,
                    },
                ))
                .id();
            let part = app
                .world_mut()
                .spawn((MeshMaterial3d(shared.clone()), ChildOf(clone)))
                .id();
            (clone, part)
        };
        let (clone, part) = spawn(true);
        let (hidden, hidden_part) = spawn(false);
        let set_tint = |app: &mut App, tint: u32| {
            let mut tints = app.world_mut().resource_mut::<Tints>();
            tints.0.insert(clone, (tint, None));
            tints.0.insert(hidden, (tint, None));
            app.update();
        };
        let drawn = |app: &App, part: Entity| {
            let handle = &app
                .world()
                .entity(part)
                .get::<MeshMaterial3d<CharacterMaterial>>()
                .unwrap()
                .0;
            let m = app
                .world()
                .resource::<Assets<CharacterMaterial>>()
                .get(handle)
                .unwrap();
            (handle.clone(), m.uniform.placement_tint, m.key.states.blend)
        };
        let n = |c: f32| c / 255.0;
        set_tint(&mut app, NEUTRAL);
        assert_eq!(drawn(&app, part).0, shared, "neutral: the shared material");

        set_tint(&mut app, 0x8080_8000);
        let (copy, t, blend) = drawn(&app, part);
        assert_ne!(copy, shared);
        assert_eq!(
            (t.w, blend),
            (0.0, Blend::Alpha),
            "comes in unseen, blending"
        );
        assert_eq!(
            app.world().entity(part).get::<TintedPart>(),
            Some(&TintedPart {
                shared: shared.clone()
            })
        );
        assert_eq!(
            drawn(&app, hidden_part).0,
            shared,
            "a hidden clone's left alone"
        );
        set_tint(&mut app, 0x8080_80A8);
        assert_eq!(
            drawn(&app, part),
            (
                copy.clone(),
                Vec4::new(n(128.0), n(128.0), n(128.0), n(168.0)),
                Blend::Alpha
            )
        );
        set_tint(&mut app, 0x2214_14FF);
        assert_eq!(
            drawn(&app, part),
            (copy, tint_of(0x2214_14FF), Blend::Opaque),
            "gone black on the same copy, opaque again"
        );
        let shared_now = app
            .world()
            .resource::<Assets<CharacterMaterial>>()
            .get(&shared)
            .unwrap()
            .clone();
        assert_eq!(shared_now.uniform.placement_tint, tint_of(NEUTRAL));
        assert_eq!(shared_now.key.states, StateKey::OPAQUE);
        // openspec AS.590: a wash lands on the copy's replace term, even at
        // a neutral tint, and goes back to the shared one's with it.
        let replace = |app: &App| {
            let handle = &app
                .world()
                .entity(part)
                .get::<MeshMaterial3d<CharacterMaterial>>()
                .unwrap()
                .0;
            let m = app.world().resource::<Assets<CharacterMaterial>>();
            m.get(handle).unwrap().uniform.replace
        };
        let wash = [1.0, 0.2, 0.0, 0.6];
        app.world_mut()
            .resource_mut::<Tints>()
            .0
            .insert(clone, (NEUTRAL, Some(wash)));
        app.update();
        assert_eq!(replace(&app), Vec4::from_array(wash), "washed");
        set_tint(&mut app, NEUTRAL);
        assert_eq!(
            replace(&app),
            shared_now.uniform.replace,
            "the scene's again"
        );
    }
}
