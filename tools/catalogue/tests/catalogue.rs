//! The committed `data/catalogue.json`, and the tool that makes it over packs
//! built in code. No figure data: a test's figure is a blank.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use skylander_catalogue::{
    Entry, TableEntry, build, image_ids, parse_table, product_id, render, report, sightings,
};
use skylander_core::{Category, GameOfOrigin, TagVariant};
use skylander_sky_parser::{BlankSerial, blank_figure};

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn committed() -> (String, Vec<Entry>) {
    // A Windows checkout may turn the line ends.
    let text = std::fs::read_to_string(repo("data/catalogue.json"))
        .unwrap()
        .replace("\r\n", "\n");
    let entries = serde_json::from_str(&text).unwrap();
    (text, entries)
}

#[test]
fn every_committed_entry_is_complete_and_the_file_is_sorted() {
    let (text, entries) = committed();
    assert_eq!(text, render(&entries).unwrap(), "not as the tool writes it");
    assert_eq!(entries.len(), 496);
    for pair in entries.windows(2) {
        assert!(
            (pair[0].toy_id, pair[0].variant) < (pair[1].toy_id, pair[1].variant),
            "out of order or repeated at {:?}",
            pair[1]
        );
    }
    for e in &entries {
        assert_eq!(e.id, product_id(e.toy_id, e.variant), "{e:?}");
        for text in [&e.name, &e.variant_group, &e.variant_tag] {
            assert!(!text.is_empty(), "{e:?}");
            assert!(
                !text.contains(['/', '\\', '_']) && !text.to_lowercase().contains(".sky"),
                "a file's name, not a toy's: {e:?}"
            );
        }
        // Where the indexer puts a path it can't classify.
        assert_ne!(e.category, Category::Other, "{e:?}");
        assert_ne!(e.game, GameOfOrigin::CrossGame, "{e:?}");
        let elemental = matches!(
            e.category,
            Category::Figure | Category::Trap | Category::Vehicle | Category::CreationCrystal
        );
        assert_eq!(e.element.is_some(), elemental, "{e:?}");
    }
}

/// An id and the entries under it: (name, whether the id opens it).
type Shared<'a> = (&'a str, Vec<(&'a str, Option<bool>)>);

#[test]
fn ids_are_unique_but_for_the_seven_pairs_the_mask_merges() {
    let (_, entries) = committed();
    let mut by_id: BTreeMap<&str, Vec<(&str, Option<bool>)>> = BTreeMap::new();
    for e in &entries {
        by_id.entry(&e.id).or_default().push((&e.name, e.opens_id));
    }
    assert_eq!(by_id.len(), 489);
    assert!(
        by_id
            .values()
            .all(|names| names.len() > 1 || names[0].1.is_none()),
        "opens_id on an id of one"
    );
    let shared: Vec<Shared> = by_id
        .into_iter()
        .filter(|(_, names)| names.len() > 1)
        .collect();
    let (yes, no) = (Some(true), Some(false));
    let pairs = [
        (
            "00000e-0805",
            "Anchors Away Gill Grunt",
            no,
            "Tidal Wave Gill Grunt",
            yes,
        ),
        (
            "000064-0805",
            "Turbo Jet Vac",
            yes,
            "Full Blast Jet Vac",
            no,
        ),
        (
            "00006c-0805",
            "Super Gulp Pop Fizz",
            yes,
            "Fizzy Frenzy Pop Fizz",
            no,
        ),
        (
            "0000c9-0000",
            "Hidden Treasure",
            no,
            "Platinum Hidden Treasure",
            yes,
        ),
        (
            "0000d3-0006",
            "Flood Flask",
            no,
            "Legendary Flood Flask",
            yes,
        ),
        (
            "0000d5-0004",
            "Spirit Sphere",
            yes,
            "Legendary Spirit Sphere",
            no,
        ),
        (
            "0000d5-0008",
            "Spectral Skull",
            yes,
            "Legendary Spectral Skull",
            no,
        ),
    ];
    let pairs: Vec<_> = pairs
        .into_iter()
        .map(|(id, a, a_opens, b, b_opens)| (id, vec![(a, a_opens), (b, b_opens)]))
        .collect();
    assert_eq!(shared, pairs);
}

#[test]
fn every_id_with_an_image_is_in_the_catalogue() {
    let (_, entries) = committed();
    let ids: BTreeSet<String> = entries.into_iter().map(|e| e.id).collect();
    let images = image_ids(&repo("data/images")).unwrap();
    assert!(!images.is_empty());
    assert_eq!(images.difference(&ids).count(), 0);
}

/// Run by hand, as the indexer's pack test is.
#[test]
#[ignore = "requires SKYLANDER_PACK_ROOT env var pointing at a firmware pack"]
fn the_committed_catalogue_is_what_the_tool_makes_of_the_pack() {
    let Some(pack) = std::env::var_os("SKYLANDER_PACK_ROOT") else {
        eprintln!("skipped: SKYLANDER_PACK_ROOT isn't set");
        return;
    };
    let make = || render(&build(&sightings(Path::new(&pack)).unwrap()).0).unwrap();
    let (first, second) = (make(), make());
    assert_eq!(first, second, "two runs differ");
    let (text, _) = committed();
    // Not assert_eq: it would print both files whole.
    let line = first.lines().zip(text.lines()).position(|(a, b)| a != b);
    assert!(first == text, "differs, first at line {line:?}");
}

/// A pack of blanks: (path under the root, toy id, raw variant).
fn pack(files: &[(&str, u16, u16)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for &(path, toy, variant) in files {
        let variant = TagVariant::new(variant);
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let file = blank_figure(toy, variant, BlankSerial::emulator_creator(toy, variant));
        std::fs::write(path, file).unwrap();
    }
    dir
}

/// Name order runs against toy id order, in the shared id the name that comes
/// last has the smaller variant, and Pip's later game has the earlier path.
const PACK: [(&str, u16, u16); 7] = [
    ("Skylanders Giants/Fire/Aaa.sky", 500, 0x0000),
    ("Skylanders Spyros Adventure/Sidekicks/Pip.sky", 505, 0x0000),
    ("Skylanders Giants/Sidekicks/Pip.sky", 505, 0x0000),
    ("Skylanders Swapforce/Water/Zulu.sky", 14, 0x2805),
    ("Skylanders Trap Team/Water/Alpha.sky", 14, 0x3805),
    ("Skylanders Swapforce/Tech/vvindup_1.sky", 3011, 0x2404),
    ("Skylanders Spyros Adventure/Air/Zzz.sky", 3, 0x0000),
];

#[test]
fn a_pack_becomes_a_sorted_catalogue_of_toys() {
    let dir = pack(&PACK);
    let seen = sightings(dir.path()).unwrap();
    let (entries, repeats) = build(&seen);

    let got: Vec<(u16, u16, &str, &str, Option<bool>)> = entries
        .iter()
        .map(|e| (e.toy_id, e.variant, &*e.id, &*e.name, e.opens_id))
        .collect();
    assert_eq!(
        got,
        [
            (3, 0x0000, "000003-0000", "Zzz", None),
            (14, 0x2805, "00000e-0805", "Zulu", Some(true)),
            (14, 0x3805, "00000e-0805", "Alpha", Some(false)),
            (500, 0x0000, "0001f4-0000", "Aaa", None),
            (505, 0x0000, "0001f9-0000", "Pip", None),
            (3011, 0x2404, "000bc3-0004", "Wind Up", None),
        ]
    );
    // The toy filed under two games is listed once, under the earlier.
    assert_eq!(entries[4].game, GameOfOrigin::SpyrosAdventure);
    assert_eq!(repeats.len(), 1, "{repeats:?}");
    assert!(
        repeats[0].starts_with("505 0x0000: Pip (SpyrosAdventure"),
        "{repeats:?}"
    );
    assert_eq!(
        (&*entries[5].variant_group, &*entries[5].variant_tag),
        ("Wind Up", "Alternate")
    );

    let again = build(&sightings(dir.path()).unwrap()).0;
    assert_eq!(render(&entries).unwrap(), render(&again).unwrap());
}

#[test]
fn a_missing_pack_is_an_error_not_an_empty_catalogue() {
    let dir = tempfile::tempdir().unwrap();
    assert!(sightings(&dir.path().join("nowhere")).is_err());
}

fn toy(toy_id: u16, variant: u16, name: &str) -> TableEntry {
    TableEntry {
        toy_id,
        variant,
        name: name.to_string(),
    }
}

/// The shapes the emulator's table has, with names of this test's own.
const TABLE: &str = r#"
static const std::map<const std::pair<const u16, const u16>, const std::string> list_skylanders = {
	{{0, 0x0000}, "One"},
	{{14, 0x2805}, "Two's Own"}, // a note
	// {{15, 0x0000}, "Commented out"},

	{{3503, 0X1C02}, "Three"}
};
{{99, 0x0000}, "After the table"},
"#;

#[test]
fn the_emulators_table_is_read_whole_or_not_at_all() {
    assert_eq!(
        parse_table(TABLE).unwrap(),
        [
            toy(0, 0, "One"),
            toy(14, 0x2805, "Two's Own"),
            toy(3503, 0x1C02, "Three"),
        ]
    );
    for bad in [
        TABLE.replace("{{0, 0x0000}", "{{0, kNone}"),
        TABLE.replace(
            "\"One\"},",
            "\"One\"}, {{1, 0x0000}, \"Second on a line\"},",
        ),
        TABLE.replace("};\n{{99", "\n{{99"),
        "no table here".to_string(),
    ] {
        assert!(parse_table(&bad).is_err(), "{bad}");
    }
}

#[test]
fn the_report_names_each_kind_of_difference() {
    let dir = pack(&PACK);
    let entries = build(&sightings(dir.path()).unwrap()).0;
    let table = [
        toy(3, 0x0000, "Zzz"),
        toy(14, 0x2805, "Zulu Spelled Otherwise"),
        toy(14, 0x3805, "Alpha"),
        toy(500, 0x3000, "Aaa"),
        toy(505, 0x1206, "Pip"),
        toy(900, 0x0000, "Table Only"),
    ];
    let images = BTreeSet::from(["000003-0000".to_string(), "000bc3-0004".to_string()]);
    let text = report(&entries, &table, Some(&images));
    let section = |title: &str| -> Vec<&str> {
        let from = text
            .split_once(&format!("\n## {title}: "))
            .unwrap_or_else(|| panic!("no section {title} in\n{text}"))
            .1;
        from.lines().skip(1).take_while(|l| !l.is_empty()).collect()
    };
    assert_eq!(
        section("Only in the catalogue"),
        [
            "505 0x0000 (0001f9-0000): Pip",
            "3011 0x2404 (000bc3-0004): Wind Up"
        ]
    );
    assert_eq!(
        section("Only in the table"),
        [
            "505 0x1206 (0001f9-0206): Pip",
            "900 0x0000 (000384-0000): Table Only"
        ]
    );
    assert_eq!(
        section("Same id, another variant word"),
        ["0001f4-0000 Aaa: catalogue 0x0000, table 0x3000"]
    );
    assert_eq!(
        section("Names that differ"),
        ["14 0x2805: catalogue \"Zulu\", table \"Zulu Spelled Otherwise\""]
    );
    assert_eq!(section("Ids the catalogue merges").len(), 1);
    assert_eq!(section("Ids the table merges").len(), 1);
    assert_eq!(section("Image ids outside the table"), ["000bc3-0004"]);
    assert_eq!(section("Catalogue ids with no image").len(), 3);
}
