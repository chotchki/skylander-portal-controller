//! The one driver: an opened cache folder gets the roster and its portraits,
//! and is marked complete.

use sha2::Digest;

use crate::Result;
use crate::extract::IdentityDir;
use crate::format::IrFormat;
use crate::ir::identity::Sha256;
use crate::ir::roster::Roster;
use crate::roster;

/// What a run wrote, and what it kept because the cache already held exactly
/// those bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Files {
    pub written: usize,
    pub kept: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone)]
pub struct Written {
    pub roster: Roster,
    pub portraits: usize,
    pub files: Files,
}

/// The roster off the dump `dir` names, into `ir/roster.<ron|postcard>`, then
/// each figure's portrait into `portraits/<figure id>.png`, the right way up,
/// each recorded as a part; then the cache is marked complete. A file already
/// as recorded is kept, so a run after an interrupted one writes what's left.
pub fn write_roster(dir: &mut IdentityDir, ir: IrFormat) -> Result<Written> {
    let m = dir.manifest();
    let (roster, portraits) =
        roster::read_with_portraits(m.source_dir.as_ref(), m.identity.clone())?;
    let mut files = Files::default();
    let bytes = ir.encode(&roster, dir, ir.roster_path())?;
    put(dir, ir.roster_path(), &bytes, &mut files)?;
    dir.record_part(roster::ROSTER, vec![ir.roster_path().to_owned()])?;
    for p in &portraits {
        put(dir, &p.path, &roster::png(p)?, &mut files)?;
    }
    let written = portraits.iter().map(|p| p.path.clone()).collect();
    dir.record_part(roster::PORTRAITS, written)?;
    dir.mark_complete()?;
    Ok(Written {
        roster,
        portraits: portraits.len(),
        files,
    })
}

/// Writes `bytes` to `rel` unless the cache already holds exactly them: the
/// manifest records these bytes and the file still hashes to the record.
fn put(dir: &mut IdentityDir, rel: &str, bytes: &[u8], files: &mut Files) -> Result<()> {
    let sha = Sha256(sha2::Sha256::digest(bytes).into());
    let size = bytes.len() as u64;
    let recorded = dir
        .manifest()
        .outputs
        .iter()
        .any(|o| o.path == rel && (o.size, o.sha256) == (size, sha));
    if recorded && dir.output_done(rel)? {
        files.kept += 1;
    } else {
        dir.write_output(rel, bytes)?;
        files.written += 1;
        files.bytes += size;
    }
    Ok(())
}
