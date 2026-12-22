//! The per-identity cache folder and its `manifest.json`:
//! `<root>/<TITLE_ID>-<APP_VER>-<hash8>/`. Every file in it, the manifest
//! included, is written to `<file>.partial` and renamed when complete; only
//! the manifest's saves are forced to disk (AS.4), every output being
//! re-hashed against its record when a later run keeps it.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::Digest;

use crate::dump::{self, DumpScan, HashCache, HashProgress, SourceFile};
use crate::error::{DiscError, Result};
use crate::ir::IR_VERSION;
use crate::ir::identity::{DumpIdentity, Sha256};
use crate::known::{self, KnownDump};
use crate::report;
use crate::root::{self, CacheRoot};
use crate::{LAYOUT_VERSION, PARTS};

pub const MANIFEST: &str = "manifest.json";
const PARTIAL: &str = ".partial";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// This crate's version that wrote it. Recorded, not compared.
    pub reader: String,
    pub layout: u32,
    pub ir_version: u32,
    pub identity: DumpIdentity,
    /// The dump folder, as resolved; the hash cache only trusts its own dump.
    pub source_dir: String,
    /// Set once every output is written; until then a run resumes.
    pub complete: bool,
    /// Sorted by path. Doubles as the hash cache for the next start.
    pub sources: Vec<SourceFile>,
    pub outputs: Vec<OutputFile>,
    /// Each part that is in, by name, with its files: a cache is current only
    /// once every one of [`PARTS`] is here.
    #[serde(default)]
    pub parts: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputFile {
    /// Relative to the identity dir, `/`-separated.
    pub path: String,
    pub size: u64,
    pub sha256: Sha256,
}

/// Read before the full manifest, so a shape change still reads as stale.
#[derive(Deserialize)]
struct VersionProbe {
    layout: u32,
    ir_version: u32,
}

/// Why an identity dir was thrown away and rebuilt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stale {
    Layout {
        found: u32,
    },
    IrVersion {
        found: u32,
    },
    /// No manifest, or one that doesn't parse or names another dump.
    Unusable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirState {
    /// No identity dir existed.
    Fresh,
    /// A complete cache at this layout and IR version.
    Current,
    /// An interrupted run: outputs already done are kept.
    Resume,
    /// A stale or unusable dir was deleted and started over.
    Rebuilt(Stale),
}

#[derive(Debug)]
pub struct Opened {
    pub dir: IdentityDir,
    pub state: DirState,
    pub files_hashed: usize,
    pub files_cached: usize,
    pub bytes_hashed: u64,
}

#[derive(Debug)]
pub struct IdentityDir {
    path: PathBuf,
    manifest: Manifest,
}

/// `<TITLE_ID>-<APP_VER>-<first 8 hex of the manifest hash>`.
pub fn dir_name(id: &DumpIdentity) -> String {
    format!(
        "{}-{}-{}",
        id.title_id,
        id.app_ver,
        &id.manifest_hash.to_string()[..8]
    )
}

/// Identifies the dump and, when it's known, opens or makes its identity dir.
/// An unknown dump writes its report beside `root` and writes nothing into it.
pub fn open(
    dump_dir: &Path,
    root: &CacheRoot,
    known: &[KnownDump],
    progress: &(dyn Fn(HashProgress) + Sync),
) -> Result<Opened> {
    // Again at use: the root may have been resolved long before.
    root.ensure_outside_checkouts()?;
    root::check_disjoint(root, dump_dir)?;
    let dump_dir = dump_dir
        .canonicalize()
        .map_err(|e| DiscError::unreadable(dump_dir, e))?;
    let source_dir = dump_dir.to_string_lossy().into_owned();

    let (title_id, app_ver) = dump::read_sfo(&dump_dir)?;
    let cache = load_cache(root.path(), &title_id, &app_ver, &source_dir);
    let scan = dump::scan(&dump_dir, &cache, progress)?;
    if known::lookup(known, &scan.identity).is_none() {
        let report = report::write(root.report_dir(), &dump_dir, &scan, known)?;
        return Err(DiscError::UnknownDump {
            identity: scan.identity,
            report,
        });
    }
    let DumpScan {
        identity,
        files,
        bytes_hashed,
        files_cached,
    } = scan;
    let files_hashed = files.len() - files_cached;

    let path = root.path().join(dir_name(&identity));
    let existing = if path.exists() {
        Some(read_manifest(&path, &identity))
    } else {
        None
    };
    let (state, mut manifest) = match existing {
        None => (DirState::Fresh, None),
        Some(Ok(m)) if current(&m) => (DirState::Current, Some(m)),
        Some(Ok(m)) => (DirState::Resume, Some(m)),
        Some(Err(stale)) => {
            fs::remove_dir_all(&path).map_err(DiscError::io(&path))?;
            (DirState::Rebuilt(stale), None)
        }
    };
    fs::create_dir_all(&path).map_err(DiscError::io(&path))?;
    if state == DirState::Resume {
        sweep_partials(&path)?;
    }
    let manifest = match manifest.take() {
        Some(mut m) => {
            m.source_dir = source_dir;
            m.sources = files;
            m.complete = state == DirState::Current;
            m
        }
        None => Manifest {
            reader: env!("CARGO_PKG_VERSION").into(),
            layout: LAYOUT_VERSION,
            ir_version: IR_VERSION,
            identity,
            source_dir,
            complete: false,
            sources: files,
            outputs: Vec::new(),
            parts: BTreeMap::new(),
        },
    };
    let dir = IdentityDir { path, manifest };
    dir.save()?;
    Ok(Opened {
        dir,
        state,
        files_hashed,
        files_cached,
        bytes_hashed,
    })
}

/// Marked complete, with every part in.
fn current(m: &Manifest) -> bool {
    m.complete && PARTS.iter().all(|p| m.parts.contains_key(*p))
}

fn read_manifest(dir: &Path, id: &DumpIdentity) -> Result<Manifest, Stale> {
    let text = fs::read_to_string(dir.join(MANIFEST)).map_err(|_| Stale::Unusable)?;
    let probe: VersionProbe = serde_json::from_str(&text).map_err(|_| Stale::Unusable)?;
    if probe.layout != LAYOUT_VERSION {
        return Err(Stale::Layout {
            found: probe.layout,
        });
    }
    if probe.ir_version != IR_VERSION {
        return Err(Stale::IrVersion {
            found: probe.ir_version,
        });
    }
    let m: Manifest = serde_json::from_str(&text).map_err(|_| Stale::Unusable)?;
    if &m.identity != id {
        return Err(Stale::Unusable);
    }
    Ok(m)
}

/// Source records from this dump's earlier manifests under `root`, any
/// identity: a dump that changed since still re-reads only what changed.
fn load_cache(root: &Path, title_id: &str, app_ver: &str, source_dir: &str) -> HashCache {
    let mut cache = HashCache::default();
    if !known::path_safe(title_id) || !known::path_safe(app_ver) {
        return cache;
    }
    let prefix = format!("{title_id}-{app_ver}-");
    let Ok(entries) = fs::read_dir(root) else {
        return cache;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_str().is_some_and(|n| n.starts_with(&prefix)) {
            continue;
        }
        let Ok(text) = fs::read_to_string(entry.path().join(MANIFEST)) else {
            continue;
        };
        if let Ok(m) = serde_json::from_str::<Manifest>(&text)
            && m.source_dir == source_dir
        {
            cache.extend(m.sources);
        }
    }
    cache
}

fn sweep_partials(dir: &Path) -> Result<()> {
    for entry in fs::read_dir(dir).map_err(DiscError::io(dir))? {
        let path = entry.map_err(DiscError::io(dir))?.path();
        if path.is_dir() {
            sweep_partials(&path)?;
        } else if path.to_str().is_some_and(|p| p.ends_with(PARTIAL)) {
            fs::remove_file(&path).map_err(DiscError::io(&path))?;
        }
    }
    Ok(())
}

fn partial_of(path: &Path) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(PARTIAL);
    PathBuf::from(p)
}

fn hash_path(path: &Path) -> Result<(u64, Sha256)> {
    let mut f = fs::File::open(path).map_err(DiscError::io(path))?;
    let mut hasher = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let n = f.read(&mut buf).map_err(DiscError::io(path))?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hasher.update(&buf[..n]);
    }
    Ok((size, Sha256(hasher.finalize().into())))
}

impl IdentityDir {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// `rel` as a path in this dir, refused unless it's plain relative names.
    fn output_path(&self, rel: &str) -> Result<PathBuf> {
        let bad = || DiscError::BadOutputPath { path: rel.into() };
        let p = Path::new(rel);
        let plain = !rel.is_empty()
            && !rel.contains('\\')
            && p.components().all(|c| matches!(c, Component::Normal(_)))
            && rel != MANIFEST
            && !rel.ends_with(PARTIAL);
        if !plain {
            return Err(bad());
        }
        Ok(self.path.join(p))
    }

    /// Where `rel` is written before [`Self::commit`]; parent dirs are made.
    fn partial_path(&self, rel: &str) -> Result<PathBuf> {
        let path = self.output_path(rel)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(DiscError::io(parent))?;
        }
        Ok(partial_of(&path))
    }

    /// Renames `rel`'s finished `.partial` into place and records it.
    fn commit(&mut self, rel: &str) -> Result<OutputFile> {
        let path = self.output_path(rel)?;
        let partial = partial_of(&path);
        let (size, sha256) = hash_path(&partial)?;
        fs::rename(&partial, &path).map_err(DiscError::io(&path))?;
        let out = OutputFile {
            path: rel.into(),
            size,
            sha256,
        };
        self.manifest.outputs.retain(|o| o.path != rel);
        self.manifest.outputs.push(out.clone());
        self.manifest.outputs.sort_by(|a, b| a.path.cmp(&b.path));
        self.save()?;
        Ok(out)
    }

    /// Writes `rel` and records it. A complete cache is saved as unfinished
    /// first, so a run that dies partway through rewriting one resumes.
    pub fn write_output(&mut self, rel: &str, bytes: &[u8]) -> Result<OutputFile> {
        let partial = self.partial_path(rel)?;
        if self.manifest.complete {
            self.manifest.complete = false;
            self.save()?;
        }
        write_file(&partial, bytes, false)?;
        self.commit(rel)
    }

    /// Recorded, present, and its bytes still hash to the record.
    pub fn output_done(&self, rel: &str) -> Result<bool> {
        let path = self.output_path(rel)?;
        let Some(rec) = self.manifest.outputs.iter().find(|o| o.path == rel) else {
            return Ok(false);
        };
        if !path.is_file() {
            return Ok(false);
        }
        Ok(hash_path(&path)? == (rec.size, rec.sha256))
    }

    /// Records `part` as in, with its files (written first).
    pub(crate) fn record_part(&mut self, part: &str, files: Vec<String>) -> Result<()> {
        self.manifest.parts.insert(part.to_owned(), files);
        self.save()
    }

    /// Every output is written: the next [`open`] reads the cache as current.
    pub(crate) fn mark_complete(&mut self) -> Result<()> {
        self.manifest.complete = true;
        self.save()
    }

    fn save(&self) -> Result<()> {
        let mut text =
            serde_json::to_string_pretty(&self.manifest).expect("the manifest serializes");
        text.push('\n');
        let path = self.path.join(MANIFEST);
        let partial = partial_of(&path);
        write_file(&partial, text.as_bytes(), true)?;
        fs::rename(&partial, &path).map_err(DiscError::io(&path))
    }
}

/// Writes `bytes` to `path`, forced to disk first when `sync` says (AS.4):
/// the manifest's saves are, since a torn manifest reads as unusable and the
/// cache starts over; an output isn't, since a later run re-hashes every kept
/// output against its record ([`IdentityDir::output_done`]), so one a crash
/// left short or empty reads as not done and is written again.
fn write_file(path: &Path, bytes: &[u8], sync: bool) -> Result<()> {
    let mut f = fs::File::create(path).map_err(DiscError::io(path))?;
    f.write_all(bytes).map_err(DiscError::io(path))?;
    if sync {
        f.sync_all().map_err(DiscError::io(path))?;
    }
    Ok(())
}
