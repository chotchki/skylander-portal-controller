//! Writes small files in code for tests (`test-fixtures`): each object a
//! layout reads, every field a known value, at the offsets AC.4's tables
//! give, written as literals so a wrong reader constant shows.

use crate::igz::Location;
use crate::igz::builder::IgzBuilder;

pub use super::tfb::{HAVOK_MAGIC, LIP_SYNC_MAGIC};

/// Where [`sample`] put each object. Indexes follow creation order.
#[derive(Debug, Clone)]
pub struct Sample {
    pub bytes: Vec<u8>,
    pub model: Location,
    pub body: Location,
    /// Bare: the body's node, never read.
    pub actor: Location,
    /// Bare: the body's combiner, never read.
    pub combiner: Location,
    pub clip_table: Location,
    pub clip_info: Location,
    pub idle: Location,
    pub lip_sync: Location,
    pub image: Location,
    /// Two materials' `igAttrList`s.
    pub materials: [Location; 2],
    /// Units 0 (shared by both materials), 4 and 3.
    pub binds: [Location; 3],
    /// Colour (with the image) and a null-image normal map.
    pub textures: [Location; 2],
    /// An attribute with no layout here, in material 0.
    pub shader_mask: Location,
}

/// The tag byte tells the skeleton's payload from the clip's.
pub fn havok_bytes(tag: u8) -> Vec<u8> {
    [&HAVOK_MAGIC[..], &[tag; 8]].concat()
}

pub fn lip_sync_bytes() -> Vec<u8> {
    [&LIP_SYNC_MAGIC[..], &[0x11; 12]].concat()
}

fn at(base: Location, offset: u32) -> Location {
    base.offset_by(offset).expect("inside the section")
}

fn u16_be(b: &mut IgzBuilder, base: Location, offset: u32, values: &[u16]) {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_be_bytes()).collect();
    b.put_bytes(at(base, offset), &bytes);
}

fn floats(b: &mut IgzBuilder, base: Location, offset: u32, values: &[f32]) {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_be_bytes()).collect();
    b.put_bytes(at(base, offset), &bytes);
}

/// An `igDataList` at `list`: count, capacity and a memory ref to the
/// element pointers (`None` stays an unmarked zero).
pub fn list(b: &mut IgzBuilder, list: Location, blocks: u8, elements: &[Option<Location>]) {
    let n = elements.len() as u32;
    b.put_u32(at(list, 0x08), n);
    b.put_u32(at(list, 0x0C), n);
    if elements.is_empty() {
        b.null_memory_ref(at(list, 0x10), 0);
        return;
    }
    let data = b.memory_ref(at(list, 0x10), blocks, &vec![0; 4 * elements.len()], 0);
    for (i, e) in elements.iter().enumerate() {
        if let Some(target) = e {
            b.pointer(at(data, 4 * i as u32), *target);
        }
    }
}

/// `tfbInfo`'s fields: name, null directory, resolve state 1.
fn info(b: &mut IgzBuilder, o: Location, name: &str) {
    b.string(at(o, 0x08), name);
    b.put_bytes(at(o, 0x10), &[1]);
}

pub fn sample() -> Sample {
    let mut b = IgzBuilder::new();
    let model = b.object(0, "tfbPhysicsModel", 0x30);
    let body = b.object(0, "tfbPhysicsBody", 0x40);
    let actor = b.object(0, "igActor2", 0x28);
    let combiner = b.object(0, "tfbPhysicsCombinerLink", 0x3C);
    let clip_table = b.object(0, "AnimationInfoList", 0x18);
    let clip_info = b.object(0, "AnimationInfo", 0x44);
    let idle = b.object(0, "tfbPhysicsAnimation", 0x2C);
    let lip_sync = b.object(0, "tfbPhysicsAnimation", 0x2C);
    let image = b.object(0, "igImage2", 0x60);
    let materials = [(); 2].map(|_| b.object(0, "igAttrList", 0x18));
    let binds = [(); 3].map(|_| b.object(0, "tfbAlphaTextureUnitIDAttr", 0x20));
    let textures = [(); 2].map(|_| b.object(0, "igTextureAttr2", 0x40));
    let shader_mask = b.object(0, "igPixelShaderVariantMaskAttr", 0x18);
    let blocks = b.section(0x80);

    // tfbPhysicsModel.
    info(&mut b, model, "Eruptor.mdl");
    b.pointer(at(model, 0x14), body);
    b.import(at(model, 0x18), "models", "ActorParameters");
    b.pointer(at(model, 0x1C), clip_table);
    b.meta_object(at(model, 0x24), "objects", "EruptorAttachList");
    b.string(at(model, 0x28), "templates/eruptor");
    b.put_u32(at(model, 0x2C), 0x1234);

    // tfbPhysicsBody.
    info(&mut b, body, "Eruptor.ma");
    b.memory_ref(at(body, 0x14), blocks, &havok_bytes(0xA5), 2);
    b.put_u32(at(body, 0x1C), (-7i32) as u32);
    b.pointer(at(body, 0x20), actor);
    b.pointer(at(body, 0x24), combiner);
    b.null_memory_ref(at(body, 0x28), 0);
    b.pointer(at(body, 0x34), lip_sync);
    b.pointer(at(body, 0x38), idle);
    b.put_u32(at(body, 0x3C), 0x55);

    // Giants' clip tables have empty slots.
    list(&mut b, clip_table, blocks, &[Some(clip_info), None]);
    b.string(at(clip_info, 0x08), "Idle");
    b.put_u32(at(clip_info, 0x30), 0x610);
    b.string(at(clip_info, 0x34), "Eruptor_Idle");
    floats(&mut b, clip_info, 0x38, &[0.5]);
    b.pointer(at(clip_info, 0x3C), idle);
    info(&mut b, idle, "Eruptor_Idle.ma");
    b.memory_ref(at(idle, 0x14), blocks, &havok_bytes(0x5A), 2);
    b.put_u32(at(idle, 0x20), 0x610);
    b.put_u32(at(idle, 0x24), 7);
    info(&mut b, lip_sync, "vo_eruptor_01");
    b.memory_ref(at(lip_sync, 0x14), blocks, &lip_sync_bytes(), 2);
    b.put_u32(at(lip_sync, 0x20), 0x200);
    b.put_u32(at(lip_sync, 0x24), (-1i32) as u32);

    // igImage2, 8x4 DXT5 with two mips.
    b.string(at(image, 0x08), "eruptor_body");
    floats(&mut b, image, 0x10, &[1.0, 0.5, 0.25, 2.0]);
    floats(&mut b, image, 0x20, &[0.125, 0.0, -1.0, 0.0]);
    u16_be(&mut b, image, 0x30, &[8, 4, 1, 2, 6]);
    b.import(at(image, 0x3C), super::METAIMAGES, "dxt5_tile_big_ps3");
    b.put_u32(at(image, 0x40), 2);
    b.handle(at(image, 0x48), blocks, &[0xAB; 128], 5);
    b.put_u32(at(image, 0x50), u32::MAX);
    b.put_bytes(at(image, 0x58), &[1]);

    // Materials: binds (unit, texture, `_unitID`, `_data`), then textures.
    list(
        &mut b,
        materials[0],
        blocks,
        &[Some(binds[0]), Some(binds[1]), Some(shader_mask)],
    );
    list(
        &mut b,
        materials[1],
        blocks,
        &[Some(binds[2]), Some(binds[0])],
    );
    for (o, (unit, texture, unit_id, data)) in binds.into_iter().zip([
        (0u16, textures[0], -2i32, -3i32),
        (4, textures[1], -4, -5),
        (3, textures[0], -6, -7),
    ]) {
        u16_be(&mut b, o, 0x08, &[unit, 0xFFFF]);
        b.pointer(at(o, 0x10), texture);
        b.put_u32(at(o, 0x14), unit_id as u32);
        b.put_u32(at(o, 0x1C), data as u32);
    }
    b.pointer(at(binds[1], 0x18), textures[1]);
    for (i, o) in textures.into_iter().enumerate() {
        let i = i as u32;
        u16_be(&mut b, o, 0x08, &[0xFFFF, 2 + i as u16]);
        b.put_u32(at(o, 0x10), 0x5446_4E31 + i);
        b.put_bytes(at(o, 0x14), &[1]);
        for (k, offset) in [0x18, 0x1C, 0x20, 0x24, 0x28, 0x2C].into_iter().enumerate() {
            b.put_u32(at(o, offset), 0x10 * i + 1 + k as u32);
        }
        b.put_u32(at(o, 0x34), u32::MAX - i);
        b.put_u32(at(o, 0x38), 0x0A + i);
        b.put_u32(at(o, 0x3C), 0x0B + i);
    }
    b.pointer(at(textures[0], 0x30), image);
    Sample {
        bytes: b.build(),
        model,
        body,
        actor,
        combiner,
        clip_table,
        clip_info,
        idle,
        lip_sync,
        image,
        materials,
        binds,
        textures,
        shader_mask,
    }
}

/// Where [`script_sample`] put each roster object (AE.1).
#[derive(Debug, Clone)]
pub struct ScriptSample {
    pub bytes: Vec<u8>,
    pub string_info: Location,
    pub value_info: Location,
    pub set: Location,
    pub set_list: Location,
    pub light: Location,
    pub pack: Location,
    pub sprite: Location,
    pub texture_data: Location,
    pub bind: Location,
    pub texture: Location,
    pub image: Location,
}

/// One of each roster layout (AE.1), every field a distinct known value,
/// plus the bind, texture and image a portrait sprite reaches.
pub fn script_sample() -> ScriptSample {
    let mut b = IgzBuilder::new();
    let string_info = b.object(0, "StringInfo", 0x28);
    let value_info = b.object(0, "ValueInfo", 0x24);
    let set = b.object(0, "ScriptSet", 0x1C);
    let set_list = b.object(0, "ScriptSetList", 0x24);
    let light = b.object(0, "DirectionalLightInfo", 0x40);
    let pack = b.object(0, "LanguagePackInfo", 0x20);
    let sprite = b.object(0, "tfbSpriteInfo", 0xE4);
    let texture_data = b.object(0, "AnimatableTextureDataInfo", 0x34);
    let bind = b.object(0, "tfbAlphaTextureUnitIDAttr", 0x20);
    let texture = b.object(0, "igTextureAttr2", 0x40);
    let image = b.object(0, "igImage2", 0x60);
    let blocks = b.section(0x10);

    b.string(at(string_info, 0x08), "ItemName_Anvil");
    for (offset, value) in [(0x1C, 7u32), (0x20, 3), (0x24, (-2i32) as u32)] {
        b.put_u32(at(string_info, offset), value);
    }

    // EXNM 0 is IntMeasurement (the set's flagged `_editType`); the
    // ValueInfo's `_type` indexes it unflagged, as Giants' do.
    b.string(at(set, 0x08), "Element_Values");
    b.pointer(at(set, 0x18), set_list);
    b.put_u32(at(set_list, 0x08), 3);
    b.put_u32(at(set_list, 0x0C), 3);
    let data = b.memory_ref(at(set_list, 0x10), blocks, &[0; 12], 0);
    b.pointer(data, value_info);
    b.import(at(data, 4), "global.bld", "Minion_Names");
    b.meta_object(at(set_list, 0x18), "metaobject", "IntMeasurement");
    b.put_u32(at(set_list, 0x1C), 0x11);
    b.put_u32(at(set_list, 0x20), 0x22);

    b.string(at(value_info, 0x08), "ElementIndex_Fire");
    b.put_u32(at(value_info, 0x18), (-4i32) as u32);
    b.unflagged_meta(at(value_info, 0x1C), 0);
    b.put_u32(at(value_info, 0x20), 5);

    b.string(at(light, 0x08), "_spriteLight1");
    b.put_bytes(
        at(light, 0x18),
        &[80, 78, 66, 255, 21, 21, 21, 255, 145, 145, 145, 255],
    );
    floats(&mut b, light, 0x24, &[1.0, 1.0, 2.0, 3.0, -45.0, 0.0, 30.0]);

    b.string(at(pack, 0x08), "ENGLISH");
    b.put_bytes(at(pack, 0x10), &[1]);
    b.put_u32(at(pack, 0x14), 6);
    b.memory_ref(at(pack, 0x18), blocks, &[0, 0x61, 0, 0, 0, 0x62, 0, 0], 0);

    // The sprite: placement fields, then its own.
    b.string(at(sprite, 0x08), "Collection_MinionIcon_009");
    b.meta_object(at(sprite, 0x18), "metaobject", "TagList");
    b.put_u32(at(sprite, 0x1C), 0x8000_0001);
    b.put_u32(at(sprite, 0x20), 42);
    floats(&mut b, sprite, 0x24, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    floats(&mut b, sprite, 0x3C, &[7.0, 8.0, 9.0, 10.0, 11.0, 12.0]);
    b.put_u32(at(sprite, 0x54), 5);
    b.put_u32(at(sprite, 0x68), (-1i32) as u32);
    b.pointer(at(sprite, 0x74), string_info);
    floats(&mut b, sprite, 0x78, &[13.0, 14.0, 15.0, 16.0, 17.0, 18.0]);
    b.import(at(sprite, 0x98), "global.bld", "ResetTemplate");
    b.put_u32(at(sprite, 0x9C), 9);
    b.put_u32(at(sprite, 0xA0), 0x1800_0000);
    u16_be(&mut b, sprite, 0xA4, &[0xFFF0, 0x0020]);
    b.put_u32(at(sprite, 0xA8), 0x2001_4408);
    floats(
        &mut b,
        sprite,
        0xAC,
        &[0.5, -3.0, 256.0, 128.0, 1.0, 2.0, 3.0],
    );
    b.put_bytes(at(sprite, 0xC8), &[0x80, 0x81, 0x82, 0xFF, 1, 2, 3, 0]);
    b.pointer(at(sprite, 0xD0), texture_data);
    b.pointer(at(sprite, 0xD4), string_info);
    b.put_u32(at(sprite, 0xD8), 77);
    floats(&mut b, sprite, 0xDC, &[100.0]);

    info(&mut b, texture_data, "portraits/eruptor.png");
    b.null_memory_ref(at(texture_data, 0x14), 0);
    b.put_u32(at(texture_data, 0x1C), 0x77);
    b.put_u32(at(texture_data, 0x24), 256);
    b.put_u32(at(texture_data, 0x28), 128);
    b.put_u32(at(texture_data, 0x2C), 3);
    b.pointer(at(texture_data, 0x30), bind);

    b.pointer(at(bind, 0x10), texture);
    b.put_u32(at(bind, 0x14), u32::MAX);
    b.put_u32(at(bind, 0x1C), u32::MAX);
    b.pointer(at(texture, 0x30), image);
    b.string(at(image, 0x08), "eruptor.png");
    u16_be(&mut b, image, 0x30, &[4, 4, 1, 1, 1]);
    b.import(at(image, 0x3C), super::METAIMAGES, "dxt5_big_ps3");
    b.handle(at(image, 0x48), blocks, &[0x5A; 0x80], 5);

    ScriptSample {
        bytes: b.build(),
        string_info,
        value_info,
        set,
        set_list,
        light,
        pack,
        sprite,
        texture_data,
        bind,
        texture,
        image,
    }
}

/// Where [`interface_sample`] put each interface object (AT.1).
#[derive(Debug, Clone)]
pub struct InterfaceSample {
    pub bytes: Vec<u8>,
    /// A text sprite, its context the font data below.
    pub sprite: Location,
    pub sprite_list: Location,
    /// Bare: the sprite's context, never read.
    pub font_data: Location,
}

/// A text sprite and its list (AT.1), every field a distinct known value.
pub fn interface_sample() -> InterfaceSample {
    let mut b = IgzBuilder::new();
    let sprite = b.object(0, "tfbSpriteInfo", 0xE4);
    let sprite_list = b.object(0, "SpriteInfoList", 0x18);
    let font_data = b.object(0, "FontDataInfo", 0x24);
    let blocks = b.section(0x10);

    b.string(at(sprite, 0x08), "Generic_TextBox");
    b.pointer(at(sprite, 0x74), sprite_list);
    b.put_u32(at(sprite, 0xA0), 0x0002_0000);
    u16_be(&mut b, sprite, 0xA4, &[0x0140, 0xFEC0]);
    // Text, crossfade, centred, anchors 6 and 4, visible, 84 points, dirty.
    b.put_u32(at(sprite, 0xA8), 0x20A9_4649);
    floats(
        &mut b,
        sprite,
        0xAC,
        &[0.0, -2.0, 237.0, 96.0, 100.0, 100.0, 100.0],
    );
    b.put_bytes(
        at(sprite, 0xC8),
        &[0x80, 0x80, 0x80, 0xFF, 0x80, 0x80, 0x80, 0],
    );
    b.pointer(at(sprite, 0xD0), font_data);
    floats(&mut b, sprite, 0xDC, &[100.0]);
    list(&mut b, sprite_list, blocks, &[]);

    InterfaceSample {
        bytes: b.build(),
        sprite,
        sprite_list,
        font_data,
    }
}

/// Seeds for the property test.
pub fn seeds() -> Vec<Vec<u8>> {
    vec![
        sample().bytes,
        script_sample().bytes,
        interface_sample().bytes,
    ]
}
