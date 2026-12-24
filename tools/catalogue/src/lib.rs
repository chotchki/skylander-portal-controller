//! The catalogue of toys, `data/catalogue.json`: built from a pack as the
//! server's indexer reads it, and compared with the emulator's own figure table.
//!
//! Facts about toys only. From a figure's file the tool reads the two id words
//! in its header; every name, game, element and category comes from the pack's
//! folder and file names, through the indexer.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use skylander_core::{Category, Element, GameOfOrigin, TagIdentity, TagVariant, ToyTypeId};
use skylander_sky_parser::{OFFSET_FIGURE_ID, OFFSET_VARIANT};

/// One toy: a toy id and the raw variant word its tag carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub toy_id: u16,
    /// The raw word, year code and all: what a new figure's file has to hold.
    pub variant: u16,
    /// The product's figure id, which masks the variant.
    pub id: String,
    pub name: String,
    pub game: GameOfOrigin,
    pub element: Option<Element>,
    pub category: Category,
    pub variant_group: String,
    pub variant_tag: String,
    /// Present only where two entries share `id`: whether this is the one the
    /// id opens in the server's `figure_index` today (the last in name order).
    /// That is what placing a figure uses; STATS, RESET and the crash restore
    /// search the list and open the other one (OpenSpec BA.22).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens_id: Option<bool>,
}

/// One figure file of the pack, as the indexer classified it.
#[derive(Debug, Clone)]
pub struct Sighting {
    pub toy_id: u16,
    pub variant: u16,
    pub name: String,
    pub game: GameOfOrigin,
    pub element: Option<Element>,
    pub category: Category,
    pub variant_group: String,
    pub variant_tag: String,
}

/// File names in the pack that aren't the toy's name: (toy id, raw variant,
/// name, variant group, variant tag).
const NAME_FIXES: &[(u16, u16, &str, &str, &str)] = &[
    // A dumper's own label for a second Wind Up; the emulator's table has no
    // entry for this variant to take a name from.
    (3011, 0x2404, "Wind Up", "Wind Up", "Alternate"),
];

pub fn product_id(toy_id: u16, variant: u16) -> String {
    TagIdentity::new(
        ToyTypeId::new(toy_id.into()),
        TagVariant::new(variant).mask_to_identity(),
    )
    .to_canonical_id_string()
}

fn read_word(file: &mut File, at: usize) -> Result<u16> {
    let mut word = [0u8; 2];
    file.seek(SeekFrom::Start(at as u64))?;
    file.read_exact(&mut word)?;
    Ok(u16::from_le_bytes(word))
}

/// Index a pack as the server does at start, then read each file's two id
/// words. In the index's name order, ties broken by path.
pub fn sightings(pack: &Path) -> Result<Vec<Sighting>> {
    // A wrong path would otherwise scan as an empty pack and write an empty catalogue.
    ensure!(pack.is_dir(), "no pack at {}", pack.display());
    let mut figures = skylander_indexer::scan(pack)?;
    figures.sort_by(|a, b| (&a.canonical_name, &a.sky_path).cmp(&(&b.canonical_name, &b.sky_path)));
    figures
        .into_iter()
        .map(|f| {
            let what = || format!("{} ({:?})", f.canonical_name, f.game);
            let identity = f
                .tag_identity
                .with_context(|| format!("{}: the indexer read no identity", what()))?;
            let mut file = File::open(&f.sky_path).with_context(what)?;
            let toy_id = read_word(&mut file, OFFSET_FIGURE_ID).with_context(what)?;
            let variant = read_word(&mut file, OFFSET_VARIANT).with_context(what)?;
            ensure!(
                product_id(toy_id, variant) == identity.to_canonical_id_string(),
                "{}: id words {toy_id} {variant:#06x} aren't the indexer's {identity}",
                what()
            );
            Ok(Sighting {
                toy_id,
                variant,
                name: f.canonical_name,
                game: f.game,
                element: f.element,
                category: f.category,
                variant_group: f.variant_group,
                variant_tag: f.variant_tag,
            })
        })
        .collect()
}

/// Which of one toy's folders wins: the earliest game, so that it stays listed
/// in every game any of its folders would have listed it in.
fn game_rank(game: GameOfOrigin) -> u8 {
    match game {
        GameOfOrigin::CrossGame => 0,
        GameOfOrigin::SpyrosAdventure => 1,
        GameOfOrigin::Giants => 2,
        GameOfOrigin::SwapForce => 3,
        GameOfOrigin::TrapTeam => 4,
        GameOfOrigin::Superchargers => 5,
        GameOfOrigin::Imaginators => 6,
    }
}

/// The catalogue of `sightings` (in the index's order), and a line for every
/// set of id words the pack files more than once.
pub fn build(sightings: &[Sighting]) -> (Vec<Entry>, Vec<String>) {
    let mut toys: BTreeMap<(u16, u16), Vec<&Sighting>> = BTreeMap::new();
    // The id's opener, as a map filled in index order leaves it.
    let mut opener: BTreeMap<String, (u16, u16)> = BTreeMap::new();
    for s in sightings {
        toys.entry((s.toy_id, s.variant)).or_default().push(s);
        opener.insert(product_id(s.toy_id, s.variant), (s.toy_id, s.variant));
    }
    let mut shared: BTreeMap<String, usize> = BTreeMap::new();
    for &(toy_id, variant) in toys.keys() {
        *shared.entry(product_id(toy_id, variant)).or_default() += 1;
    }

    let mut repeats = Vec::new();
    let entries = toys
        .into_iter()
        .map(|((toy_id, variant), mut files)| {
            // Stable: within one game the first in name order stays first.
            files.sort_by_key(|s| game_rank(s.game));
            let s = files[0];
            if files.len() > 1 {
                let seen: Vec<String> = files
                    .iter()
                    .map(|f| format!("{} ({:?}, {:?})", f.name, f.game, f.category))
                    .collect();
                repeats.push(format!(
                    "{toy_id} {variant:#06x}: {}; kept the first",
                    seen.join(" | ")
                ));
            }
            let id = product_id(toy_id, variant);
            let fix = NAME_FIXES
                .iter()
                .find(|fix| (fix.0, fix.1) == (toy_id, variant));
            let (name, variant_group, variant_tag) = match fix {
                Some(&(_, _, name, group, tag)) => (name.into(), group.into(), tag.into()),
                None => (
                    s.name.clone(),
                    s.variant_group.clone(),
                    s.variant_tag.clone(),
                ),
            };
            Entry {
                toy_id,
                variant,
                opens_id: (shared[&id] > 1).then(|| opener[&id] == (toy_id, variant)),
                id,
                name,
                game: s.game,
                element: s.element,
                category: s.category,
                variant_group,
                variant_tag,
            }
        })
        .collect();
    (entries, repeats)
}

/// The committed file's bytes.
pub fn render(entries: &[Entry]) -> Result<String> {
    Ok(serde_json::to_string_pretty(entries)? + "\n")
}

/// One line of the emulator's figure table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableEntry {
    pub toy_id: u16,
    pub variant: u16,
    pub name: String,
}

/// Read `list_skylanders` out of the emulator's `skylander_dialog.cpp`. Any line
/// of the table that isn't blank, a comment or an entry is an error, so a new
/// shape upstream can't drop entries from the report unnoticed.
pub fn parse_table(source: &str) -> Result<Vec<TableEntry>> {
    let mut lines = source
        .lines()
        .skip_while(|l| !(l.contains("list_skylanders") && l.trim_end().ends_with('{')));
    ensure!(lines.next().is_some(), "no list_skylanders table");
    let mut table = Vec::new();
    for line in lines {
        let line = line.trim();
        if line == "};" {
            return Ok(table);
        }
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        table.push(parse_line(line).with_context(|| format!("table line: {line}"))?);
    }
    bail!("the list_skylanders table never closes")
}

/// `{{16, 0x1801}, "Name"},`, maybe with a comment after it.
fn parse_line(line: &str) -> Option<TableEntry> {
    let rest = line.strip_prefix("{{")?;
    let (toy_id, rest) = rest.split_once(',')?;
    let (variant, rest) = rest.split_once('}')?;
    let (_, rest) = rest.split_once('"')?;
    let (name, tail) = rest.split_once('"')?;
    let tail = tail.trim_start().strip_prefix('}')?;
    let tail = tail.strip_prefix(',').unwrap_or(tail).trim_start();
    if !(tail.is_empty() || tail.starts_with("//")) {
        return None;
    }
    let variant = variant.trim();
    let hex = variant
        .strip_prefix("0x")
        .or_else(|| variant.strip_prefix("0X"))?;
    Some(TableEntry {
        toy_id: toy_id.trim().parse().ok()?,
        variant: u16::from_str_radix(hex, 16).ok()?,
        name: name.to_string(),
    })
}

fn section(out: &mut String, title: &str, lines: &[String]) {
    out.push_str(&format!("\n## {title}: {}\n", lines.len()));
    for line in lines {
        out.push_str(&format!("{line}\n"));
    }
}

/// The product ids that stand for more than one of `toys`, a line each.
fn merged<'a>(toys: impl Iterator<Item = (u16, u16, &'a str)>) -> (usize, Vec<String>) {
    let mut by_id: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (toy_id, variant, name) in toys {
        by_id
            .entry(product_id(toy_id, variant))
            .or_default()
            .push(format!("{name} ({variant:#06x})"));
    }
    let ids = by_id.len();
    let lines = by_id
        .into_iter()
        .filter(|(_, names)| names.len() > 1)
        .map(|(id, names)| format!("{id}: {}", names.join(" | ")))
        .collect();
    (ids, lines)
}

/// Every difference between the catalogue, the emulator's table and, when
/// given, the ids the repo holds images for. Entries are matched on toy id and
/// raw variant first, then, among the rest, on the product id.
pub fn report(
    entries: &[Entry],
    table: &[TableEntry],
    images: Option<&BTreeSet<String>>,
) -> String {
    let mut left: BTreeMap<(u16, u16), &TableEntry> =
        table.iter().map(|t| ((t.toy_id, t.variant), t)).collect();
    let mut names = Vec::new();
    let mut unmatched = Vec::new();
    let differ = |e: &Entry, t: &TableEntry| {
        (e.name != t.name).then(|| {
            format!(
                "{} {:#06x}: catalogue \"{}\", table \"{}\"",
                e.toy_id, e.variant, e.name, t.name
            )
        })
    };
    let mut exact = 0;
    for e in entries {
        match left.remove(&(e.toy_id, e.variant)) {
            Some(t) => {
                exact += 1;
                names.extend(differ(e, t));
            }
            None => unmatched.push(e),
        }
    }
    let mut words = Vec::new();
    let mut only_catalogue = Vec::new();
    for e in unmatched {
        let same_id = left
            .keys()
            .copied()
            .find(|&(toy_id, variant)| product_id(toy_id, variant) == e.id);
        match same_id.and_then(|key| left.remove(&key)) {
            Some(t) => {
                words.push(format!(
                    "{} {}: catalogue {:#06x}, table {:#06x}",
                    e.id, e.name, e.variant, t.variant
                ));
                names.extend(differ(e, t));
            }
            None => only_catalogue.push(format!(
                "{} {:#06x} ({}): {}",
                e.toy_id, e.variant, e.id, e.name
            )),
        }
    }
    let only_table: Vec<String> = left
        .values()
        .map(|t| {
            format!(
                "{} {:#06x} ({}): {}",
                t.toy_id,
                t.variant,
                product_id(t.toy_id, t.variant),
                t.name
            )
        })
        .collect();

    let (catalogue_ids, catalogue_merged) = merged(
        entries
            .iter()
            .map(|e| (e.toy_id, e.variant, e.name.as_str())),
    );
    let (table_ids, table_merged) =
        merged(table.iter().map(|t| (t.toy_id, t.variant, t.name.as_str())));
    let mut out = format!(
        "catalogue: {} entries, {catalogue_ids} ids\ntable: {} entries, {table_ids} ids\n\
         same toy id and raw variant on both sides: {exact}\n",
        entries.len(),
        table.len(),
    );
    section(&mut out, "Only in the catalogue", &only_catalogue);
    section(&mut out, "Only in the table", &only_table);
    section(&mut out, "Same id, another variant word", &words);
    section(&mut out, "Names that differ", &names);
    section(&mut out, "Ids the catalogue merges", &catalogue_merged);
    section(&mut out, "Ids the table merges", &table_merged);

    if let Some(images) = images {
        let in_table: BTreeSet<String> = table
            .iter()
            .map(|t| product_id(t.toy_id, t.variant))
            .collect();
        let in_catalogue: BTreeSet<String> = entries.iter().map(|e| e.id.clone()).collect();
        let only = |a: &BTreeSet<String>, b: &BTreeSet<String>| -> Vec<String> {
            a.difference(b).cloned().collect()
        };
        out.push_str(&format!("\nimage ids: {}\n", images.len()));
        section(
            &mut out,
            "Image ids outside the table",
            &only(images, &in_table),
        );
        section(
            &mut out,
            "Image ids outside the catalogue",
            &only(images, &in_catalogue),
        );
        section(
            &mut out,
            "Catalogue ids with no image",
            &only(&in_catalogue, images),
        );
    }
    out
}

/// The ids `data/images/` holds a folder for.
pub fn image_ids(dir: &Path) -> Result<BTreeSet<String>> {
    let mut ids = BTreeSet::new();
    for entry in std::fs::read_dir(dir).with_context(|| dir.display().to_string())? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            ids.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(ids)
}
