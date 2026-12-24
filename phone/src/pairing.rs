//! Whether this browser is paired, as the server says (OpenSpec BC).
//!
//! The phone holds no key: opening the join address on the TV sets a cookie the
//! page can't read and the browser sends by itself. So the page only listens. A
//! `paired: false` from the version route, or a `401` from any request, shows
//! the pairing screen.
//!
//! The one thing left of the old scheme is its stored key, which is traded for
//! the cookie once: removed first, then sent to the join address, so a wrong
//! one ends on the pairing screen with nothing left to try.
//!
//! The rules are plain functions over [`Page`]. Only [`web`] touches a browser.

/// Where an earlier version kept the pairing key. Read once, to trade it.
const OLD_KEY: &str = "hmac_key";

/// Where an earlier version kept its seat's secret. Nothing takes it now.
const OLD_SEAT_TOKEN: &str = "seat_token";

/// The old key as hex.
const KEY_HEX: usize = 64;

/// One thing heard from the server that bears on pairing or the build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerSaid {
    /// `GET /api/version`'s reply.
    Version {
        build_token: String,
        paired: bool,
    },
    /// A `401`, from any request.
    Refused,
    Unreachable,
}

/// Which blocking overlay, if any, the app draws.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    /// Nothing: paired, or nothing heard yet.
    #[default]
    App,
    Pairing,
    /// The page is older or newer than the server: REFRESH.
    Stale {
        server_token: String,
    },
}

/// [`boot_action`]'s answer to one reply and the old key found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    ShowApp,
    ShowPairing,
    ShowStale(String),
    /// Send the old key to the join address.
    TradeOldKey(String),
    /// Nothing is known, so nothing changes.
    Wait,
}

/// An unpaired browser with a key to trade trades it even when the page is
/// stale: the join address leads to a fresh page as well as a cookie.
pub fn boot_action(said: &ServerSaid, old_key: Option<&str>, local_token: &str) -> Action {
    let trade = || old_key.filter(|k| usable_key(k)).map(str::to_string);
    match said {
        ServerSaid::Unreachable => Action::Wait,
        ServerSaid::Refused => trade().map_or(Action::ShowPairing, Action::TradeOldKey),
        ServerSaid::Version {
            build_token,
            paired,
        } => {
            let stale = build_token != local_token;
            match (*paired, trade()) {
                (false, Some(key)) => Action::TradeOldKey(key),
                _ if stale => Action::ShowStale(build_token.clone()),
                (true, _) => Action::ShowApp,
                (false, None) => Action::ShowPairing,
            }
        }
    }
}

/// Whether a stored key or a fragment's is worth sending.
fn usable_key(key: &str) -> bool {
    key.len() == KEY_HEX && key.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The key of a home-screen icon pinned with `#k=`, which the server never sees.
fn fragment_key(hash: &str) -> Option<&str> {
    hash.strip_prefix('#')?
        .split('&')
        .find_map(|part| part.strip_prefix("k="))
}

/// Storage and address, behind a trait so the trade is tested off a phone.
pub trait Page {
    fn stored(&self, name: &str) -> Option<String>;
    /// Whether it is gone.
    fn forget(&self, name: &str) -> bool;
    fn hash(&self) -> String;
    /// Leaves the page, with no way back to it.
    fn replace_address(&self, address: &str);
}

/// Run once, before anything is asked.
pub fn start_up(page: &impl Page) {
    page.forget(OLD_SEAT_TOKEN);
}

/// What the page does on hearing `said`: the screen it shows from here. `left`
/// is set once it has gone to the join address, and nothing is done after.
pub fn hear(
    said: &ServerSaid,
    shown: &Screen,
    local_token: &str,
    left: &mut bool,
    page: &impl Page,
) -> Screen {
    if *left || *said == ServerSaid::Unreachable {
        return shown.clone();
    }
    let hash = page.hash();
    let old_key = fragment_key(&hash)
        .filter(|k| usable_key(k))
        .map(str::to_string)
        .or_else(|| page.stored(OLD_KEY));
    let action = boot_action(said, old_key.as_deref(), local_token);
    // Paired or not, this is the key's last moment in storage, and it goes
    // before it is sent anywhere.
    let gone = page.forget(OLD_KEY);
    match action {
        Action::TradeOldKey(key) if gone => {
            page.replace_address(&format!("/?k={key}"));
            *left = true;
            shown.clone()
        }
        // It would still be there to try again.
        Action::TradeOldKey(_) => Screen::Pairing,
        // A 401 says nothing of the build, so it doesn't end a stale screen.
        Action::ShowPairing if *said == ServerSaid::Refused => match shown {
            Screen::Stale { .. } => shown.clone(),
            _ => Screen::Pairing,
        },
        Action::ShowPairing => Screen::Pairing,
        Action::ShowStale(server_token) => Screen::Stale { server_token },
        Action::ShowApp => Screen::App,
        Action::Wait => shown.clone(),
    }
}

/// Whether a reply's status says this browser isn't paired. Only the server's
/// pairing check answers `401`; a `403` is an ordinary refusal.
pub fn says_unpaired(status: u16) -> bool {
    status == 401
}

/// The server's close code for a socket whose session another socket took
/// (another tab of this browser).
const CLOSE_REPLACED: u16 = 4001;

/// Whether, and how soon, a closed socket is tried again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterClose {
    /// Reconnecting would take the seat straight back, and the two tabs would
    /// trade it forever. KICK BACK IN is how this page returns.
    StayClosed,
    Retry,
    /// It never got a Welcome, and a page can't see why: ask the version route.
    AskFirst,
}

pub fn after_close(close_code: u16, welcomed: bool) -> AfterClose {
    match (close_code, welcomed) {
        (CLOSE_REPLACED, _) => AfterClose::StayClosed,
        (_, true) => AfterClose::Retry,
        (_, false) => AfterClose::AskFirst,
    }
}

/// Whether to try the socket again after asking. An unpaired browser is refused
/// every time.
pub fn retries_after_asking(said: &ServerSaid) -> bool {
    !matches!(
        said,
        ServerSaid::Refused | ServerSaid::Version { paired: false, .. }
    )
}

/// The browser's side: one signal the app draws from.
pub mod web {
    use std::cell::Cell;

    use leptos::prelude::*;

    use super::{hear, says_unpaired, start_up, Page, Screen, ServerSaid};

    thread_local! {
        static SCREEN: Cell<Option<RwSignal<Screen>>> = const { Cell::new(None) };
        static LEFT: Cell<bool> = const { Cell::new(false) };
    }

    struct Browser;

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    impl Page for Browser {
        fn stored(&self, name: &str) -> Option<String> {
            storage()?.get_item(name).ok().flatten()
        }

        fn forget(&self, name: &str) -> bool {
            // With no storage there is nothing kept.
            storage().is_none_or(|s| s.remove_item(name).is_ok())
        }

        fn hash(&self) -> String {
            web_sys::window()
                .and_then(|w| w.location().hash().ok())
                .unwrap_or_default()
        }

        fn replace_address(&self, address: &str) {
            if let Some(window) = web_sys::window() {
                let _ = window.location().replace(address);
            }
        }
    }

    /// Call before the first request.
    pub fn start(screen: RwSignal<Screen>) {
        SCREEN.with(|s| s.set(Some(screen)));
        start_up(&Browser);
    }

    pub fn heard(said: &ServerSaid) {
        let Some(screen) = SCREEN.with(Cell::get) else {
            return;
        };
        let shown = screen.get_untracked();
        let mut left = LEFT.with(Cell::get);
        let next = hear(said, &shown, crate::api::BUILD_TOKEN, &mut left, &Browser);
        LEFT.with(|l| l.set(left));
        if next != shown {
            screen.set(next);
        }
    }

    /// Whether the pairing screen is up.
    pub fn unpaired() -> bool {
        SCREEN
            .with(Cell::get)
            .is_some_and(|s| s.get_untracked() == Screen::Pairing)
    }

    /// Every reply's status passes through here.
    pub fn status_came(status: u16) {
        if says_unpaired(status) {
            heard(&ServerSaid::Refused);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use super::*;

    const KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899AABBCCDDEEFF";
    const OTHER: &str = "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";
    const LOCAL: &str = "this-build";

    fn version(paired: bool, build: &str) -> ServerSaid {
        ServerSaid::Version {
            build_token: build.into(),
            paired,
        }
    }

    fn stale_screen() -> Screen {
        Screen::Stale {
            server_token: "other".into(),
        }
    }

    #[test]
    fn the_boot_rule_for_every_reply_and_stored_key() {
        use Action::*;
        let trade = || TradeOldKey(KEY.to_string());
        let stale = || ShowStale("other".to_string());
        // (reply, with no key, with a good one)
        for (said, without, with) in [
            (version(true, LOCAL), ShowApp, ShowApp),
            (version(true, "other"), stale(), stale()),
            (version(false, LOCAL), ShowPairing, trade()),
            (version(false, "other"), stale(), trade()),
            (ServerSaid::Refused, ShowPairing, trade()),
            (ServerSaid::Unreachable, Wait, Wait),
        ] {
            assert_eq!(boot_action(&said, None, LOCAL), without, "{said:?}");
            assert_eq!(boot_action(&said, Some(KEY), LOCAL), with, "{said:?}");
        }
    }

    #[test]
    fn a_malformed_key_is_not_traded() {
        let long = format!("{KEY}0");
        let not_hex = format!("{}g", &KEY[1..]);
        let spliced = format!("{}&x=1", &KEY[..60]);
        for bad in ["", "abc", &KEY[1..], &long, &not_hex, &spliced] {
            assert_eq!(
                boot_action(&version(false, LOCAL), Some(bad), LOCAL),
                Action::ShowPairing,
                "{bad:?}"
            );
            assert_eq!(
                boot_action(&ServerSaid::Refused, Some(bad), LOCAL),
                Action::ShowPairing,
                "{bad:?}"
            );
        }
    }

    /// A browser with a storage, an address and a diary of what was done.
    #[derive(Default)]
    struct Fake {
        storage: RefCell<HashMap<String, String>>,
        hash: String,
        stuck: bool,
        did: RefCell<Vec<String>>,
    }

    impl Fake {
        fn holding(key: &str) -> Self {
            let fake = Self::default();
            fake.storage.borrow_mut().insert(OLD_KEY.into(), key.into());
            fake
        }

        fn went(&self) -> Vec<String> {
            let did = self.did.borrow();
            did.iter()
                .filter(|d| d.starts_with("go "))
                .cloned()
                .collect()
        }
    }

    impl Page for Fake {
        fn stored(&self, name: &str) -> Option<String> {
            self.storage.borrow().get(name).cloned()
        }
        fn forget(&self, name: &str) -> bool {
            if self.stuck {
                return false;
            }
            self.storage.borrow_mut().remove(name);
            self.did.borrow_mut().push(format!("forget {name}"));
            true
        }
        fn hash(&self) -> String {
            self.hash.clone()
        }
        fn replace_address(&self, address: &str) {
            self.did.borrow_mut().push(format!("go {address}"));
        }
    }

    fn hears(page: &Fake, said: &ServerSaid, shown: &Screen) -> Screen {
        hear(said, shown, LOCAL, &mut false, page)
    }

    #[test]
    fn the_old_key_is_removed_and_then_sent_once() {
        let page = Fake::holding(KEY);
        let mut left = false;
        let shown = hear(
            &version(false, LOCAL),
            &Screen::App,
            LOCAL,
            &mut left,
            &page,
        );
        assert_eq!(shown, Screen::App);
        assert!(left);
        assert_eq!(
            *page.did.borrow(),
            [format!("forget {OLD_KEY}"), format!("go /?k={KEY}")]
        );
        // The same page hearing it again does nothing.
        for said in [version(false, LOCAL), ServerSaid::Refused] {
            hear(&said, &Screen::App, LOCAL, &mut left, &page);
        }
        assert_eq!(page.did.borrow().len(), 2);
    }

    /// The page that comes back from a wrong key has nothing left to try.
    #[test]
    fn a_wrong_key_ends_on_the_pairing_screen() {
        let page = Fake::holding(KEY);
        hears(&page, &ServerSaid::Refused, &Screen::App);
        let back = hears(&page, &version(false, LOCAL), &Screen::App);
        assert_eq!(back, Screen::Pairing);
        assert_eq!(page.went().len(), 1);
    }

    #[test]
    fn a_key_that_will_not_go_is_not_sent() {
        let mut page = Fake::holding(KEY);
        page.stuck = true;
        let shown = hears(&page, &version(false, LOCAL), &Screen::App);
        assert_eq!(shown, Screen::Pairing);
        assert!(page.went().is_empty());
    }

    #[test]
    fn a_malformed_key_is_removed_and_not_sent() {
        let page = Fake::holding("junk");
        let shown = hears(&page, &version(false, LOCAL), &Screen::App);
        assert_eq!(shown, Screen::Pairing);
        assert_eq!(page.stored(OLD_KEY), None);
        assert!(page.went().is_empty());
    }

    #[test]
    fn a_paired_page_drops_the_key_without_sending_it() {
        for build in [LOCAL, "other"] {
            let page = Fake::holding(KEY);
            hears(&page, &version(true, build), &Screen::App);
            assert_eq!(page.stored(OLD_KEY), None, "{build}");
            assert!(page.went().is_empty(), "{build}");
        }
    }

    #[test]
    fn an_unreachable_server_changes_nothing() {
        let page = Fake::holding(KEY);
        for shown in [Screen::App, Screen::Pairing, stale_screen()] {
            assert_eq!(hears(&page, &ServerSaid::Unreachable, &shown), shown);
        }
        assert_eq!(page.stored(OLD_KEY).as_deref(), Some(KEY));
        assert!(page.did.borrow().is_empty());
    }

    #[test]
    fn a_pinned_fragment_is_traded_and_goes_before_the_stored_key() {
        for hash in [format!("#k={OTHER}"), format!("#a=1&k={OTHER}")] {
            let mut page = Fake::holding(KEY);
            page.hash = hash;
            hears(&page, &version(false, LOCAL), &Screen::App);
            assert_eq!(page.went(), [format!("go /?k={OTHER}")]);
            assert_eq!(page.stored(OLD_KEY), None);
        }
        // A fragment that is no key doesn't hide the stored one.
        for hash in ["#k=junk", "#", "", "#x=1", "k=nohash"] {
            let mut page = Fake::holding(KEY);
            page.hash = hash.into();
            hears(&page, &version(false, LOCAL), &Screen::App);
            assert_eq!(page.went(), [format!("go /?k={KEY}")], "{hash}");
        }
    }

    #[test]
    fn the_screen_follows_the_server() {
        let page = Fake::default();
        let stale = stale_screen();
        for (said, shown, next) in [
            (version(false, LOCAL), Screen::App, Screen::Pairing),
            (ServerSaid::Refused, Screen::App, Screen::Pairing),
            (version(true, LOCAL), Screen::Pairing, Screen::App),
            (version(true, "other"), Screen::App, stale.clone()),
            (version(false, "other"), Screen::Pairing, stale.clone()),
            (version(true, LOCAL), stale.clone(), Screen::App),
            (ServerSaid::Refused, stale.clone(), stale.clone()),
        ] {
            assert_eq!(hears(&page, &said, &shown), next, "{said:?} on {shown:?}");
        }
    }

    #[test]
    fn starting_up_drops_the_old_seat_token_and_keeps_the_key_to_trade() {
        let page = Fake::holding(KEY);
        page.storage
            .borrow_mut()
            .insert(OLD_SEAT_TOKEN.into(), "secret".into());
        start_up(&page);
        assert_eq!(page.stored(OLD_SEAT_TOKEN), None);
        assert_eq!(page.stored(OLD_KEY).as_deref(), Some(KEY));
    }

    #[test]
    fn only_a_401_says_unpaired() {
        assert!(says_unpaired(401));
        for status in [200, 202, 303, 400, 403, 404, 409, 429, 500, 503] {
            assert!(!says_unpaired(status), "{status}");
        }
    }

    #[test]
    fn a_socket_nobody_greeted_asks_before_it_tries_again() {
        // A normal close, a dropped link and a server going away.
        for code in [1000, 1001, 1005, 1006, 1012] {
            assert_eq!(after_close(code, true), AfterClose::Retry, "{code}");
            assert_eq!(after_close(code, false), AfterClose::AskFirst, "{code}");
        }
        for welcomed in [true, false] {
            assert_eq!(after_close(4001, welcomed), AfterClose::StayClosed);
        }
    }

    #[test]
    fn only_an_unpaired_browser_stops_trying() {
        assert!(!retries_after_asking(&ServerSaid::Refused));
        for build in [LOCAL, "other"] {
            assert!(!retries_after_asking(&version(false, build)), "{build}");
            assert!(retries_after_asking(&version(true, build)), "{build}");
        }
        assert!(retries_after_asking(&ServerSaid::Unreachable));
    }

    /// The rules above hold only if every reply is seen: one call of `fetch`
    /// in the crate, and it reports its status.
    #[test]
    fn every_request_goes_through_the_one_place_that_hears_a_401() {
        fn sources(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).expect("src") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    sources(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let name = path.file_name().expect("a name").to_string_lossy();
                    let text = std::fs::read_to_string(&path).expect("read");
                    out.push((name.into_owned(), text));
                }
            }
        }
        let mut all = Vec::new();
        sources(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut all,
        );
        // Spelled apart so this file doesn't count itself.
        let call = concat!("fetch_with", "_request");
        let asking: Vec<&str> = all
            .iter()
            .flat_map(|(name, text)| text.matches(call).map(move |_| name.as_str()))
            .collect();
        assert_eq!(asking, ["api.rs"]);
        // An unpaired page's log posts would be refused, and logged as refused,
        // once a second.
        let (_, log) = all
            .iter()
            .find(|(n, _)| n == "dev_log.rs")
            .expect("dev_log.rs");
        assert!(log.contains("|| crate::pairing::web::unpaired()"));
        let (_, api) = all.iter().find(|(n, _)| n == "api.rs").expect("api.rs");
        let after = &api[api.find(call).expect("the call")..];
        let body = &after[..after.find("\n}\n").expect("the function's end")];
        assert!(body.contains("pairing::web::status_came(status)"), "{body}");
    }
}
