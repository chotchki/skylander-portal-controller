//! Integration test for the profile + PIN flow (PLAN 3.9).
//!
//! Exercises the store + lockout together against an in-memory SQLite DB.
//! Deliberately *not* routed through HTTP — the HTTP plumbing is covered by
//! the e2e suite. This test pins down the policy: right-pin succeeds;
//! three wrong pins trigger a lockout; the 4th attempt inside the window
//! is rejected with a retry deadline.

use std::time::{Duration, Instant};

use skylander_server::profiles::{
    Connection, DeviceId, GHOST_TIMEOUT, LOCKOUT_DURATION, LockoutCheck, ProfileStore,
    REPLAY_BUFFER_LIMIT, RegistrationOutcome, SessionId, SessionRegistry,
};

#[tokio::test]
async fn three_strikes_then_lockout_with_retry_after() {
    let store = ProfileStore::open_in_memory().await.expect("open");
    let id = store
        .create("Alice", "1234", "#ff00aa")
        .await
        .expect("create");

    // Right pin → allowed, verifies true.
    let t0 = Instant::now();
    assert_eq!(store.lockouts.check(&id, t0).await, LockoutCheck::Allowed);
    assert!(store.verify_pin(&id, "1234").await.unwrap());
    store.lockouts.record_success(&id).await;

    // Three wrong pins.
    for _ in 0..2 {
        assert_eq!(store.lockouts.check(&id, t0).await, LockoutCheck::Allowed);
        assert!(!store.verify_pin(&id, "0000").await.unwrap());
        assert!(!store.lockouts.record_failure(&id, t0).await);
    }
    // Third failure triggers the lockout.
    assert_eq!(store.lockouts.check(&id, t0).await, LockoutCheck::Allowed);
    assert!(!store.verify_pin(&id, "0000").await.unwrap());
    assert!(store.lockouts.record_failure(&id, t0).await);

    // Fourth attempt, even with the *correct* pin, is rejected by the
    // lockout gate.
    match store.lockouts.check(&id, t0).await {
        LockoutCheck::LockedOut { retry_after } => {
            assert!(retry_after > Duration::from_millis(100));
            assert!(retry_after <= LOCKOUT_DURATION);
        }
        other => panic!("expected lockout, got {other:?}"),
    }

    // After the freeze elapses, the correct pin works again.
    let after = t0 + LOCKOUT_DURATION + Duration::from_millis(1);
    assert_eq!(
        store.lockouts.check(&id, after).await,
        LockoutCheck::Allowed
    );
    assert!(store.verify_pin(&id, "1234").await.unwrap());
}

#[tokio::test]
async fn create_delete_roundtrip_and_max_profiles_enforced_externally() {
    // The store itself doesn't cap count (the HTTP handler does); verify
    // the count() helper is accurate so the handler can rely on it.
    let store = ProfileStore::open_in_memory().await.unwrap();
    for i in 0..4 {
        let pin = format!("{i:04}");
        store
            .create(&format!("P{i}"), &pin, "#112233")
            .await
            .unwrap();
    }
    assert_eq!(store.count().await.unwrap(), 4);
    let rows = store.list().await.unwrap();
    for row in &rows {
        assert!(store.delete(&row.id).await.unwrap());
    }
    assert_eq!(store.count().await.unwrap(), 0);
}

/// Locks down the resume-modal "Start Fresh" path (PLAN 4.20.x):
/// save a layout → load returns it → clear → load returns None.
/// Pre-fix the modal only dismissed itself client-side, so the
/// server's saved JSON survived and re-fired on every subsequent
/// unlock. The clear step is the contract that broke that loop.
#[tokio::test]
async fn clear_portal_layout_drops_saved_layout() {
    let store = ProfileStore::open_in_memory().await.unwrap();
    let id = store.create("Alice", "1234", "#abcdef").await.unwrap();

    // Empty load before any save.
    assert_eq!(store.load_portal_layout(&id).await.unwrap(), None);

    // Save → load round-trips.
    let layout = r#"[{"Loaded":{"figure_id":"abc","display_name":"Eruptor"}}]"#;
    store.save_portal_layout(&id, layout).await.unwrap();
    assert_eq!(
        store.load_portal_layout(&id).await.unwrap().as_deref(),
        Some(layout),
    );

    // Clear nukes the JSON.
    store.clear_portal_layout(&id).await.unwrap();
    assert_eq!(store.load_portal_layout(&id).await.unwrap(), None);

    // Idempotent — clearing again on an already-cleared profile is fine.
    store.clear_portal_layout(&id).await.unwrap();
    assert_eq!(store.load_portal_layout(&id).await.unwrap(), None);

    // After clear, save still works (next time the user does a real
    // load on the portal we re-record the layout).
    store.save_portal_layout(&id, "[]").await.unwrap();
    assert_eq!(
        store.load_portal_layout(&id).await.unwrap().as_deref(),
        Some("[]"),
    );
}

/// Kaos toggle round-trip (PLAN 8.2b.1): a fresh profile defaults to
/// kaos_enabled = false; set_kaos_enabled flips the column and surfaces
/// via `get`. Covers both `true` and `false` transitions + the no-op
/// when the id doesn't match a profile.
#[tokio::test]
async fn kaos_toggle_roundtrips_against_store() {
    let store = ProfileStore::open_in_memory().await.unwrap();
    let id = store.create("Alice", "1234", "#ff00aa").await.unwrap();

    // Default — new profiles are opted-out.
    let row = store.get(&id).await.unwrap().expect("just created");
    assert!(
        !row.kaos_enabled,
        "fresh profiles default to kaos_enabled=false"
    );

    // Enable.
    assert!(store.set_kaos_enabled(&id, true).await.unwrap());
    let row = store.get(&id).await.unwrap().expect("still there");
    assert!(row.kaos_enabled);

    // Disable.
    assert!(store.set_kaos_enabled(&id, false).await.unwrap());
    let row = store.get(&id).await.unwrap().expect("still there");
    assert!(!row.kaos_enabled);

    // Unknown id — returns false, doesn't error.
    assert!(
        !store
            .set_kaos_enabled("nonexistent-id", true)
            .await
            .unwrap(),
        "setter reports no-op on unknown id rather than erroring",
    );
}

/// Display-mode persistence (PLAN 4.20.x): unknown serial → None,
/// save a mode → get returns it, save again with different values →
/// the conflict-on-serial UPSERT overwrites cleanly.
#[tokio::test]
async fn display_mode_persistence_roundtrip_and_overwrite() {
    use skylander_server::display_mode::DisplayMode;

    let store = ProfileStore::open_in_memory().await.unwrap();

    // Cold cache — no mode for any serial yet.
    assert_eq!(store.get_display_mode("BLUS31442").await.unwrap(), None,);

    // Save once.
    let first = DisplayMode {
        width: 1920,
        height: 1080,
        refresh_hz: 60,
    };
    store.save_display_mode("BLUS31442", first).await.unwrap();
    assert_eq!(
        store.get_display_mode("BLUS31442").await.unwrap(),
        Some(first),
    );

    // Overwrite — the second save should completely replace the first
    // (this is what happens on a re-launch where RPCS3 picked a
    // different mode than we pre-set, e.g. native res differs).
    let second = DisplayMode {
        width: 3840,
        height: 2160,
        refresh_hz: 30,
    };
    store.save_display_mode("BLUS31442", second).await.unwrap();
    assert_eq!(
        store.get_display_mode("BLUS31442").await.unwrap(),
        Some(second),
    );

    // Different serial reads independently — modes are per-game.
    assert_eq!(store.get_display_mode("BLUS30779").await.unwrap(), None,);
}

// ---- Ghost-session lifecycle (PLAN 8.1) -----------------------------------

/// Ghost a live session and confirm:
///   - the entry remains in the registry (still counts against MAX_SESSIONS)
///   - the profile_id is returned so the WS exit path knows what cleanup
///     to defer
///   - the session reads back as a ghost via `is_ghost()`
#[tokio::test]
async fn ghost_keeps_session_in_registry_and_returns_profile() {
    let reg = SessionRegistry::default();
    let t0 = Instant::now();
    let sid = match reg
        .register_at(DeviceId::random(), &Connection::default(), t0)
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("expected Admitted, got {other:?}"),
    };
    reg.set_profile(sid, Some("alice".into())).await;

    let returned = reg.ghost(sid, t0).await;
    assert_eq!(returned.as_deref(), Some("alice"));

    // Ghosted session still occupies a slot.
    assert_eq!(reg.all_ids().await, vec![sid]);
    let s = reg.get(sid).await.expect("ghosted session readable");
    assert!(s.is_ghost(), "ghosted_at should be set");
    assert_eq!(s.profile_id.as_deref(), Some("alice"));
}

/// Ghosting an unknown session id is a no-op — handles the race where
/// a forced eviction removed the entry just before the WS exit path
/// reaches into the registry.
#[tokio::test]
async fn ghost_unknown_session_is_noop() {
    let reg = SessionRegistry::default();
    let returned = reg.ghost(SessionId(99_999), Instant::now()).await;
    assert_eq!(returned, None);
    assert!(reg.all_ids().await.is_empty());
}

/// Sweep removes only ghosts older than the timeout — live sessions
/// and recently-ghosted ones stay. Returns the (sid, profile_id) pairs
/// the caller needs to run `clear_slots_for_profile` on.
#[tokio::test]
async fn expire_ghosts_older_than_returns_only_stale_ghosts() {
    let reg = SessionRegistry::default();
    let t0 = Instant::now();

    // Live session (never ghosted).
    let live = match reg
        .register_at(DeviceId::random(), &Connection::default(), t0)
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("expected Admitted, got {other:?}"),
    };
    reg.set_profile(live, Some("live-alice".into())).await;

    // Recent ghost (within timeout).
    let recent = match reg
        .register_at(
            DeviceId::random(),
            &Connection::default(),
            t0 + Duration::from_secs(1),
        )
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("expected Admitted, got {other:?}"),
    };
    reg.set_profile(recent, Some("recent-bob".into())).await;
    reg.ghost(recent, t0 + Duration::from_secs(2)).await;

    // Sweep at GHOST_TIMEOUT - 1s after the recent ghost was set:
    // nothing should be evicted.
    let early = t0 + Duration::from_secs(2) + GHOST_TIMEOUT - Duration::from_secs(1);
    let removed = reg.expire_ghosts_older_than(GHOST_TIMEOUT, early).await;
    assert!(removed.is_empty());
    assert_eq!(reg.all_ids().await.len(), 2);

    // Sweep AFTER the timeout: only the ghost is evicted; the live
    // session stays.
    let late = t0 + Duration::from_secs(2) + GHOST_TIMEOUT + Duration::from_secs(1);
    let removed = reg.expire_ghosts_older_than(GHOST_TIMEOUT, late).await;
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].0, recent);
    assert_eq!(removed[0].1.as_deref(), Some("recent-bob"));

    // Live session intact post-sweep.
    let still_live = reg.all_ids().await;
    assert_eq!(still_live, vec![live]);
}

/// Replay buffer collects events while the session is ghosted, only
/// for matching profile_id, in arrival order. Live sessions are
/// skipped — they get the events via the broadcast channel directly.
#[tokio::test]
async fn replay_buffer_collects_events_for_matching_ghost_only() {
    use skylander_core::Event;

    let reg = SessionRegistry::default();
    let t0 = Instant::now();

    // Live session, profile alice — should NOT receive replays.
    let live = match reg
        .register_at(DeviceId::random(), &Connection::default(), t0)
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("{other:?}"),
    };
    reg.set_profile(live, Some("alice".into())).await;

    // Ghost session, profile bob.
    let ghost_bob = match reg
        .register_at(
            DeviceId::random(),
            &Connection::default(),
            t0 + Duration::from_secs(1),
        )
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("{other:?}"),
    };
    reg.set_profile(ghost_bob, Some("bob".into())).await;
    reg.ghost(ghost_bob, t0 + Duration::from_secs(2)).await;

    // Push two events for bob, one for a non-existent profile.
    let evt1 = Event::Error {
        message: "first".into(),
    };
    let evt2 = Event::Error {
        message: "second".into(),
    };
    let evt_other = Event::Error {
        message: "other".into(),
    };
    assert_eq!(reg.push_replay_for_profile("bob", &evt1).await, 1);
    assert_eq!(reg.push_replay_for_profile("bob", &evt2).await, 1);
    assert_eq!(
        reg.push_replay_for_profile("nobody", &evt_other).await,
        0,
        "no ghost for unknown profile, no buffer touched",
    );

    // Drain bob's ghost: events come back in order.
    let drained = reg.drain_replay(ghost_bob).await;
    assert_eq!(drained.len(), 2);
    match (&drained[0], &drained[1]) {
        (Event::Error { message: m1 }, Event::Error { message: m2 }) => {
            assert_eq!(m1, "first");
            assert_eq!(m2, "second");
        }
        _ => panic!("unexpected event variants in drain: {drained:?}"),
    }

    // Re-draining is empty (drain consumes).
    assert!(reg.drain_replay(ghost_bob).await.is_empty());

    // Live session never accumulated anything.
    assert!(reg.drain_replay(live).await.is_empty());
}

/// Pushing past `REPLAY_BUFFER_LIMIT` drops the oldest event. Verifies
/// the ring stays bounded so a long-abandoned ghost can't grow without
/// limit until eviction.
#[tokio::test]
async fn replay_buffer_drops_oldest_on_overflow() {
    use skylander_core::Event;

    let reg = SessionRegistry::default();
    let t0 = Instant::now();
    let sid = match reg
        .register_at(DeviceId::random(), &Connection::default(), t0)
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("{other:?}"),
    };
    reg.set_profile(sid, Some("alice".into())).await;
    reg.ghost(sid, t0).await;

    // Push LIMIT + 5 events; the first 5 should fall out.
    for i in 0..(REPLAY_BUFFER_LIMIT + 5) {
        let e = Event::Error {
            message: format!("e{i}"),
        };
        reg.push_replay_for_profile("alice", &e).await;
    }
    let drained = reg.drain_replay(sid).await;
    assert_eq!(drained.len(), REPLAY_BUFFER_LIMIT);
    // Newest entry is the last one pushed.
    if let Event::Error { message } = drained.last().unwrap() {
        assert_eq!(message, &format!("e{}", REPLAY_BUFFER_LIMIT + 4));
    } else {
        panic!("unexpected variant");
    }
    // Oldest survivor is push #5 (the first 5 were evicted).
    if let Event::Error { message } = &drained[0] {
        assert_eq!(message, "e5");
    } else {
        panic!("unexpected variant");
    }
}

/// Reclamation: a phone reconnecting with a profile_id hint adopts
/// the matching ghost — same SessionId, replay buffer drained in
/// order, ghost flag cleared. Subsequent claim attempts for the same
/// profile see no remaining ghost.
#[tokio::test]
async fn claim_ghost_un_ghosts_session_and_drains_replay() {
    use skylander_core::Event;

    let reg = SessionRegistry::default();
    let t0 = Instant::now();

    let sid = match reg
        .register_at(DeviceId::random(), &Connection::default(), t0)
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("{other:?}"),
    };
    reg.set_profile(sid, Some("alice".into())).await;
    reg.ghost(sid, t0 + Duration::from_secs(1)).await;

    // Buffer up some events.
    for i in 0..3 {
        let e = Event::Error {
            message: format!("queued-{i}"),
        };
        reg.push_replay_for_profile("alice", &e).await;
    }

    // Claim — same SessionId returned, buffer drained in order, ghost
    // flag cleared.
    let (claimed, replay) = reg
        .claim_ghost(DeviceId::random(), &Connection::default(), "alice")
        .await
        .expect("ghost matched");
    assert_eq!(claimed, sid, "session id preserved across reconnect");
    assert_eq!(replay.len(), 3);
    let messages: Vec<_> = replay
        .into_iter()
        .map(|e| match e {
            Event::Error { message } => message,
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(messages, vec!["queued-0", "queued-1", "queued-2"]);

    // Post-claim the session is live again.
    let s = reg.get(sid).await.expect("session still registered");
    assert!(!s.is_ghost(), "ghosted_at cleared by claim");

    // No remaining ghost for that profile.
    assert!(
        reg.claim_ghost(DeviceId::random(), &Connection::default(), "alice")
            .await
            .is_none()
    );
}

/// Claim with no matching ghost returns `None` so the WS handler can
/// fall through to the normal `register()` path.
#[tokio::test]
async fn claim_ghost_returns_none_when_no_match() {
    let reg = SessionRegistry::default();

    // No sessions at all.
    assert!(
        reg.claim_ghost(DeviceId::random(), &Connection::default(), "anyone")
            .await
            .is_none()
    );

    // Live session exists for alice but isn't ghosted — no claim.
    let t0 = Instant::now();
    let live = match reg
        .register_at(DeviceId::random(), &Connection::default(), t0)
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("{other:?}"),
    };
    reg.set_profile(live, Some("alice".into())).await;
    assert!(
        reg.claim_ghost(DeviceId::random(), &Connection::default(), "alice")
            .await
            .is_none()
    );

    // Ghost exists for bob, not alice — wrong-profile claim still None.
    let bob = match reg
        .register_at(
            DeviceId::random(),
            &Connection::default(),
            t0 + Duration::from_secs(1),
        )
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("{other:?}"),
    };
    reg.set_profile(bob, Some("bob".into())).await;
    reg.ghost(bob, t0 + Duration::from_secs(2)).await;
    assert!(
        reg.claim_ghost(DeviceId::random(), &Connection::default(), "alice")
            .await
            .is_none()
    );
}

/// When two ghosts exist for the same profile (rare — same profile
/// disconnected from two separate sessions), the OLDEST is claimed
/// first. The other stays in the registry until its own claim or
/// expiry sweep.
#[tokio::test]
async fn claim_ghost_picks_oldest_when_multiple_match() {
    let reg = SessionRegistry::default();
    let t0 = Instant::now();

    let older = match reg
        .register_at(DeviceId::random(), &Connection::default(), t0)
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("{other:?}"),
    };
    reg.set_profile(older, Some("alice".into())).await;
    reg.ghost(older, t0 + Duration::from_secs(1)).await;

    let newer = match reg
        .register_at(
            DeviceId::random(),
            &Connection::default(),
            t0 + Duration::from_secs(2),
        )
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("{other:?}"),
    };
    reg.set_profile(newer, Some("alice".into())).await;
    reg.ghost(newer, t0 + Duration::from_secs(3)).await;

    let (claimed, _) = reg
        .claim_ghost(DeviceId::random(), &Connection::default(), "alice")
        .await
        .expect("at least one matches");
    assert_eq!(claimed, older);

    // Second claim hits the newer ghost.
    let (claimed_again, _) = reg
        .claim_ghost(DeviceId::random(), &Connection::default(), "alice")
        .await
        .expect("newer still ghosted");
    assert_eq!(claimed_again, newer);

    // Third claim: nothing left.
    assert!(
        reg.claim_ghost(DeviceId::random(), &Connection::default(), "alice")
            .await
            .is_none()
    );
}

/// End-to-end round-trip mirroring the WS handler's flow: a profile
/// unlocks on a session, the WS drops, an event arrives during the
/// disconnect window, the same profile reconnects and adopts the
/// ghost. Verifies SessionId preservation, replay-buffer ordering,
/// and the live state restored on the registry.
///
/// Stands in for the 8.2b.4 KaosTaunt-during-disconnect flow (the
/// KaosTaunt variant doesn't exist yet, so we use `Event::Error` as
/// the in-flight event — the buffer's behavior is variant-agnostic).
#[tokio::test]
async fn ghost_reclaim_full_roundtrip() {
    use skylander_core::Event;

    let reg = SessionRegistry::default();
    let t0 = Instant::now();

    // Phase 1 — phone connects, unlocks alice.
    let initial_sid = match reg
        .register_at(DeviceId::random(), &Connection::default(), t0)
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("expected Admitted, got {other:?}"),
    };
    reg.set_profile(initial_sid, Some("alice".into())).await;
    let s = reg.get(initial_sid).await.unwrap();
    assert!(!s.is_ghost(), "live before ghosting");
    assert_eq!(s.profile_id.as_deref(), Some("alice"));

    // Phase 2 — phone goes away (PWA-background, etc). WS exit path
    // ghosts the session instead of removing it.
    let returned = reg.ghost(initial_sid, t0 + Duration::from_secs(5)).await;
    assert_eq!(returned.as_deref(), Some("alice"));
    let s = reg.get(initial_sid).await.unwrap();
    assert!(s.is_ghost());
    // Ghost still occupies a registry slot — figures stay placed.
    assert_eq!(reg.all_ids().await.len(), 1);

    // Phase 3 — events arrive during the disconnect window. The
    // handler-side broadcaster fans these into the ghost's replay
    // buffer via push_replay_for_profile. Order matters — drain
    // must reproduce arrival order so the phone catches up linearly.
    let t_event_a = t0 + Duration::from_secs(10);
    let t_event_b = t0 + Duration::from_secs(20);
    let _ = (t_event_a, t_event_b); // timestamps only doc the ordering
    let event_a = Event::Error {
        message: "kaos-taunt-stand-in-A".into(),
    };
    let event_b = Event::Error {
        message: "kaos-taunt-stand-in-B".into(),
    };
    assert_eq!(
        reg.push_replay_for_profile("alice", &event_a).await,
        1,
        "ghost matched, A buffered"
    );
    assert_eq!(
        reg.push_replay_for_profile("alice", &event_b).await,
        1,
        "ghost matched, B buffered"
    );
    // An event for an unrelated profile should NOT touch alice's buffer.
    let evt_other = Event::Error {
        message: "noise".into(),
    };
    assert_eq!(reg.push_replay_for_profile("eve", &evt_other).await, 0);

    // Phase 4 — phone reconnects with `?reclaim=alice`. Server
    // adopts the ghost atomically, returning the same SessionId
    // and the drained events in arrival order.
    let (reclaimed_sid, replay) = reg
        .claim_ghost(DeviceId::random(), &Connection::default(), "alice")
        .await
        .expect("ghost matches profile");
    assert_eq!(
        reclaimed_sid, initial_sid,
        "session id preserved across the disconnect → reconnect cycle",
    );
    assert_eq!(replay.len(), 2);
    let messages: Vec<_> = replay
        .into_iter()
        .map(|e| match e {
            Event::Error { message } => message,
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(
        messages,
        vec!["kaos-taunt-stand-in-A", "kaos-taunt-stand-in-B"],
        "buffer drained in arrival order",
    );

    // Phase 5 — post-claim the session is live again. The phone
    // can place new figures, broadcast events flow normally.
    let s = reg.get(initial_sid).await.unwrap();
    assert!(!s.is_ghost(), "claim un-ghosts the session");
    assert_eq!(s.profile_id.as_deref(), Some("alice"));
    assert!(
        reg.claim_ghost(DeviceId::random(), &Connection::default(), "alice")
            .await
            .is_none(),
        "no remaining ghost for alice — second claim is a no-op",
    );
}

/// Ghosts count against the 2-session FIFO cap — a 3rd registration
/// still triggers forced eviction of the oldest, ghost or not. This
/// is what keeps the abandoned-PWA case from blocking real users.
#[tokio::test]
async fn ghost_counts_toward_max_sessions_and_can_be_force_evicted() {
    use skylander_server::profiles::MAX_SESSIONS;
    assert_eq!(MAX_SESSIONS, 2, "test assumes the 2-slot cap");

    let reg = SessionRegistry::default();
    let t0 = Instant::now();

    let s1 = match reg
        .register_at(DeviceId::random(), &Connection::default(), t0)
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("expected Admitted, got {other:?}"),
    };
    reg.set_profile(s1, Some("alice".into())).await;
    reg.ghost(s1, t0).await;

    let _s2 = match reg
        .register_at(
            DeviceId::random(),
            &Connection::default(),
            t0 + Duration::from_secs(1),
        )
        .await
    {
        RegistrationOutcome::Admitted(s) => s,
        other => panic!("expected Admitted (slot 2), got {other:?}"),
    };

    // 3rd registration: forced-evict cooldown is fresh (no prior
    // forced eviction), so it should evict the oldest (the ghost).
    // Since that seat was a ghost holding alice, the outcome must
    // surface alice's profile_id so the WS handler can clean up the
    // figures the ghost still has on the portal (PLAN 8.1.4).
    let third_outcome = reg
        .register_at(
            DeviceId::random(),
            &Connection::default(),
            t0 + Duration::from_secs(2),
        )
        .await;
    match third_outcome {
        RegistrationOutcome::AdmittedByEvicting {
            evicted,
            evicted_ghost_profile,
            ..
        } => {
            assert_eq!(evicted, s1, "ghost should be evicted as the oldest");
            assert_eq!(
                evicted_ghost_profile.as_deref(),
                Some("alice"),
                "ghost eviction must surface the profile_id for slot cleanup",
            );
        }
        other => panic!("expected AdmittedByEvicting, got {other:?}"),
    }
}

/// The old socket hears of a takeover even if it wasn't listening yet, and its
/// end then leaves the session alone.
#[tokio::test]
async fn a_replaced_connection_is_told_and_cannot_release() {
    use futures_util::FutureExt;

    let reg = SessionRegistry::default();
    let device = DeviceId::random();
    let (old, new) = (Connection::default(), Connection::default());
    let RegistrationOutcome::Admitted(sid) = reg.register(device, &old).await else {
        panic!("a free seat");
    };
    assert!(old.replaced().now_or_never().is_none());

    let (taken, _) = reg.take_over(device, &new).await.expect("its seat");
    assert_eq!(taken, sid);
    assert!(old.replaced().now_or_never().is_some());
    assert!(new.replaced().now_or_never().is_none());

    // No profile: a release by the holder drops the session.
    reg.release(sid, &old, std::time::Instant::now()).await;
    assert!(reg.get(sid).await.is_some());
    reg.release(sid, &new, std::time::Instant::now()).await;
    assert!(reg.get(sid).await.is_none());
}

/// A device has one seat: registering again takes it over, ghost or not, with
/// what the ghost had queued, and costs nobody theirs.
#[tokio::test]
async fn a_device_that_registers_twice_keeps_one_seat() {
    use futures_util::FutureExt;

    let reg = SessionRegistry::default();
    let device = DeviceId::random();
    let t0 = Instant::now();
    let first = Connection::default();
    let RegistrationOutcome::Admitted(sid) = reg.register_at(device, &first, t0).await else {
        panic!("a free seat");
    };
    reg.set_profile(sid, Some("alice".into())).await;
    let other = reg
        .register_at(DeviceId::random(), &Connection::default(), t0)
        .await;
    assert!(matches!(other, RegistrationOutcome::Admitted(_)));
    reg.ghost(sid, t0).await;
    let missed = skylander_core::Event::Error {
        message: "missed".into(),
    };
    reg.push_replay_for_profile("alice", &missed).await;

    let second = Connection::default();
    let RegistrationOutcome::Resumed { session, replay } =
        reg.register_at(device, &second, t0).await
    else {
        panic!("not its own seat");
    };
    assert_eq!(session, sid);
    assert_eq!(replay.len(), 1);
    assert!(first.replaced().now_or_never().is_some());
    assert!(!reg.get(sid).await.expect("session").is_ghost());
    assert_eq!(reg.all_ids().await.len(), 2);
}

/// A device's requests act through its own seat, ghost or not (OpenSpec BC.30),
/// and through no other.
#[tokio::test]
async fn a_seat_is_its_own_devices_caller_ghost_or_not() {
    let reg = SessionRegistry::default();
    let device = DeviceId::random();
    assert_eq!(reg.seat_of(device).await, None);
    let RegistrationOutcome::Admitted(sid) = reg.register(device, &Connection::default()).await
    else {
        panic!("a free seat");
    };
    assert_eq!(reg.seat_of(device).await, Some(sid));
    assert_eq!(reg.seat_of(DeviceId::random()).await, None);
    reg.ghost(sid, Instant::now()).await;
    assert_eq!(reg.seat_of(device).await, Some(sid));
    assert_eq!(reg.seat_of(DeviceId::random()).await, None);
    reg.expire_ghosts_older_than(Duration::ZERO, Instant::now())
        .await;
    assert_eq!(reg.seat_of(device).await, None);
}

/// A ghost adopted on a profile id becomes the adopter's, and the phone that
/// left it can't take it back. A device that has a seat adopts nothing.
#[tokio::test]
async fn an_adopted_ghost_changes_hands() {
    let reg = SessionRegistry::default();
    let (owner, claimer) = (DeviceId::random(), DeviceId::random());
    let conn = Connection::default();
    let RegistrationOutcome::Admitted(sid) = reg.register(owner, &conn).await else {
        panic!("a free seat");
    };
    reg.set_profile(sid, Some("alice".into())).await;
    reg.ghost(sid, Instant::now()).await;

    let seated = DeviceId::random();
    let RegistrationOutcome::Admitted(own) = reg.register(seated, &conn).await else {
        panic!("a free seat");
    };
    assert!(reg.claim_ghost(seated, &conn, "alice").await.is_none());
    reg.remove(own).await;

    let (claimed, _) = reg
        .claim_ghost(claimer, &conn, "alice")
        .await
        .expect("a ghost");
    assert_eq!(claimed, sid);
    assert_eq!(reg.seat_of(claimer).await, Some(sid));
    assert!(reg.take_over(owner, &conn).await.is_none());
}
