//! The remaster (openspec AE.12, design decision 12; chotchki, 2026-10-18:
//! "let's do the modern bevy look, I'll decide later if there are lighting
//! issues with it"): the character-shading spec worked in linear light,
//! drawn at high dynamic range, through the original's own output below a
//! knee and a hue-keeping shoulder above it ([`super::shoulder`], AS.3384;
//! TonyMcMapface until then). The one
//! place that says what the remaster decodes and how its camera draws, so
//! `hero_view`, the GPU lanes and the turntable (AE.13) can't drift apart.
//!
//! What's decoded and what isn't (the remaster-look spec's decoding
//! requirement):
//! - colours the disc stores encoded for display: the lights' ambient,
//!   diffuse and specular and the fog's, each held as `Srgba::rgb_u8` and
//!   converted with `LinearRgba::from` ([`linear`], [`light`]); the colour,
//!   spec and rim maps and the other
//!   layers' colour maps, sampled through `*UnormSrgb` views so the hardware
//!   decodes before it filters ([`is_srgb`], [`texture`]);
//! - as stored: the replace colour, which the shader mixes on stored
//!   values as the original does ([`replace`], AS.614); normal maps
//!   (`Unorm`), a level's gloss map, which is a
//!   weight ([`samples_srgb`], AG.22), and tints and vertex colours, which
//!   are multipliers centred on half grey (×4·tint·material tint,
//!   ×2·vertex colour), not colours ([`tint`]): decoded, a neutral tint's
//!   0.216 would scale every part by 4 · 0.216² = 0.186 instead of 1.0079.
//!   Twice the vertex colour goes into linear light after the doubling, at
//!   [`LIGHT_POWER`] (AS.3384, AG.291's rule): half grey stays 1, and a
//!   level's baked shading and colour keep the original's depth (208's sky
//!   at (112, 117, 231) in the original's frame reads (109, 115, 227) so,
//!   (142, 156, 221) as stored).
//!   Weights, exponents, alpha references and fog distances are numbers.
//! - a level's rim that multiplies (AG.79): its map decoded as the other
//!   colour maps are, and its strength raised to 2.2 ([`in_light`]), so
//!   colour × map × strength on stored values comes out as the decoded
//!   product: a grey of one over the strength stays neutral and the map's
//!   highlights keep their reach (the coins' bronze, 2 · 0.82 stored at its
//!   middle, multiplies by 2.9 in linear light, not 1.6 as stored or 1.3 as
//!   decoded at strength 2). A character's rim keeps its strength (AG.95).
//! - the directional sum (AG.286): the lights' ambient and diffuse added on
//!   stored values ([`stored`]) and twice the sum raised to 2.2 before it
//!   multiplies the decoded colour map, since the original multiplies its
//!   stored colour by 2·Σ(ambient + diffuse·facing). Decoding each term
//!   first drew every lit part at about 0.55 of the original's brightness
//!   facing the key light; the decoded copies stay for the additive terms
//!   (the unlit relief and specular), so an unlit part (Eruptor's) is as
//!   AE.12 checked it.
//!
//! The camera ([`camera`]) is HDR (an `Rgba16Float` main texture) with 4x
//! MSAA, the shoulder ([`super::shoulder::Shoulder`]) and no Bevy
//! tonemapper into an 8-bit sRGB image ([`target`]). No exposure lift: the
//! material reads neither Bevy's `Exposure` nor a scale of its own, so its
//! linear result reaches the curve at scale 1, which AE.12's GPU lane
//! checks with the curve off. The game's glow ([`super::glow`]) runs on the
//! linear frame before the curve. Debanding dither is off, so a frame repeats byte for byte and
//! the measured look is the one drawn.

use bevy::asset::RenderAssetUsages;
use bevy::camera::{Camera3d, Hdr};
use bevy::color::{LinearRgba, Srgba};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::image::{
    CompressedImageFormats, Image, ImageAddressMode, ImageFilterMode, ImageSampler,
    ImageSamplerDescriptor, ImageType, TextureError,
};
use bevy::math::UVec2;
use bevy::pbr::ScreenSpaceTransmission;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::Msaa;
use guac_ir::model::{Filter, Material, Sampler, TextureRole, Wrap};
use guac_ir::shading::{DirectionalLight, Scene};

use super::key::bit;
use super::shoulder::Shoulder;

/// Bevy's tonemapper on a remaster camera: linear, no curve, the shoulder
/// ([`super::shoulder`]) being the curve (AS.3384). Open question 1's (d),
/// TonyMcMapface, darkened and greyed every bright colour against the
/// original's frames: 208's sunlit snow 172 where the original's reads 218.
/// Not `None`: that skips Bevy's pass and the colour grading in it, which
/// is how the drain greys a level (`drain.rs`, AS.2847).
pub const TONEMAPPING: Tonemapping = Tonemapping::Linear;
/// What the camera draws into: 8-bit sRGB, which a card shows as it is.
pub const TARGET_FORMAT: TextureFormat = TextureFormat::Rgba8UnormSrgb;
pub const MSAA: Msaa = Msaa::Sample4;

/// A colour the disc stores encoded for display, in linear light.
pub fn linear(code: [u8; 3]) -> [f32; 3] {
    let l = LinearRgba::from(Srgba::rgb_u8(code[0], code[1], code[2]));
    [l.red, l.green, l.blue]
}

/// A directional light from the codes the disc stores: its three colours
/// decoded for the additive terms, its ambient and diffuse also kept as
/// stored for the directional sum ([`stored`], AG.286), its way of travel
/// (unit length, the space the shader lights in) as given.
pub fn light(
    travel: [f32; 3],
    ambient: [u8; 3],
    diffuse: [u8; 3],
    specular: [u8; 3],
) -> DirectionalLight {
    DirectionalLight {
        travel,
        ambient: linear(ambient),
        diffuse: linear(diffuse),
        specular: linear(specular),
        ambient_stored: stored(ambient),
        diffuse_stored: stored(diffuse),
    }
}

/// A colour code as stored, over 255, never decoded: what the directional
/// sum adds (openspec AG.286). The original adds its lights' ambient and
/// diffuse on stored values and the sum multiplies the colour, so the sum
/// goes into linear light at [`LIGHT_POWER`] once it's added up, as a
/// multiplying rim's strength does ([`in_light`]).
pub fn stored(code: [u8; 3]) -> [f32; 3] {
    code.map(|c| f32::from(c) / 255.0)
}

/// A scene in the remaster's working space: the spec's defaults with the
/// directional sum taken into linear light ([`LIGHT_POWER`], AG.286). Every
/// scene the TV draws a lit part in starts here.
pub fn scene() -> Scene {
    Scene {
        light_power: LIGHT_POWER,
        ..Scene::new()
    }
}

/// The replace colour as stored, its amount (a number) as given: the
/// scene's `replace`, mixed on stored values (openspec AS.614,
/// [`guac_ir::shading::replace_mix`]), so never decoded.
pub fn replace(code: [u8; 3], amount: f32) -> [f32; 4] {
    let [r, g, b] = code.map(|c| f32::from(c) / 255.0);
    [r, g, b, amount]
}

/// A placement or material tint as stored: a multiplier of 255, neutral at
/// 128, never decoded.
pub fn tint(code: [u8; 4]) -> [f32; 4] {
    code.map(|c| f32::from(c) / 255.0)
}

/// A placement tint the scripts move, as the shader takes it in linear
/// light (AH.67): each colour channel's ratio to neutral raised to 2.2,
/// since the original multiplies stored values by it, alpha as stored. At
/// neutral it's [`tint`]'s to the bit; the eruption's going-black (34, 20,
/// 20) scales a part by 0.055, 0.016 and 0.016, where as stored it scaled
/// by 0.27, 0.16 and 0.16.
pub fn tint_in_light(code: [u8; 4]) -> [f32; 4] {
    let neutral = 128.0 / 255.0;
    let [r, g, b, a] = tint(code);
    let in_light = |c: f32| neutral * (c / neutral).powf(2.2);
    [in_light(r), in_light(g), in_light(b), a]
}

/// Whether a role's texture samples through an sRGB view: every colour the
/// game paints (colour, spec and rim maps, the layers' colour maps), not
/// the normal maps.
pub fn is_srgb(role: TextureRole) -> bool {
    role.is_color()
}

/// Whether `material` samples its texture in `role` through an sRGB view:
/// [`is_srgb`]'s answer, except that a gloss map (the third layer's texture
/// on a material with the gloss bit, a level's) is a weight the shader
/// reads as stored (character-shading's gloss map).
pub fn samples_srgb(material: &Material, role: TextureRole) -> bool {
    let gloss = material.pixel.base >> bit::GLOSS_MAP & 1 == 1;
    is_srgb(role) && !(gloss && role == TextureRole::Layer3ColorMap)
}

/// What a strength the original multiplies stored colours by multiplies
/// decoded ones by: its 2.2nd power, since (s · c)^2.2 = s^2.2 · c^2.2. A
/// level's multiplying rim takes it (AG.79, [`super::CharacterUniform::multiplies_in_light`]).
pub fn in_light(strength: f32) -> f32 {
    strength.max(0.0).powf(LIGHT_POWER)
}

/// The power [`in_light`] raises a multiplier on stored colours to.
pub const LIGHT_POWER: f32 = 2.2;

/// The grey the original's shadow pass draws its casters in (its
/// `g_tintColor`, read off AC.13's captures at AE.11: 109 of the 113 caster
/// draws into the 960x540 shadow map in (0.27, 0.27, 0.27), the other four
/// in 0.5 and 0.46 at alpha 0, colour alone, onto a map cleared to a half,
/// its unshadowed sample). A receiver in shadow mode 1
/// takes twice the sample's colour, so the original's full shadow scales a
/// part's stored colour by 0.54.
pub const SHADOW_CASTER_GREY: f32 = 0.27;

/// What the original's full shadow scales a stored colour by: its mode-1
/// term on a caster's grey, 2 · [`SHADOW_CASTER_GREY`].
pub const SHADOW_DARKEST: f32 = 2.0 * SHADOW_CASTER_GREY;

/// The shadow-receive term's sample for a visibility of the level's key
/// light (openspec AG.23): `visibility` is Bevy's filtered cascade sample,
/// 1 lit and 0 wholly shadowed. The original's term on stored values runs
/// from [`SHADOW_DARKEST`] in full shadow to 1 lit; as a multiplier on
/// stored colours it goes into linear light at its 2.2nd power
/// ([`in_light`]), so the sample is half that, grey on all four channels,
/// and the spec's 2·(a + (2 − k)·(rgb − a)) gives the term itself in either
/// shadow mode: 1 lit, 0.258 wholly shadowed, 0.563 half way. The shader
/// works the same numbers off the uniform's `shadow` ([`shadow_uniform`]).
pub fn shadow_sample(visibility: f32) -> [f32; 4] {
    let stored = SHADOW_DARKEST + (1.0 - SHADOW_DARKEST) * visibility.clamp(0.0, 1.0);
    [0.5 * in_light(stored); 4]
}

/// The uniform's `shadow`: x [`SHADOW_DARKEST`], y [`LIGHT_POWER`], what
/// the shader turns a visibility into [`shadow_sample`]'s sample with.
pub fn shadow_uniform() -> bevy::math::Vec4 {
    bevy::math::Vec4::new(SHADOW_DARKEST, LIGHT_POWER, 0.0, 0.0)
}

/// An IR sampler as Bevy's; one without a mipmap filter samples level 0
/// alone, as the original does.
pub fn sampler(s: &Sampler) -> ImageSamplerDescriptor {
    let wrap = |w: Wrap| match w {
        Wrap::Clamp => ImageAddressMode::ClampToEdge,
        Wrap::Repeat => ImageAddressMode::Repeat,
    };
    let filter = |f: Filter| match f {
        Filter::Nearest => ImageFilterMode::Nearest,
        Filter::Linear => ImageFilterMode::Linear,
    };
    ImageSamplerDescriptor {
        address_mode_u: wrap(s.wrap_u),
        address_mode_v: wrap(s.wrap_v),
        mag_filter: filter(s.mag),
        min_filter: filter(s.min),
        mipmap_filter: s.mip.map_or(ImageFilterMode::Nearest, filter),
        lod_max_clamp: if s.mip.is_some() { 32.0 } else { 0.0 },
        ..ImageSamplerDescriptor::default()
    }
}

/// An extract's KTX2 as the role samples it: through an sRGB view when
/// [`is_srgb`], with the IR's sampler, its blocks kept compressed when
/// `formats` takes them.
pub fn texture(
    ktx2: &[u8],
    role: TextureRole,
    s: &Sampler,
    formats: CompressedImageFormats,
) -> Result<Image, TextureError> {
    texture_view(ktx2, is_srgb(role), s, formats)
}

/// An extract's KTX2 through an sRGB view or not, as [`texture`] loads it
/// for a role; a level's loader picks the view by [`samples_srgb`].
pub fn texture_view(
    ktx2: &[u8],
    srgb: bool,
    s: &Sampler,
    formats: CompressedImageFormats,
) -> Result<Image, TextureError> {
    Image::from_buffer(
        ktx2,
        ImageType::Extension("ktx2"),
        formats,
        srgb,
        ImageSampler::Descriptor(sampler(s)),
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// The remaster's camera, before its place, projection and target: HDR,
/// 4x MSAA, the shoulder and no Bevy tonemapper, no dither, and Bevy's screen-space transmission,
/// whose copy of the frame a level's warp reads (openspec AG.24): every
/// remaster camera has it, so a pipeline the warm compiles on its stage is
/// the one a card or the level draws with, and it copies nothing in a frame
/// with no warp in it.
pub fn camera() -> (
    Camera3d,
    Hdr,
    Tonemapping,
    Shoulder,
    Msaa,
    DebandDither,
    ScreenSpaceTransmission,
) {
    (
        Camera3d::default(),
        Hdr,
        TONEMAPPING,
        Shoulder,
        MSAA,
        DebandDither::Disabled,
        ScreenSpaceTransmission::default(),
    )
}

/// An image for [`camera`] to draw into, `size` texels, readable by the UI
/// and by a screenshot.
pub fn target(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(size.x, size.y, TARGET_FORMAT, None);
    image.asset_usage = RenderAssetUsages::default();
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::material::{CharacterUniform, reference_material};
    use bevy::camera::Exposure;
    use bevy::ecs::world::World;
    use bevy::render::render_resource::TextureUsages;
    use guac_formats::texture::{Format, Texture};
    use guac_ir::model::{self, Blend, Mask, Params, RenderStates};
    use guac_ir::shading::{self, Flat, Fragment, Scene, Textures};

    fn close(a: [f32; 3], b: [f32; 3], tolerance: f32) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < tolerance)
    }

    #[test]
    fn the_discs_colours_reach_the_uniform_in_linear_light() {
        // The tutorial's key light: (172, 134, 18) lights at its linear
        // value, not at 172/255, 134/255 and 18/255.
        let key = linear([172, 134, 18]);
        assert!(close(key, [0.4125, 0.2384, 0.0060], 5e-5), "{key:?}");
        assert_eq!(linear([255, 255, 255]), [1.0; 3]);
        assert_eq!(linear([0, 0, 0]), [0.0; 3]);
        let want = LinearRgba::from(Srgba::rgb_u8(172, 134, 18));
        assert_eq!(key, [want.red, want.green, want.blue]);

        let mut scene = Scene::new();
        scene.lights[0] = light(
            [0.0, 0.0, -1.0],
            [39, 42, 67],
            [172, 134, 18],
            [75, 85, 107],
        );
        scene.fog = true;
        scene.fog_colour = linear([115, 83, 49]);
        scene.replace = replace([255, 128, 0], 0.25);
        let material = reference_material(&material([128, 128, 128, 255])).unwrap();
        let u = CharacterUniform::new(&material, &scene, 0.0);
        let rgb = |v: bevy::math::Vec4| [v.x, v.y, v.z];
        assert!(close(
            rgb(u.light_diffuse[0]),
            [0.4125, 0.2384, 0.0060],
            5e-5
        ));
        assert_eq!(rgb(u.light_ambient[0]), linear([39, 42, 67]));
        assert_eq!(rgb(u.light_specular[0]), linear([75, 85, 107]));
        assert_eq!(rgb(u.fog_colour), linear([115, 83, 49]));
        // The replace colour as stored: the shader mixes it so (AS.614).
        assert_eq!(u.replace.to_array(), [1.0, 128.0 / 255.0, 0.0, 0.25]);
        // The travel and the amount are numbers, kept as given.
        assert_eq!(rgb(u.light_travel[0]), [0.0, 0.0, -1.0]);
        // The directional sum's copies as stored (AG.286).
        assert_eq!(
            rgb(u.light_ambient_stored[0]),
            [39.0 / 255.0, 42.0 / 255.0, 67.0 / 255.0]
        );
        assert_eq!(rgb(u.light_diffuse_stored[0]), stored([172, 134, 18]));
        assert_eq!(stored([255, 128, 0]), [1.0, 128.0 / 255.0, 0.0]);
    }

    /// A pixel facing the eye and the key light, 5 in front of the eye.
    fn facing_fragment() -> Fragment {
        Fragment {
            normal: [0.0, 0.0, 1.0],
            tangent: [1.0, 0.0, 0.0],
            bitangent: [0.0, 1.0, 0.0],
            position: [0.0, 0.0, -5.0],
            depth: 5.0,
            eye: [0.0, 0.0, 1.0],
            vertex_colour: shading::HALF_GREY,
            uv: [[0.5; 2]; 3],
            shadow: [0.5; 4],
        }
    }

    /// The start zone's key light as the level lights it: the zone's
    /// ambient (39, 42, 67) on it, its diffuse (172, 134, 18), travelling
    /// into the screen.
    fn start_zone_key() -> DirectionalLight {
        light(
            [0.0, 0.0, -1.0],
            [39, 42, 67],
            [172, 134, 18],
            [75, 85, 107],
        )
    }

    /// AG.286: a lit part draws the original's light in linear light. The
    /// original multiplies its stored colour by 2·Σ(ambient + diffuse·facing)
    /// on stored values, so the remaster raises twice the stored sum to 2.2
    /// and multiplies the decoded colour by it: a stored grey of a half
    /// facing the key light comes out about (0.649, 0.435, 0.088) at
    /// neutral tints, where summing the decoded terms gave about (0.185,
    /// 0.112, 0.027).
    #[test]
    fn a_lit_part_draws_the_originals_light_in_linear_light() {
        let neutral = [128, 128, 128, 255];
        let mut ir = material(neutral);
        ir.pixel.base = 1 << bit::DIRECTIONAL;
        let m = reference_material(&ir).unwrap();
        assert!(m.directional);
        let mut scene = scene();
        assert_eq!(scene.light_power, LIGHT_POWER);
        scene.placement_tint = tint(neutral);
        scene.lights[0] = start_zone_key();
        let half = LinearRgba::from(Srgba::new(0.5, 0.5, 0.5, 1.0)).red;
        assert!((half - 0.2140).abs() < 1e-4, "{half}");
        let colour = Flat([half, half, half, 1.0]);
        let textures = Textures {
            colour: Some(&colour),
            ..Textures::default()
        };
        let got = shading::shade(&m, &scene, &facing_fragment(), &textures)
            .unwrap()
            .colour;
        let neutral_scale = 4.0 * (128.0f32 / 255.0).powi(2);
        let sum = [39.0 + 172.0, 42.0 + 134.0, 67.0 + 18.0].map(|s: f32| s / 255.0);
        let want: [f32; 3] =
            std::array::from_fn(|i| half * (2.0 * sum[i]).powf(2.2) * neutral_scale);
        assert!(close(got, want, 1e-5), "{got:?} against {want:?}");
        let at_neutral = got.map(|c| c / neutral_scale);
        assert!(
            close(at_neutral, [0.649, 0.435, 0.088], 2e-3),
            "{at_neutral:?}"
        );
        // Summed on the decoded terms, as before AG.286, it drew at about
        // a third of that.
        let decoded: [f32; 3] = {
            let (a, d) = (linear([39, 42, 67]), linear([172, 134, 18]));
            std::array::from_fn(|i| 2.0 * half * (a[i] + d[i]))
        };
        assert!(close(decoded, [0.185, 0.112, 0.027], 2e-3), "{decoded:?}");
        assert!((0..3).all(|i| at_neutral[i] > 3.0 * decoded[i]));
    }

    /// AG.286 moves nothing on an unlit part: Eruptor's body (rim, normal
    /// map, spec map, no directional bit) reads neither the stored sum nor
    /// its power, its relief and specular the decoded lights', so AE.12's
    /// checked look stands.
    #[test]
    fn an_unlit_part_is_unchanged() {
        let neutral = [128, 128, 128, 255];
        let mut ir = material(neutral);
        ir.pixel.base = 0x1c;
        let m = reference_material(&ir).unwrap();
        assert!(!m.directional && m.normal_map && m.spec_map && m.rim.is_some());
        let (colour, normal, spec, rim) = (
            Flat([0.4, 0.2, 0.1, 1.0]),
            // A mapped normal tilted off the geometric one, so the relief
            // shows.
            Flat([0.0, 0.5, 0.0, 0.8]),
            Flat([0.2, 0.3, 0.4, 1.0]),
            Flat([0.1, 0.05, 0.02, 0.6]),
        );
        let textures = Textures {
            colour: Some(&colour),
            normal_map: Some(&normal),
            spec_map: Some(&spec),
            rim: Some(&rim),
            ..Textures::default()
        };
        let shade = |stored: Option<[f32; 3]>, power: f32| {
            let mut scene = scene();
            scene.placement_tint = tint(neutral);
            scene.light_power = power;
            scene.lights[0] = DirectionalLight {
                travel: [-0.6, 0.0, -0.8],
                ..start_zone_key()
            };
            if let Some(s) = stored {
                scene.lights[0].ambient_stored = s;
                scene.lights[0].diffuse_stored = s;
            }
            shading::shade(&m, &scene, &facing_fragment(), &textures).unwrap()
        };
        let remaster = shade(None, LIGHT_POWER);
        assert_eq!(remaster, shade(Some([9.0; 3]), 1.0));
        assert_eq!(remaster, shade(Some([0.0; 3]), LIGHT_POWER));
        // And the relief is the decoded diffuse's: with that diffuse off,
        // the colour moves.
        let mut scene = scene();
        scene.placement_tint = tint(neutral);
        scene.lights[0] = DirectionalLight {
            travel: [-0.6, 0.0, -0.8],
            diffuse: [0.0; 3],
            ..start_zone_key()
        };
        let no_relief = shading::shade(&m, &scene, &facing_fragment(), &textures).unwrap();
        assert_ne!(no_relief.colour, remaster.colour);
    }

    /// An IR material with a colour map alone and this tint.
    fn material(tint: [u8; 4]) -> model::Material {
        model::Material {
            name: "made up".into(),
            pixel: Mask {
                base: 0,
                ignore: 0x2FF,
            },
            vertex: Mask {
                base: 0,
                ignore: 0x1AFF,
            },
            textures: Vec::new(),
            params: Params {
                fixed_alpha: [-1.0; 4],
                layer1_extra: [1.0, 1.0, 1.0, 0.25],
                layer2_extra: None,
                layer2_blend: None,
                layer3_blend: None,
                layer4_blend: [0.0, 1.0, 0.0, 0.0],
                layer4_values: [0.0, 1.0, 0.0, 0.0],
                material_tint: tint,
                glow: model::Glow::None,
            },
            states: RenderStates {
                blend: Blend::Opaque,
                depth_write: true,
                two_sided: false,
                alpha_test: None,
            },
            scrolls: Vec::new(),
            tracks: Vec::new(),
        }
    }

    #[test]
    fn a_neutral_tint_scales_by_1_0079() {
        let neutral = [128, 128, 128, 255];
        let mut scene = Scene::new();
        scene.placement_tint = tint(neutral);
        let m = reference_material(&material(neutral)).unwrap();
        let u = CharacterUniform::new(&m, &scene, 0.0);
        // Each tint centred on 128 of 255, so four times their product is
        // about 1 for two neutral ones.
        let scale = 4.0 * u.placement_tint.x * u.material_tint.x;
        assert!((scale - 1.0079).abs() < 1e-4, "{scale}");
        assert_eq!((u.placement_tint.w, u.material_tint.w), (1.0, 1.0));
        // Decoded, the same tint would darken every part about 5.4 times.
        let decoded = linear([128, 128, 128])[0];
        assert!((4.0 * decoded * decoded - 0.186).abs() < 1e-3);

        // The spec's model on those numbers: an unlit part shows its colour
        // map times 1.0079, the vertex colour's half grey counting twice.
        let colour = Flat([0.25, 0.5, 0.125, 1.0]);
        let fragment = Fragment {
            normal: [0.0, 0.0, 1.0],
            tangent: [1.0, 0.0, 0.0],
            bitangent: [0.0, 1.0, 0.0],
            position: [0.0, 0.0, -5.0],
            depth: 5.0,
            eye: [0.0, 0.0, 1.0],
            vertex_colour: shading::HALF_GREY,
            uv: [[0.5; 2]; 3],
            shadow: [0.0; 4],
        };
        let textures = Textures {
            colour: Some(&colour),
            ..Textures::default()
        };
        let shaded = shading::shade(&m, &scene, &fragment, &textures).unwrap();
        for (got, map) in shaded.colour.iter().zip(colour.0) {
            assert!((got - map * scale).abs() < 1e-6, "{got} for {map}");
        }
    }

    /// AG.23: a visibility of the shadow light (Bevy's cascade sample, 1 lit)
    /// becomes the shadow term's sample: the original's term on stored
    /// values, 0.54 in full shadow to 1 lit, at its 2.2nd power in light,
    /// halved and grey, so the spec's term is that power in either mode.
    #[test]
    fn a_visibility_maps_onto_the_shadow_terms_sample() {
        // Fully lit: the half the spec leaves a colour unchanged at.
        assert_eq!(shadow_sample(1.0), [0.5; 4]);
        // Wholly shadowed: 0.54 on stored values, 0.258 in light.
        let dark = shadow_sample(0.0);
        assert!((2.0 * dark[0] - 0.54f32.powf(2.2)).abs() < 1e-6, "{dark:?}");
        assert!((2.0 * dark[0] - 0.2578).abs() < 1e-4, "{dark:?}");
        // Half way: half way on stored values (0.77), 0.563 in light.
        let half = shadow_sample(0.5);
        assert!((2.0 * half[0] - 0.77f32.powf(2.2)).abs() < 1e-6, "{half:?}");
        assert!((2.0 * half[0] - 0.5627).abs() < 1e-4, "{half:?}");
        // Grey on all four channels, and held to [0, 1].
        for v in [0.0, 0.3, 0.5, 1.0] {
            let s = shadow_sample(v);
            assert!(s.iter().all(|c| *c == s[0]), "{s:?}");
        }
        assert_eq!(shadow_sample(1.5), shadow_sample(1.0));
        assert_eq!(shadow_sample(-0.5), shadow_sample(0.0));
        // The uniform carries what the shader works the same numbers with.
        let u = shadow_uniform();
        assert_eq!((u.x, u.y), (2.0 * SHADOW_CASTER_GREY, 2.2));

        // Through the spec's model, an unlit part with shadows on, in both
        // shadow modes: its colour scaled by twice the sample.
        let neutral = [128, 128, 128, 255];
        let m = reference_material(&material(neutral)).unwrap();
        let colour = Flat([0.25, 0.5, 0.125, 1.0]);
        let textures = Textures {
            colour: Some(&colour),
            ..Textures::default()
        };
        let shade = |v: f32, mode: f32| {
            let mut scene = Scene::new();
            scene.placement_tint = tint(neutral);
            scene.shadows = true;
            scene.shadow_mode = mode;
            let fragment = Fragment {
                normal: [0.0, 0.0, 1.0],
                tangent: [1.0, 0.0, 0.0],
                bitangent: [0.0, 1.0, 0.0],
                position: [0.0, 0.0, -5.0],
                depth: 5.0,
                eye: [0.0, 0.0, 1.0],
                vertex_colour: shading::HALF_GREY,
                uv: [[0.5; 2]; 3],
                shadow: shadow_sample(v),
            };
            shading::shade(&m, &scene, &fragment, &textures)
                .unwrap()
                .colour
        };
        for mode in [1.0, 2.0] {
            let lit = shade(1.0, mode);
            for (v, term) in [(0.0, 0.54f32.powf(2.2)), (0.5, 0.77f32.powf(2.2))] {
                let got = shade(v, mode);
                for ch in 0..3 {
                    assert!(
                        (got[ch] - lit[ch] * term).abs() < 1e-6,
                        "mode {mode}, visibility {v}: {got:?} against {lit:?}"
                    );
                }
            }
        }
    }

    /// A 4x4 KTX2 of `format`, every texel the same.
    fn ktx2(format: Format) -> Vec<u8> {
        let block = match format {
            Format::Bc1RgbaUnorm => vec![0xFF, 0xFF, 0x00, 0x00, 0, 0, 0, 0],
            Format::Bc3Unorm => {
                let mut b = vec![0xFF, 0xFF, 0, 0, 0, 0, 0, 0];
                b.extend([0xFF, 0xFF, 0x00, 0x00, 0, 0, 0, 0]);
                b
            }
            Format::R8Unorm => vec![200; 16],
            Format::Rgba8Unorm => vec![200; 64],
        };
        Texture {
            format,
            width: 4,
            height: 4,
            levels: vec![block],
        }
        .to_ktx2()
    }

    #[test]
    fn each_role_samples_through_its_view() {
        let linear_sampler = Sampler {
            wrap_u: Wrap::Repeat,
            wrap_v: Wrap::Clamp,
            mag: Filter::Linear,
            min: Filter::Linear,
            mip: Some(Filter::Linear),
        };
        let roles = [
            (TextureRole::Layer1ColorMap, true),
            (TextureRole::Layer1BaseNormalMap, false),
            (TextureRole::Layer1BaseSpecMap, true),
            (TextureRole::Layer2ColorMap, true),
            (TextureRole::Layer2BaseNormalMap, false),
            (TextureRole::Layer2BaseSpecMap, true),
            (TextureRole::Layer3ColorMap, true),
            (TextureRole::Layer4ColorMap, true),
        ];
        for (role, srgb) in roles {
            assert_eq!(is_srgb(role), srgb, "{role:?}");
            for (format, want) in [
                (
                    Format::Bc1RgbaUnorm,
                    [TextureFormat::Bc1RgbaUnorm, TextureFormat::Bc1RgbaUnormSrgb],
                ),
                (
                    Format::Bc3Unorm,
                    [TextureFormat::Bc3RgbaUnorm, TextureFormat::Bc3RgbaUnormSrgb],
                ),
                // An image the extract stores decoded (AH.244: the level-up's
                // arrow), through the same views.
                (
                    Format::Rgba8Unorm,
                    [TextureFormat::Rgba8Unorm, TextureFormat::Rgba8UnormSrgb],
                ),
            ] {
                let image = texture(
                    &ktx2(format),
                    role,
                    &linear_sampler,
                    CompressedImageFormats::BC,
                )
                .unwrap();
                assert_eq!(
                    image.texture_descriptor.format,
                    want[usize::from(srgb)],
                    "{role:?} {format:?}"
                );
                let ImageSampler::Descriptor(d) = &image.sampler else {
                    panic!("{role:?}: the IR's sampler, not the default");
                };
                assert_eq!(*d, sampler(&linear_sampler));
            }
        }
    }

    /// AE.31: a model's or a level's texture keeps the disc's row order,
    /// bottom row first, the row RSX samples at v = 0 (AC.15, AC.21), so the
    /// disc's UVs read what the original does. Only a portrait's PNG flips.
    #[test]
    fn a_texture_keeps_the_stored_rows() {
        let red = vec![0x00, 0xF8, 0, 0, 0, 0, 0, 0];
        let blue = vec![0x1F, 0x00, 0, 0, 0, 0, 0, 0];
        let stored = [red, blue].concat();
        let ktx2 = Texture {
            format: Format::Bc1RgbaUnorm,
            width: 4,
            height: 8,
            levels: vec![stored.clone()],
        }
        .to_ktx2();
        let s = Sampler {
            wrap_u: Wrap::Repeat,
            wrap_v: Wrap::Repeat,
            mag: Filter::Linear,
            min: Filter::Linear,
            mip: None,
        };
        for srgb in [true, false] {
            let image = texture_view(&ktx2, srgb, &s, CompressedImageFormats::BC).unwrap();
            assert_eq!((image.width(), image.height()), (4, 8));
            assert_eq!(image.data.as_deref(), Some(&stored[..]), "sRGB {srgb}");
        }
    }

    #[test]
    fn a_gloss_map_samples_as_stored() {
        // A third layer's colour map decodes; the same slot holding a gloss
        // map is a weight. Every other role keeps its view either way.
        let mut third = material([128, 128, 128, 255]);
        third.pixel.base = 0x02;
        let mut gloss = material([128, 128, 128, 255]);
        gloss.pixel.base = 0x84;
        for role in [
            TextureRole::Layer1ColorMap,
            TextureRole::Layer1BaseNormalMap,
            TextureRole::Layer1BaseSpecMap,
            TextureRole::Layer4ColorMap,
        ] {
            assert_eq!(samples_srgb(&gloss, role), is_srgb(role), "{role:?}");
            assert_eq!(samples_srgb(&third, role), is_srgb(role), "{role:?}");
        }
        assert!(samples_srgb(&third, TextureRole::Layer3ColorMap));
        assert!(!samples_srgb(&gloss, TextureRole::Layer3ColorMap));
        let s = Sampler {
            wrap_u: Wrap::Repeat,
            wrap_v: Wrap::Repeat,
            mag: Filter::Linear,
            min: Filter::Linear,
            mip: None,
        };
        let image = texture_view(
            &ktx2(Format::Bc1RgbaUnorm),
            samples_srgb(&gloss, TextureRole::Layer3ColorMap),
            &s,
            CompressedImageFormats::BC,
        )
        .unwrap();
        assert_eq!(image.texture_descriptor.format, TextureFormat::Bc1RgbaUnorm);
    }

    /// AH.67: a moved placement tint reaches the shader in light, neutral
    /// untouched to the bit, alpha as stored; the lava's going-black darkens
    /// a part as the original's stored multiply does once decoded.
    #[test]
    fn a_moved_placement_tint_multiplies_in_light() {
        assert_eq!(
            tint_in_light([128, 128, 128, 255]),
            tint([128, 128, 128, 255])
        );
        assert_eq!(tint_in_light([128, 128, 128, 83])[3], 83.0 / 255.0);
        let black = tint_in_light([34, 20, 20, 255]);
        let neutral = 128.0 / 255.0;
        for (c, code) in [(black[0], 34.0), (black[1], 20.0), (black[2], 20.0)] {
            // Four times it and a neutral material tint: the part's scale,
            // the original's stored multiply decoded.
            let scale = 4.0 * c * neutral;
            let stored = 4.0 * code / 255.0 * neutral;
            assert!(
                (scale - f32::powf(stored, 2.2)).abs() < 0.002,
                "{code}: {scale}"
            );
        }
        assert!((4.0 * black[0] * neutral - 0.055).abs() < 0.001);
        assert_eq!(black[3], 1.0);
        // Brighter than neutral brightens more than as stored.
        assert!(tint_in_light([200, 128, 128, 255])[0] > 200.0 / 255.0);
    }

    /// AG.79: a strength on stored values is its 2.2nd power on decoded
    /// ones, so the coins' bronze at strength 2 stays neutral at a grey of
    /// one half and multiplies by 2.9 at its middle (0.82 stored), where as
    /// stored it multiplied by 1.6 and decoded at 2 by 1.3.
    #[test]
    fn a_strength_on_stored_values_is_its_power_on_decoded_ones() {
        assert_eq!(in_light(1.0), 1.0);
        assert_eq!(in_light(0.0), 0.0);
        assert_eq!(in_light(-1.0), 0.0, "no strength");
        let grey = linear([128, 128, 128])[0];
        assert!(
            (in_light(2.0) * grey - 1.0).abs() < 0.02,
            "{}",
            in_light(2.0) * grey
        );
        let middle = linear([209, 209, 209])[0];
        let stored = 2.0 * 209.0 / 255.0;
        assert!((in_light(2.0) * middle - f32::powf(stored, 2.2)).abs() < 0.06);
        assert!(in_light(2.0) * middle > 2.8 && 2.0 * middle < 1.3);
        // Every texture keeps the view it had: a rim map decodes.
        let mut coin = material([128, 128, 128, 255]);
        coin.params.layer4_blend = [0.0, 0.0, 1.0, 0.0];
        assert!(samples_srgb(&coin, TextureRole::Layer4ColorMap));
    }

    #[test]
    fn ir_samplers_map_to_bevys() {
        let d = sampler(&Sampler {
            wrap_u: Wrap::Repeat,
            wrap_v: Wrap::Clamp,
            mag: Filter::Linear,
            min: Filter::Linear,
            mip: Some(Filter::Linear),
        });
        assert_eq!(
            (d.address_mode_u, d.address_mode_v),
            (ImageAddressMode::Repeat, ImageAddressMode::ClampToEdge)
        );
        assert_eq!(
            (d.mag_filter, d.min_filter, d.mipmap_filter, d.lod_max_clamp),
            (
                ImageFilterMode::Linear,
                ImageFilterMode::Linear,
                ImageFilterMode::Linear,
                32.0
            )
        );
        let flat = sampler(&Sampler {
            wrap_u: Wrap::Clamp,
            wrap_v: Wrap::Clamp,
            mag: Filter::Nearest,
            min: Filter::Nearest,
            mip: None,
        });
        assert_eq!(
            (flat.min_filter, flat.lod_max_clamp),
            (ImageFilterMode::Nearest, 0.0)
        );
    }

    #[test]
    fn the_camera_is_hdr_through_the_shoulder_on_8_bit_srgb() {
        let mut world = World::new();
        let e = world.spawn(camera()).id();
        let e = world.entity(e);
        assert!(e.contains::<Hdr>(), "an Rgba16Float main texture");
        // The shoulder is the curve, Bevy's tonemapper linear so the drain's
        // grading still runs (AS.3384).
        assert_eq!(e.get::<Tonemapping>(), Some(&Tonemapping::Linear));
        assert!(e.contains::<Shoulder>());
        assert_eq!(e.get::<Msaa>(), Some(&Msaa::Sample4));
        assert_eq!(e.get::<DebandDither>(), Some(&DebandDither::Disabled));
        assert!(
            e.contains::<ScreenSpaceTransmission>(),
            "the copy of the frame a warp reads (AG.24)"
        );
        // No exposure lift: nothing scales the material's result, which
        // doesn't read Bevy's exposure anyway.
        assert!(
            e.get::<Exposure>()
                .is_none_or(|x| x.ev100 == Exposure::default().ev100)
        );

        let image = target(UVec2::new(960, 540));
        let d = &image.texture_descriptor;
        assert_eq!(d.format, TextureFormat::Rgba8UnormSrgb);
        assert_eq!((d.size.width, d.size.height), (960, 540));
        assert!(
            d.usage
                .contains(TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING)
        );
        assert_eq!(image.asset_usage, RenderAssetUsages::default());
    }
}
