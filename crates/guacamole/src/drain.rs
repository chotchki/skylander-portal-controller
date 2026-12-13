//! The view drained of colour (openspec AS.2847): the viewport's black and
//! white effect as the scripts leave it ([`guacamole::viewport::drain`],
//! level 210's flat world at 60 % and each switch post's slide to 0), laid
//! on the level camera as its colour grading's saturation after the tone
//! map, 1 - drain: a blend toward the picture's luminance (BT.709), the
//! level's view alone. The TV's UI (the HUD, the join code) draws over the
//! level's output, not through its camera, so it keeps its colour. At 0 the
//! saturation is 1, which the tone map's blend leaves exact: a level that
//! never sets the effect draws as it did, at no cost (the tone map runs
//! anyway). What the original drains (the whole frame or the world without
//! its heroes) and by what curve is unread: no recording of 210 exists
//! (stand-in ledger: `black-and-white`).

use bevy::prelude::*;
use bevy::render::view::ColorGrading;
use guacamole::scripts::ScriptRuntime;

use crate::level::LevelCamera;
use crate::play::{Play, PlaySystems};

/// Reads the drain off the run after the level's step, then lays it on the
/// level's camera.
pub(crate) struct DrainPlugin;

impl Plugin for DrainPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Drain>()
            .add_systems(Update, (read_drain, drain_view).chain().after(PlaySystems));
    }
}

/// How far the level's view is drained, 0 in full colour to 1 grey, this
/// frame: none outside a started level.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Drain(pub f32);

fn read_drain(
    play: Option<Res<Play>>,
    runtime: Option<Res<ScriptRuntime>>,
    mut drain: ResMut<Drain>,
) {
    let now = match (play.as_deref(), runtime.as_deref()) {
        (Some(p), Some(rt)) if p.started() => guacamole::viewport::drain(&rt.vm),
        _ => 0.0,
    };
    if drain.0 != now {
        drain.0 = now;
    }
}

/// Saturation for a drain: 1 full colour, 0 grey, held to that range.
pub(crate) fn saturation(drain: f32) -> f32 {
    1.0 - drain.clamp(0.0, 1.0)
}

fn drain_view(
    drain: Res<Drain>,
    mut cameras: Query<&mut ColorGrading, With<LevelCamera>>,
    bare: Query<Entity, (With<LevelCamera>, Without<ColorGrading>)>,
    mut commands: Commands,
) {
    let want = saturation(drain.0);
    for e in &bare {
        if want != 1.0 {
            let mut grading = ColorGrading::default();
            grading.global.post_saturation = want;
            commands.entity(e).insert(grading);
        }
    }
    for mut grading in &mut cameras {
        if grading.global.post_saturation != want {
            grading.global.post_saturation = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(drain: f32) -> App {
        let mut app = App::new();
        app.insert_resource(Drain(drain));
        app.add_systems(Update, drain_view);
        app
    }

    fn saturations(app: &mut App) -> Vec<Option<f32>> {
        let mut q = app
            .world_mut()
            .query_filtered::<Option<&ColorGrading>, With<LevelCamera>>();
        q.iter(app.world())
            .map(|g| g.map(|g| g.global.post_saturation))
            .collect()
    }

    /// openspec AS.2847: the drain reaches the level camera's saturation as
    /// it moves (60 % drains to 0.4, the post's slide back to full), and a
    /// camera never drained keeps no grading of its own.
    #[test]
    fn the_drain_reaches_the_level_cameras_saturation() {
        let mut app = app(0.0);
        app.world_mut().spawn(LevelCamera);
        app.update();
        assert_eq!(saturations(&mut app), vec![None], "never drained");
        app.world_mut().resource_mut::<Drain>().0 = 0.6;
        app.update();
        app.update();
        let s = saturations(&mut app)[0].unwrap();
        assert!((s - 0.4).abs() < 1e-6, "{s}");
        app.world_mut().resource_mut::<Drain>().0 = 0.3;
        app.update();
        let s = saturations(&mut app)[0].unwrap();
        assert!((s - 0.7).abs() < 1e-6, "{s}");
        app.world_mut().resource_mut::<Drain>().0 = 0.0;
        app.update();
        assert_eq!(saturations(&mut app), vec![Some(1.0)], "back to full");
    }

    /// Only the level's camera drains: another camera (the TV's own, over
    /// which the HUD and the join code draw) keeps none.
    #[test]
    fn only_the_level_camera_drains() {
        let mut app = app(0.6);
        let tv = app.world_mut().spawn(Camera3d::default()).id();
        app.world_mut().spawn(LevelCamera);
        app.update();
        app.update();
        assert!(app.world().get::<ColorGrading>(tv).is_none());
    }

    /// No level started, no drain, whatever the run holds.
    #[test]
    fn no_level_no_drain() {
        let mut app = App::new();
        app.insert_resource(Drain(0.6));
        app.add_systems(Update, read_drain);
        app.update();
        assert_eq!(app.world().resource::<Drain>().0, 0.0);
    }

    /// openspec AS.2996: the plugin's two systems over a started level and
    /// a run whose scripts left the effect's level at 60: the drain read off
    /// the VM reaches the level camera as a saturation of 0.4.
    #[test]
    fn the_runs_drain_reaches_the_camera_through_the_plugin() {
        use guac_formats::igz::Igz;
        use guac_formats::script::{Graph, builder};
        use guac_script::{Config, Generator, MemberId, Mode, Role, Unit, Value, Vm};
        let bytes = builder::ui_containers();
        let igz = Igz::parse(&bytes).unwrap();
        let graph = Graph::read(&igz).unwrap();
        let unit = Unit {
            name: "global",
            role: Role::Other,
            igz: &igz,
            graph: &graph,
        };
        let program = std::sync::Arc::new(guac_script::Program::link(&[unit]).unwrap());
        let mut vm = Vm::new(program, Config::new(Mode::Strict));
        vm.set_value_cell_beneath(
            MemberId::named("viewportinfo", "black and white effect"),
            MemberId::named("viewportblackandwhiteeffectinfo", "level"),
            Value::Float(60.0),
        );
        let mut app = App::new();
        app.add_plugins(DrainPlugin);
        let camera = app.world_mut().spawn(LevelCamera).id();
        app.insert_resource(Play::started_for_tests(camera));
        app.insert_resource(ScriptRuntime {
            vm,
            generator: Generator::seeded(1),
            player_loop: Default::default(),
            steps: 0,
            stopped: Vec::new(),
            entry_stopped: None,
        });
        app.update();
        app.update();
        let s = app
            .world()
            .get::<ColorGrading>(camera)
            .expect("drained")
            .global
            .post_saturation;
        assert!((s - 0.4).abs() < 1e-6, "{s}");
    }

    #[test]
    fn saturation_is_one_minus_the_drain_held_to_0_1() {
        assert_eq!(saturation(0.0), 1.0);
        assert!((saturation(0.6) - 0.4).abs() < 1e-6);
        assert_eq!(saturation(1.5), 0.0);
        assert_eq!(saturation(-1.0), 1.0);
    }
}
