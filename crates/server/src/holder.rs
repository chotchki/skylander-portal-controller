//! Whose folder under `working/` a figure's file is in. The only strings that
//! can name one are here, so no string from the wire is joined to a path: a
//! function that reaches the disk takes a [`Holder`], and the sole way to one
//! from a string is [`ProfileId::parse`].

/// The folder a session with no profile unlocked plays from. No profile's id
/// can be it.
const LOCKED: &str = "_locked";

/// A profile id of the one shape the server mints (`ProfileStore::create`): a
/// ULID, 26 upper-case Crockford base32 characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileId(String);

impl ProfileId {
    pub fn parse(id: &str) -> Option<Self> {
        let crockford = |b: u8| {
            b.is_ascii_digit()
                || (b.is_ascii_uppercase() && !matches!(b, b'I' | b'L' | b'O' | b'U'))
        };
        // 128 bits in 26 characters of five leaves the first at most 7.
        let shaped =
            id.len() == 26 && id.bytes().all(crockford) && matches!(id.as_bytes()[0], b'0'..=b'7');
        shaped.then(|| Self(id.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holder {
    Profile(ProfileId),
    /// A session with no profile unlocked.
    Locked,
}

impl Holder {
    /// The holder a session plays as, from the profile it has unlocked. `None`
    /// for a string that is no profile's id.
    pub fn of(profile: Option<&str>) -> Option<Self> {
        match profile {
            Some(id) => ProfileId::parse(id).map(Self::Profile),
            None => Some(Self::Locked),
        }
    }

    /// The folder's name.
    pub fn dir_name(&self) -> &str {
        match self {
            Self::Profile(id) => id.as_str(),
            Self::Locked => LOCKED,
        }
    }
}

impl std::fmt::Display for Holder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.dir_name())
    }
}

/// A well-formed id of its own for a test that names a profile.
#[cfg(test)]
pub(crate) fn test_id(name: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(name.as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&hash[..16]);
    ulid::Ulid::from(u128::from_be_bytes(bytes)).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "01JABCDEFGHJKMNPQRSTVWXYZ0";

    #[test]
    fn what_the_server_mints_parses() {
        for _ in 0..200 {
            let minted = ulid::Ulid::new().to_string();
            assert_eq!(
                ProfileId::parse(&minted).map(|id| id.as_str().to_string()),
                Some(minted)
            );
        }
        for edge in [
            ID,
            "00000000000000000000000000",
            "7ZZZZZZZZZZZZZZZZZZZZZZZZZ",
        ] {
            assert!(ProfileId::parse(edge).is_some(), "{edge}");
        }
    }

    #[test]
    fn nothing_else_parses() {
        // A good id with one character swapped for `c`, at `at`.
        let with = |at: usize, c: char| {
            let mut s: Vec<char> = ID.chars().collect();
            s[at] = c;
            s.into_iter().collect::<String>()
        };
        for c in [
            '/', '\\', '.', ':', '\0', ' ', '_', '-', 'a', 'z', 'I', 'L', 'O', 'U', '%', '\u{e9}',
        ] {
            for at in [0, 13, 25] {
                assert_eq!(ProfileId::parse(&with(at, c)), None, "{c:?} at {at}");
            }
        }
        for first in ['8', '9', 'Z'] {
            assert_eq!(ProfileId::parse(&with(0, first)), None, "{first}");
        }
        for wrong in [
            "",
            &ID[..25],
            &format!("{ID}0"),
            &"0".repeat(300),
            LOCKED,
            "_demo",
            "../x",
            "..",
        ] {
            assert_eq!(ProfileId::parse(wrong), None, "{wrong:?}");
        }
    }

    #[test]
    fn only_no_profile_is_the_locked_folder() {
        assert_eq!(Holder::of(None).map(|h| h.to_string()), Some(LOCKED.into()));
        assert_eq!(Holder::of(Some(LOCKED)), None);
        assert_eq!(
            Holder::of(Some(ID)).map(|h| h.to_string()),
            Some(ID.to_string())
        );
    }
}
