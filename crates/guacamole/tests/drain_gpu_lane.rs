// Bevy system signatures trip both by design.
#![allow(clippy::type_complexity, clippy::too_many_arguments)]
//! The drain on the GPU (openspec AS.2847): the level camera's colour
//! grading as `drain.rs` lays it, the tone map's post saturation, on the
//! remaster's own camera (`character::remaster::camera`: HDR, 4x MSAA,
//! TonyMcMapface) over six unlit coloured quads into an 8-bit sRGB target.
//! Four cameras draw the same quads: one with no grading of its own (every
//! level today), one at saturation 1 (a drain back at 0), one at 0.4 (210's
//! flat world, 60 % drained) and one at 0. The first two must match byte
//! for byte; each colour's spread (its largest linear channel less its
//! smallest) shrinks by the saturation at 0.4, and at 0 every pixel is grey.
//!
//! `cargo test -p guacamole --release --test drain_gpu_lane -- --ignored --nocapture`

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::app::ScheduleRunnerPlugin;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{
    ClearColorConfig, OrthographicProjection, Projection, RenderTarget, ScalingMode,
};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::ColorGrading;
use bevy::render::view::window::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use guacamole::character::remaster;

const SIZE: u32 = 96;
const MAX_WAIT: Duration = Duration::from_secs(180);
const EVERY: u32 = 10;
const SETTLED: u32 = 3;
/// Every level today (no grading), a drain back at 0, 210's flat world (60 %
/// drained) and a drain at full.
const CASES: [Option<f32>; 4] = [None, Some(1.0), Some(0.4), Some(0.0)];
/// The quads' colours, linear, under the tone map's knee.
const COLOURS: [[f32; 3]; 6] = [
    [0.60, 0.05, 0.05],
    [0.05, 0.45, 0.08],
    [0.06, 0.10, 0.55],
    [0.50, 0.40, 0.04],
    [0.30, 0.05, 0.40],
    [0.04, 0.35, 0.40],
];

#[derive(Resource, Default, Clone)]
struct Targets(Vec<Handle<Image>>);

type Shots = Arc<Mutex<Vec<Option<Vec<[u8; 4]>>>>>;

#[derive(Resource, Default, Clone)]
struct Captured(Shots);

#[derive(Resource, Default, Clone)]
struct Outcome(Arc<Mutex<Option<Result<Vec<Vec<[u8; 4]>>, String>>>>);

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut targets: ResMut<Targets>,
) {
    let quad = meshes.add(Rectangle::new(SIZE as f32 / 3.0, SIZE as f32 / 2.0));
    for (n, saturation) in CASES.iter().enumerate() {
        let layer = n + 1;
        for (i, c) in COLOURS.iter().enumerate() {
            let x = (i % 3) as f32 * SIZE as f32 / 3.0 - SIZE as f32 / 3.0;
            let y = if i < 3 {
                SIZE as f32 / 4.0
            } else {
                -(SIZE as f32) / 4.0
            };
            commands.spawn((
                Mesh3d(quad.clone()),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::linear_rgb(c[0], c[1], c[2]),
                    unlit: true,
                    ..default()
                })),
                Transform::from_xyz(x, y, -10.0),
                RenderLayers::layer(layer),
            ));
        }
        let mut target = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
        target.asset_usage = RenderAssetUsages::default();
        let handle = images.add(target);
        let camera = commands
            .spawn((
                remaster::camera(),
                Camera {
                    clear_color: ClearColorConfig::Custom(Color::BLACK),
                    ..default()
                },
                RenderTarget::Image(handle.clone().into()),
                Projection::Orthographic(OrthographicProjection {
                    scaling_mode: ScalingMode::Fixed {
                        width: SIZE as f32,
                        height: SIZE as f32,
                    },
                    near: 0.0,
                    far: 100.0,
                    ..OrthographicProjection::default_3d()
                }),
                Transform::IDENTITY,
                RenderLayers::layer(layer),
            ))
            .id();
        if let Some(s) = saturation {
            let mut grading = ColorGrading::default();
            grading.global.post_saturation = *s;
            commands.entity(camera).insert(grading);
        }
        targets.0.push(handle);
    }
}

fn capture(
    mut commands: Commands,
    targets: Res<Targets>,
    captured: Res<Captured>,
    outcome: Res<Outcome>,
    mut frame: Local<u32>,
    mut started: Local<Option<Instant>>,
    mut previous: Local<Option<Vec<Vec<[u8; 4]>>>>,
    mut agreeing: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    *frame += 1;
    let started = *started.get_or_insert_with(Instant::now);
    let done = {
        let c = captured.0.lock().unwrap();
        !c.is_empty() && c.iter().all(Option::is_some)
    };
    if done {
        let shots: Vec<Vec<[u8; 4]>> = std::mem::take(&mut *captured.0.lock().unwrap())
            .into_iter()
            .map(Option::unwrap)
            .collect();
        // Ready once every target shows its quads (some pixel not black)
        // and the captures agree.
        let drawn = shots
            .iter()
            .all(|s| s.iter().filter(|p| p[..3] != [0, 0, 0]).count() > s.len() / 2);
        let stable = previous.as_ref() == Some(&shots);
        *agreeing = if stable { *agreeing + 1 } else { 0 };
        if drawn && *agreeing >= SETTLED {
            *outcome.0.lock().unwrap() = Some(Ok(shots));
            exit.write(AppExit::Success);
            return;
        }
        *previous = Some(shots);
    }
    if started.elapsed() > MAX_WAIT {
        *outcome.0.lock().unwrap() = Some(Err(format!(
            "not drawn after {MAX_WAIT:?} ({} frames)",
            *frame
        )));
        exit.write(AppExit::error());
        return;
    }
    if (*frame).is_multiple_of(EVERY) && captured.0.lock().unwrap().is_empty() {
        *captured.0.lock().unwrap() = vec![None; targets.0.len()];
        for (i, handle) in targets.0.iter().enumerate() {
            let store = captured.0.clone();
            commands.spawn(Screenshot::image(handle.clone())).observe(
                move |c: On<ScreenshotCaptured>| {
                    let data = c.image.data.as_ref().expect("pixels");
                    let px: Vec<[u8; 4]> = data.as_chunks::<4>().0.to_vec();
                    store.lock().unwrap()[i] = Some(px);
                },
            );
        }
    }
}

fn render() -> Vec<Vec<[u8; 4]>> {
    let outcome = Outcome::default();
    let mut app = App::new();
    app.add_plugins((
        DefaultPlugins
            .set(LogPlugin {
                filter: "wgpu=error,naga=warn,bevy_render=warn".into(),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .disable::<WinitPlugin>(),
        ScheduleRunnerPlugin::run_loop(Duration::from_millis(1)),
    ))
    .insert_resource(Targets::default())
    .insert_resource(Captured::default())
    .insert_resource(outcome.clone())
    .add_systems(Startup, setup)
    .add_systems(Update, capture);
    app.run();
    outcome
        .0
        .lock()
        .unwrap()
        .take()
        .expect("an outcome")
        .expect("every camera drew")
}

fn linear(code: u8) -> f64 {
    let e = f64::from(code) / 255.0;
    if e <= 0.04045 {
        e / 12.92
    } else {
        ((e + 0.055) / 1.055).powf(2.4)
    }
}

/// A pixel's spread in linear light, where the tone map's saturation blend
/// scales it by exactly the saturation (before 8-bit rounding).
fn spread(p: &[u8; 4]) -> f64 {
    let c = [linear(p[0]), linear(p[1]), linear(p[2])];
    c.iter().cloned().fold(f64::MIN, f64::max) - c.iter().cloned().fold(f64::MAX, f64::min)
}

#[test]
#[ignore = "needs the GPU"]
fn the_drain_greys_the_level_view_and_draws_nothing_at_zero() {
    let shots = render();
    let (none, one, part, grey) = (&shots[0], &shots[1], &shots[2], &shots[3]);
    assert_eq!(none.len(), (SIZE * SIZE) as usize);
    assert!(
        none == one,
        "saturation 1 draws byte for byte what no grading draws"
    );
    let lit: Vec<usize> = (0..none.len())
        .filter(|&i| spread(&none[i]) > 0.05)
        .collect();
    assert!(
        lit.len() > none.len() / 2,
        "the quads cover the frame: {}",
        lit.len()
    );
    let mean =
        |s: &Vec<[u8; 4]>| lit.iter().map(|&i| spread(&s[i])).sum::<f64>() / lit.len() as f64;
    let (full, drained, gone) = (mean(none), mean(part), mean(grey));
    let ratio = drained / full;
    println!("mean spread full {full:.4}, at 0.4 {drained:.4} (ratio {ratio:.3}), at 0 {gone:.5}");
    assert!(
        (ratio - 0.4).abs() < 0.03,
        "60 % drained keeps 0.4 of the colour: {ratio}"
    );
    assert!(
        grey.iter()
            .all(|p| p[0].abs_diff(p[1]) <= 1 && p[1].abs_diff(p[2]) <= 1),
        "fully drained is grey"
    );
}
