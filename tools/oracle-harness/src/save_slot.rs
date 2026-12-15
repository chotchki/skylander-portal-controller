//! A story save slot written for the oracle (the as-oracle-saves lane): the
//! original's slot with its first `n` adventures marked done, so the title's
//! load starts the game past them (in the hub, at the stage and with the next
//! chapter on offer that `n` gives) and any chapter can be reached from a cold
//! boot.
//!
//! What a slot file is, as read off saves the oracle wrote itself: the save's
//! 32-bit words big-endian, then a 4-byte trailer that is FNV-1a (32-bit) over
//! every byte before it, big-endian. Nothing is enciphered. Which bits mean
//! what is the save layout guacamole's VM reads off the disc's own save
//! scripts (`guacamole::story_save::Layout`, serialized as JSON): every param
//! a bit field at a bit index, low bit first across the words. The layout is
//! read from a file outside the tree, never compiled in, since its numbers
//! come off the disc.
//!
//! The output goes through the work-tree refusal like every harness output: a
//! save slot is game data.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

/// One param of the layout, as `guacamole::story_save::Param` serializes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Param {
    pub name: String,
    pub header: bool,
    pub bit: u32,
    pub bits: u32,
    pub fields: u32,
    pub signed: bool,
}

/// The save layout, as `guacamole::story_save::Layout` serializes (fields
/// this module doesn't read are ignored).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Layout {
    pub params: Vec<Param>,
    pub adventures: Vec<String>,
    pub slot_words: usize,
}

impl Layout {
    pub fn read(path: &Path) -> Result<Layout> {
        let text =
            fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
    }

    fn slot_param(&self, name: &str) -> Result<&Param> {
        match self.params.iter().find(|p| p.name == name) {
            Some(p) if p.header => bail!("{name:?} is a header param, not the slot's"),
            Some(p) => Ok(p),
            None => bail!("the layout has no param {name:?}"),
        }
    }
}

/// The save trailer's checksum: FNV-1a with the standard 32-bit offset basis
/// and prime.
pub fn fnv1a(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5u32, |h, &b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// The words of a save file whose trailer reads, or why it doesn't.
pub fn words(file: &[u8]) -> Result<Vec<u32>> {
    if file.len() < 4 || !file.len().is_multiple_of(4) {
        bail!(
            "a save file is whole words and a trailer: {} bytes",
            file.len()
        );
    }
    let (body, tail) = file.split_at(file.len() - 4);
    let stored = u32::from_be_bytes(tail.try_into().expect("4 bytes"));
    let sum = fnv1a(body);
    if stored != sum {
        bail!("the trailer reads {stored:08x}, the body sums to {sum:08x}");
    }
    Ok(body
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_be_bytes(*c))
        .collect())
}

/// `words` as a save file: big-endian, the FNV-1a trailer after.
pub fn file(words: &[u32]) -> Vec<u8> {
    let mut out: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    let sum = fnv1a(&out);
    out.extend_from_slice(&sum.to_be_bytes());
    out
}

/// `bits` bits of `x` into `words` from bit `at`, low bit first across the
/// words (bit k is bit k % 32 of word k / 32).
pub fn put_field(words: &mut [u32], at: u32, bits: u32, x: u64) {
    for j in 0..bits {
        let k = (at + j) as usize;
        let mask = 1u32 << (k % 32);
        if (x >> j) & 1 == 1 {
            words[k / 32] |= mask;
        } else {
            words[k / 32] &= !mask;
        }
    }
}

/// `bits` bits of `words` from bit `at`, unsigned.
pub fn field(words: &[u32], at: u32, bits: u32) -> u64 {
    (0..bits).fold(0u64, |v, j| {
        let k = (at + j) as usize;
        v | (u64::from((words[k / 32] >> (k % 32)) & 1) << j)
    })
}

/// The template's words with fields `0..done` of `param` set to `value`.
/// Refuses a template whose trailer doesn't read or whose length isn't the
/// layout's, more fields than the param holds, or a value wider than a field.
pub fn with_done(
    layout: &Layout,
    template: &[u8],
    param: &str,
    done: u32,
    value: u64,
) -> Result<Vec<u8>> {
    let mut w = words(template).context("the template")?;
    if w.len() != layout.slot_words {
        bail!(
            "the template holds {} words, the layout's slot {}",
            w.len(),
            layout.slot_words
        );
    }
    let p = layout.slot_param(param)?;
    if done > p.fields {
        bail!("{param:?} holds {} fields, asked {done}", p.fields);
    }
    if p.bits < 64 && value >> p.bits != 0 {
        bail!("{value} is wider than {param:?}'s {} bits", p.bits);
    }
    let end = p.bit as usize + (p.fields * p.bits) as usize;
    if end > w.len() * 32 {
        bail!("{param:?} runs past the slot's words");
    }
    for i in 0..done {
        put_field(&mut w, p.bit + i * p.bits, p.bits, value);
    }
    Ok(file(&w))
}

/// `oracle save slot`: the slot written to `out` (refused inside a work
/// tree); prints the adventures it marks.
pub fn write_slot(
    layout_path: &Path,
    template: &Path,
    param: &str,
    done: u32,
    value: u64,
    out: &Path,
) -> Result<()> {
    let layout = Layout::read(layout_path)?;
    let bytes = fs::read(template).with_context(|| format!("reading {}", template.display()))?;
    let slot = with_done(&layout, &bytes, param, done, value)?;
    // The refusal runs on the folder: on an existing file it hands back the
    // path with a trailing separator, which no write takes (a slot is written
    // over the home's own).
    let name = out.file_name().context("--out names no file")?;
    let dir = out.parent().filter(|d| !d.as_os_str().is_empty());
    let out = rrc_dump::output::refuse_repo_output(dir.unwrap_or(Path::new(".")))?.join(name);
    fs::write(&out, &slot).with_context(|| format!("writing {}", out.display()))?;
    let marked: Vec<&str> = layout
        .adventures
        .iter()
        .take(done as usize)
        .map(String::as_str)
        .collect();
    println!(
        "{}: {done} of {param:?} set to {value} ({}), trailer {:08x}",
        out.display(),
        marked.join(", "),
        u32::from_be_bytes(slot[slot.len() - 4..].try_into().expect("4 bytes"))
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout {
            params: vec![
                Param {
                    name: "flags".into(),
                    header: false,
                    bit: 26,
                    bits: 12,
                    fields: 4,
                    signed: false,
                },
                Param {
                    name: "head".into(),
                    header: true,
                    bit: 0,
                    bits: 8,
                    fields: 1,
                    signed: false,
                },
            ],
            adventures: vec!["a".into(), "b".into(), "c".into(), "d".into()],
            slot_words: 3,
        }
    }

    #[test]
    fn fnv1a_is_the_published_32_bit_function() {
        // The reference vectors of FNV's authors (isthe.com/chongo/tech/comp/fnv).
        assert_eq!(fnv1a(b""), 0x811c_9dc5);
        assert_eq!(fnv1a(b"a"), 0xe40c_292c);
        assert_eq!(fnv1a(b"foobar"), 0xbf9c_f968);
    }

    #[test]
    fn a_file_is_its_words_big_endian_then_the_trailer() {
        let f = file(&[0x0102_0304, 0xa0b0_c0d0]);
        assert_eq!(&f[..8], &[1, 2, 3, 4, 0xa0, 0xb0, 0xc0, 0xd0]);
        assert_eq!(
            u32::from_be_bytes(f[8..].try_into().unwrap()),
            fnv1a(&f[..8])
        );
        assert_eq!(words(&f).unwrap(), [0x0102_0304, 0xa0b0_c0d0]);
    }

    #[test]
    fn a_trailer_that_doesnt_sum_or_a_ragged_file_is_refused() {
        let mut f = file(&[7, 8]);
        *f.last_mut().unwrap() ^= 1;
        assert!(words(&f).unwrap_err().to_string().contains("trailer"));
        assert!(words(&[0, 0, 0]).is_err());
        assert!(words(&[0; 9]).is_err());
        // Ragged but summing: five body bytes under a good trailer.
        let mut ragged = vec![1, 2, 3, 4, 5];
        ragged.extend_from_slice(&fnv1a(&ragged).to_be_bytes());
        assert!(
            words(&ragged)
                .unwrap_err()
                .to_string()
                .contains("whole words")
        );
    }

    #[test]
    fn fields_pack_low_bit_first_across_words() {
        let mut w = [0u32; 2];
        // 12 bits from bit 26: six in word 0's top, six in word 1's bottom.
        put_field(&mut w, 26, 12, 0xabc);
        assert_eq!(w[0], 0x3c << 26);
        assert_eq!(w[1], 0x2a);
        assert_eq!(field(&w, 26, 12), 0xabc);
        put_field(&mut w, 26, 12, 0);
        assert_eq!(w, [0, 0]);
    }

    #[test]
    fn done_sets_the_first_n_fields_and_nothing_else() {
        let template = file(&[(1 << 26) - 1, 0, 0x55 << 16]);
        let out = with_done(&layout(), &template, "flags", 2, 0x181).unwrap();
        let w = words(&out).unwrap();
        assert_eq!(field(&w, 26, 12), 0x181);
        assert_eq!(field(&w, 38, 12), 0x181);
        assert_eq!(field(&w, 50, 12), 0);
        assert_eq!(field(&w, 62, 12), 0);
        // The bits round the param are the template's.
        assert_eq!(w[0] & ((1 << 26) - 1), (1 << 26) - 1);
        assert_eq!(w[2], 0x55 << 16);
    }

    #[test]
    fn none_done_writes_the_template_back_byte_for_byte() {
        let template = file(&[0x1234_5678, 0x9abc_def0, 0x0fed_cba9]);
        assert_eq!(
            with_done(&layout(), &template, "flags", 0, 1).unwrap(),
            template
        );
    }

    #[test]
    fn a_template_or_an_ask_the_layout_doesnt_fit_is_refused() {
        let l = layout();
        let short = file(&[0, 0]);
        assert!(with_done(&l, &short, "flags", 1, 1).is_err(), "two words");
        let t = file(&[0, 0, 0]);
        assert!(with_done(&l, &t, "flags", 5, 1).is_err(), "past the fields");
        assert!(with_done(&l, &t, "flags", 1, 0x1000).is_err(), "too wide");
        assert!(with_done(&l, &t, "head", 1, 1).is_err(), "the header's");
        assert!(with_done(&l, &t, "nope", 1, 1).is_err(), "not in it");
    }

    #[test]
    fn a_slot_is_written_over_an_existing_file_outside_the_tree() {
        let dir = tempfile::tempdir().unwrap();
        let layout = dir.path().join("layout.json");
        fs::write(
            &layout,
            r#"{"params":[{"name":"flags","header":false,"bit":26,"bits":12,
            "fields":4,"signed":false}],"adventures":["a","b","c","d"],"slot_words":3}"#,
        )
        .unwrap();
        let template = dir.path().join("template");
        fs::write(&template, file(&[0, 0, 0])).unwrap();
        let out = dir.path().join("E_SLOT_1");
        fs::write(&out, b"the home's old slot").unwrap();
        write_slot(&layout, &template, "flags", 1, 1, &out).unwrap();
        let w = words(&fs::read(&out).unwrap()).unwrap();
        assert_eq!(field(&w, 26, 12), 1);
    }

    #[test]
    fn the_layout_reads_as_guacamole_writes_it() {
        let json = r#"{"params":[{"name":"flags","header":false,"bit":26,"bits":12,
            "fields":4,"signed":false}],"adventures":["a"],"slot_words":3,"header_words":1}"#;
        let l: Layout = serde_json::from_str(json).unwrap();
        assert_eq!(l.params[0].bit, 26);
        assert_eq!(l.slot_words, 3);
    }
}
