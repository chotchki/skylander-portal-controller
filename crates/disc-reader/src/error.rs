//! What can stop a read. Each variant carries a stable `DISC-E-*` code, so a
//! CLI line and a log line name the same thing.

use std::io;
use std::path::PathBuf;

use crate::ir::identity::DumpIdentity;

#[derive(Debug, thiserror::Error)]
pub enum DiscError {
    /// The dump isn't in the known table (design decision 5). Nothing was
    /// read into the cache; `report` lists every file's name, size and hash.
    #[error(
        "DISC-E-UNKNOWN-DUMP: {} {} (manifest hash {}) isn't a dump this reader knows, so nothing \
         was read into the cache; the file list is in {}",
        identity.title_id, identity.app_ver, identity.manifest_hash, report.display()
    )]
    UnknownDump {
        identity: DumpIdentity,
        report: PathBuf,
    },

    #[error("DISC-E-DUMP-UNREADABLE: couldn't read the dump at {}: {reason}", path.display())]
    DumpUnreadable { path: PathBuf, reason: String },

    #[error(
        "DISC-E-CACHE-IN-CHECKOUT: the cache folder {} is inside the git working tree at {}; \
         files read off a disc may not live inside a source checkout",
        root.display(), repo.display()
    )]
    InCheckout { root: PathBuf, repo: PathBuf },

    #[error(
        "DISC-E-CACHE-OVERLAPS-DUMP: the cache folder {} and the dump {} overlap; nothing is \
         ever written inside a dump",
        root.display(), dump.display()
    )]
    OverlapsDump { root: PathBuf, dump: PathBuf },

    #[error(
        "DISC-E-NO-CACHE-DIR: DISC_CACHE_DIR isn't set; a dev build needs a cache folder \
         outside the checkout and has no default"
    )]
    NoCacheDir,

    #[error("DISC-E-BAD-OUTPUT-PATH: `{path}` isn't a plain relative path inside the cache")]
    BadOutputPath { path: String },

    /// The dump is a known one but its figure roster didn't read.
    #[error("DISC-E-ROSTER-UNREADABLE: the figure roster in {} didn't read: {reason}", path.display())]
    RosterUnreadable { path: PathBuf, reason: String },

    #[error("DISC-E-CACHE-IO: {}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

impl DiscError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownDump { .. } => "DISC-E-UNKNOWN-DUMP",
            Self::DumpUnreadable { .. } => "DISC-E-DUMP-UNREADABLE",
            Self::InCheckout { .. } => "DISC-E-CACHE-IN-CHECKOUT",
            Self::OverlapsDump { .. } => "DISC-E-CACHE-OVERLAPS-DUMP",
            Self::NoCacheDir => "DISC-E-NO-CACHE-DIR",
            Self::BadOutputPath { .. } => "DISC-E-BAD-OUTPUT-PATH",
            Self::RosterUnreadable { .. } => "DISC-E-ROSTER-UNREADABLE",
            Self::Io { .. } => "DISC-E-CACHE-IO",
        }
    }

    pub(crate) fn io(path: impl Into<PathBuf>) -> impl FnOnce(io::Error) -> Self {
        let path = path.into();
        move |source| Self::Io { path, source }
    }

    pub(crate) fn unreadable(path: impl Into<PathBuf>, reason: impl ToString) -> Self {
        Self::DumpUnreadable {
            path: path.into(),
            reason: reason.to_string(),
        }
    }
}

pub type Result<T, E = DiscError> = std::result::Result<T, E>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::identity::Sha256;

    #[test]
    fn every_message_starts_with_its_code() {
        let identity = DumpIdentity {
            title_id: "BLUS30968".into(),
            app_ver: "01.01".into(),
            manifest_hash: Sha256([0; 32]),
        };
        let errors = [
            DiscError::UnknownDump {
                identity,
                report: "r.json".into(),
            },
            DiscError::unreadable("d", "x"),
            DiscError::InCheckout {
                root: "a".into(),
                repo: "b".into(),
            },
            DiscError::OverlapsDump {
                root: "a".into(),
                dump: "b".into(),
            },
            DiscError::NoCacheDir,
            DiscError::BadOutputPath { path: "..".into() },
            DiscError::RosterUnreadable {
                path: "character/init_setup.bld".into(),
                reason: "x".into(),
            },
            DiscError::io("p")(io::Error::other("x")),
        ];
        for e in errors {
            assert!(e.to_string().starts_with(&format!("{}: ", e.code())), "{e}");
        }
    }
}
