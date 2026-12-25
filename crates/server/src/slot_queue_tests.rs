//! A slot marked LOADING always has a job that will end it, whatever happens
//! to the request that marked it or to the driver's queue (OpenSpec AX.133,
//! AX.162).

use std::path::PathBuf;
use std::time::Duration;

use axum::body::Body;
use skylander_core::{Category, Element, Figure, FigureId, GameOfOrigin, SlotIndex, TagVariant};
use skylander_sky_parser::{BlankSerial, blank_figure};
use tokio::sync::{broadcast, mpsc};
use tokio::task::JoinHandle;
use tower::ServiceExt;

use super::test_requests::{paired_as, sit};
use super::*;
use crate::library::Library;
use crate::pairing::DeviceId;
use crate::state::DriverJob;

const BODY: &str = r#"{"figure_id":"00000e-0805"}"#;
const ROUTES: [&str; 3] = ["load", "reset", "clear"];
const STALL: Duration = Duration::from_secs(10);

struct Room {
    state: Arc<AppState>,
    jobs: Option<mpsc::Receiver<DriverJob>>,
    events: broadcast::Receiver<Event>,
    profile: String,
    device: DeviceId,
    pack: tempfile::TempDir,
}

impl Drop for Room {
    fn drop(&mut self) {
        crate::working_copies::remove_all_of(&Holder::of(Some(&self.profile)).unwrap());
    }
}

impl Room {
    /// A phone with its profile unlocked, a figure in the pack, and a driver
    /// queue of `queue` jobs that nothing drains.
    async fn new(name: &str, queue: usize) -> Self {
        let pack = tempfile::tempdir().unwrap();
        let file = pack.path().join("a.sky");
        let variant = TagVariant::new(0x2805);
        std::fs::write(&file, blank_figure(14, variant, BlankSerial([1, 2, 3, 4]))).unwrap();
        let figure = Figure {
            id: FigureId::new("00000e-0805"),
            canonical_name: "Gill Grunt".into(),
            variant_group: "Gill Grunt".into(),
            variant_tag: "base".into(),
            game: GameOfOrigin::TrapTeam,
            element: Some(Element::Water),
            category: Category::Figure,
            vehicle_terrain: None,
            toy_id: 14,
            variant,
            in_pack: true,
        };
        let profile = crate::holder::test_id(&format!("test_slot_queue_{name}"));
        crate::working_copies::remove_all_of(&Holder::of(Some(&profile)).unwrap());
        let (driver_tx, jobs) = mpsc::channel(queue);
        let mut state = Arc::into_inner(super::ws_handshake_tests::app_state().await).unwrap();
        state.library = Arc::new(Library::of(vec![(figure, Some(file))]));
        state.driver_tx = driver_tx;
        let state = Arc::new(state);
        let (device, session) = sit(&state).await;
        state
            .sessions
            .set_profile(session, Some(profile.clone()))
            .await;
        let events = state.events.subscribe();
        Self {
            state,
            jobs: Some(jobs),
            events,
            profile,
            device,
            pack,
        }
    }

    /// Fill the queue of one, so the next job waits for room.
    fn fill_the_queue(&self) {
        self.state
            .driver_tx
            .try_send(DriverJob::RefreshPortal)
            .expect("room for one");
    }

    /// A request on its way, to be awaited or dropped.
    fn tap(&self, slot: u8, route: &str) -> JoinHandle<(StatusCode, String)> {
        let request = paired_as(
            &self.state,
            self.device,
            "POST",
            &format!("/api/portal/slot/{slot}/{route}"),
        )
        .header("content-type", "application/json")
        .body(Body::from(BODY))
        .unwrap();
        let router = router(self.state.clone(), PathBuf::new());
        tokio::spawn(async move {
            let response = router.oneshot(request).await.unwrap();
            let status = response.status();
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            (status, String::from_utf8(body.to_vec()).unwrap())
        })
    }

    async fn slot(&self, slot: u8) -> SlotState {
        self.state.portal.lock().await[usize::from(slot) - 1].clone()
    }

    async fn put(&self, slot: u8, state: SlotState) {
        self.state.portal.lock().await[usize::from(slot) - 1] = state;
    }

    async fn until_slot(&self, slot: u8, what: &str, is: impl Fn(&SlotState) -> bool) {
        tokio::time::timeout(STALL, async {
            while !is(&self.slot(slot).await) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("slot {slot} never {what}"));
    }

    async fn until_loading(&self, slot: u8) {
        self.until_slot(slot, "was marked LOADING", |s| {
            matches!(s, SlotState::Loading { .. })
        })
        .await;
    }

    async fn job(&mut self) -> DriverJob {
        let jobs = self.jobs.as_mut().expect("queue open");
        tokio::time::timeout(STALL, jobs.recv())
            .await
            .expect("no job was queued")
            .expect("queue open")
    }

    /// The driver worker is gone.
    fn close_the_queue(&mut self) {
        self.jobs = None;
    }

    /// The slot changes the phones were told, in order, and nothing is left.
    fn told(&mut self, slot: u8) -> Vec<SlotState> {
        let mut told = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            if let Event::SlotChanged { slot: n, state } = event
                && n.display() == slot
            {
                told.push(state);
            }
        }
        told
    }
}

fn eruptor() -> SlotState {
    SlotState::Loaded {
        figure_id: Some(FigureId::new("000009-0000")),
        display_name: "Eruptor".into(),
        placed_by: None,
    }
}

fn is_the_job(job: &DriverJob, route: &str, slot: u8) -> bool {
    let at = SlotIndex::from_display(slot).unwrap();
    match job {
        DriverJob::LoadFigure { slot, .. } => route != "clear" && *slot == at,
        DriverJob::ClearSlot { slot } => route == "clear" && *slot == at,
        _ => false,
    }
}

/// The phone locks while the driver's queue is full.
async fn dropped_while_waiting(route: &str) {
    let mut room = Room::new(&format!("dropped_{route}"), 1).await;
    room.fill_the_queue();
    room.put(1, eruptor()).await;

    let request = room.tap(1, route);
    room.until_loading(1).await;
    request.abort();
    assert!(request.await.expect_err("aborted").is_cancelled());

    assert!(matches!(room.job().await, DriverJob::RefreshPortal));
    let job = room.job().await;
    assert!(is_the_job(&job, route, 1), "{route}: {job:?}");
    assert!(matches!(room.slot(1).await, SlotState::Loading { .. }));
}

#[tokio::test]
async fn a_load_dropped_while_the_queue_is_full_is_still_queued() {
    dropped_while_waiting("load").await;
}

#[tokio::test]
async fn a_reset_dropped_while_the_queue_is_full_is_still_queued() {
    dropped_while_waiting("reset").await;
}

#[tokio::test]
async fn a_clear_dropped_while_the_queue_is_full_is_still_queued() {
    dropped_while_waiting("clear").await;
}

/// The driver worker is gone: the 503, and the slot as it was on every phone.
async fn with_the_queue_closed(route: &str) {
    let mut room = Room::new(&format!("closed_{route}"), 1).await;
    room.close_the_queue();
    room.put(1, eruptor()).await;

    let (status, said) = room.tap(1, route).await.unwrap();

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{route}: {said}");
    assert!(said.contains("The portal has stopped"), "{route}: {said}");
    assert_eq!(room.slot(1).await, eruptor(), "{route}");
    let told = room.told(1);
    assert!(
        matches!(told.first(), Some(SlotState::Loading { .. })),
        "{route}: {told:?}"
    );
    assert_eq!(told.last(), Some(&eruptor()), "{route}");
    assert_eq!(told.len(), 2, "{route}: {told:?}");
}

#[tokio::test]
async fn a_load_with_the_queue_closed_leaves_the_slot_as_it_was() {
    with_the_queue_closed("load").await;
}

#[tokio::test]
async fn a_reset_with_the_queue_closed_leaves_the_slot_as_it_was() {
    with_the_queue_closed("reset").await;
}

#[tokio::test]
async fn a_clear_with_the_queue_closed_leaves_the_slot_as_it_was() {
    with_the_queue_closed("clear").await;
}

/// Dropped while waiting, and then no room ever comes.
#[tokio::test]
async fn a_dropped_request_whose_queue_then_closes_leaves_the_slot_as_it_was() {
    for route in ROUTES {
        let mut room = Room::new(&format!("dropped_closed_{route}"), 1).await;
        room.fill_the_queue();
        room.put(1, eruptor()).await;
        let request = room.tap(1, route);
        room.until_loading(1).await;
        request.abort();
        assert!(request.await.expect_err("aborted").is_cancelled());

        room.close_the_queue();

        room.until_slot(1, "went back", |s| *s == eruptor()).await;
        assert_eq!(room.told(1).last(), Some(&eruptor()), "{route}");
    }
}

/// RESUME loads several slots, and the phone may leave with them all waiting.
#[tokio::test]
async fn several_loads_dropped_together_are_all_queued() {
    let mut room = Room::new("resume_dropped", 1).await;
    room.fill_the_queue();
    let requests: Vec<_> = [1, 2, 3].map(|n| room.tap(n, "load")).into();
    for n in [1, 2, 3] {
        room.until_loading(n).await;
    }
    for request in requests {
        request.abort();
        assert!(request.await.expect_err("aborted").is_cancelled());
    }

    assert!(matches!(room.job().await, DriverJob::RefreshPortal));
    let mut queued = Vec::new();
    for _ in 0..3 {
        match room.job().await {
            DriverJob::LoadFigure { slot, .. } => queued.push(slot.display()),
            other => panic!("not a load: {other:?}"),
        }
    }
    queued.sort();
    assert_eq!(queued, [1, 2, 3]);
}

#[tokio::test]
async fn several_loads_with_the_queue_closed_all_go_back() {
    let mut room = Room::new("resume_closed", 1).await;
    room.close_the_queue();
    for n in [1, 2, 3] {
        let (status, said) = room.tap(n, "load").await.unwrap();
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{said}");
    }
    for n in [1, 2, 3] {
        assert_eq!(room.slot(n).await, SlotState::Empty, "slot {n}");
    }
}

/// The second of two taps is refused at once, the first still waiting.
#[tokio::test]
async fn a_second_tap_is_busy_while_the_first_waits_for_the_queue() {
    for route in ROUTES {
        let mut room = Room::new(&format!("second_{route}"), 1).await;
        room.fill_the_queue();
        let first = room.tap(1, route);
        room.until_loading(1).await;

        let (status, _) = tokio::time::timeout(STALL, room.tap(1, route))
            .await
            .expect("the second tap waited")
            .unwrap();
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{route}");
        assert!(!first.is_finished(), "{route}");

        assert!(matches!(room.job().await, DriverJob::RefreshPortal));
        let job = room.job().await;
        assert!(is_the_job(&job, route, 1), "{route}: {job:?}");
        assert_eq!(first.await.unwrap().0, StatusCode::ACCEPTED, "{route}");
        assert!(room.jobs.as_mut().unwrap().try_recv().is_err(), "{route}");
    }
}

/// The pack file is there at start and gone by the reset.
#[tokio::test]
async fn a_reset_whose_copy_fails_leaves_the_slot_as_it_was_and_tells_the_phones() {
    let mut room = Room::new("copy_fails", 1).await;
    std::fs::remove_dir_all(room.pack.path()).unwrap();
    room.put(1, eruptor()).await;

    let (status, said) = room.tap(1, "reset").await.unwrap();

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{said}");
    assert_eq!(room.slot(1).await, eruptor());
    assert_eq!(room.told(1).last(), Some(&eruptor()));
    assert!(room.jobs.as_mut().unwrap().try_recv().is_err());
}

/// Putting the slot back waits for the portal's lock, and the phone may leave
/// in that wait.
#[tokio::test]
async fn a_reset_dropped_while_its_failed_copy_is_put_back_still_puts_it_back() {
    let mut room = Room::new("copy_fails_dropped", 1).await;
    std::fs::remove_dir_all(room.pack.path()).unwrap();
    room.put(1, eruptor()).await;

    // The lock is fair: the request is in line for it first and the second
    // waiter next, so the second holds it from the mark until it lets go.
    let held = room.state.portal.clone().lock_owned().await;
    let request = room.tap(1, "reset");
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    let second = tokio::spawn(room.state.portal.clone().lock_owned());
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    drop(held);
    let held = second.await.unwrap();
    assert!(
        matches!(held[0], SlotState::Loading { .. }),
        "{:?}",
        held[0]
    );
    request.abort();
    assert!(request.await.expect_err("aborted").is_cancelled());
    drop(held);

    room.until_slot(1, "went back", |s| *s == eruptor()).await;
    assert_eq!(room.told(1).last(), Some(&eruptor()));
}
