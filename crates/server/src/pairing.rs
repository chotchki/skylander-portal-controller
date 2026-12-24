//! How a phone is paired (OpenSpec BC): a cookie of a device id and its MAC,
//! made and checked from the install's saved key with no table. No I/O.
//!
//! The pairing code is the key itself, hex, the `k` of the join address. The
//! cookie's MAC key, the cookie name's tag and the manifest token are each
//! derived from it under a label of their own, so none gives away the code or
//! stands in for another.

use hmac::{Hmac, Mac};
use rand_core::{OsRng, RngCore};
use sha2::Sha256;
use subtle::ConstantTimeEq;

/// The longest a browser keeps a cookie.
const MAX_AGE_SECS: u64 = 400 * 24 * 60 * 60;

const COOKIE_MAC_LABEL: &[u8] = b"skylander-portal/pairing/cookie-mac";
const COOKIE_NAME_LABEL: &[u8] = b"skylander-portal/pairing/cookie-name";
const MANIFEST_LABEL: &[u8] = b"skylander-portal/pairing/manifest-token";

const ID_HEX: usize = 32;
const MAC_HEX: usize = 64;
/// `<id>.<mac>`, both hex. Nothing of another length is looked into.
const VALUE_LEN: usize = ID_HEX + 1 + MAC_HEX;

/// One paired browser. Not printable: it is the half of a cookie that is secret
/// to that browser.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceId([u8; 16]);

impl DeviceId {
    pub fn random() -> Self {
        let mut id = [0u8; 16];
        OsRng.fill_bytes(&mut id);
        Self(id)
    }
}

impl std::fmt::Debug for DeviceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DeviceId(..)")
    }
}

/// Everything derived from one install's key.
pub(crate) struct Pairing<'a> {
    key: &'a [u8],
}

impl<'a> Pairing<'a> {
    pub(crate) fn new(key: &'a [u8]) -> Self {
        Self { key }
    }

    fn mac(key: &[u8], data: &[u8]) -> Hmac<Sha256> {
        let mut mac =
            <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes a key of any length");
        mac.update(data);
        mac
    }

    fn derive(&self, label: &[u8]) -> [u8; 32] {
        Self::mac(self.key, label).finalize().into_bytes().into()
    }

    /// Whether `given` is the pairing code. Hex in either case.
    pub(crate) fn code_matches(&self, given: &str) -> bool {
        if self.key.is_empty() || given.len() != self.key.len() * 2 {
            return false;
        }
        hex::decode(given).is_ok_and(|given| given.ct_eq(self.key).into())
    }

    /// What a paired browser's page carries in its manifest link, and the
    /// manifest wants before it gives out the code (OpenSpec BC.5). The same
    /// for every phone of an install.
    pub(crate) fn manifest_token(&self) -> String {
        hex::encode(self.derive(MANIFEST_LABEL))
    }

    pub(crate) fn token_matches(&self, given: &str) -> bool {
        let token = self.manifest_token();
        given.as_bytes().ct_eq(token.as_bytes()).into()
    }

    /// Tagged per install: a browser scopes cookies by host and not by port, so
    /// two installs on one computer would otherwise overwrite each other's.
    pub(crate) fn cookie_name(&self) -> String {
        format!(
            "skylander_{}",
            hex::encode(&self.derive(COOKIE_NAME_LABEL)[..4])
        )
    }

    fn mint(&self, id: DeviceId) -> String {
        let mac = Self::mac(&self.derive(COOKIE_MAC_LABEL), &id.0)
            .finalize()
            .into_bytes();
        format!("{}.{}", hex::encode(id.0), hex::encode(mac))
    }

    /// The `Set-Cookie` value that pairs `id`, or gives its cookie a fresh age.
    pub(crate) fn set_cookie(&self, id: DeviceId) -> String {
        format!(
            "{}={}; Max-Age={MAX_AGE_SECS}; Path=/; HttpOnly; SameSite=Lax",
            self.cookie_name(),
            self.mint(id)
        )
    }

    /// The one judge of a cookie's value: whose it is, if this install made it.
    pub(crate) fn check(&self, value: &str) -> Option<DeviceId> {
        if value.len() != VALUE_LEN {
            return None;
        }
        let (id, mac) = value.split_once('.')?;
        if id.len() != ID_HEX || mac.len() != MAC_HEX {
            return None;
        }
        let mut bytes = [0u8; 16];
        hex::decode_to_slice(id, &mut bytes).ok()?;
        let mut given = [0u8; 32];
        hex::decode_to_slice(mac, &mut given).ok()?;
        // `verify_slice` compares in constant time.
        Self::mac(&self.derive(COOKIE_MAC_LABEL), &bytes)
            .verify_slice(&given)
            .ok()?;
        Some(DeviceId(bytes))
    }

    /// The device the request's `Cookie` headers prove, if any. A browser can
    /// send two of one name, so the first good one wins.
    pub(crate) fn device<'h>(
        &self,
        cookie_headers: impl IntoIterator<Item = &'h str>,
    ) -> Option<DeviceId> {
        let name = self.cookie_name();
        cookie_headers
            .into_iter()
            .flat_map(|header| header.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .filter(|(n, _)| *n == name)
            .find_map(|(_, value)| self.check(value))
    }
}

/// Whether an `Origin` header names the host and port the request's `Host`
/// does, host case aside (OpenSpec BC.3). A missing port is the default of the
/// scheme: the origin's own, and `http`'s for `Host`, the only one served.
/// `null` and anything else that isn't `http(s)://host[:port]` matches nothing.
pub(crate) fn same_origin(origin: &str, host: &str) -> bool {
    let Some((scheme, authority)) = origin.split_once("://") else {
        return false;
    };
    let default = match scheme.to_ascii_lowercase().as_str() {
        "http" => 80,
        "https" => 443,
        _ => return false,
    };
    match (host_and_port(authority, default), host_and_port(host, 80)) {
        (Some((a, p)), Some((b, q))) => a.eq_ignore_ascii_case(b) && p == q,
        _ => false,
    }
}

/// `host[:port]`, an IPv6 address in its brackets.
fn host_and_port(authority: &str, default: u16) -> Option<(&str, u16)> {
    let end = if authority.starts_with('[') {
        authority.find(']')? + 1
    } else {
        authority.find(':').unwrap_or(authority.len())
    };
    let (host, rest) = authority.split_at(end);
    if host.is_empty() || host.contains(['/', '@', '?', '#', ' ']) {
        return None;
    }
    let port = match rest.strip_prefix(':') {
        None if rest.is_empty() => default,
        Some(digits) if digits.bytes().all(|b| b.is_ascii_digit()) => digits.parse().ok()?,
        _ => return None,
    };
    Some((host, port))
}

/// A `GET /` query split for pairing: the values of `k`, and what is left of
/// the query to keep in the address.
pub(crate) fn split_code(query: &str) -> (Vec<&str>, String) {
    let mut codes = Vec::new();
    let mut rest = Vec::new();
    for pair in query.split('&') {
        match pair.split_once('=') {
            Some(("k", value)) => codes.push(value),
            None if pair == "k" => codes.push(""),
            _ => rest.push(pair),
        }
    }
    (codes, rest.join("&"))
}

/// What a test of any route sends to be a paired browser.
#[cfg(test)]
pub(crate) fn test_cookie(key: &[u8], id: DeviceId) -> String {
    let pairing = Pairing::new(key);
    format!("{}={}", pairing.cookie_name(), pairing.mint(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [7; 32];
    const OTHER: [u8; 32] = [8; 32];

    fn minted(key: &[u8]) -> (DeviceId, String) {
        let id = DeviceId([3; 16]);
        (id, Pairing::new(key).mint(id))
    }

    /// `value` with the hex digit at `at` turned into another.
    fn changed(value: &str, at: usize) -> String {
        let mut chars: Vec<char> = value.chars().collect();
        chars[at] = if chars[at] == '0' { '1' } else { '0' };
        chars.into_iter().collect()
    }

    #[test]
    fn a_minted_cookie_checks_and_nothing_else_does() {
        let pairing = Pairing::new(&KEY);
        let (id, value) = minted(&KEY);
        assert_eq!(pairing.check(&value), Some(id));
        for (what, bad) in [
            ("a changed id", changed(&value, 0)),
            ("the id's last digit", changed(&value, ID_HEX - 1)),
            ("a changed MAC", changed(&value, ID_HEX + 1)),
            ("the MAC's last digit", changed(&value, VALUE_LEN - 1)),
            ("another install's", minted(&OTHER).1),
            ("empty", String::new()),
            ("garbage", "garbage".into()),
            ("garbage of the length", "z".repeat(VALUE_LEN)),
            ("no dot", value.replace('.', "0")),
            (
                "a dot elsewhere",
                format!("{}.{}", &value[..31], &value[31..96]),
            ),
            ("too long", format!("{value}0")),
            ("huge", "0".repeat(1 << 20)),
            ("not ascii", "\u{e9}".repeat(VALUE_LEN / 2) + "0"),
        ] {
            assert_eq!(pairing.check(&bad), None, "{what}");
        }
    }

    #[test]
    fn the_code_is_the_key_and_nothing_near_it() {
        let pairing = Pairing::new(&KEY);
        let code = hex::encode(KEY);
        assert!(pairing.code_matches(&code));
        assert!(pairing.code_matches(&code.to_uppercase()));
        for bad in [
            "",
            "07",
            &code[..62],
            &format!("{code}07"),
            &hex::encode(OTHER),
            &changed(&code, 63),
            &"z".repeat(64),
        ] {
            assert!(!pairing.code_matches(bad), "{bad:?}");
        }
        assert!(!Pairing::new(&[]).code_matches(""));
    }

    /// None of the derived values is the code, or another of them.
    #[test]
    fn every_derived_value_is_its_own() {
        let pairing = Pairing::new(&KEY);
        let all = [
            ("code", hex::encode(KEY)),
            ("MAC key", hex::encode(pairing.derive(COOKIE_MAC_LABEL))),
            ("name", hex::encode(pairing.derive(COOKIE_NAME_LABEL))),
            ("manifest token", pairing.manifest_token()),
        ];
        for (i, (a, x)) in all.iter().enumerate() {
            for (b, y) in &all[i + 1..] {
                assert_ne!(x, y, "{a} and {b}");
                // The name's tag is a prefix of its value.
                assert_ne!(x[..8], y[..8], "{a} and {b}");
            }
        }
    }

    #[test]
    fn the_manifest_token_is_this_installs_and_nothing_near_it() {
        let pairing = Pairing::new(&KEY);
        let token = pairing.manifest_token();
        assert!(pairing.token_matches(&token));
        for bad in [
            "",
            &token[..63],
            &format!("{token}0"),
            &changed(&token, 63),
            &Pairing::new(&OTHER).manifest_token(),
            &hex::encode(KEY),
        ] {
            assert!(!pairing.token_matches(bad), "{bad:?}");
        }
    }

    #[test]
    fn each_install_has_a_cookie_name_of_its_own() {
        assert_ne!(
            Pairing::new(&KEY).cookie_name(),
            Pairing::new(&OTHER).cookie_name()
        );
        assert_eq!(
            Pairing::new(&KEY).cookie_name(),
            Pairing::new(&KEY).cookie_name()
        );
    }

    #[test]
    fn the_cookie_is_found_among_others() {
        let pairing = Pairing::new(&KEY);
        let (id, value) = minted(&KEY);
        let name = pairing.cookie_name();
        let good = format!("{name}={value}");
        let bad = format!("{name}={}", changed(&value, 40));
        for headers in [
            vec![good.clone()],
            vec![format!("a=1; {good}; b=2")],
            vec!["a=1".to_string(), good.clone()],
            vec![format!("{bad}; {good}")],
            vec![format!("{good}; {bad}")],
        ] {
            let got = pairing.device(headers.iter().map(String::as_str));
            assert_eq!(got, Some(id), "{}", headers.len());
        }
        let other = test_cookie(&OTHER, id);
        for headers in [
            "",
            "a=1",
            &bad,
            &other,
            &value,
            &format!("x{good}"),
            &format!("{name}x={value}"),
        ] {
            assert_eq!(pairing.device([headers]), None);
        }
    }

    #[test]
    fn an_origin_is_the_hosts_own_or_it_is_not() {
        for (origin, host) in [
            ("http://pc.local:8765", "pc.local:8765"),
            ("http://PC.Local:8765", "pc.local:8765"),
            ("HTTP://pc.local:8765", "PC.LOCAL:8765"),
            ("http://pc.local", "pc.local"),
            ("http://pc.local", "pc.local:80"),
            ("http://pc.local:80", "pc.local"),
            ("http://10.0.0.2:8765", "10.0.0.2:8765"),
            ("http://[fe80::1]:8765", "[fe80::1]:8765"),
        ] {
            assert!(same_origin(origin, host), "{origin} {host}");
        }
        for (origin, host) in [
            ("http://pc.local:8090", "pc.local:8765"),
            ("http://pc.local", "pc.local:8765"),
            ("http://pc.local:8765", "pc.local"),
            ("https://pc.local", "pc.local"),
            ("http://other.local:8765", "pc.local:8765"),
            ("http://pc.local.evil:8765", "pc.local:8765"),
            ("http://pc.local:8765@evil:8765", "pc.local:8765"),
            ("http://[fe80::2]:8765", "[fe80::1]:8765"),
            ("null", "pc.local"),
            ("null", "null"),
            ("", ""),
            ("pc.local:8765", "pc.local:8765"),
            ("file://pc.local", "pc.local"),
            ("http://", ""),
            ("http://pc.local:8765/", "pc.local:8765"),
            ("http://pc.local:+8765", "pc.local:8765"),
            ("http://pc.local:", "pc.local"),
            ("http://pc.local:99999", "pc.local:99999"),
        ] {
            assert!(!same_origin(origin, host), "{origin} {host}");
        }
    }

    #[test]
    fn a_query_gives_up_its_codes_and_keeps_the_rest() {
        assert_eq!(split_code("k=ab"), (vec!["ab"], String::new()));
        assert_eq!(
            split_code("x=1&k=ab&y=2&k=cd"),
            (vec!["ab", "cd"], "x=1&y=2".into())
        );
        assert_eq!(split_code("k&kk=1"), (vec![""], "kk=1".into()));
        assert_eq!(split_code("a=k=1"), (vec![], "a=k=1".into()));
    }
}
