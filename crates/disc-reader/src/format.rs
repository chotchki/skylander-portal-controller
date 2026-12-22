//! The two forms the roster's file takes, and reading and writing it.

use std::fs;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::extract::IdentityDir;
use crate::ir::{self, IrError};
use crate::{DiscError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IrFormat {
    /// Dev: diffs by eye.
    Ron,
    /// An install.
    Postcard,
}

impl IrFormat {
    /// The roster's file in a dump's cache folder.
    pub fn roster_path(self) -> &'static str {
        match self {
            Self::Ron => "ir/roster.ron",
            Self::Postcard => "ir/roster.postcard",
        }
    }

    /// `body` in the IR's envelope; `rel` names the file in an error.
    pub fn encode<T: Serialize>(self, body: &T, dir: &IdentityDir, rel: &str) -> Result<Vec<u8>> {
        match self {
            Self::Ron => ir::to_ron(body).map(String::into_bytes),
            Self::Postcard => ir::to_postcard(body),
        }
        .map_err(|e: IrError| DiscError::Io {
            path: dir.path().join(rel),
            source: std::io::Error::other(e),
        })
    }

    /// `rel` in `dir` read back out of the IR's envelope, refused when it
    /// won't read or decode.
    pub fn decode<T: DeserializeOwned>(self, dir: &IdentityDir, rel: &str) -> Result<T> {
        let path = dir.path().join(rel);
        let bytes = fs::read(&path).map_err(DiscError::io(&path))?;
        let bad = |why: String| DiscError::Io {
            path: path.clone(),
            source: std::io::Error::other(why),
        };
        match self {
            Self::Ron => {
                let text = std::str::from_utf8(&bytes).map_err(|e| bad(e.to_string()))?;
                ir::from_ron(text).map_err(|e| bad(e.to_string()))
            }
            Self::Postcard => ir::from_postcard(&bytes).map_err(|e| bad(e.to_string())),
        }
    }
}
