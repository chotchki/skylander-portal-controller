//! The version header on every IR file the reader writes, and the RON and
//! postcard helpers around it.
//!
//! Every file is an envelope `{ ir_version, body }`. Reading checks the
//! version before the body, so a file from another version fails with
//! [`IrError::VersionMismatch`] instead of a confusing shape error, and the
//! reader rebuilds the dump's cache folder. Bump [`IR_VERSION`] whenever a
//! type under this module changes shape.

pub mod identity;
pub mod roster;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The IR's shape version. 1 holds two shapes: the dump's identity
/// ([`identity::DumpIdentity`]) and the figure roster ([`roster::Roster`]).
pub const IR_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum IrError {
    #[error("IR version {found}, this build reads {expected}")]
    VersionMismatch { found: u32, expected: u32 },
    #[error("RON: {0}")]
    Ron(#[from] ron::Error),
    #[error("RON: {0}")]
    RonSpanned(#[from] ron::error::SpannedError),
    #[error("postcard: {0}")]
    Postcard(#[from] postcard::Error),
    #[error("{count} trailing bytes after the postcard body")]
    TrailingBytes { count: usize },
}

#[derive(Serialize)]
struct EnvelopeRef<'a, T> {
    ir_version: u32,
    body: &'a T,
}

/// How [`Envelope`] says the version is another, through serde's custom
/// error; [`from_ron`] turns it back into [`IrError::VersionMismatch`].
const MISMATCH: &str = "disc-reader: IR version ";

/// The envelope read in one pass, `ir_version` before `body` as [`to_ron`]
/// writes it, so a file from another version stops at its version without
/// reading its body.
struct Envelope<T>(T);

#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "snake_case")]
enum EnvelopeField {
    IrVersion,
    Body,
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Envelope<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::{Error, MapAccess, Visitor};

        struct V<T>(std::marker::PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for V<T> {
            type Value = Envelope<T>;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an IR envelope: ir_version, then body")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let (mut version, mut body) = (false, None);
                while let Some(key) = map.next_key::<EnvelopeField>()? {
                    match key {
                        EnvelopeField::IrVersion => {
                            let found: u32 = map.next_value()?;
                            if found != IR_VERSION {
                                return Err(A::Error::custom(format!("{MISMATCH}{found}")));
                            }
                            version = true;
                        }
                        EnvelopeField::Body => body = Some(map.next_value()?),
                    }
                }
                if !version {
                    return Err(A::Error::missing_field("ir_version"));
                }
                body.map(Envelope)
                    .ok_or_else(|| A::Error::missing_field("body"))
            }
        }

        d.deserialize_struct(
            "Envelope",
            &["ir_version", "body"],
            V(std::marker::PhantomData),
        )
    }
}

fn check_version(found: u32) -> Result<(), IrError> {
    if found == IR_VERSION {
        Ok(())
    } else {
        Err(IrError::VersionMismatch {
            found,
            expected: IR_VERSION,
        })
    }
}

/// Pretty RON, the dev format: stable field order, one field per line.
pub fn to_ron<T: Serialize>(body: &T) -> Result<String, IrError> {
    let envelope = EnvelopeRef {
        ir_version: IR_VERSION,
        body,
    };
    Ok(ron::ser::to_string_pretty(
        &envelope,
        ron::ser::PrettyConfig::default(),
    )?)
}

pub fn from_ron<T: DeserializeOwned>(text: &str) -> Result<T, IrError> {
    match ron::from_str::<Envelope<T>>(text) {
        Ok(Envelope(body)) => Ok(body),
        Err(e) => match &e.code {
            ron::Error::Message(m) if m.starts_with(MISMATCH) => Err(IrError::VersionMismatch {
                found: m[MISMATCH.len()..].parse().map_err(|_| e.clone())?,
                expected: IR_VERSION,
            }),
            _ => Err(e.into()),
        },
    }
}

/// postcard, the install format. The version is the first varint, so it reads
/// back without knowing the body's shape.
pub fn to_postcard<T: Serialize>(body: &T) -> Result<Vec<u8>, IrError> {
    let envelope = EnvelopeRef {
        ir_version: IR_VERSION,
        body,
    };
    Ok(postcard::to_stdvec(&envelope)?)
}

pub fn from_postcard<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, IrError> {
    let (found, rest) = postcard::take_from_bytes::<u32>(bytes)?;
    check_version(found)?;
    let (body, rest) = postcard::take_from_bytes::<T>(rest)?;
    if !rest.is_empty() {
        return Err(IrError::TrailingBytes { count: rest.len() });
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::identity::{DumpIdentity, Sha256};
    use super::*;
    use std::collections::BTreeMap;

    fn identity() -> DumpIdentity {
        DumpIdentity {
            title_id: "BLUS30968".into(),
            app_ver: "01.00".into(),
            manifest_hash: Sha256(std::array::from_fn(|i| (i * 7) as u8)),
        }
    }

    /// The serde shapes an IR type may lean on (maps, enums with and without
    /// data, options, nested vecs), so a postcard quirk shows up here before a
    /// real table hits it.
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    enum Source {
        Disc,
        Other { note: String },
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Shapes {
        identity: DumpIdentity,
        by_toy_type: BTreeMap<u16, Vec<String>>,
        source: Vec<Source>,
        intro: Option<String>,
        missing: Option<u32>,
        signed: i64,
        ratio: f32,
    }

    fn shapes() -> Shapes {
        Shapes {
            identity: identity(),
            by_toy_type: BTreeMap::from([(9, vec!["a".into()]), (16, vec!["b".into()])]),
            source: vec![Source::Disc, Source::Other { note: "x".into() }],
            intro: Some("name".into()),
            missing: None,
            signed: -3,
            ratio: 0.5,
        }
    }

    #[test]
    fn ir_shapes_round_trip_through_both() {
        let text = to_ron(&shapes()).unwrap();
        assert_eq!(from_ron::<Shapes>(&text).unwrap(), shapes());
        let bytes = to_postcard(&shapes()).unwrap();
        assert_eq!(from_postcard::<Shapes>(&bytes).unwrap(), shapes());
    }

    #[test]
    fn ron_carries_the_version_and_a_hex_hash() {
        let text = to_ron(&identity()).unwrap();
        assert!(text.contains("ir_version: 1"), "{text}");
        assert!(
            text.contains(&format!("\"{}\"", identity().manifest_hash)),
            "{text}"
        );
    }

    #[test]
    fn postcard_starts_with_the_version() {
        let bytes = to_postcard(&identity()).unwrap();
        assert_eq!(bytes[0], IR_VERSION as u8);
    }

    #[test]
    fn another_ir_version_is_refused_in_ron() {
        let text = to_ron(&identity())
            .unwrap()
            .replace("ir_version: 1", "ir_version: 3");
        assert!(matches!(
            from_ron::<DumpIdentity>(&text),
            Err(IrError::VersionMismatch {
                found: 3,
                expected: 1
            })
        ));
    }

    #[test]
    fn another_versions_ron_stops_at_its_version() {
        // A body this build couldn't read at all: the version is what's
        // reported, so the body was never read.
        let text = "(ir_version: 3, body: (no: [such, (shape)]))";
        assert!(matches!(
            from_ron::<DumpIdentity>(text),
            Err(IrError::VersionMismatch {
                found: 3,
                expected: 1
            })
        ));
        // No version, a stray field, or no body: refused as malformed.
        let body = to_ron(&identity()).unwrap();
        let unversioned = body.replace("ir_version: 1,", "");
        assert!(matches!(
            from_ron::<DumpIdentity>(&unversioned),
            Err(IrError::RonSpanned(_))
        ));
        let stray = body.replace("ir_version: 1,", "ir_version: 1, extra: 5,");
        assert!(from_ron::<DumpIdentity>(&stray).is_err());
        assert!(from_ron::<DumpIdentity>("(ir_version: 1)").is_err());
    }

    #[test]
    fn another_ir_version_is_refused_in_postcard() {
        // A file whose body no longer parses as today's type still reports
        // the version, not a shape error.
        let bytes = postcard::to_stdvec(&(7u32, "another body")).unwrap();
        assert!(matches!(
            from_postcard::<DumpIdentity>(&bytes),
            Err(IrError::VersionMismatch {
                found: 7,
                expected: 1
            })
        ));
    }

    #[test]
    fn postcard_trailing_bytes_are_refused() {
        let mut bytes = to_postcard(&identity()).unwrap();
        bytes.extend_from_slice(&[0, 0]);
        assert!(matches!(
            from_postcard::<DumpIdentity>(&bytes),
            Err(IrError::TrailingBytes { count: 2 })
        ));
    }
}
