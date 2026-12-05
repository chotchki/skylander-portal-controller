//! The scripts' own sprites over a level (openspec AS.99; level-scene's A
//! carried bomb shows its count): the interface's model lays them out and
//! says what they draw ([`guacamole::interface_host`]'s `DRAWN_SPRITES`), and
//! this puts each image on the screen at its place in the model's 1280 by 720
//! frame, a node a glyph, its alpha what the scripts slide it to. The model
//! runs for the scripts whether or not a sprite shows; only a listed one's
//! clone costs a layout here.
//!
//! Each image comes off the extract the first time one of its quads shows.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::input::gamepad::Gamepad;
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use guacamole::interface_host::{IconQuad, SpriteQuad};
use guacamole::scripts::ScriptWorld;
use serde::Serialize;
use tracing::warn;

use crate::button_prompt::{self, icon_face, prompt_image, walking_labels};
use crate::completion::glyph_tint;
use crate::hero_scripts::ScriptSource;
use crate::pad::{self, FacesPrinted, LevelPads, Prompt};
use crate::play::PlaySystems;

/// Over the level and its HUD (800), beside a bite's numbers (850), under
/// the announcements (860) and all that takes the screen.
const SPRITE_Z: i32 = 850;

/// The model's frame, pixels.
const FRAME: [f32; 2] = [1280.0, 720.0];

/// The overlay's root: the whole window, [`frame_node`] centred in it.
fn root_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(0),
        top: px(0),
        width: percent(100),
        height: percent(100),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

/// The model's frame on the screen (openspec AS.2061): 16:9 at the most
/// the window holds, centred, so a window of another shape (his desk's 5:3,
/// a 21:9) draws a sprite at its own shape and not stretched across. The
/// TV lays out 1080 design px tall (`tv::scale_ui`), so 1920 is 16:9's
/// width; a narrower window fits the width and leaves room top and bottom.
fn frame_node() -> Node {
    Node {
        width: percent(100),
        max_width: px(crate::tv::DESIGN_HEIGHT * FRAME[0] / FRAME[1]),
        aspect_ratio: Some(FRAME[0] / FRAME[1]),
        flex_shrink: 0.0,
        ..default()
    }
}

/// Marks what's drawn, which the shots and the mirror find it by.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScriptSprites;

/// The model's frame inside [`ScriptSprites`]' root ([`frame_node`]).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScriptFrame;

/// One image drawn, its part of `/api/_test/tv`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpriteShot {
    pub sprite: String,
    pub value: f32,
    pub rect: [f32; 4],
    pub alpha: u8,
}

/// What's drawn, its part of `/api/_test/tv`, and the images that didn't
/// load, by path with why.
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize)]
pub struct SpriteReport {
    pub shown: Vec<SpriteShot>,
    pub refused: Vec<(String, String)>,
}

/// The images read so far, none for one that didn't load.
#[derive(Resource, Default)]
struct Images(HashMap<String, Option<Handle<Image>>>);

pub(crate) struct ScriptSpritesPlugin;

impl Plugin for ScriptSpritesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SpriteReport>()
            .init_resource::<Images>()
            .add_systems(Update, show.after(PlaySystems));
    }
}

/// `rect`, in the model's frame, as shares of the picture: left, top, width,
/// height, percent.
pub(crate) fn place(rect: [f32; 4]) -> [f32; 4] {
    [
        rect[0] / FRAME[0] * 100.0,
        rect[1] / FRAME[1] * 100.0,
        (rect[2] - rect[0]) / FRAME[0] * 100.0,
        (rect[3] - rect[1]) / FRAME[1] * 100.0,
    ]
}

/// `rel` off the extract at `dir`.
fn read_image(
    dir: &std::path::Path,
    rel: &str,
    formats: CompressedImageFormats,
) -> Result<Image, String> {
    let bytes = std::fs::read(dir.join(rel)).map_err(|e| e.to_string())?;
    Image::from_buffer(
        &bytes,
        ImageType::Extension("ktx2"),
        formats,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::RENDER_WORLD,
    )
    .map_err(|e| e.to_string())
}

/// `quad`'s unturned box in the model's frame (left, top, right, bottom)
/// and its turn, radians clockwise on the screen: off its corners, which
/// the model turns about the sprite's own axes (openspec AS.1930: a clock's
/// hands). An unturned one is its rect as laid out.
pub(crate) fn unturned(quad: &SpriteQuad) -> ([f32; 4], f32) {
    let [a, b, _, d] = quad.corners;
    let (across, down) = ([b[0] - a[0], b[1] - a[1]], [d[0] - a[0], d[1] - a[1]]);
    let turn = across[1].atan2(across[0]);
    if turn.abs() < 1e-4 {
        return (quad.rect, 0.0);
    }
    let (w, h) = (across[0].hypot(across[1]), down[0].hypot(down[1]));
    let c = [
        (quad.rect[0] + quad.rect[2]) / 2.0,
        (quad.rect[1] + quad.rect[3]) / 2.0,
    ];
    (
        [
            c[0] - w / 2.0,
            c[1] - h / 2.0,
            c[0] + w / 2.0,
            c[1] + h / 2.0,
        ],
        turn,
    )
}

/// `quad`'s node: where the model puts it, its cut of the image, its tint
/// and its turn.
fn node(quad: &SpriteQuad, size: Vec2, image: Handle<Image>) -> (Node, ImageNode, UiTransform) {
    let (rect, turn) = unturned(quad);
    let [left, top, width, height] = place(rect);
    let [r, g, b, a] = quad.colour;
    (
        Node {
            position_type: PositionType::Absolute,
            left: percent(left),
            top: percent(top),
            width: percent(width),
            height: percent(height),
            ..default()
        },
        ImageNode {
            color: glyph_tint(Color::srgba_u8(r, g, b, a)),
            // The original stretches its uv rect over the quad; Bevy's
            // default fits it inside by aspect, which left a frame tile
            // narrower than its quad and the clock's box open (AS.2061).
            image_mode: NodeImageMode::Stretch,
            // `Rect::new` sorts its corners, so the model's texture flip (a
            // uv's ends swapped: the box's right cap is its left one's image
            // mirrored) goes in as Bevy's flips, and an art image, stored
            // bottom row first, is turned upright as `completion`'s
            // `upright_image` turns one (openspec AS.2135).
            flip_x: quad.uv[0] > quad.uv[2],
            flip_y: (quad.uv[1] > quad.uv[3]) != quad.art,
            rect: Some(Rect::new(
                quad.uv[0] * size.x,
                quad.uv[1] * size.y,
                quad.uv[2] * size.x,
                quad.uv[3] * size.y,
            )),
            ..ImageNode::new(image)
        },
        UiTransform::from_rotation(Rot2::radians(turn)),
    )
}

/// `icon`'s node (openspec AS.1984): the TV's button prompt for the face its
/// model stands for, square in the middle of the rect the model lays it
/// over, its side the rect's shorter one.
fn icon_node(icon: &IconQuad) -> Node {
    let [l, t, r, b] = icon.rect;
    let side = (r - l).min(b - t);
    let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0);
    let [left, top, width, height] = place([
        cx - side / 2.0,
        cy - side / 2.0,
        cx + side / 2.0,
        cy + side / 2.0,
    ]);
    Node {
        position_type: PositionType::Absolute,
        left: percent(left),
        top: percent(top),
        width: percent(width),
        height: percent(height),
        ..default()
    }
}

/// `prompt`'s image for the screen (openspec AS.1984): `button_prompt`'s,
/// whose rows run up the disc as a model's map does, turned so its rows run
/// down the screen, and clear outside the disc (on a model the mesh cuts the
/// corners away; on the screen nothing does).
fn icon_image(prompt: Prompt) -> Image {
    let mut image = prompt_image(prompt);
    let size = button_prompt::SIZE as usize;
    if let Some(data) = image.data.as_mut() {
        let rows: Vec<Vec<u8>> = data.chunks(size * 4).map(<[u8]>::to_vec).collect();
        for (y, row) in rows.iter().rev().enumerate() {
            for x in 0..size {
                let i = (y * size + x) * 4;
                data[i..i + 4].copy_from_slice(&row[x * 4..x * 4 + 4]);
                let (u, v) = (
                    (x as f32 + 0.5) / size as f32 - 0.5,
                    (y as f32 + 0.5) / size as f32 - 0.5,
                );
                if u.hypot(v) > 0.5 {
                    data[i + 3] = 0;
                }
            }
        }
    }
    image
}

/// The prompt `icon` draws for the walking pad's `labels`: its model's face
/// (`button_prompt`'s table) by the pad's own letter there.
fn icon_prompt(icon: &IconQuad, labels: pad::Labels) -> Option<Prompt> {
    icon_face(&icon.model).map(|face| pad::prompt(labels, face))
}

#[allow(clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    pads: Res<LevelPads>,
    gamepads: Query<(&Gamepad, Option<&FacesPrinted>)>,
    mut prompts: Local<HashMap<Prompt, Handle<Image>>>,
    world: Option<ResMut<ScriptWorld>>,
    source: Option<Res<ScriptSource>>,
    device: Option<Res<RenderDevice>>,
    mut images: ResMut<Assets<Image>>,
    mut read: ResMut<Images>,
    mut report: ResMut<SpriteReport>,
    mut shown: Local<Option<Entity>>,
) {
    let (quads, icons) = match world {
        Some(w) if pads.shows() => {
            let w = w.into_inner();
            let quads = if w.draws_sprites() {
                w.drawn_sprites()
            } else {
                Vec::new()
            };
            (quads, w.drawn_icons())
        }
        _ => (Vec::new(), Vec::new()),
    };
    let none = quads.is_empty() && icons.is_empty();
    if let Some(root) = shown.take_if(|_| report.shown.is_empty() && none)
        && let Ok(mut root) = commands.get_entity(root)
    {
        root.despawn();
    }
    if none && report.shown.is_empty() {
        return;
    }
    let formats = device.as_deref().map_or(CompressedImageFormats::BC, |d| {
        CompressedImageFormats::from_features(d.features())
    });
    let dir = source.as_deref().and_then(ScriptSource::extract);
    let mut drawn = Vec::new();
    let mut shots = Vec::new();
    for quad in &quads {
        if !read.0.contains_key(&quad.image) {
            let image = dir
                .ok_or("the run's extract isn't known".to_owned())
                .and_then(|(dir, _)| read_image(dir, &quad.image, formats));
            match &image {
                Ok(_) => {}
                Err(why) => {
                    warn!(image = %quad.image, reason = %why, "a sprite's image didn't load");
                    report.refused.push((quad.image.clone(), why.clone()));
                }
            }
            let handle = image.ok().map(|i| images.add(i));
            read.0.insert(quad.image.clone(), handle);
        }
        let Some(Some(handle)) = read.0.get(&quad.image) else {
            continue;
        };
        let Some(size) = images.get(handle).map(|i| i.size_f32()) else {
            continue;
        };
        drawn.push(node(quad, size, handle.clone()));
        shots.push(SpriteShot {
            sprite: quad.sprite.clone(),
            value: quad.value,
            rect: quad.rect,
            alpha: quad.colour[3],
        });
    }
    let labels = walking_labels(&pads, &gamepads);
    let mut drawn_icons = Vec::new();
    for icon in &icons {
        let Some(prompt) = icon_prompt(icon, labels) else {
            continue;
        };
        let image = prompts
            .entry(prompt)
            .or_insert_with(|| images.add(icon_image(prompt)))
            .clone();
        drawn_icons.push((icon_node(icon), ImageNode::new(image)));
        shots.push(SpriteShot {
            sprite: icon.sprite.clone(),
            value: 0.0,
            rect: icon.rect,
            alpha: 255,
        });
    }
    // Rebuilt whole: a few glyphs, and only while one shows.
    if let Some(root) = shown.take()
        && let Ok(mut root) = commands.get_entity(root)
    {
        root.despawn();
    }
    if !drawn.is_empty() || !drawn_icons.is_empty() {
        let root = commands
            .spawn((ScriptSprites, root_node(), GlobalZIndex(SPRITE_Z)))
            .with_children(|b| {
                b.spawn((ScriptFrame, frame_node())).with_children(|f| {
                    for quad in drawn {
                        f.spawn(quad);
                    }
                    for icon in drawn_icons {
                        f.spawn(icon);
                    }
                });
            })
            .id();
        *shown = Some(root);
    }
    if report.shown != shots {
        report.shown = shots;
    }
}

#[cfg(test)]
mod tests {
    use guac_interface::model::Str;
    use guac_interface::sprite::{SpriteId, kind, props};
    use guac_interface::{Keeper, Model};
    use guac_ir::interface::{Content, Font, Glyph, Template};
    use guac_script::{Obj, Value};
    use guacamole::interface_host::{DRAWN_SPRITES, SpriteQuad};
    use guacamole::scripts::{Files, ScriptWorld, headless_handles, headless_objects};

    use super::*;

    fn glyph(c: char) -> Glyph {
        Glyph {
            char: c as u16,
            step: 40.0,
            offset: [0.0, 0.0],
            size: [40.0, 82.0],
            uv_min: [0.25, 0.5],
            uv_max: [0.5, 1.0],
            kern: [0; 4],
        }
    }

    fn template(name: &str) -> Template {
        Template {
            name: name.into(),
            object: 1,
            properties: props::VISIBLE | (1 << 3) | kind::TEXT,
            flags: 0,
            position: [0, 0],
            z_depth: 0.0,
            priority: 0.0,
            width: 0.0,
            height: 0.0,
            scale: [100.0; 3],
            color: [255, 255, 255, 255],
            replace_color: [0x80, 0x80, 0x80, 0],
            num_value: 0,
            depth: 0.0,
            init_matrix: Default::default(),
            matrix: Default::default(),
            content: Content::Container,
            string: None,
        }
    }

    /// A world with a counter's clone and another text's, each `7` in a font
    /// off `textures/font.ktx2`: the world and the counter's clone.
    fn world() -> (ScriptWorld, SpriteId) {
        world_with(|_, _| {})
    }

    /// [`world`], `then` given the model and the counter's clone first.
    fn world_with(then: impl FnOnce(&mut Model, SpriteId)) -> (ScriptWorld, SpriteId) {
        let mut m = Model::default();
        let font = m.add_font(Font {
            name: None,
            source: None,
            height: 82.0,
            base_line: 0.0,
            char_padding: 0.0,
            kern_amount: 0.0,
            color: [0.5, 0.5, 0.5, 1.0],
            atlas: "textures/font.ktx2".into(),
            atlas_size: [1024, 1024],
            glyphs: vec![glyph('7')],
        });
        let s = m.add_file_string(Obj { unit: 0, index: 3 }, "7", Str::default());
        let counter = m.add_template(None, &template(DRAWN_SPRITES[0]), s);
        let other = m.add_template(None, &template("Generic_Text"), s);
        m.set_font(counter, Some(font));
        m.set_font(other, Some(font));
        let clone = m.spawn(counter);
        m.spawn(other);
        let point = guac_interface::find("spriteinfo", "point size").unwrap();
        m.set(clone, point, Value::Int(82)).unwrap();
        then(&mut m, clone);
        let files = Files::default();
        let handles = headless_handles(&files);
        let mut w = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        w.set_interface(Keeper::new(m));
        (w, clone)
    }

    /// AS.99: a listed sprite's clone draws its glyph; another's doesn't;
    /// taken off, none is left.
    #[test]
    fn only_a_listed_sprites_clone_draws_and_none_once_its_gone() {
        let (mut w, _) = world();
        assert!(w.draws_sprites());
        let quads = w.drawn_sprites();
        assert_eq!(quads.len(), 1, "{quads:?}");
        let q = &quads[0];
        assert_eq!(q.sprite, DRAWN_SPRITES[0]);
        assert_eq!(q.image, "textures/font.ktx2");
        assert_eq!(q.uv, [0.25, 0.5, 0.5, 1.0]);
        assert_eq!(q.colour, [255, 255, 255, 255], "its colour by its letter's");
    }

    /// AS.99: a glyph drawn takes its letter's tint over its sprite's colour
    /// (the text colour converter's colour set), as the model draws it.
    #[test]
    fn a_drawn_glyph_takes_its_letters_tint() {
        let (mut w, _) = world_with(|m, clone| {
            let sprite = m.value_of(clone);
            let text = guac_interface::find("textcolorconverter", "text sprite").unwrap();
            m.set_global(text, sprite, &guac_interface::NoWorld)
                .unwrap();
            let colours = guac_interface::find("textcolorconverter", "color set").unwrap();
            let letter = [0x40, 0x80, 0xFF, 0xFF];
            m.set_global_elements(colours, &[Value::Color(u32::from_be_bytes(letter))])
                .unwrap();
        });
        let quads = w.drawn_sprites();
        assert_eq!(quads.len(), 1, "{quads:?}");
        assert_eq!(
            quads[0].colour,
            [127, 255, 255, 255],
            "half red, the rest full"
        );
    }

    /// AS.99: a quad lands at its share of the picture, its cut in the
    /// image's pixels, its alpha the sprite's, its body the colour asked.
    #[test]
    fn a_quad_lands_at_its_share_of_the_picture() {
        assert_eq!(place([640.0, 360.0, 704.0, 432.0]), [50.0, 50.0, 5.0, 10.0]);
        let quad = SpriteQuad {
            sprite: "Bomb_Counter".into(),
            image: "x".into(),
            rect: [640.0, 360.0, 704.0, 432.0],
            corners: [
                [640.0, 360.0],
                [704.0, 360.0],
                [704.0, 432.0],
                [640.0, 432.0],
            ],
            uv: [0.25, 0.5, 0.5, 1.0],
            colour: [255, 255, 255, 127],
            value: 7.0,
            art: false,
        };
        let (node, image, turn) = node(&quad, Vec2::new(1024.0, 512.0), Handle::default());
        assert_eq!(turn, UiTransform::from_rotation(Rot2::radians(0.0)));
        assert_eq!(node.left, percent(50.0));
        assert_eq!(node.height, percent(10.0));
        assert_eq!(
            image.rect,
            Some(Rect::new(256.0, 256.0, 512.0, 512.0)),
            "the glyph's cut"
        );
        assert!((image.color.alpha() - 127.0 / 255.0).abs() < 1e-3);
    }

    /// openspec AS.1930: a clock's hand, turned 30 degrees clockwise about
    /// its middle, lands unturned at its own width and height round the
    /// middle of the box its corners span, turned by the same 30 degrees.
    #[test]
    fn a_turned_quad_lands_at_its_own_size_turned() {
        let (w, h, t) = (40.0f32, 10.0f32, 30f32.to_radians());
        let c = [200.0f32, 100.0f32];
        let at = |x: f32, y: f32| {
            [
                c[0] + x * t.cos() - y * t.sin(),
                c[1] + x * t.sin() + y * t.cos(),
            ]
        };
        let corners = [
            at(-w / 2.0, -h / 2.0),
            at(w / 2.0, -h / 2.0),
            at(w / 2.0, h / 2.0),
            at(-w / 2.0, h / 2.0),
        ];
        let xs = corners.map(|p| p[0]);
        let ys = corners.map(|p| p[1]);
        let fold = |v: [f32; 4], f: fn(f32, f32) -> f32| v.into_iter().reduce(f).unwrap();
        let quad = SpriteQuad {
            sprite: "ClockHand".into(),
            image: "x".into(),
            rect: [
                fold(xs, f32::min),
                fold(ys, f32::min),
                fold(xs, f32::max),
                fold(ys, f32::max),
            ],
            corners,
            uv: [0.0, 0.0, 1.0, 1.0],
            colour: [255; 4],
            value: 0.0,
            art: true,
        };
        let (rect, turn) = unturned(&quad);
        let want = [
            c[0] - w / 2.0,
            c[1] - h / 2.0,
            c[0] + w / 2.0,
            c[1] + h / 2.0,
        ];
        for (got, want) in rect.iter().zip(want) {
            assert!((got - want).abs() < 1e-3, "{rect:?} against {want:?}");
        }
        assert!((turn - t).abs() < 1e-5, "turned {turn}");
    }

    /// openspec AS.1930: a timer's clock face draws its whole box (the box
    /// it hangs on, its hands and digits, all hung under it at any depth);
    /// a sprite hung elsewhere doesn't, nor the box's blur pane; with the
    /// face taken off, nothing.
    #[test]
    fn a_clocks_whole_box_draws_and_nothing_else() {
        let mut ids = Vec::new();
        let (mut w, _) = world_with(|m, counter| {
            let point = guac_interface::find("spriteinfo", "point size").unwrap();
            let s = m.add_file_string(Obj { unit: 0, index: 4 }, "7", Str::default());
            let font = m.sprite(counter).font;
            let mut make = |name: &str| {
                let t = m.add_template(None, &template(name), s);
                m.set_font(t, font);
                let c = m.spawn(t);
                m.set(c, point, Value::Int(82)).unwrap();
                c
            };
            let (boxed, frame, hand, digits, outside, blur) = (
                make("UI_Box"),
                make(guacamole::interface_host::DRAWN_BOXES[0]),
                make("ClockHand"),
                make("Digits"),
                make("Elsewhere"),
                make(guacamole::interface_host::UNDRAWN_IN_BOXES[0]),
            );
            m.attach(blur, Some(boxed));
            m.attach(frame, Some(boxed));
            m.attach(hand, Some(frame));
            m.attach(digits, Some(boxed));
            m.remove(counter);
            ids.extend([frame]);
            let _ = outside;
        });
        assert!(w.draws_sprites());
        let mut names: Vec<String> = w.drawn_sprites().into_iter().map(|q| q.sprite).collect();
        names.dedup();
        names.sort();
        assert_eq!(names, ["ClockFrame", "ClockHand", "Digits", "UI_Box"]);
        let mut k = w.interface().unwrap().clone();
        k.model_mut().remove(ids[0]);
        w.set_interface(k);
        assert!(!w.draws_sprites(), "the face gone");
        assert!(w.drawn_sprites().is_empty());
    }

    /// A world with a gesture prompt's pad icon (a model sprite on
    /// `ButtonIcons_HD_ps3.mdl`, as `UI_Controller_Prompt` hangs it) and a
    /// model sprite on another model: the world and the icon's clone.
    fn icon_world() -> (ScriptWorld, SpriteId) {
        let mut m = Model::default();
        let model = |name: &str, path: &str| Template {
            properties: props::VISIBLE | (1 << 3) | kind::MODEL,
            width: 100.0,
            height: 68.0,
            position: [320, 400],
            content: Content::Model(Some(path.into())),
            ..template(name)
        };
        let s = m.add_file_string(Obj { unit: 0, index: 3 }, "", Str::default());
        let icon = m.add_template(
            None,
            &model(
                "PS3Controller",
                "C:/tfb/Content/Models/UI/ButtonIcons_HD_ps3.mdl",
            ),
            s,
        );
        let other = m.add_template(
            None,
            &model("Spinner", "C:/tfb/Content/Models/UI/Other.mdl"),
            s,
        );
        let clone = m.spawn(icon);
        m.spawn(other);
        let files = Files::default();
        let handles = headless_handles(&files);
        let mut w = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        w.set_interface(Keeper::new(m));
        (w, clone)
    }

    /// openspec AS.1984: a gesture prompt's pad icon is read where the model
    /// lays it out, by its model's file name; another model's sprite isn't,
    /// and taken off, none is.
    #[test]
    fn a_gestures_pad_icon_is_read_where_the_model_lays_it() {
        let (mut w, clone) = icon_world();
        assert!(w.draws_icons());
        assert!(!w.draws_sprites(), "no listed sprite: the icon alone");
        let icons = w.drawn_icons();
        assert_eq!(icons.len(), 1, "{icons:?}");
        assert_eq!(icons[0].sprite, "PS3Controller");
        assert_eq!(icons[0].model, guacamole::interface_host::DRAWN_ICONS[0]);
        let [l, t, r, b] = icons[0].rect;
        assert!(r > l && b > t, "a rect: {:?}", icons[0].rect);
        let mut k = w.interface().unwrap().clone();
        k.model_mut().remove(clone);
        w.set_interface(k);
        assert!(!w.draws_icons(), "the prompt gone");
        assert!(w.drawn_icons().is_empty());
    }

    /// openspec AS.1984: the icon's image stands upright on the screen: the
    /// top button's mark at the top (the model's map runs up; a screen's
    /// rows run down), the corners outside the disc clear.
    #[test]
    fn a_gesture_icons_image_marks_the_top_at_the_top_and_clears_its_corners() {
        let image = icon_image(pad::prompt(pad::Labels::Position, pad::Face::North));
        let size = button_prompt::SIZE as usize;
        let data = image.data.unwrap();
        let at = |x: f32, y: f32| {
            let (x, y) = ((x * size as f32) as usize, (y * size as f32) as usize);
            let i = (y * size + x) * 4;
            [data[i], data[i + 1], data[i + 2], data[i + 3]]
        };
        let green = |c: [u8; 4]| c[1] > c[0] + 80;
        assert!(green(at(0.5, 0.24)), "the top's mark at the top");
        assert!(!green(at(0.5, 0.76)), "none at the bottom");
        assert_eq!(at(0.02, 0.02)[3], 0, "a corner clear");
        assert_eq!(at(0.5, 0.5)[3], 255, "the disc whole");
    }

    /// openspec AS.1984: on the TV the icon draws the TV's own prompt for
    /// the pad's top button (what every gesture is answered on), square in
    /// the middle of its rect, reported by its sprite's name; with the
    /// prompt gone, so is the overlay.
    #[test]
    fn a_gestures_pad_icon_draws_the_top_buttons_prompt_and_goes() {
        let (w, clone) = icon_world();
        let icon = icon_world().0.drawn_icons().remove(0);
        assert_eq!(
            icon_prompt(&icon, pad::Labels::Position),
            Some(pad::prompt(pad::Labels::Position, pad::Face::North))
        );
        let node = icon_node(&icon);
        let [l, t, r, b] = icon.rect;
        let side = (r - l).min(b - t);
        assert_eq!(node.width, percent(side / FRAME[0] * 100.0));
        assert_eq!(node.height, percent(side / FRAME[1] * 100.0));
        let mut app = app(w);
        app.update();
        let shown = app.world().resource::<SpriteReport>().shown.clone();
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert_eq!(shown[0].sprite, "PS3Controller");
        assert_eq!(shown[0].rect, icon.rect);
        let mut k = app
            .world()
            .resource::<ScriptWorld>()
            .interface()
            .unwrap()
            .clone();
        k.model_mut().remove(clone);
        app.world_mut()
            .resource_mut::<ScriptWorld>()
            .set_interface(k);
        app.update();
        app.update();
        assert_eq!(app.world().resource::<SpriteReport>().shown, []);
        let mut roots = app
            .world_mut()
            .query_filtered::<Entity, With<ScriptSprites>>();
        assert_eq!(roots.iter(app.world()).count(), 0, "the overlay gone");
    }

    fn app(world: ScriptWorld) -> App {
        let mut pads = LevelPads::default();
        pads.show();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .insert_resource(world)
            .insert_resource(pads)
            .add_plugins(ScriptSpritesPlugin);
        app
    }

    /// AS.99: on the TV a listed clone draws a node a glyph, reported with
    /// its number; its image not on the extract, it's refused by name and
    /// nothing draws; the sprite gone, the overlay goes with it.
    #[test]
    fn a_sprite_draws_and_goes_and_one_with_no_image_is_refused() {
        let (w, _) = world();
        let mut app = app(w);
        app.update();
        let report = app.world().resource::<SpriteReport>();
        assert_eq!(report.shown, []);
        assert_eq!(report.refused.len(), 1, "{report:?}");
        assert_eq!(report.refused[0].0, "textures/font.ktx2");
        // The read is made once, for the image.
        app.update();
        assert_eq!(app.world().resource::<SpriteReport>().refused.len(), 1);
        // Read: the image in, the sprite draws.
        let handle = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        app.world_mut()
            .resource_mut::<Images>()
            .0
            .insert("textures/font.ktx2".into(), Some(handle));
        app.update();
        app.update();
        let shown = app.world().resource::<SpriteReport>().shown.clone();
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert_eq!(shown[0].alpha, 255);
        let mut roots = app
            .world_mut()
            .query_filtered::<&Children, With<ScriptSprites>>();
        let drawn: Vec<usize> = roots.iter(app.world()).map(|c| c.len()).collect();
        assert_eq!(drawn, [1], "one root, its frame");
        let mut frames = app
            .world_mut()
            .query_filtered::<&Children, With<ScriptFrame>>();
        let drawn: Vec<usize> = frames.iter(app.world()).map(|c| c.len()).collect();
        assert_eq!(drawn, [1], "one frame, a node a glyph");
        // Gone, as the timer's shutdown takes it off.
        app.world_mut()
            .resource_mut::<ScriptWorld>()
            .set_interface(Keeper::new(Model::default()));
        app.update();
        app.update();
        assert_eq!(app.world().resource::<SpriteReport>().shown, []);
        let mut roots = app
            .world_mut()
            .query_filtered::<Entity, With<ScriptSprites>>();
        assert_eq!(roots.iter(app.world()).count(), 0, "the overlay gone");
    }

    /// openspec AS.2061: a quad's image is stretched over its node (the
    /// original stretches its uv rect over the quad), where Bevy's default
    /// fits it inside by aspect; an icon's square image keeps the default.
    #[test]
    fn a_quads_image_is_stretched_over_it_and_an_icons_is_not() {
        let quad = SpriteQuad {
            sprite: "ClockFrame".into(),
            image: "x".into(),
            rect: [100.0, 100.0, 300.0, 140.0],
            corners: [
                [100.0, 100.0],
                [300.0, 100.0],
                [300.0, 140.0],
                [100.0, 140.0],
            ],
            uv: [0.0, 0.0, 0.25, 1.0],
            colour: [255; 4],
            value: 0.0,
            art: true,
        };
        let (_, image, _) = node(&quad, Vec2::new(64.0, 64.0), Handle::default());
        assert_eq!(image.image_mode, NodeImageMode::Stretch);
        assert_eq!(ImageNode::default().image_mode, NodeImageMode::Auto);
    }

    /// openspec AS.2135: the model's texture flip reaches the image (209's
    /// clock box: its right cap and fill are the left ones' images with the
    /// uv's u ends swapped, and `Rect::new` sorts them back), and an art
    /// quad's image, stored bottom row first, is drawn upright (the box's
    /// top fade bright along the screen's top, not in a hard edge across the
    /// clock); a glyph's uv addresses its atlas's rows as stored.
    #[test]
    fn a_quads_flips_reach_its_image_and_art_is_drawn_upright() {
        let at = |uv: [f32; 4], art: bool| {
            let quad = SpriteQuad {
                sprite: "UI_ZoneTItle_Cap_(2)".into(),
                image: "x".into(),
                rect: [252.25, -13.5, 300.25, 133.5],
                corners: [
                    [252.25, -13.5],
                    [300.25, -13.5],
                    [300.25, 133.5],
                    [252.25, 133.5],
                ],
                uv,
                colour: [128, 128, 128, 255],
                value: 0.0,
                art,
            };
            let (_, image, _) = node(&quad, Vec2::new(32.0, 98.0), Handle::default());
            (image.flip_x, image.flip_y, image.rect)
        };
        let whole = Some(Rect::new(0.0, 0.0, 32.0, 98.0));
        assert_eq!(
            at([0.0, 0.0, 1.0, 1.0], true),
            (false, true, whole),
            "the left cap"
        );
        assert_eq!(
            at([1.0, 0.0, 0.0, 1.0], true),
            (true, true, whole),
            "the right cap"
        );
        assert_eq!(
            at([0.0, 1.0, 1.0, 0.0], true),
            (false, false, whole),
            "art flipped in v"
        );
        assert_eq!(
            at([0.0, 0.0, 1.0, 1.0], false),
            (false, false, whole),
            "a glyph"
        );
        assert_eq!(
            at([1.0, 0.0, 0.0, 1.0], false),
            (true, false, whole),
            "a glyph flipped in u"
        );
    }

    /// The overlay laid out by Bevy's UI on a `physical` target at
    /// `scale_factor`, as the TV's camera has it (`tv::scale_ui`'s
    /// UiScale), drawing `quads` on an image `side` px square: each quad's
    /// laid-out box, physical px (left, top, width, height).
    fn laid_out(physical: UVec2, scale_factor: f32, quads: &[[f32; 4]]) -> Vec<[f32; 4]> {
        use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
            bevy::image::TextureAtlasPlugin,
            bevy::input::InputPlugin,
            WindowPlugin {
                primary_window: None,
                exit_condition: bevy::window::ExitCondition::DontExit,
                ..default()
            },
            bevy::transform::TransformPlugin,
            bevy::text::TextPlugin,
            bevy::picking::DefaultPickingPlugins,
            bevy::ui::UiPlugin,
        ));
        let logical_height = physical.y as f32 / scale_factor;
        app.insert_resource(UiScale(logical_height / crate::tv::DESIGN_HEIGHT));
        app.world_mut().spawn((
            Camera2d,
            IsDefaultUiCamera,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: physical,
                        scale_factor,
                    }),
                    ..default()
                },
                ..default()
            },
        ));
        let image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        let mut spawned = Vec::new();
        let root = app.world_mut().spawn((ScriptSprites, root_node())).id();
        let frame = app
            .world_mut()
            .spawn((ScriptFrame, frame_node(), ChildOf(root)))
            .id();
        for r in quads {
            let quad = SpriteQuad {
                sprite: "ClockFrame".into(),
                image: "x".into(),
                rect: *r,
                corners: [[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]],
                uv: [0.0, 0.0, 1.0, 1.0],
                colour: [255; 4],
                value: 0.0,
                art: true,
            };
            let parts = node(&quad, Vec2::splat(8.0), image.clone());
            spawned.push(app.world_mut().spawn((parts, ChildOf(frame))).id());
        }
        app.update();
        app.update();
        spawned
            .into_iter()
            .map(|e| {
                let computed = app.world().get::<ComputedNode>(e).unwrap();
                let at = app.world().get::<UiGlobalTransform>(e).unwrap().translation;
                let size = computed.size();
                [at.x - size.x / 2.0, at.y - size.y / 2.0, size.x, size.y]
            })
            .collect()
    }

    /// openspec AS.2061: the model's 1280 by 720 frame lands as the largest
    /// 16:9 box the window holds, centred, at his desk's 5:3 (1561 by 939,
    /// and 3122 by 1878 at scale 2), at 16:9 and at 21:9: the frame's whole
    /// quad fills that box and a square quad stays square.
    #[test]
    fn the_models_frame_is_16_by_9_centred_in_any_window() {
        let whole = [0.0, 0.0, 1280.0, 720.0];
        let square = [600.0, 320.0, 680.0, 400.0];
        for (physical, scale) in [
            (UVec2::new(1561, 939), 1.0),
            (UVec2::new(3122, 1878), 2.0),
            (UVec2::new(1920, 1080), 1.0),
            (UVec2::new(2520, 1080), 1.0),
            (UVec2::new(3440, 1440), 1.0),
        ] {
            let got = laid_out(physical, scale, &[whole, square]);
            let (w, h) = (physical.x as f32, physical.y as f32);
            let fw = w.min(h * 16.0 / 9.0);
            let fh = fw * 9.0 / 16.0;
            let want = [(w - fw) / 2.0, (h - fh) / 2.0, fw, fh];
            for (g, x) in got[0].iter().zip(want) {
                assert!(
                    (g - x).abs() < 1.5,
                    "{physical}: the frame {:?} against {want:?}",
                    got[0]
                );
            }
            let [_, _, sw, sh] = got[1];
            assert!(
                (sw - sh).abs() < 1.0,
                "{physical}: a square quad {sw} by {sh}"
            );
        }
    }
}
