//! The hats (openspec AS.2103): the 96 `outfit/hat_NNN.bld` archives a hat
//! box streams in, a part of their own as the card stones are
//! ([`crate::screens::CARD_STONES_PART`]), read on demand by the readers the
//! rest of the extract uses, so nothing here is a new byte layout.
//!
//! A box asks for its hat by number (`Portal - Load Hat`: its own placement
//! id, the outfit prefix and three digits); the archive's one running
//! placement registers its hat template as the level's outfit record
//! (`Portal - Register Outfit Item`) and the box clones that template at
//! itself. So per archive the part keeps what the TV links and draws:
//!
//! - its script entry, raw, at `scripts/<stem>.igz` (the scripts part's
//!   rule, [`crate::scripts::script_path`]), checked to parse and to hold an
//!   op graph;
//! - every model its placements name, read as a level's props are
//!   ([`crate::scripts::spawn_models`]), with their textures, into
//!   [`model_path`];
//! - those models' attach lists ([`crate::levels::nodes`]) into
//!   [`nodes_path`], where any hold one;
//! - one record for the lot ([`RECORD`]) naming per hat what landed and
//!   every refusal with why.
//!
//! It lands whole or not at all and resumes alone (AG.15's rule): an extract
//! made before it reads this part at its next start and nothing else. An
//! archive the dump lacks is listed in the record, a dump with none of them
//! (the e2e fixture's) records the part with no file.

use std::path::Path;

use crate::scripts;

/// The part's name in the manifest ([`crate::PARTS`]).
pub const PART: &str = "hats";

/// Where the part's own files (models, nodes, the record) sit.
pub const DIR: &str = "hats";

/// How many hats the disc holds, numbered from 0.
pub const COUNT: usize = 96;

/// The part's record: per hat what landed and every refusal by name. Its
/// name carries the record's shape (`v1`), so a later shape reads the part
/// again ([`records_current`]).
pub const RECORD: &str = "hats/hats.v1.json";

/// Hat `n`'s archive.
pub fn archive(n: usize) -> String {
    format!("outfit/hat_{n:03}.bld")
}

/// Every hat's archive, in their numbers' order.
pub fn archives() -> Vec<String> {
    (0..COUNT).map(archive).collect()
}

/// The hat a request's text names (`outfit/hat_007`, either slash, any
/// case, with or without `.bld`), by number; none for any other text or a
/// number past the disc's.
pub fn asked(text: &str) -> Option<usize> {
    let last = text.rsplit(['/', '\\']).next()?.to_ascii_lowercase();
    let last = last.strip_suffix(".bld").unwrap_or(&last);
    let digits = last.strip_prefix("hat_")?;
    if digits.len() != 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: usize = digits.parse().ok()?;
    (n < COUNT).then_some(n)
}

fn ir_ext(ir: crate::intros::IrFormat) -> &'static str {
    match ir {
        crate::intros::IrFormat::Ron => "ron",
        crate::intros::IrFormat::Postcard => "postcard",
    }
}

/// `hats/models/<stem>.<ron|postcard>`: a hat archive's models.
pub fn model_path(ir: crate::intros::IrFormat, archive: &str) -> String {
    format!("{DIR}/models/{}.{}", scripts::stem(archive), ir_ext(ir))
}

/// `hats/nodes/<stem>.<ron|postcard>`: its models' attach lists.
pub fn nodes_path(ir: crate::intros::IrFormat, archive: &str) -> String {
    format!("{DIR}/nodes/{}.{}", scripts::stem(archive), ir_ext(ir))
}

/// Whether a recorded part's `files` are this build's shape: a part that
/// wrote any file holds this shape's record.
pub fn records_current(files: &[String]) -> bool {
    files.is_empty() || files.iter().any(|f| f == RECORD)
}

/// One hat's archive, read.
#[derive(Debug)]
pub struct HatRead {
    pub archive: String,
    /// The checked script entry and the scripts it holds.
    pub entry: Vec<u8>,
    pub scripts: Vec<String>,
    pub models: crate::levels::Read<guac_ir::spawn::SpawnModels>,
    pub nodes: guac_ir::nodes::LevelNodes,
}

/// `archive` off the dump at `usrdir`. A model or attach list that won't
/// read is listed in its IR's `refused`; the error is an archive or entry
/// that won't read at all.
pub fn read(
    usrdir: &Path,
    archive: &str,
    identity: guac_ir::DumpIdentity,
) -> Result<HatRead, String> {
    let entry = scripts::entry(usrdir, archive)?;
    let names = scripts::check(&entry)?;
    let igz = guac_formats::igz::Igz::parse(&entry).map_err(|e| e.to_string())?;
    let models = scripts::spawn_models(&igz, archive, identity.clone(), None, None)?;
    let nodes = crate::levels::nodes(&igz, archive, identity)?.ir;
    Ok(HatRead {
        archive: archive.to_owned(),
        scripts: names,
        models,
        nodes,
        entry,
    })
}

/// [`RECORD`]'s body.
#[derive(Debug, Default, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HatRecord {
    pub hats: Vec<HatEntry>,
    /// The archives the dump lacks.
    pub missing: Vec<String>,
}

/// One hat's line in [`HatRecord`].
#[derive(Debug, Default, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HatEntry {
    pub archive: String,
    /// The scripts its entry holds, by source path.
    pub scripts: Vec<String>,
    /// Each model read, by the path placements name it by.
    pub models: Vec<String>,
    pub textures: usize,
    /// Each model whose attach list the part keeps, by path.
    pub nodes: Vec<String>,
    /// `(what, why)`: models and attach lists that didn't read.
    pub refused: Vec<(String, String)>,
}

impl HatEntry {
    /// `hat`'s line.
    pub fn of(hat: &HatRead) -> Self {
        let mut refused: Vec<(String, String)> = hat
            .models
            .ir
            .refused
            .iter()
            .map(|r| (format!("model {}", r.path), r.reason.clone()))
            .collect();
        refused.extend(
            hat.nodes
                .refused
                .iter()
                .map(|r| (format!("nodes {}", r.path), r.reason.clone())),
        );
        Self {
            archive: hat.archive.clone(),
            scripts: hat.scripts.clone(),
            models: hat.models.ir.props.iter().map(|p| p.path.clone()).collect(),
            textures: hat.models.textures.len(),
            nodes: hat
                .nodes
                .models
                .iter()
                .map(|m| m.load_file.clone())
                .collect(),
            refused,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intros::IrFormat;

    /// The archives run 000 to 095 under `outfit/`, their entries beside the
    /// scripts part's by their stems, none on a card stone's or a screen's
    /// place, each its own.
    #[test]
    fn the_hats_sit_by_their_numbers() {
        let all = archives();
        assert_eq!(all.len(), COUNT);
        assert_eq!(all[0], "outfit/hat_000.bld");
        assert_eq!(all[95], "outfit/hat_095.bld");
        assert_eq!(scripts::script_path(&all[7]), "scripts/hat_007.igz");
        assert_eq!(
            model_path(IrFormat::Ron, &all[7]),
            "hats/models/hat_007.ron"
        );
        assert_eq!(
            nodes_path(IrFormat::Postcard, &all[7]),
            "hats/nodes/hat_007.postcard"
        );
        let others: Vec<String> = crate::screens::card_art_archives()
            .iter()
            .chain(
                crate::screens::ARCHIVES
                    .iter()
                    .map(|a| (*a).to_owned())
                    .collect::<Vec<_>>()
                    .iter(),
            )
            .map(|a| scripts::script_path(a))
            .collect();
        let mut paths: Vec<String> = all.iter().map(|a| scripts::script_path(a)).collect();
        assert!(paths.iter().all(|p| !others.contains(p)));
        paths.dedup();
        assert_eq!(paths.len(), COUNT);
    }

    /// A request names its hat by the outfit folder and three digits, either
    /// slash and any case; nothing else is a hat, nor a number past the
    /// disc's.
    #[test]
    fn a_request_names_its_hat_by_number() {
        assert_eq!(asked("outfit/hat_007"), Some(7));
        assert_eq!(asked("OUTFIT\\HAT_095.bld"), Some(95));
        assert_eq!(asked("hat_000"), Some(0));
        assert_eq!(asked("outfit/hat_096"), None);
        assert_eq!(asked("outfit/hat_7"), None);
        assert_eq!(asked("outfit/hat_0071"), None);
        assert_eq!(asked("misc/storeitem_hat_007"), None);
        assert_eq!(asked("misc/cardgame_card_007"), None);
        assert_eq!(asked(""), None);
    }

    /// A part that wrote files is current only with this shape's record.
    #[test]
    fn a_part_is_current_with_its_record() {
        assert!(records_current(&[]));
        assert!(records_current(&[RECORD.to_owned(), "x".to_owned()]));
        assert!(!records_current(&["hats/hats.json".to_owned()]));
    }
}
