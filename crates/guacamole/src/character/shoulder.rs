//! The remaster's output curve (openspec AS.3384): the original's own output
//! below a knee, and above it a shoulder that keeps the hue, in place of
//! Bevy's tonemapper (the camera's is `Tonemapping::Linear`,
//! [`super::remaster::TONEMAPPING`]).
//!
//! The original writes its stored arithmetic straight to the screen, so
//! a frame of ours whose linear values are the original's in linear light
//! matches it only through no curve at all: TonyMcMapface (AE.12 to
//! AS.3384) darkened and greyed every bright colour, 208's sunlit snow
//! from 205 to 172 and its sky's blue from 221 to 188. Past full the
//! original clips each channel, which turns Eruptor's orange lava yellow;
//! the remaster-look spec keeps it orange. So a pixel whose largest channel
//! is under [`KNEE`] passes as it is, and one over it is scaled down as a
//! whole, its largest channel eased toward 1 without reaching it
//! ([`shoulder`]), so no colour changes hue running past full. The knee is
//! ours (stand-in ledger: `shoulder`).
//!
//! The pass ([`shoulder.wesl`](shoulder.wesl)) runs on every camera
//! carrying [`Shoulder`] (each remaster camera, [`super::remaster::camera`])
//! after the game's glow has added back and before Bevy's tonemapping step.

use bevy::app::{App, Plugin};
use bevy::asset::{AssetServer, Handle, embedded_asset};
use bevy::camera::Hdr;
use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::ecs::prelude::*;
use bevy::ecs::query::QueryItem;
use bevy::render::camera::ExtractedCamera;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::render_resource::binding_types::texture_2d;
use bevy::render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedRenderPipelineId,
    ColorTargetState, ColorWrites, FragmentState, Operations, PipelineCache,
    RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, ShaderStages,
    TextureFormat, TextureSampleType,
};
use bevy::render::renderer::{RenderContext, ViewQuery};
use bevy::render::sync_component::SyncComponent;
use bevy::render::view::ViewTarget;
use bevy::render::{RenderApp, RenderStartup};
use bevy::shader::Shader;

/// The shader, embedded by [`ShoulderPlugin`].
pub const SHADER: &str = "embedded://guacamole/character/shoulder.wesl";

/// The largest channel, linear, up to which a pixel passes as it is: 0.8,
/// an sRGB code of 231, over every level's lit ground and sky the original's
/// frames show (208's sunlit snow peaks at 238, 0.855, which the shoulder
/// takes one code down). A look choice (stand-in ledger: `shoulder`).
pub const KNEE: f32 = 0.8;

/// The frame the pass reads and writes: the remaster's HDR main texture.
const FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// A linear colour through the curve: as it is while its largest channel
/// is at most [`KNEE`], else scaled as a whole so that channel reads
/// `KNEE + (1 - KNEE)(1 - e^(-(m - KNEE)/(1 - KNEE)))`, which leaves the
/// knee at slope 1 and never reaches 1. Negative channels count as 0.
pub fn shoulder(rgb: [f32; 3]) -> [f32; 3] {
    let c = rgb.map(|x| x.max(0.0));
    let m = c[0].max(c[1]).max(c[2]);
    if m <= KNEE {
        return c;
    }
    let span = 1.0 - KNEE;
    let eased = KNEE + span * (1.0 - (-(m - KNEE) / span).exp());
    c.map(|x| x * eased / m)
}

/// On an HDR remaster camera: run [`shoulder`] over its frame.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Shoulder;

impl SyncComponent<RenderApp> for Shoulder {
    type Target = Self;
}

impl ExtractComponent<RenderApp> for Shoulder {
    type QueryData = &'static Self;
    type QueryFilter = With<Hdr>;
    type Out = Self;

    fn extract_component(s: QueryItem<'_, '_, Self::QueryData>) -> Option<Self> {
        Some(*s)
    }
}

/// Registers [`Shoulder`] and runs the pass on every camera that has it.
pub struct ShoulderPlugin;

impl Plugin for ShoulderPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shoulder.wesl");
        app.add_plugins(ExtractComponentPlugin::<Shoulder>::default());
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, init_pipeline)
            .add_systems(
                Core3d,
                shoulder_pass
                    .after(super::glow::GlowChain)
                    .before(tonemapping)
                    .in_set(Core3dSystems::PostProcess),
            );
    }
}

#[derive(Resource)]
struct ShoulderPipeline {
    layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
}

fn init_pipeline(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>,
    pipeline_cache: Res<PipelineCache>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "shoulder_bind_group_layout",
        &BindGroupLayoutEntries::single(
            ShaderStages::FRAGMENT,
            texture_2d(TextureSampleType::Float { filterable: false }),
        ),
    );
    let shader: Handle<Shader> = asset_server.load(SHADER);
    let id = pipeline_cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("shoulder".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader,
            entry_point: Some("shoulder".into()),
            targets: vec![Some(ColorTargetState {
                format: FORMAT,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
            ..Default::default()
        }),
        ..Default::default()
    });
    commands.insert_resource(ShoulderPipeline { layout, id });
}

fn shoulder_pass(
    view: ViewQuery<(&ExtractedCamera, &ViewTarget), With<Shoulder>>,
    pipeline: Option<Res<ShoulderPipeline>>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (camera, target) = view.into_inner();
    let Some(pipeline) = pipeline else { return };
    if !camera.hdr || target.main_texture_format() != FORMAT {
        return;
    }
    let Some(render) = pipeline_cache.get_render_pipeline(pipeline.id) else {
        return;
    };
    let layout = pipeline_cache.get_bind_group_layout(&pipeline.layout);
    let write = target.post_process_write();
    let group = ctx.render_device().create_bind_group(
        "shoulder",
        &layout,
        &BindGroupEntries::single(write.source),
    );
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("shoulder"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: write.destination,
                depth_slice: None,
                resolve_target: None,
                ops: Operations::default(),
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    pass.set_pipeline(render);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hue_ratio(c: [f32; 3]) -> [f32; 2] {
        [c[1] / c[0], c[2] / c[0]]
    }

    /// Under the knee a colour passes untouched: the original's frame is its
    /// stored arithmetic with no curve, which 208's sky and snow match only
    /// so (AS.3384's pixels).
    #[test]
    fn under_the_knee_a_colour_passes_as_it_is() {
        for c in [
            [0.0, 0.0, 0.0],
            [0.18, 0.18, 0.18],
            [0.16, 0.17, 0.75],
            [0.8, 0.3, 0.1],
        ] {
            assert_eq!(shoulder(c), c, "{c:?}");
        }
        assert_eq!(shoulder([-0.2, 0.5, 0.1]), [0.0, 0.5, 0.1]);
    }

    /// Past the knee the largest channel eases toward 1 and never reaches
    /// it, and every channel scales alike: the lava stays orange, never
    /// running to full red and green (the remaster-look spec).
    #[test]
    fn past_the_knee_the_hue_stays_and_full_is_never_reached() {
        let lava = [3.0, 0.9, 0.05];
        let out = shoulder(lava);
        assert!(out[0] < 1.0 && out[0] > 0.97, "{out:?}");
        let (a, b) = (hue_ratio(lava), hue_ratio(out));
        assert!(
            (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6,
            "{out:?}"
        );
        // Rises with the input, at slope 1 at the knee.
        let mut last = KNEE;
        for k in 1..25 {
            let m = KNEE + k as f32 * 0.05;
            let y = shoulder([m, 0.0, 0.0])[0];
            assert!(y > last && y < 1.0, "{m}: {y}");
            last = y;
        }
        let slope = (shoulder([KNEE + 1e-3, 0.0, 0.0])[0] - KNEE) / 1e-3;
        assert!((slope - 1.0).abs() < 0.01, "{slope}");
        // 208's sunlit snow, 0.855 at its largest, moves under one sRGB code.
        let snow = shoulder([0.70, 0.66, 0.855]);
        assert!((snow[2] - 0.855).abs() < 0.01, "{snow:?}");
    }

    /// The shader's knee is this one.
    #[test]
    fn the_shader_takes_the_same_knee() {
        let wesl = include_str!("shoulder.wesl");
        let line = format!("const KNEE: f32 = {KNEE:?};");
        assert!(wesl.contains(&line), "{line}");
    }
}
