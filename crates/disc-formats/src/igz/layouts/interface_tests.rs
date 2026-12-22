//! AT.1: the sprite layouts the interface files hold, on objects built in
//! code.

use super::builder::{InterfaceSample, interface_sample};
use super::*;
use crate::igz::builder::IgzBuilder;

fn index(igz: &Igz<'_>, at: Location) -> usize {
    igz.object_at(at).expect("an object there").0
}

fn at(base: Location, offset: u32) -> Location {
    base.offset_by(offset).unwrap()
}

fn sampled() -> (InterfaceSample, Vec<u8>) {
    let s = interface_sample();
    let bytes = s.bytes.clone();
    (s, bytes)
}

#[test]
fn a_text_sprite_reads_its_bits_and_list() {
    let (s, bytes) = sampled();
    let igz = Igz::parse(&bytes).unwrap();
    let sprite = SpriteInfo::read(&igz, index(&igz, s.sprite)).unwrap();
    assert_eq!(sprite.properties, 0x20A9_4649);
    assert_eq!(
        sprite.bits(),
        SpriteBits {
            visual_type: 1,
            blend_mode: 1,
            justification: 1,
            alignment: 6,
            align_to_parent: 4,
            visible: true,
            point_size: 84,
            dirty: true,
            string_width_valid: false,
        }
    );
    assert_eq!(sprite.bits().kind(), VisualType::Text);
    assert_eq!(VISUAL_TYPES[1], "text");
    assert_eq!(ALIGNMENTS[6], "bottom-left");
    // 12.4 halves: x 20, y -20.
    assert_eq!(sprite.position, [0x0140, -0x0140]);
    assert_eq!(
        sprite.placement.attached_objects,
        ObjectRef::Object(index(&igz, s.sprite_list))
    );
    let list = SpriteInfoList::read(&igz, index(&igz, s.sprite_list)).unwrap();
    assert_eq!((list.list.count, list.elements.len()), (0, 0));
    assert_eq!(
        sprite.context_data_info,
        ObjectRef::Object(index(&igz, s.font_data))
    );
    // A text sprite has no texture context.
    assert_eq!(sprite.texture_data(&igz), None);
}

/// Each field's own bits, set one at a time in an otherwise clear word.
#[test]
fn each_sprite_bit_lands_in_its_own_field() {
    let fields: [(&str, BitField); 9] = [
        ("visual type", SpriteBits::VISUAL_TYPE),
        ("blend mode", SpriteBits::BLEND_MODE),
        ("justification", SpriteBits::JUSTIFICATION),
        ("alignment", SpriteBits::ALIGNMENT),
        ("align to parent", SpriteBits::ALIGN_TO_PARENT),
        ("visible", SpriteBits::VISIBLE),
        ("point size", SpriteBits::POINT_SIZE),
        ("dirty", SpriteBits::DIRTY),
        ("string width valid", SpriteBits::STRING_WIDTH_VALID),
    ];
    let read = |b: SpriteBits| -> [u32; 9] {
        [
            u32::from(b.visual_type),
            u32::from(b.blend_mode),
            u32::from(b.justification),
            u32::from(b.alignment),
            u32::from(b.align_to_parent),
            u32::from(b.visible),
            u32::from(b.point_size),
            u32::from(b.dirty),
            u32::from(b.string_width_valid),
        ]
    };
    // The registration function's shifts and widths, as literals.
    let expected: [(u32, u32); 9] = [
        (0, 3),
        (3, 3),
        (6, 2),
        (8, 4),
        (12, 4),
        (16, 1),
        (17, 12),
        (29, 1),
        (30, 1),
    ];
    for ((name, field), (shift, width)) in fields.iter().zip(expected) {
        assert_eq!((field.shift, field.width), (shift, width), "{name}");
    }
    for bit in 0..32 {
        let word = 1u32 << bit;
        let got = read(SpriteBits::from_word(word));
        let owner = expected
            .iter()
            .position(|&(shift, width)| bit >= shift && bit < shift + width);
        for (i, value) in got.iter().enumerate() {
            let want = match owner {
                Some(o) if o == i => 1 << (bit - expected[o].0),
                _ => 0,
            };
            assert_eq!(*value, want, "bit {bit}, {}", fields[i].0);
        }
        // Every bit but 31 round-trips.
        let back = SpriteBits::from_word(word).to_word();
        assert_eq!(back, if bit == 31 { 0 } else { word }, "bit {bit}");
    }
}

#[test]
fn a_bitfield_sets_only_its_bits() {
    let f = BitField::new(8, 4);
    assert_eq!(f.mask(), 0xF);
    assert_eq!(f.set(0xFFFF_FFFF, 0), 0xFFFF_F0FF);
    assert_eq!(f.set(0, 0x1F), 0xF00);
    assert_eq!(f.get(0x0000_0A00), 0xA);
}

/// A zeroed list at its MTSZ reads; four short or long is refused by its
/// type's size check, and a reader handed another type names the type it
/// wanted.
#[test]
fn a_sprite_list_refuses_a_short_object_and_a_stranger() {
    let (ty, size) = ("SpriteInfoList", 0x18);
    assert_eq!(file_size(ty), Some(size));
    let zeroed = |mtsz: u32| {
        let mut b = IgzBuilder::new();
        let o = b.object(0, ty, mtsz);
        if 0x10 + 8 <= mtsz {
            b.null_memory_ref(at(o, 0x10), 0);
        }
        b.build()
    };
    let read = |bytes: &[u8]| SpriteInfoList::read(&Igz::parse(bytes).unwrap(), 0).map(drop);
    read(&zeroed(size)).unwrap();
    for wrong in [size - 4, size + 4] {
        let e = read(&zeroed(wrong)).unwrap_err();
        assert_eq!(
            (e.field, e.kind),
            (
                "MTSZ",
                ErrorKind::Unsupported {
                    value: wrong.into()
                }
            ),
            "{ty} at {wrong:#x}"
        );
    }
    // Another type of the same size, refused with the wanted type named.
    let mut b = IgzBuilder::new();
    b.object(0, "igSomethingElse", size);
    match read(&b.build()).unwrap_err().kind {
        ErrorKind::WrongType { expected, found } => {
            assert_eq!((expected, found.as_str()), (ty, "igSomethingElse"))
        }
        other => panic!("{ty}: {other:?}"),
    }
}
