//! Nothing a phone sends is used as a path (CLAUDE.md, Security): every route
//! that takes a string and ends at the disk, sent strings that aren't the
//! thing they stand for.
//!
//! Each room has a runtime folder of its own inside a temp folder, and the
//! whole temp folder is compared before and after, so a write anywhere near
//! the root fails the test, outside it too.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use axum::body::Body;
use skylander_core::{Category, Element, Figure, FigureId, GameOfOrigin, TagVariant};
use skylander_sky_parser::{BlankSerial, blank_figure};
use tokio::sync::mpsc;
use tower::ServiceExt;

use super::test_requests::{paired_as, sit};
use super::ws_handshake_tests::Phone;
use super::*;
use crate::library::Library;
use crate::pairing::DeviceId;
use crate::state::DriverJob;

const ID: &str = "00000e-0805";

/// What every entry under a folder holds; a folder holds nothing.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut out = BTreeMap::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(next) = left.pop() {
        for entry in std::fs::read_dir(&next).expect("read the temp folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                left.push(path.clone());
                out.insert(path, None);
            } else {
                let bytes = std::fs::read(&path).expect("read a file");
                out.insert(path, Some(bytes));
            }
        }
    }
    out
}

/// Every byte but the alphanumerics as `%XX`, so a segment arrives as sent.
fn encoded(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// Also the door `stats_readback_tests` come through, over their own lists.
pub(super) struct Room {
    pub(super) state: Arc<AppState>,
    pub(super) jobs: mpsc::Receiver<DriverJob>,
    /// The phone that asks, and its seat.
    device: DeviceId,
    session: SessionId,
    /// The session's own profile, and another real one.
    pub(super) mine: String,
    pub(super) theirs: String,
    tmp: tempfile::TempDir,
    _pack: tempfile::TempDir,
}

impl Drop for Room {
    fn drop(&mut self) {
        crate::paths::TEST_RUNTIME_DIR.with(|d| *d.borrow_mut() = None);
    }
}

impl Room {
    pub(super) async fn new() -> Self {
        let pack = tempfile::tempdir().unwrap();
        let file = pack.path().join("gill.sky");
        let variant = TagVariant::new(0x2805);
        std::fs::write(&file, blank_figure(14, variant, BlankSerial([1, 0, 0, 0]))).unwrap();
        let figure = Figure {
            id: FigureId::new(ID),
            canonical_name: "Gill Grunt".into(),
            variant_group: "Gill Grunt".into(),
            variant_tag: "base".into(),
            game: GameOfOrigin::SpyrosAdventure,
            element: Some(Element::Water),
            category: Category::Figure,
            vehicle_terrain: None,
            toy_id: 14,
            variant,
            in_pack: true,
        };
        let mut room = Self::with(Library::of(vec![(figure, Some(file))])).await;
        room._pack = pack;
        // The other profile has played the figure.
        let theirs = room.working().join(&room.theirs);
        std::fs::create_dir_all(&theirs).unwrap();
        std::fs::copy(
            room._pack.path().join("gill.sky"),
            theirs.join(format!("{ID}.sky")),
        )
        .unwrap();
        room
    }

    /// A temp runtime folder, two real profiles and a session with `mine`
    /// unlocked, over `library`.
    pub(super) async fn with(library: Library) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let runtime = tmp.path().join("runtime");
        std::fs::create_dir_all(runtime.join("working")).unwrap();
        crate::paths::TEST_RUNTIME_DIR.with(|d| *d.borrow_mut() = Some(runtime));

        let (driver_tx, jobs) = mpsc::channel(8);
        let mut state = Arc::into_inner(super::ws_handshake_tests::app_state().await).unwrap();
        state.library = Arc::new(library);
        state.driver_tx = driver_tx;
        let mine = state
            .profiles
            .create("Mine", "1111", "#ff0000")
            .await
            .unwrap();
        let theirs = state
            .profiles
            .create("Theirs", "2222", "#00ff00")
            .await
            .unwrap();
        let state = Arc::new(state);
        let (device, session) = sit(&state).await;
        state
            .sessions
            .set_profile(session, Some(mine.clone()))
            .await;
        Self {
            state,
            jobs,
            device,
            session,
            mine,
            theirs,
            tmp,
            _pack: tempfile::tempdir().unwrap(),
        }
    }

    /// The portal, the profiles and the runtime folder, to compare.
    pub(super) async fn everything(&self) -> (String, String, BTreeMap<PathBuf, Option<Vec<u8>>>) {
        let portal = format!("{:?}", *self.state.portal.lock().await);
        let mut profiles = format!("{:?}", self.state.profiles.list().await.unwrap());
        for id in [&self.mine, &self.theirs] {
            profiles += &format!("{:?}", self.state.profiles.load_portal_layout(id).await);
        }
        (portal, profiles, tree(self.tmp.path()))
    }

    fn working(&self) -> PathBuf {
        self.tmp.path().join("runtime").join("working")
    }

    pub(super) fn session(&self) -> SessionId {
        self.session
    }

    pub(super) async fn unlock(&self, profile: &str) {
        self.state
            .sessions
            .set_profile(self.session, Some(profile.to_string()))
            .await;
    }

    pub(super) async fn send(
        &self,
        method: &str,
        uri: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> (StatusCode, String) {
        let mut request = paired_as(&self.state, self.device, method, uri)
            .header("content-type", "application/json");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = router(self.state.clone(), PathBuf::new())
            .oneshot(request.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Strings that aren't the session's profile: not ids at all, and one
    /// that is another profile's.
    fn not_mine(&self) -> Vec<String> {
        let absolute = self.tmp.path().join("abs_target");
        vec![
            "../x".into(),
            "../../x".into(),
            "..".into(),
            ".".into(),
            absolute.to_str().unwrap().into(),
            String::new(),
            "a\0b".into(),
            "A".repeat(300),
            "_locked".into(),
            "_demo".into(),
            self.theirs.clone(),
        ]
    }
}

/// STATS, its edit and RESET, each as `(method, last segment, body)`.
const FIGURE_ROUTES: [(&str, &str, &str); 3] = [
    ("GET", "stats", ""),
    ("POST", "edit", r#"{"level":5,"gold":7}"#),
    ("POST", "reset", ""),
];

/// Every id in `ids`, sent to one route: refused, and the disk as it was.
async fn refused_everywhere(room: &Room, route: usize, ids: &[String]) {
    let (method, last, body) = FIGURE_ROUTES[route];
    for id in ids {
        let uri = format!("/api/profiles/{}/figures/{ID}/{last}", encoded(id));
        let before = tree(room.tmp.path());
        let (status, said) = room.send(method, &uri, &[], body).await;
        assert!(
            status.is_client_error(),
            "{method} {last} with {id:?}: {status} {said}"
        );
        assert_eq!(before, tree(room.tmp.path()), "{method} {last} with {id:?}");
    }
}

#[tokio::test]
async fn stats_reads_only_the_sessions_own_profile() {
    let room = Room::new().await;
    refused_everywhere(&room, 0, &room.not_mine()).await;
}

#[tokio::test]
async fn an_edit_writes_only_the_sessions_own_profile() {
    let room = Room::new().await;
    refused_everywhere(&room, 1, &room.not_mine()).await;
}

#[tokio::test]
async fn a_figure_reset_writes_only_the_sessions_own_profile() {
    let room = Room::new().await;
    refused_everywhere(&room, 2, &room.not_mine()).await;
}

#[tokio::test]
async fn the_sessions_own_profile_is_served() {
    let room = Room::new().await;
    for route in [1, 2, 0] {
        let (method, last, body) = FIGURE_ROUTES[route];
        let uri = format!("/api/profiles/{}/figures/{ID}/{last}", room.mine);
        let (status, said) = room.send(method, &uri, &[], body).await;
        assert!(status.is_success(), "{method} {last}: {status} {said}");
    }
    assert!(
        room.working()
            .join(&room.mine)
            .join(format!("{ID}.sky"))
            .is_file()
    );
}

/// A session that is locked has no profile to act for.
#[tokio::test]
async fn a_locked_session_reaches_no_profiles_files() {
    let room = Room::new().await;
    room.state.sessions.set_profile(room.session, None).await;
    let ids = [room.mine.clone(), room.theirs.clone(), "_locked".into()];
    for route in 0..3 {
        refused_everywhere(&room, route, &ids).await;
    }
}

/// The second layer: even a session that somehow holds a string that is no id
/// gets nowhere near the disk with it.
#[tokio::test]
async fn a_session_holding_no_profile_id_writes_nothing() {
    let mut room = Room::new().await;
    let not_ids: Vec<String> = room
        .not_mine()
        .into_iter()
        .filter(|id| *id != room.theirs)
        .collect();
    for id in &not_ids {
        room.unlock(id).await;
        for (method, last, body) in FIGURE_ROUTES {
            let uri = format!("/api/profiles/{}/figures/{ID}/{last}", encoded(id));
            let before = tree(room.tmp.path());
            let (status, said) = room.send(method, &uri, &[], body).await;
            assert!(!status.is_success(), "{last} with {id:?}: {status} {said}");
            assert_eq!(before, tree(room.tmp.path()), "{last} with {id:?}");
        }
        for verb in ["load", "reset"] {
            let uri = format!("/api/portal/slot/1/{verb}");
            let body = format!(r#"{{"figure_id":"{ID}"}}"#);
            let before = tree(room.tmp.path());
            let (status, said) = room.send("POST", &uri, &[], &body).await;
            assert!(!status.is_success(), "{verb} with {id:?}: {status} {said}");
            assert_eq!(before, tree(room.tmp.path()), "{verb} with {id:?}");
        }
        assert!(
            room.jobs.try_recv().is_err(),
            "the driver was asked: {id:?}"
        );
    }
}

/// The two paths to a load that no route names a profile on: a Kaos swap and
/// the figures put back after a crash.
#[tokio::test]
async fn a_swap_and_a_restore_for_no_profile_id_write_nothing() {
    let mut room = Room::new().await;
    let slot = SlotIndex::from_display(1).unwrap();
    let swap = crate::kaos::KaosSwap {
        slot,
        old_figure_id: FigureId::new("000009-0000"),
        new_figure_id: FigureId::new(ID),
    };
    for id in room.not_mine().into_iter().filter(|id| *id != room.theirs) {
        let before = tree(room.tmp.path());
        room.state.execute_kaos_swap(&swap, &id, "ha").await;
        crate::state::restore_portal_figures(
            &room.state.portal,
            &room.state.events,
            &room.state.driver_tx,
            &room.state.library,
            &[(slot, FigureId::new(ID), Some(id.clone()))],
        )
        .await;
        assert_eq!(before, tree(room.tmp.path()), "{id:?}");
        assert!(
            room.jobs.try_recv().is_err(),
            "the driver was asked: {id:?}"
        );
    }
}

// ---- A session number is no claim (BA.40) ----------------------------------

/// The second player: a seat of its own with the other profile unlocked, and
/// its session number, which the first player can guess.
async fn second_player(room: &Room) -> (DeviceId, SessionId) {
    let (device, sid) = sit(&room.state).await;
    room.state
        .sessions
        .set_profile(sid, Some(room.theirs.clone()))
        .await;
    (device, sid)
}

/// The first player's phone, sending the second's session number for the
/// second's profile.
async fn naming_the_other(route: usize) {
    let room = Room::new().await;
    let (_, other) = second_player(&room).await;
    let (method, last, body) = FIGURE_ROUTES[route];
    let uri = format!("/api/profiles/{}/figures/{ID}/{last}", room.theirs);
    let before = tree(room.tmp.path());
    let request = paired_as(&room.state, room.device, method, &uri)
        .header("content-type", "application/json")
        .header("x-session-id", other.0.to_string());
    let response = router(room.state.clone(), PathBuf::new())
        .oneshot(request.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN, "{last}");
    assert_eq!(before, tree(room.tmp.path()), "{last}");
}

#[tokio::test]
async fn another_phones_session_number_reads_nothing_of_its_profile() {
    naming_the_other(0).await;
}

#[tokio::test]
async fn another_phones_session_number_edits_nothing_of_its_profile() {
    naming_the_other(1).await;
}

#[tokio::test]
async fn another_phones_session_number_resets_nothing_of_its_profile() {
    naming_the_other(2).await;
}

/// Nobody unpaired, and nobody holding another install's cookie, gets at a
/// profile's figures, the read included.
#[tokio::test]
async fn an_unpaired_caller_reaches_no_profiles_files() {
    let room = Room::new().await;
    let other = crate::pairing::test_cookie(&[9; 32], DeviceId::random());
    for (method, last, body) in FIGURE_ROUTES {
        let uri = format!("/api/profiles/{}/figures/{ID}/{last}", room.mine);
        for cookie in [None, Some(other.as_str())] {
            let mut request = axum::http::Request::builder()
                .method(method)
                .uri(&uri)
                .header("content-type", "application/json");
            if let Some(cookie) = cookie {
                request = request.header("cookie", cookie);
            }
            let before = tree(room.tmp.path());
            let response = router(room.state.clone(), PathBuf::new())
                .oneshot(request.body(Body::from(body)).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{last}");
            assert_eq!(before, tree(room.tmp.path()), "{last}");
        }
    }
}

/// What the phone sends for the two writes: the body as it is, an empty one
/// with no content type for RESET.
#[tokio::test]
async fn a_paired_edit_and_reset_are_taken() {
    let room = Room::new().await;
    for (method, last, body) in [FIGURE_ROUTES[1], FIGURE_ROUTES[2]] {
        let uri = format!("/api/profiles/{}/figures/{ID}/{last}", room.mine);
        let mut request = paired_as(&room.state, room.device, method, &uri);
        if !body.is_empty() {
            request = request.header("content-type", "application/json");
        }
        let response = router(room.state.clone(), PathBuf::new())
            .oneshot(request.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::ACCEPTED, "{last}");
    }
}

/// Binding and unbinding a profile act on the caller's own seat, whatever
/// number the request carries.
#[tokio::test]
async fn an_unlock_and_a_lock_touch_only_the_callers_own_seat() {
    let room = Room::new().await;
    let (their_phone, their_seat) = sit(&room.state).await;
    let named = room.session.0.to_string();
    let post = async |uri: String, body: &'static str| {
        let request = paired_as(&room.state, their_phone, "POST", &uri)
            .header("content-type", "application/json")
            .header("x-session-id", &named);
        let response = router(room.state.clone(), PathBuf::new())
            .oneshot(request.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
    };
    let held = async |sid| room.state.sessions.profile_of(sid).await;

    post(
        format!("/api/profiles/{}/unlock", room.theirs),
        r#"{"pin":"2222"}"#,
    )
    .await;
    assert_eq!(held(their_seat).await.as_ref(), Some(&room.theirs));
    assert_eq!(held(room.session).await.as_ref(), Some(&room.mine));

    post(format!("/api/profiles/{}/lock", room.mine), "").await;
    assert_eq!(held(their_seat).await, None);
    assert_eq!(held(room.session).await.as_ref(), Some(&room.mine));
}

/// STATS, its edit and RESET on the room's own profile, a slot reset and a
/// load: what a phone with no seat gets. The disk keeps what it held but for
/// the locked folder's copy.
async fn acts_as_nobody(room: &mut Room, what: &str) {
    for route in 0..3 {
        refused_everywhere(room, route, std::slice::from_ref(&room.mine)).await;
    }
    let body = format!(r#"{{"figure_id":"{ID}"}}"#);
    let (status, _) = room
        .send("POST", "/api/portal/slot/2/reset", &[], &body)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{what}");
    // A load goes ahead as nobody's, from the locked folder.
    let (status, said) = room
        .send("POST", "/api/portal/slot/1/load", &[], &body)
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{what}: {said}");
    let Ok(DriverJob::LoadFigure {
        placed_by, path, ..
    }) = room.jobs.try_recv()
    else {
        panic!("no load: {what}");
    };
    assert_eq!(placed_by, None, "{what}");
    assert!(path.starts_with(room.working().join("_locked")), "{path:?}");
}

/// A paired phone that never sat down (the harness's own client) is a locked
/// session to every route, and keeps the answers an unknown session got.
#[tokio::test]
async fn a_phone_with_no_seat_acts_for_no_profile() {
    let mut room = Room::new().await;
    room.device = DeviceId::random();
    acts_as_nobody(&mut room, "no seat").await;
    // The PIN is judged and nothing is bound.
    let unlock = format!("/api/profiles/{}/unlock", room.theirs);
    let (status, _) = room.send("POST", &unlock, &[], r#"{"pin":"2222"}"#).await;
    assert_eq!(status, StatusCode::OK);
    let held = room.state.sessions.profile_of(room.session).await;
    assert_eq!(held.as_ref(), Some(&room.mine));
}

/// The room's phone opens its socket and closes it again, leaving a ghost with
/// `mine` unlocked.
async fn drop_the_socket(room: &Room) {
    let mut phone = Phone::come_back(&room.state, room.device, None);
    phone.handshake().await;
    phone.hang_up().await;
    let seat = room.state.sessions.get(room.session).await.expect("a seat");
    assert!(seat.is_ghost());
    assert_eq!(seat.profile_id.as_ref(), Some(&room.mine));
}

/// Between a socket dropping and the phone noticing, its taps still act for the
/// player (OpenSpec BC.30).
#[tokio::test]
async fn a_dropped_phone_still_acts_for_its_own_profile() {
    let mut room = Room::new().await;
    drop_the_socket(&room).await;

    // STATS first, since an edit is refused while the figure is on the portal:
    // the edit and RESET, then the read of the copy they made.
    for (method, last, body) in [FIGURE_ROUTES[1], FIGURE_ROUTES[2], FIGURE_ROUTES[0]] {
        let uri = format!("/api/profiles/{}/figures/{ID}/{last}", room.mine);
        let (status, said) = room.send(method, &uri, &[], body).await;
        assert!(status.is_success(), "{method} {last}: {status} {said}");
    }

    let mine = room.working().join(&room.mine);
    let body = format!(r#"{{"figure_id":"{ID}"}}"#);
    for (uri, what) in [
        ("/api/portal/slot/1/load", "load"),
        ("/api/portal/slot/2/reset", "slot reset"),
    ] {
        let (status, said) = room.send("POST", uri, &[], &body).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{what}: {said}");
        let Ok(DriverJob::LoadFigure {
            placed_by, path, ..
        }) = room.jobs.try_recv()
        else {
            panic!("no job: {what}");
        };
        assert_eq!(placed_by.as_ref(), Some(&room.mine), "{what}");
        assert!(path.starts_with(&mine), "{what}: {path:?}");
    }
    assert!(!room.working().join("_locked").exists());
}

/// Once the sweep has taken the ghost the phone has no seat.
#[tokio::test]
async fn a_ghost_that_timed_out_answers_as_no_seat_does() {
    let mut room = Room::new().await;
    drop_the_socket(&room).await;
    let gone = std::time::Instant::now() + crate::profiles::GHOST_TIMEOUT;
    let expired = room
        .state
        .sessions
        .expire_ghosts_older_than(crate::profiles::GHOST_TIMEOUT, gone)
        .await;
    assert_eq!(expired.len(), 1);
    acts_as_nobody(&mut room, "timed out").await;
}

/// A ghost is its own device's and nobody else's, whatever another paired phone
/// sends: one with no seat, and one seated on the other profile.
#[tokio::test]
async fn another_phone_gets_nothing_of_a_ghost() {
    for seated in [false, true] {
        let mut room = Room::new().await;
        drop_the_socket(&room).await;
        if seated {
            let (device, seat) = sit(&room.state).await;
            room.state
                .sessions
                .set_profile(seat, Some(room.theirs.clone()))
                .await;
            room.device = device;
        } else {
            room.device = DeviceId::random();
        }
        for route in 0..3 {
            refused_everywhere(&room, route, std::slice::from_ref(&room.mine)).await;
        }
        let body = format!(r#"{{"figure_id":"{ID}"}}"#);
        let (status, said) = room
            .send("POST", "/api/portal/slot/1/load", &[], &body)
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{said}");
        let Ok(DriverJob::LoadFigure {
            placed_by, path, ..
        }) = room.jobs.try_recv()
        else {
            panic!("no load: {seated}");
        };
        assert_ne!(placed_by.as_ref(), Some(&room.mine), "{seated}");
        assert!(
            !path.starts_with(room.working().join(&room.mine)),
            "{path:?}"
        );
        let ghost = room.state.sessions.get(room.session).await.expect("kept");
        assert!(ghost.is_ghost(), "{seated}");
        assert_eq!(ghost.profile_id.as_ref(), Some(&room.mine), "{seated}");
    }
}

/// A game's serial from the wire is looked up in the games found at start.
#[tokio::test]
async fn a_serial_that_isnt_a_game_is_nothing() {
    let room = Room::new().await;
    for serial in ["../x", "/etc/passwd", "", "BLUS30968/.."] {
        let before = tree(room.tmp.path());
        let body = serde_json::json!({ "serial": serial }).to_string();
        let (status, said) = room.send("POST", "/api/launch", &[], &body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{serial:?}: {said}");
        assert_eq!(before, tree(room.tmp.path()), "{serial:?}");
    }
}

/// Figure ids from the wire are looked up, never joined.
#[tokio::test]
async fn a_figure_id_that_isnt_one_is_nothing() {
    let mut room = Room::new().await;
    for id in [
        "../x",
        "..\\x",
        "/etc/passwd",
        "",
        "00000e-0805/../x",
        "a\0b",
    ] {
        let before = tree(room.tmp.path());
        let body = serde_json::json!({ "figure_id": id }).to_string();
        for uri in ["/api/portal/slot/1/load", "/api/portal/slot/1/reset"] {
            let (status, said) = room.send("POST", uri, &[], &body).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri} {id:?}: {said}");
        }
        for (method, last, body) in FIGURE_ROUTES {
            let uri = format!("/api/profiles/{}/figures/{}/{last}", room.mine, encoded(id));
            let (status, said) = room.send(method, &uri, &[], body).await;
            assert!(!status.is_success(), "{last} {id:?}: {status} {said}");
        }
        assert_eq!(before, tree(room.tmp.path()), "{id:?}");
        assert!(
            room.jobs.try_recv().is_err(),
            "the driver was asked: {id:?}"
        );
    }
}

/// The picture routes join a name from the URL to the data folder.
#[tokio::test]
async fn a_picture_comes_only_from_the_picture_folders() {
    let mut room = Room::new().await;
    let data = room.tmp.path().join("data");
    std::fs::create_dir_all(data.join("images")).unwrap();
    std::fs::create_dir_all(data.join("games")).unwrap();
    // What a climbing name would reach.
    for planted in ["thumb.png", "hero.png"] {
        std::fs::write(data.join(planted), b"planted").unwrap();
    }
    std::fs::write(room.tmp.path().join("x.png"), b"planted").unwrap();
    let state = Arc::get_mut(&mut room.state).expect("the state is the room's alone");
    state.data_root = data;
    for name in [
        "..",
        "../x",
        "../../x",
        "/etc/passwd",
        "sha:../../../../../",
        "BLUS../..",
        // Nine bytes, the fourth and fifth one character.
        "BLU\u{e9}0000",
    ] {
        let name = encoded(name);
        for uri in [
            format!("/api/figures/{name}/image"),
            format!("/api/games/{name}/image"),
        ] {
            let (status, said) = room.send("GET", &uri, &[], "").await;
            assert!(status.is_client_error(), "{uri}: {status}");
            assert!(!said.contains("planted"), "{uri}");
        }
    }
}

/// The static files: a debug build reads them off the disk on each request.
#[cfg(unix)]
#[tokio::test]
async fn a_static_path_stays_in_the_bundle() {
    let room = Room::new().await;
    // A symlink, which the embedding crate would follow out of the bundle.
    let real = std::fs::read("/etc/localtime").expect("a symlink every unix has");
    let up = "../".repeat(24);
    for uri in [
        format!("/{up}etc/localtime"),
        format!("/icons/{}", encoded(&format!("{up}etc/localtime"))),
    ] {
        let (_, said) = room.send("GET", &uri, &[], "").await;
        let leaked = said == String::from_utf8_lossy(&real);
        assert!(!leaked, "{uri} served a file from outside the bundle");
    }
}

// ---- The other half: no path is ever sent to a phone --------------------

/// Fails everything it is asked, with the text a real driver's failure has:
/// the outermost layer names the files it was at.
struct Failing {
    root: PathBuf,
}

impl Failing {
    fn at(&self, path: &Path) -> anyhow::Error {
        let pipe = self.root.join("rpcs3-skylander.sock");
        anyhow::anyhow!("the system cannot find {}", pipe.display()).context(format!(
            "copy {} → {}",
            path.display(),
            pipe.display()
        ))
    }
}

impl skylander_rpcs3_control::PortalDriver for Failing {
    fn open_dialog(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn read_slots(&self) -> anyhow::Result<[SlotState; SLOT_COUNT]> {
        Err(self.at(&self.root.join("slots.sky")))
    }
    fn load(&self, _: SlotIndex, path: &Path) -> anyhow::Result<String> {
        Err(self.at(path))
    }
    fn clear(&self, _: SlotIndex) -> anyhow::Result<()> {
        Err(self.at(&self.root.join("cleared.sky")))
    }
}

/// Text a phone was sent: a sentence, and nothing of where anything is.
fn names_no_path(room: &Room, said: &str) {
    let root = room.tmp.path().to_str().unwrap();
    for named in [root, "/", "\\", ".sky", ".sock"] {
        assert!(!said.contains(named), "{named:?} sent to a phone: {said}");
    }
}

/// The room with the real driver worker over a driver that fails.
async fn failing_room() -> (Room, broadcast::Receiver<Event>) {
    let mut room = Room::new().await;
    let driver = Arc::new(Failing {
        root: room.tmp.path().to_path_buf(),
    });
    let state = Arc::get_mut(&mut room.state).expect("the state is the room's alone");
    // Subscribed after the worker's first read, which tells the phones nothing.
    state.driver_tx = crate::state::spawn_driver_worker(
        driver,
        crate::config::DriverKind::Mock,
        state.portal.clone(),
        state.events.clone(),
        state.profiles.clone(),
        state.sessions.clone(),
        state.library.clone(),
        state.rpcs3.clone(),
        PathBuf::new(),
        PathBuf::new(),
        state.launcher_status.clone(),
    );
    let events = state.events.subscribe();
    (room, events)
}

/// The toasts sent until the first one, or a failure after five seconds.
async fn next_toast(events: &mut broadcast::Receiver<Event>) -> String {
    loop {
        let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
            .await
            .expect("no toast")
            .expect("channel");
        if let Event::Error { message } = event {
            return message;
        }
    }
}

const LOAD_BODY: &str = r#"{"figure_id":"00000e-0805"}"#;

#[tokio::test]
async fn a_load_that_fails_on_a_file_tells_the_phone_no_path() {
    let (room, mut events) = failing_room().await;
    let (status, _) = room
        .send("POST", "/api/portal/slot/1/load", &[], LOAD_BODY)
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let said = next_toast(&mut events).await;
    names_no_path(&room, &said);
    assert!(
        said.contains("Gill Grunt") && said.contains("slot 1"),
        "{said}"
    );
}

#[tokio::test]
async fn a_clear_and_a_refresh_that_fail_tell_the_phone_no_path() {
    let (room, mut events) = failing_room().await;
    let (status, _) = room.send("POST", "/api/portal/slot/2/clear", &[], "").await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let said = next_toast(&mut events).await;
    names_no_path(&room, &said);
    assert!(said.contains("slot 2"), "{said}");

    let (status, _) = room.send("POST", "/api/portal/refresh", &[], "").await;
    assert_eq!(status, StatusCode::ACCEPTED);
    names_no_path(&room, &next_toast(&mut events).await);

    let job = DriverJob::WindowSet {
        x: 0,
        y: 0,
        w: 1,
        h: 1,
    };
    room.state.driver_tx.send(job).await.unwrap();
    names_no_path(&room, &next_toast(&mut events).await);
}

/// The pack's file is there at start and gone by the reset.
#[tokio::test]
async fn a_reset_that_fails_on_a_file_tells_the_phone_no_path() {
    let room = Room::new().await;
    let mut events = room.state.events.subscribe();
    std::fs::remove_file(room._pack.path().join("gill.sky")).unwrap();
    let (status, said) = room
        .send("POST", "/api/portal/slot/1/reset", &[], LOAD_BODY)
        .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    names_no_path(&room, &said);
    let toast = next_toast(&mut events).await;
    names_no_path(&room, &toast);
    assert!(toast.contains("Gill Grunt"), "{toast}");

    let uri = format!("/api/profiles/{}/figures/{ID}/reset", room.mine);
    let (status, said) = room.send("POST", &uri, &[], "").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    names_no_path(&room, &said);
}

/// Every other failure a route reports: the reply is the server's sentence,
/// whatever the error said.
#[tokio::test]
async fn a_failed_route_replies_with_a_sentence_not_the_error() {
    let room = Room::new().await;
    let copy = room.working().join(&room.mine);
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::write(copy.join(format!("{ID}.sky")), b"short").unwrap();
    let uri = format!("/api/profiles/{}/figures/{ID}/stats", room.mine);
    let (status, said) = room.send("GET", &uri, &[], "").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    a_sentence(&room, &said);

    room.state.profiles.pool.close().await;
    let id = &room.mine;
    let create = r##"{"display_name":"a","pin":"1111","color":"#ff0000"}"##;
    for (method, uri, body) in [
        ("GET", "/api/profiles".to_string(), ""),
        ("POST", "/api/profiles".to_string(), create),
        ("DELETE", format!("/api/profiles/{id}"), "{}"),
        (
            "POST",
            format!("/api/profiles/{id}/unlock"),
            r#"{"pin":"1111"}"#,
        ),
        (
            "POST",
            format!("/api/profiles/{id}/reset_pin"),
            r#"{"new_pin":"2222"}"#,
        ),
        ("POST", format!("/api/profiles/{id}/clear_resume"), ""),
        (
            "POST",
            format!("/api/profiles/{id}/kaos"),
            r#"{"enabled":true}"#,
        ),
    ] {
        let (status, said) = room.send(method, &uri, &[], body).await;
        assert!(!status.is_success(), "{method} {uri}: {status}");
        a_sentence(&room, &said);
    }
}

/// A value the server won't take is the typist's to mend, so the reply says
/// what is wrong with it. The phone shows it with nothing in front.
#[tokio::test]
async fn a_refused_pin_name_or_colour_says_why() {
    let room = Room::new().await;
    let create = |name: &str, pin: &str, color: &str| {
        serde_json::json!({ "display_name": name, "pin": pin, "color": color }).to_string()
    };
    let reset_pin = format!("/api/profiles/{}/reset_pin", room.mine);
    const PIN: &str = "A PIN is 4 numbers. Try again.";
    const NAME: &str = "That name is too long. Pick a shorter one.";
    const COLOR: &str = "That color can't be used. Pick another one.";
    // As many characters as the phone's box takes.
    let long = "\u{2605}".repeat(16);
    for (uri, body, why) in [
        ("/api/profiles", create("a", "12", "#ff0000"), PIN),
        (
            "/api/profiles",
            create(" ", "1111", "#ff0000"),
            "Type a name first.",
        ),
        ("/api/profiles", create(&long, "1111", "#ff0000"), NAME),
        ("/api/profiles", create("a", "1111", "red"), COLOR),
        (&reset_pin, r#"{"new_pin":"12"}"#.to_string(), PIN),
    ] {
        let (status, said) = room.send("POST", uri, &[], &body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}: {said}");
        a_sentence(&room, &said);
        assert_eq!(said, serde_json::json!({ "message": why }).to_string());
    }
}

/// The one shape the phone shows: `{"message": …}`, short enough for a toast.
fn a_sentence(room: &Room, said: &str) {
    names_no_path(room, said);
    let json: serde_json::Value = serde_json::from_str(said).expect(said);
    let message = json["message"].as_str().expect(said);
    assert!(message.chars().count() <= 200, "{message}");
    assert!(
        !message.contains("pool") && !message.contains("sqlite"),
        "{message}"
    );
}

/// The settings screen's launch error names the emulator it looked for. There
/// is none here, so nothing is started.
#[tokio::test]
async fn a_settings_screen_that_cant_start_tells_the_phone_no_path() {
    let mut room = Room::new().await;
    let root = room.tmp.path().to_path_buf();
    let state = Arc::get_mut(&mut room.state).expect("the state is the room's alone");
    state.driver_kind = crate::config::DriverKind::Ipc;
    state.rpcs3_exe = root.join("no-emulator-here").join("rpcs3.exe");
    state.config_dir = root.clone();
    let (status, body) = room.send("POST", "/api/rpcs3/settings", &[], "{}").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    a_sentence(&room, &body);
    assert!(body.contains("emulator's settings"), "{body}");
}
