//! The figures the server offers and where the configured pack keeps them.
//!
//! The list is the committed catalogue (`data/catalogue.json`, built into the
//! binary), so an install with no pack lists every toy. A pack is read only to
//! find which of them it holds.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;
use skylander_core::{Category, Element, Figure, FigureId, GameOfOrigin, TagVariant};
use tracing::{info, warn};

use crate::config::DriverKind;
use crate::state::figure_by_id;
use crate::working_copies::blank_kinds;

const CATALOGUE: &str = include_str!("../../../data/catalogue.json");

/// The fields the server takes from a catalogue entry (`tools/catalogue`
/// writes the file and its own test pins the rest).
#[derive(Deserialize)]
struct Entry {
    toy_id: u16,
    variant: u16,
    id: FigureId,
    name: String,
    game: GameOfOrigin,
    element: Option<Element>,
    category: Category,
    variant_group: String,
    variant_tag: String,
}

/// The pack's file for each figure it holds. The only place in the server a
/// pack path lives: nothing outside reads one, so none reaches a phone or the
/// emulator.
#[derive(Debug, Default, Clone)]
pub struct Pack {
    files: HashMap<FigureId, PathBuf>,
}

impl Pack {
    pub(crate) fn file(&self, id: &FigureId) -> Option<&Path> {
        self.files.get(id).map(PathBuf::as_path)
    }
}

#[derive(Debug, Default)]
pub struct Library {
    /// Looked up by id through [`figure_by_id`] and nothing else: two toys can
    /// share an id.
    pub figures: Vec<Figure>,
    pub pack: Pack,
    /// The kinds a new file is made for when the pack holds no file
    /// ([`crate::working_copies::blank_kinds`]).
    pub blanks: &'static [Category],
    /// The mock driver's library. It makes kinds no game has been seen to
    /// take, so what it makes is kept apart from the profiles' own files
    /// ([`crate::working_copies::copy_path`]).
    pub demo: bool,
}

/// Every toy of the catalogue, in name order: the order the pack's index had,
/// so the toy a shared id opens (the last) is the one it opened from a pack.
fn catalogue() -> Result<Vec<Figure>> {
    let entries: Vec<Entry> =
        serde_json::from_str(CATALOGUE).context("the built-in figure catalogue")?;
    let mut figures: Vec<Figure> = entries
        .into_iter()
        .map(|e| Figure {
            id: e.id,
            canonical_name: e.name,
            variant_group: e.variant_group,
            variant_tag: e.variant_tag,
            game: e.game,
            element: e.element,
            category: e.category,
            vehicle_terrain: None,
            toy_id: e.toy_id,
            variant: TagVariant::new(e.variant),
            in_pack: false,
        })
        .collect();
    figures.sort_by(|a, b| a.canonical_name.cmp(&b.canonical_name));
    Ok(figures)
}

/// The catalogue, marked with what the pack at `pack_root` holds. An empty
/// path is no pack.
pub fn load(pack_root: &Path, driver: DriverKind) -> Result<Library> {
    let mut library = Library {
        figures: catalogue()?,
        pack: Pack::default(),
        blanks: blank_kinds(driver),
        demo: driver == DriverKind::Mock,
    };
    if pack_root.as_os_str().is_empty() {
        info!("no firmware pack configured: every figure's first file has to be made");
        return Ok(library);
    }
    let Library { figures, pack, .. } = &mut library;

    // The name of the file that holds each id: of two, the last in name order.
    let mut held_names = HashMap::new();
    for f in skylander_indexer::scan(pack_root).context("scan firmware pack")? {
        held_names.insert(f.id.clone(), f.canonical_name);
        pack.files.insert(f.id, f.sky_path);
    }
    for f in figures.iter_mut() {
        f.in_pack = pack.files.contains_key(&f.id);
    }

    let unknown = pack
        .files
        .keys()
        .filter(|id| figure_by_id(figures, id).is_none())
        .count();
    if unknown > 0 {
        warn!(
            unknown,
            "the pack holds figures the catalogue doesn't know; they aren't listed"
        );
    }

    // A pack with only one toy of a shared id opens that one.
    for (id, name) in &held_names {
        let of_id: Vec<usize> = (0..figures.len())
            .filter(|&i| &figures[i].id == id)
            .collect();
        let held = of_id.iter().find(|&&i| &figures[i].canonical_name == name);
        if let (Some(&held), Some(&last)) = (held, of_id.last()) {
            figures.swap(held, last);
        }
    }

    info!(
        held = figures.iter().filter(|f| f.in_pack).count(),
        of = figures.len(),
        "read the firmware pack"
    );
    Ok(library)
}

#[cfg(test)]
impl Library {
    /// A library whose pack holds the figures given a file.
    pub(crate) fn of(figures: Vec<(Figure, Option<PathBuf>)>) -> Self {
        let mut library = Library::default();
        for (mut figure, file) in figures {
            figure.in_pack = file.is_some();
            if let Some(file) = file {
                library.pack.files.insert(figure.id.clone(), file);
            }
            library.figures.push(figure);
        }
        library
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use rand_core::RngCore;
    use skylander_core::{SLOT_COUNT, SlotState, compat::is_compatible};
    use skylander_sky_parser::{BlankSerial, blank_figure};

    use super::*;

    type Row = (String, String, String, Option<String>, String);

    /// The eight sidekicks a pack files under Giants and again under Trap
    /// Team with the same id words: the catalogue has each once, under Giants.
    const FILED_TWICE: [&str; 8] = [
        "Barkley",
        "Eye Small",
        "Gill Runt",
        "Mini-Jini",
        "Terrabite",
        "Thumpling",
        "Trigger Snappy",
        "Whisper Elf",
    ];

    fn repo_json(path: &str) -> serde_json::Value {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        serde_json::from_str(&std::fs::read_to_string(repo.join(path)).unwrap()).unwrap()
    }

    fn word(v: impl serde::Serialize) -> Option<String> {
        serde_json::to_value(v)
            .unwrap()
            .as_str()
            .map(str::to_string)
    }

    fn row(f: &Figure) -> Row {
        (
            f.id.0.clone(),
            f.canonical_name.clone(),
            word(f.game).unwrap(),
            word(f.element),
            word(f.category).unwrap(),
        )
    }

    /// The inventory's rows as (row, path), its old ids mapped to today's.
    fn inventory() -> Vec<(Row, String)> {
        let ids: BTreeMap<String, String> = repo_json("data/rekey-log.json")["sha_to_new"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p[0].as_str().unwrap().into(), p[1].as_str().unwrap().into()))
            .collect();
        repo_json("docs/research/firmware-inventory.json")
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                let s = |k: &str| e[k].as_str().unwrap().to_string();
                let row = (
                    ids[&s("id")].clone(),
                    s("name"),
                    s("game").to_lowercase().replace(' ', "-"),
                    e["element"].as_str().map(str::to_lowercase),
                    s("category"),
                );
                (row, s("relative_path"))
            })
            .collect()
    }

    /// The inventory as today's list has it. It predates the index, so each
    /// way it differs is named here with how many rows it changes: any other
    /// difference fails.
    fn inventory_as_listed() -> Vec<Row> {
        let (mut traps, mut vehicles, mut names, mut twice, mut wind_up) = (0, 0, 0, 0, 0);
        let mut out = Vec::new();
        for ((id, mut name, game, element, mut category), path) in inventory() {
            // It files the traps as items and the vehicles as other.
            if path.contains("/Traps/") && category == "item" {
                category = "trap".into();
                traps += 1;
            }
            if path.contains("/Vehicle/") && category == "other" {
                category = "vehicle".into();
                vehicles += 1;
            }
            // It keeps the file names' underscores and `.key`.
            if name.contains('_') || name.contains(".key") {
                name = name.replace(".key", "").replace('_', " ");
                names += 1;
            }
            // One file is a dumper's label (the catalogue names the toy).
            if name == "vvindup 1" {
                name = "Wind Up".into();
                wind_up += 1;
            }
            if path.starts_with("Skylanders Trap Team/Minis/")
                && FILED_TWICE.contains(&name.as_str())
            {
                twice += 1;
                continue;
            }
            out.push((id, name, game, element, category));
        }
        assert_eq!(
            (traps, vehicles, names, twice, wind_up),
            (57, 27, 21, 8, 1),
            "traps, vehicles, names, filed twice, Wind Up"
        );
        out.sort();
        out
    }

    /// A pack with a blank at every path of the inventory.
    fn full_pack() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for ((id, ..), path) in inventory() {
            let (toy, variant) = id.split_once('-').unwrap();
            let toy = u32::from_str_radix(toy, 16).unwrap() as u16;
            let variant = TagVariant::new(u16::from_str_radix(variant, 16).unwrap());
            let file = path
                .split('/')
                .fold(dir.path().to_path_buf(), |p, seg| p.join(seg));
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, blank_figure(toy, variant, BlankSerial([1, 2, 3, 4]))).unwrap();
        }
        dir
    }

    fn rows(figures: &[Figure]) -> Vec<Row> {
        let mut rows: Vec<Row> = figures.iter().map(row).collect();
        rows.sort();
        rows
    }

    #[test]
    fn with_no_pack_the_list_is_what_a_full_pack_gave() {
        let library = load(Path::new(""), DriverKind::Mock).unwrap();
        assert_eq!(rows(&library.figures), inventory_as_listed());
        assert!(library.figures.iter().all(|f| !f.in_pack));
    }

    #[test]
    fn a_full_pack_changes_only_what_it_holds() {
        let pack = full_pack();
        let library = load(pack.path(), DriverKind::Mock).unwrap();
        assert_eq!(rows(&library.figures), inventory_as_listed());
        for f in &library.figures {
            assert!(f.in_pack, "{}", f.canonical_name);
            assert!(library.pack.file(&f.id).unwrap().starts_with(pack.path()));
        }
    }

    /// What the server listed before the catalogue: the pack's index, with the
    /// two differences named above taken out so a seeded pick can be compared
    /// (a sidekick filed twice was in Kaos's pool twice).
    fn index_as_listed(pack: &Path) -> Vec<Figure> {
        let mut seen = BTreeSet::new();
        let mut figures: Vec<Figure> = skylander_indexer::scan(pack)
            .unwrap()
            .into_iter()
            .map(|f| Figure {
                id: f.id,
                canonical_name: match f.canonical_name.as_str() {
                    "vvindup 1" => "Wind Up".into(),
                    _ => f.canonical_name,
                },
                variant_group: f.variant_group,
                variant_tag: f.variant_tag,
                game: f.game,
                element: f.element,
                category: f.category,
                vehicle_terrain: None,
                toy_id: 0,
                variant: TagVariant::new(0),
                in_pack: true,
            })
            .collect();
        // Earlier game first, so the Giants copy of a sidekick is the one kept.
        figures.sort_by_key(|f| (f.canonical_name.clone(), f.game != GameOfOrigin::Giants));
        figures.retain(|f| seen.insert((f.id.clone(), f.canonical_name.clone())));
        figures
    }

    const GAMES: [GameOfOrigin; 6] = [
        GameOfOrigin::SpyrosAdventure,
        GameOfOrigin::Giants,
        GameOfOrigin::SwapForce,
        GameOfOrigin::TrapTeam,
        GameOfOrigin::Superchargers,
        GameOfOrigin::Imaginators,
    ];

    #[test]
    fn each_game_lists_the_figures_it_did() {
        let pack = full_pack();
        let before = index_as_listed(pack.path());
        let after = load(Path::new(""), DriverKind::Mock).unwrap().figures;
        for game in GAMES {
            let of = |list: &[Figure]| {
                let mut rows = rows(list);
                let fits: BTreeSet<(String, String)> = list
                    .iter()
                    .filter(|f| is_compatible(f.game, f.category, game))
                    .map(|f| (f.id.0.clone(), f.canonical_name.clone()))
                    .collect();
                rows.retain(|r| fits.contains(&(r.0.clone(), r.1.clone())));
                rows
            };
            assert_eq!(of(&before), of(&after), "{game:?}");
        }
    }

    /// splitmix64: a fixed seed gives the same picks every run.
    struct Seeded(u64);

    impl RngCore for Seeded {
        fn next_u32(&mut self) -> u32 {
            (self.next_u64() >> 32) as u32
        }
        fn next_u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
        fn fill_bytes(&mut self, dest: &mut [u8]) {
            for chunk in dest.chunks_mut(8) {
                let n = self.next_u64().to_le_bytes();
                chunk.copy_from_slice(&n[..chunk.len()]);
            }
        }
        fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), rand_core::Error> {
            self.fill_bytes(dest);
            Ok(())
        }
    }

    #[test]
    fn kaos_picks_as_it_did() {
        let pack = full_pack();
        let before = index_as_listed(pack.path());
        let after = load(Path::new(""), DriverKind::Mock).unwrap().figures;
        let mut portal: [SlotState; SLOT_COUNT] = std::array::from_fn(|_| SlotState::Empty);
        portal[0] = SlotState::Loaded {
            figure_id: Some(FigureId::new("000000-0000")),
            display_name: "Whirlwind".into(),
            placed_by: Some("alice".into()),
        };
        for game in GAMES {
            for seed in 0..50 {
                let pick = |list: &[Figure]| {
                    let kinds = blank_kinds(DriverKind::Mock);
                    crate::kaos::select_swap(game, &portal, list, kinds, "alice", &mut Seeded(seed))
                };
                let (was, is) = (pick(&before), pick(&after));
                assert!(was.is_some());
                assert_eq!(was, is, "{game:?}, seed {seed}");
            }
        }
    }

    #[test]
    fn a_shared_id_opens_what_the_catalogue_says() {
        let library = load(Path::new(""), DriverKind::Mock).unwrap();
        let mut shared = 0;
        for e in repo_json("data/catalogue.json").as_array().unwrap() {
            if e["opens_id"] == true {
                let id = FigureId::new(e["id"].as_str().unwrap());
                let opens = figure_by_id(&library.figures, &id).unwrap();
                assert_eq!(opens.canonical_name, e["name"].as_str().unwrap());
                shared += 1;
            }
        }
        assert_eq!(shared, 7);
    }

    /// A pack with one toy of a pair opens that one, whichever it is.
    #[test]
    fn a_pack_with_one_of_a_pair_opens_that_one() {
        for name in ["Anchors Away Gill Grunt", "Tidal Wave Gill Grunt"] {
            let dir = tempfile::tempdir().unwrap();
            let folder = dir.path().join("Skylanders Swapforce").join("Water");
            std::fs::create_dir_all(&folder).unwrap();
            let variant = TagVariant::new(0x2805);
            let file = blank_figure(14, variant, BlankSerial([0; 4]));
            std::fs::write(folder.join(format!("{name}.sky")), file).unwrap();
            let library = load(dir.path(), DriverKind::Mock).unwrap();
            let opens = figure_by_id(&library.figures, &FigureId::new("00000e-0805")).unwrap();
            assert_eq!(opens.canonical_name, name);
            assert!(opens.in_pack);
        }
    }

    /// With both toys' files in the pack, the id opens the later name and
    /// its own file.
    #[test]
    fn a_pack_with_both_of_a_pair_keeps_the_toy_with_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Skylanders Swapforce").join("Water");
        std::fs::create_dir_all(&folder).unwrap();
        let variant = TagVariant::new(0x2805);
        for (serial, name) in ["Anchors Away Gill Grunt", "Tidal Wave Gill Grunt"]
            .iter()
            .enumerate()
        {
            let file = blank_figure(14, variant, BlankSerial([serial as u8; 4]));
            std::fs::write(folder.join(format!("{name}.sky")), file).unwrap();
        }
        let library = load(dir.path(), DriverKind::Mock).unwrap();
        let id = FigureId::new("00000e-0805");
        let opens = figure_by_id(&library.figures, &id).unwrap();
        assert_eq!(opens.canonical_name, "Tidal Wave Gill Grunt");
        assert_eq!(
            library.pack.file(&id),
            Some(folder.join("Tidal Wave Gill Grunt.sky").as_path())
        );
    }

    /// Run by hand against a real pack; only its names and ids are read.
    #[test]
    #[ignore = "requires SKYLANDER_PACK_ROOT env var pointing at a firmware pack"]
    fn the_real_pack_lists_as_the_catalogue_does() {
        let pack = std::env::var_os("SKYLANDER_PACK_ROOT").expect("SKYLANDER_PACK_ROOT");
        let pack = Path::new(&pack);
        let before = rows(&index_as_listed(pack));
        let library = load(pack, DriverKind::Ipc).unwrap();
        let after = rows(&library.figures);
        let held = library.figures.iter().filter(|f| f.in_pack).count();
        eprintln!(
            "indexed {} listed {} held {held}",
            skylander_indexer::scan(pack).unwrap().len(),
            after.len()
        );
        // Not assert_eq: it would print both lists whole.
        let only = |a: &[Row], b: &[Row]| -> Vec<Row> {
            a.iter().filter(|r| !b.contains(r)).cloned().collect()
        };
        assert_eq!(
            only(&before, &after),
            Vec::<Row>::new(),
            "only in the index"
        );
        assert_eq!(only(&after, &before), Vec::<Row>::new(), "only in the list");
        assert_eq!(before.len(), after.len());
        assert_eq!(held, after.len());
    }
}
