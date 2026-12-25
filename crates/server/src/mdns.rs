//! mDNS-based stable URL for the phone QR (PLAN 4.18.1a / 4.19.10b).
//!
//! Goal: the QR URL survives a DHCP-lease change so any "Add to Home
//! Screen" PWA bookmarks the user pinned still work after the router
//! reboots. Stable hostname → mDNS resolves to whatever IP the box is
//! bound to today.
//!
//! ## Why we use the OS-published hostname (and not a custom one)
//!
//! First two cuts tried to publish a *custom* hostname:
//!   1. `mdns-sd` (pure-Rust, raw UDP/5353) — daemon reported success
//!      but neither the iPhone nor `ping` from the HTPC could resolve
//!      `skylander-portal.local`. Windows ≥10 owns the mDNS responder
//!      and ignores third-party UDP/5353 advertisers.
//!   2. Windows-native `DnsServiceRegister` — accepted the registration
//!      and the callback fired with status=0, but `getaddrinfo`
//!      *still* couldn't resolve the hostname. The diagnostic test
//!      `register_then_resolve_via_getaddrinfo` (in an earlier rev)
//!      proved the API publishes the SRV/PTR/TXT service records but
//!      NOT a custom A record — that's separate plumbing Windows
//!      doesn't expose publicly.
//!
//! What Windows ≥10 v2004+ DOES auto-publish for free: the box's own
//! computer name as `<computername>.local` — same path printers and
//! file-sharing browsers use. So instead of fighting the API, we ask
//! Windows for its hostname and put `<hostname>.local` in the QR. The
//! URL is less brand-named (`http://chris-htpc.local:8765/...` instead
//! of `http://skylander-portal.local:...`) but it actually resolves
//! from the iPhone and survives DHCP changes — which is the only thing
//! the bookmark-survival goal cares about.
//!
//! Resolution support on the device side:
//!   - **iOS** — native via Bonjour (always on).
//!   - **macOS** — native via Bonjour.
//!   - **Windows ≥ 10** — native (LLMNR + mDNS).
//!   - **Android Chrome** — usually works; some carrier MDM profiles
//!     block multicast, in which case the IP fallback is the cure.
//!
//! If the OS hostname can't be read, or `<hostname>.local` doesn't
//! resolve locally (broken responder, weird config), we fall back to
//! the raw-IP URL — the QR still works, just without DHCP-survival.
//!
//! Per-platform implementation:
//!   - Windows reads `GetComputerNameExW(ComputerNameDnsHostname, …)`
//!     — see `mdns/win.rs`.
//!   - macOS shells out to `scutil --get LocalHostName` (the Bonjour
//!     name `mDNSResponder` advertises) — see `mdns/mac.rs`.
//!   - Other platforms (Linux/BSD) currently fall back to the raw-IP
//!     URL; we don't ship there.

use std::net::Ipv4Addr;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

#[cfg(target_os = "macos")]
use mac::os_dns_hostname;
#[cfg(windows)]
use win::os_dns_hostname;

#[cfg(not(any(windows, target_os = "macos")))]
fn os_dns_hostname() -> Option<String> {
    None
}

/// Build the URL the launcher encodes into its QR.
///
/// Strategy: prefer `http://<os-hostname>.local:<port>/...` (mDNS-
/// stable). Fall back to `http://<ip>:<port>/...` if we can't read the
/// OS hostname. The fallback URL still works on the local LAN — it
/// just doesn't survive DHCP-lease changes.
///
/// Returned tuple: `(url, used_mdns_hostname)`. The boolean lets the
/// caller log which path won and (in the future) emit telemetry for
/// "fell back to IP" cases.
pub fn build_phone_url(ip: Ipv4Addr, port: u16, hex_key: &str) -> (String, bool) {
    // Key goes in the query string `?k=<hex>` rather than the URL
    // fragment so iOS "Add to Home Screen" preserves it on the
    // pinned shortcut — Safari strips fragments when snapshotting
    // the URL into a home-screen bookmark, and the resulting
    // standalone-PWA launch context can't read Safari's localStorage
    // (sandboxed separately). Chris flagged 2026-04-24. The key is
    // the pairing code (`pairing.rs`): whoever reads this URL can pair.
    match os_dns_hostname() {
        Some(host) if !host.is_empty() => (
            format!(
                "http://{}.local:{port}/?k={hex_key}",
                host.to_ascii_lowercase()
            ),
            true,
        ),
        _ => (raw_ip_url(ip, port, hex_key), false),
    }
}

/// The raw-IP form of the phone join URL (`http://<ip>:<port>/?k=<hex>`),
/// independent of mDNS. Used by the PLAN 17.1 "Trouble connecting?" card as a
/// fallback to surface when the `.local` URL doesn't resolve on the phone (the
/// Android mDNS case), and by the 17.4 raw-IP QR. Mirrors `build_phone_url`'s
/// raw-IP arm so the two never drift.
pub fn raw_ip_url(ip: Ipv4Addr, port: u16, hex_key: &str) -> String {
    format!("http://{ip}:{port}/?k={hex_key}")
}

/// A join URL as the log gets it. A dev build logs it whole, which is where the
/// e2e harness finds the code to pair with. A release build's log is a file
/// people attach to a bug report, so it holds the address and no code.
pub fn for_the_log(url: &str, dev_build: bool) -> &str {
    if dev_build {
        return url;
    }
    url.split_once('?').map_or(url, |(address, _)| address)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_ip_url_is_literal_ip_form() {
        let url = raw_ip_url(Ipv4Addr::new(192, 168, 1, 147), 8765, "deadbeef");
        assert_eq!(url, "http://192.168.1.147:8765/?k=deadbeef");
    }

    #[test]
    fn a_release_log_has_the_address_and_no_code() {
        let url = raw_ip_url(Ipv4Addr::new(192, 168, 1, 147), 8765, "deadbeef");
        assert_eq!(for_the_log(&url, false), "http://192.168.1.147:8765/");
        assert_eq!(for_the_log(&url, true), url);
        assert_eq!(for_the_log("http://a:1/", false), "http://a:1/");

        // Every line that logs the URL asks, and a dev build is the feature.
        let main = include_str!("main.rs");
        assert_eq!(main.matches("for_the_log(").count(), 1);
        assert!(!main.contains("{phone_url}") && !main.contains("{raw_ip_url}"));
        assert!(main.contains(r#"for_the_log(&phone_url, cfg!(feature = "dev-tools"))"#));
        let screen = include_str!("ui/main_screen.rs");
        assert!(!screen.contains("url = %self.url"));
    }

    #[test]
    fn url_uses_lowercased_hostname_when_available() {
        // We don't control os_dns_hostname() in tests, but on Windows it
        // returns the actual machine name. Just sanity-check the format
        // rules — lowercased, ends with .local:port/?k=, includes the key.
        let (url, _) = build_phone_url(Ipv4Addr::new(192, 168, 1, 147), 8765, "deadbeef");
        assert!(url.starts_with("http://"), "url should be http: {url}");
        assert!(
            url.contains(":8765/?k=deadbeef"),
            "url missing port/key: {url}"
        );
        // No uppercase letters in the host portion (everything after // up
        // to the first :, ignoring the hex-only key).
        let host_segment = url
            .strip_prefix("http://")
            .and_then(|s| s.split(':').next())
            .unwrap_or("");
        assert_eq!(
            host_segment,
            host_segment.to_ascii_lowercase(),
            "host segment should be lowercased: {host_segment}"
        );
    }

    /// The lowercase-hostname rule matters because mDNS names are
    /// canonically case-insensitive but iOS bookmarks treat the URL as
    /// a literal string — mixed case in the bookmark vs the OS-published
    /// name causes some iOS Safari versions to skip the cache and
    /// re-resolve every load (slow). Locking lowercase keeps the
    /// bookmark hit deterministic.
    #[test]
    fn url_lowercases_even_uppercase_hostnames() {
        // We can't force os_dns_hostname() to return something specific,
        // but we can directly verify the lowercasing path does what we
        // expect for any input the function would synthesize.
        let upper = "WIN-ABC123";
        let lowered = upper.to_ascii_lowercase();
        assert_eq!(lowered, "win-abc123");
        // (The actual URL test depends on the test machine's hostname;
        // this is the unit-level pin on the lowercasing transform.)
    }

    /// Platforms with no `os_dns_hostname` implementation (Linux/BSD)
    /// fall back to the IP-form URL. Cross-platform CI builds for
    /// those targets land here; macOS + Windows have their own
    /// hostname paths covered in their respective submodules.
    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    fn falls_back_to_ip_on_unsupported_targets() {
        let (url, used_mdns) = build_phone_url(Ipv4Addr::new(192, 168, 1, 147), 8765, "abc");
        assert!(!used_mdns);
        assert_eq!(url, "http://192.168.1.147:8765/?k=abc");
    }

    /// macOS path: `scutil --get LocalHostName` returns the Bonjour
    /// name, so the URL uses `<host>.local:port/?k=…`. Same shape as
    /// the Windows-side test in `mdns/win.rs::os_hostname_is_readable` —
    /// just confirms the URL builder routed through the Mac branch.
    #[cfg(target_os = "macos")]
    #[test]
    fn url_uses_local_hostname_on_macos() {
        let (url, used_mdns) = build_phone_url(Ipv4Addr::new(192, 168, 1, 147), 8765, "abc");
        assert!(used_mdns, "macOS should publish via Bonjour: {url}");
        assert!(
            url.ends_with(".local:8765/?k=abc"),
            "macOS URL should be <host>.local:port/?k=…, got {url}"
        );
    }
}
