//! Profile system: SQLite-backed profiles with argon2 PIN hashes, an
//! in-memory three-strikes lockout, and a per-connection session registry.
//!
//! This module is deliberately self-contained — HTTP handlers live in
//! `http.rs` and pull the pieces they need from [`ProfileStore`].

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use argon2::Argon2;
use argon2::password_hash::{
    PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Pool, Sqlite};
use tokio::sync::{Mutex, Notify, RwLock};

/// Which paired browser a session belongs to.
pub use crate::pairing::DeviceId;

/// Maximum number of profiles. SPEC Q20 — the family-size cap.
pub const MAX_PROFILES: usize = 4;

/// Lockout policy. Three wrong PINs in a row → 5-second freeze for the
/// offending profile. Cleared on the next successful unlock.
pub const LOCKOUT_STRIKES: u32 = 3;
pub const LOCKOUT_DURATION: Duration = Duration::from_secs(5);

// ---- DB row + public view -------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ProfileRow {
    pub id: String,
    pub display_name: String,
    pub pin_hash: String,
    pub color: String,
    #[allow(dead_code)] // surfaced via ORDER BY, not read directly
    pub created_at: String,
    /// PLAN 8.2b.1 — per-profile Kaos feature toggle. `true` opts the
    /// profile into mid-game swaps; `false` (the default) keeps the
    /// timer dormant for that profile. Stored as INTEGER 0/1 in SQLite;
    /// sqlx maps it to bool automatically.
    #[sqlx(default)]
    pub kaos_enabled: bool,
}

/// Public shape returned to the phone — never includes `pin_hash`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublicProfile {
    pub id: String,
    pub display_name: String,
    pub color: String,
    /// Surfaced to the phone so the AdminEdit (Konami-gated) screen
    /// can render an immediate-fire Kaos toggle without first unlocking
    /// the profile via PIN. Previously only on `UnlockedProfile`, where
    /// the menu-overlay button consumed it; that button overflowed the
    /// iPhone screen and moved here per PLAN 9.7 playtest 2026-05-04.
    #[serde(default)]
    pub kaos_enabled: bool,
}

impl From<&ProfileRow> for PublicProfile {
    fn from(r: &ProfileRow) -> Self {
        PublicProfile {
            id: r.id.clone(),
            display_name: r.display_name.clone(),
            color: r.color.clone(),
            kaos_enabled: r.kaos_enabled,
        }
    }
}

// ---- Path resolution ------------------------------------------------------

/// Resolve the SQLite DB path. Dev builds put it under `./dev-data/`,
/// release under `%APPDATA%/skylander-portal-controller/`.
///
/// Re-exported from [`crate::paths::db_path`] so existing callers keep
/// working; the dev/release split lives in `paths.rs`.
pub fn resolve_db_path() -> Result<PathBuf> {
    crate::paths::db_path()
}

// ---- Lockout state machine ------------------------------------------------

#[derive(Debug, Default, Clone)]
struct LockoutEntry {
    strikes: u32,
    locked_until: Option<Instant>,
}

/// In-memory map of profile_id → lockout state. Not persisted — a server
/// restart clears strikes (acceptable; this is anti-sibling, not anti-adversary).
#[derive(Default)]
pub struct Lockouts {
    inner: Mutex<HashMap<String, LockoutEntry>>,
}

/// Outcome of a PIN attempt from the lockout's perspective.
#[derive(Debug, PartialEq, Eq)]
pub enum LockoutCheck {
    /// No active lockout — proceed with the verification.
    Allowed,
    /// Profile is frozen; `retry_after` is the remaining duration.
    LockedOut { retry_after: Duration },
}

impl Lockouts {
    /// Check lockout before verifying a PIN. `now` is the reference instant
    /// (injectable for tests; callers normally pass `Instant::now()`).
    pub async fn check(&self, profile_id: &str, now: Instant) -> LockoutCheck {
        let map = self.inner.lock().await;
        match map.get(profile_id).and_then(|e| e.locked_until) {
            Some(until) if until > now => LockoutCheck::LockedOut {
                retry_after: until - now,
            },
            _ => LockoutCheck::Allowed,
        }
    }

    /// Record a failed attempt. Returns true if this attempt triggered a
    /// fresh lockout.
    pub async fn record_failure(&self, profile_id: &str, now: Instant) -> bool {
        let mut map = self.inner.lock().await;
        let entry = map.entry(profile_id.to_string()).or_default();
        entry.strikes += 1;
        if entry.strikes >= LOCKOUT_STRIKES {
            entry.locked_until = Some(now + LOCKOUT_DURATION);
            entry.strikes = 0;
            true
        } else {
            false
        }
    }

    /// Record a successful unlock — clears strikes and any lockout.
    pub async fn record_success(&self, profile_id: &str) {
        let mut map = self.inner.lock().await;
        map.remove(profile_id);
    }
}

// ---- Session registry (2-slot FIFO with forced-eviction cooldown, PLAN 3.10) -

/// Maximum concurrent phone sessions. Matches the co-op player count per
/// SPEC Round 4. A 3rd connection evicts the oldest session (FIFO).
pub const MAX_SESSIONS: usize = 2;

/// Minimum time between forced evictions. Anti-ping-pong guard — SPEC Q31.
pub const FORCED_EVICT_COOLDOWN: Duration = Duration::from_secs(60);

/// How long a ghosted session sticks around before it's expired and its
/// portal slots get cleaned up. PLAN 8.1 — keeps a phone's figures on the
/// portal across PWA backgrounding / WS-drop without leaking forever after
/// a real abandon. One hour matches the wall-clock window for "the kid put
/// the iPad down and went to dinner"; longer than that and it's a real
/// session-end, not a transient disconnect.
pub const GHOST_TIMEOUT: Duration = Duration::from_secs(3600);

/// Maximum number of events held in a ghost session's replay buffer
/// (PLAN 8.1.2). Bounded ring — when full, the oldest event is dropped
/// to make room for the newest. Sized to hold a generous burst of
/// SlotChanged + a Kaos taunt during a short backgrounding without
/// retaining the entire history of a long-abandoned session. Tune up
/// if real-world replay logs show events getting truncated.
pub const REPLAY_BUFFER_LIMIT: usize = 32;

/// The WS close code for a socket whose session another socket has taken over.
/// The phone must not reconnect on it, or the two would trade the seat forever.
pub const CLOSE_REPLACED: u16 = 4001;

/// One socket's hold on a session. A session changes hands when its phone comes
/// back on a new socket, and the old one is told through this.
#[derive(Debug, Clone, Default)]
pub struct Connection(Arc<Notify>);

impl Connection {
    /// Resolves once another socket has taken the session, even if that was
    /// before the call.
    pub async fn replaced(&self) {
        self.0.notified().await
    }

    fn hand_to(&mut self, next: &Connection) {
        // `notify_one` keeps the permit for a socket not yet listening.
        std::mem::replace(self, next.clone()).0.notify_one();
    }

    fn is(&self, other: &Connection) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// A session's public number, for the ownership pips and for events meant for
/// one phone. It is no credential: who is calling is the [`DeviceId`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionId(pub u64);

#[derive(Debug, Clone)]
pub struct SessionState {
    pub profile_id: Option<String>,
    pub created_at: Instant,
    /// Set when the WS connection drops while the session held an
    /// unlocked profile + had figures placed on the portal. The
    /// session entry stays in the registry (counts against
    /// `MAX_SESSIONS`) so the slot ownership and the placed figures
    /// stick around until either:
    ///   - The same profile reconnects and adopts the ghost (PLAN
    ///     8.1.3 — adoption surface not yet wired).
    ///   - `GHOST_TIMEOUT` elapses since `ghosted_at` (caller sweeps
    ///     via `expire_ghosts_older_than`).
    ///   - A new session forces eviction for FIFO capacity.
    ///
    /// `None` for live sessions.
    pub ghosted_at: Option<Instant>,
    /// Events that arrived while this session was ghosted, waiting to
    /// be replayed when the same profile reconnects (PLAN 8.1.2).
    /// Bounded ring of `REPLAY_BUFFER_LIMIT`; oldest dropped on
    /// overflow. Empty for live sessions — they receive directly via
    /// the broadcast channel.
    pub replay_buffer: VecDeque<skylander_core::Event>,
    /// Next wall-clock instant at which the Kaos swap timer
    /// should fire for this session (PLAN 8.2b.2). `None` means
    /// "not scheduled" — either the session hasn't unlocked a
    /// Kaos-enabled profile yet, or the toggle is currently off.
    /// Preserved across ghost/reclaim so the same SessionId
    /// picks up its pending schedule on reconnect without a fresh
    /// 20-min warmup.
    pub kaos_next_fire_at: Option<Instant>,
    /// The browser whose seat this is. No two sessions share one.
    pub device: DeviceId,
    /// The socket that holds the session now.
    pub connection: Connection,
}

impl SessionState {
    fn new(
        device: DeviceId,
        connection: &Connection,
        profile_id: Option<String>,
        now: Instant,
    ) -> Self {
        Self {
            profile_id,
            created_at: now,
            ghosted_at: None,
            replay_buffer: VecDeque::new(),
            kaos_next_fire_at: None,
            device,
            connection: connection.clone(),
        }
    }

    /// Makes `connection` the socket that holds the session, live again if it
    /// was a ghost, and returns what the ghost had queued. The socket that
    /// held it is told.
    fn hand_to(&mut self, connection: &Connection) -> Vec<skylander_core::Event> {
        self.ghosted_at = None;
        self.connection.hand_to(connection);
        self.replay_buffer.drain(..).collect()
    }

    /// True when this session has been ghosted (WS dropped, slots
    /// kept). See [`SessionState::ghosted_at`] for lifecycle.
    pub fn is_ghost(&self) -> bool {
        self.ghosted_at.is_some()
    }
}

/// Outcome of registering a new WS connection via [`SessionRegistry::register`].
#[derive(Debug, Clone)]
pub enum RegistrationOutcome {
    /// Session slot was free; registered without touching anyone else.
    Admitted(SessionId),
    /// The device already had a seat (another socket of its own registered
    /// first), and the new socket holds it now.
    Resumed {
        session: SessionId,
        replay: Vec<skylander_core::Event>,
    },
    /// Both slots were full and we evicted the oldest session to make room.
    /// The caller must send `Event::TakenOver` to `evicted` and remove its
    /// WS task. Updates the registry's cooldown clock.
    ///
    /// `evicted_ghost_profile` is `Some(pid)` when the seat we took came
    /// from a ghosted session — that phone has no live WS to receive
    /// `TakenOver`, so the caller skips the broadcast and instead runs
    /// `clear_slots_for_profile(pid)` to drop its placed figures (PLAN
    /// 8.1.4). `None` for normal live-eviction.
    AdmittedByEvicting {
        session: SessionId,
        evicted: SessionId,
        evicted_ghost_profile: Option<String>,
    },
    /// Both slots were full and the forced-evict cooldown hasn't elapsed yet.
    /// Caller should close the WS with a `Retry-After`-style signal and not
    /// touch the existing sessions.
    RejectedByCooldown { retry_after: Duration },
}

pub struct SessionRegistry {
    sessions: RwLock<HashMap<SessionId, SessionState>>,
    last_forced_evict_at: RwLock<Option<Instant>>,
    next_id: std::sync::atomic::AtomicU64,
    /// When set, the next session registered adopts this profile_id as its
    /// unlock and the field clears itself. Used by the `test-hooks`
    /// `inject_profile` + `unlock_session` flow so tests can wire profile
    /// state before the phone's WS handshake. Also useful during
    /// eviction-then-reconnect flows to preserve intent across sessions
    /// (not currently exercised outside tests).
    pending_unlock: RwLock<Option<String>>,
}

impl Default for SessionRegistry {
    fn default() -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
            last_forced_evict_at: RwLock::new(None),
            next_id: std::sync::atomic::AtomicU64::new(1),
            pending_unlock: RwLock::new(None),
        }
    }
}

impl SessionRegistry {
    fn mint(&self) -> SessionId {
        let id = self
            .next_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        SessionId(id)
    }

    /// Give `device` a seat for `connection`, enforcing the 2-session FIFO cap and the
    /// forced-eviction cooldown. Test-only callers can drive the clock via
    /// [`Self::register_at`].
    pub async fn register(&self, device: DeviceId, connection: &Connection) -> RegistrationOutcome {
        self.register_at(device, connection, Instant::now()).await
    }

    /// Like [`Self::register`] but with a caller-supplied `now`. Used by
    /// tests to fast-forward the cooldown without real sleeping.
    pub async fn register_at(
        &self,
        device: DeviceId,
        connection: &Connection,
        now: Instant,
    ) -> RegistrationOutcome {
        let mut sessions = self.sessions.write().await;
        if let Some((sid, s)) = sessions.iter_mut().find(|(_, s)| s.device == device) {
            return RegistrationOutcome::Resumed {
                session: *sid,
                replay: s.hand_to(connection),
            };
        }
        if sessions.len() < MAX_SESSIONS {
            let sid = self.mint();
            let pending = self.pending_unlock.write().await.take();
            sessions.insert(sid, SessionState::new(device, connection, pending, now));
            return RegistrationOutcome::Admitted(sid);
        }

        // Both slots full — forced-eviction path. Check cooldown first.
        if let Some(last) = *self.last_forced_evict_at.read().await
            && let Some(remaining) =
                FORCED_EVICT_COOLDOWN.checked_sub(now.saturating_duration_since(last))
            && !remaining.is_zero()
        {
            return RegistrationOutcome::RejectedByCooldown {
                retry_after: remaining,
            };
        }

        // Pick the oldest session to evict.
        let evicted = sessions
            .iter()
            .min_by_key(|(_, s)| s.created_at)
            .map(|(sid, _)| *sid)
            .expect("len >= MAX_SESSIONS > 0");
        let evicted_state = sessions.remove(&evicted).expect("just located");
        // If the evicted seat was a ghost, surface its profile_id so
        // the caller can run `clear_slots_for_profile` — there's no
        // live WS to receive `TakenOver`. Live evictions return None
        // here; the caller broadcasts TakenOver as before. (PLAN 8.1.4)
        let evicted_ghost_profile = evicted_state
            .is_ghost()
            .then(|| evicted_state.profile_id.clone())
            .flatten();
        let sid = self.mint();
        let pending = self.pending_unlock.write().await.take();
        sessions.insert(sid, SessionState::new(device, connection, pending, now));
        drop(sessions);
        *self.last_forced_evict_at.write().await = Some(now);
        RegistrationOutcome::AdmittedByEvicting {
            session: sid,
            evicted,
            evicted_ghost_profile,
        }
    }

    /// Polite removal — WS connection closed on its own. Does NOT touch the
    /// cooldown clock; the freed seat can be filled immediately.
    pub async fn remove(&self, id: SessionId) {
        self.sessions.write().await.remove(&id);
    }

    /// Mark a session ghosted (PLAN 8.1) — WS dropped but the session
    /// stays in the registry so the user's placed figures survive a
    /// PWA-backgrounding / network blip. Returns the ghosted session's
    /// `profile_id` if it had one. The caller (WS exit path) uses the
    /// return value to decide what cleanup to defer.
    ///
    /// No-op if the session id isn't registered (already removed via
    /// `remove`, e.g. a forced eviction).
    pub async fn ghost(&self, id: SessionId, now: Instant) -> Option<String> {
        let mut map = self.sessions.write().await;
        match map.get_mut(&id) {
            Some(s) => {
                s.ghosted_at = Some(now);
                s.profile_id.clone()
            }
            None => None,
        }
    }

    /// Give `device` its own seat back on a new socket, ghost or not: a phone
    /// that slept can be back before anything noticed its old socket was gone.
    /// The id, profile and place in the FIFO stay, and the old socket is told
    /// it was replaced. Also returns what a ghost had queued.
    pub async fn take_over(
        &self,
        device: DeviceId,
        connection: &Connection,
    ) -> Option<(SessionId, Vec<skylander_core::Event>)> {
        let mut map = self.sessions.write().await;
        let (sid, s) = map.iter_mut().find(|(_, s)| s.device == device)?;
        Some((*sid, s.hand_to(connection)))
    }

    /// The seat `device` holds, a ghost's included: a phone that has just
    /// lost its socket still acts for its own profile until the ghost times
    /// out (OpenSpec BC.30). Found by the device alone.
    pub async fn seat_of(&self, device: DeviceId) -> Option<SessionId> {
        self.sessions
            .read()
            .await
            .iter()
            .find(|(_, s)| s.device == device)
            .map(|(sid, _)| *sid)
    }

    /// A socket is finished with its session: ghost it if it holds a profile,
    /// drop it if not. Does nothing when another socket has taken the session
    /// since, or it has been evicted. Returns the profile of a session ghosted.
    pub async fn release(
        &self,
        id: SessionId,
        connection: &Connection,
        now: Instant,
    ) -> Option<String> {
        let mut map = self.sessions.write().await;
        let s = map.get_mut(&id)?;
        if !s.connection.is(connection) {
            return None;
        }
        match s.profile_id.clone() {
            Some(pid) => {
                s.ghosted_at = Some(now);
                Some(pid)
            }
            None => {
                map.remove(&id);
                None
            }
        }
    }

    /// Find ghosted sessions whose `ghosted_at` is older than `timeout`
    /// (i.e. ready for hard eviction + slot cleanup). Removes them from
    /// the registry and returns their (session_id, profile_id) pairs so
    /// the caller can run `clear_slots_for_profile` on each. Live
    /// sessions are untouched. Caller schedules this on a tick — once
    /// per minute is plenty.
    ///
    /// Returns the freshly-evicted entries; entries without a profile_id
    /// (shouldn't happen via the ghost path but defensively handled)
    /// are still returned with `None` so the caller can log the case.
    pub async fn expire_ghosts_older_than(
        &self,
        timeout: Duration,
        now: Instant,
    ) -> Vec<(SessionId, Option<String>)> {
        let mut map = self.sessions.write().await;
        let expired: Vec<SessionId> = map
            .iter()
            .filter_map(|(sid, s)| {
                let g = s.ghosted_at?;
                let elapsed = now.saturating_duration_since(g);
                (elapsed >= timeout).then_some(*sid)
            })
            .collect();
        expired
            .into_iter()
            .map(|sid| {
                let s = map.remove(&sid).expect("just enumerated");
                (sid, s.profile_id)
            })
            .collect()
    }

    /// Push `event` into the replay buffer of every ghost session whose
    /// `profile_id` matches. Live sessions are skipped — they receive
    /// the same event via the broadcast channel directly. Bounded by
    /// `REPLAY_BUFFER_LIMIT`; the oldest entry is dropped to make room
    /// when the ring is full.
    ///
    /// Returns the number of ghost sessions whose buffer was touched
    /// (mostly for caller logging — typically 0 or 1, can be 2 if the
    /// same profile is somehow ghosted across multiple slots).
    pub async fn push_replay_for_profile(
        &self,
        profile_id: &str,
        event: &skylander_core::Event,
    ) -> usize {
        let mut map = self.sessions.write().await;
        let mut touched = 0usize;
        for s in map.values_mut() {
            if !s.is_ghost() || s.profile_id.as_deref() != Some(profile_id) {
                continue;
            }
            if s.replay_buffer.len() >= REPLAY_BUFFER_LIMIT {
                s.replay_buffer.pop_front();
            }
            s.replay_buffer.push_back(event.clone());
            touched += 1;
        }
        touched
    }

    /// Drain the replay buffer for a session. Used by the reclamation
    /// path (PLAN 8.1.3) — once the new WS connection has adopted a
    /// ghost, the events queued during the disconnect window are
    /// flushed in order to the freshly-connected client. Empty `Vec`
    /// for unknown ids OR for sessions whose buffer is empty.
    pub async fn drain_replay(&self, id: SessionId) -> Vec<skylander_core::Event> {
        let mut map = self.sessions.write().await;
        match map.get_mut(&id) {
            Some(s) => s.replay_buffer.drain(..).collect(),
            None => Vec::new(),
        }
    }

    /// Adopt a ghost session for the reconnecting phone (PLAN 8.1.3).
    /// Atomically: find the *oldest* ghost whose `profile_id` matches,
    /// clear its `ghosted_at` (back to live), drain its replay buffer,
    /// and return both. The same `SessionId` is preserved so the `placed_by`
    /// slot attribution from the pre-disconnect window keeps working. The seat
    /// becomes `device`'s: knowing a profile id doesn't prove this is the phone
    /// that left, so the one that did can no longer take it.
    ///
    /// Returns `None` if no ghost matches or `device` has a seat already; the WS handler should then
    /// fall through to the normal `register()` path. Concurrent
    /// claims for the same profile are serialised by the registry's
    /// write lock — first writer wins, second sees `None`.
    ///
    /// "Oldest first" is deliberate: if a profile has somehow ended up
    /// with multiple ghosts (rare — would need two simultaneous
    /// disconnects of the same profile across separate sessions), the
    /// one with the earliest `ghosted_at` is the most stale and worth
    /// adopting; the others time-out via the normal sweep.
    pub async fn claim_ghost(
        &self,
        device: DeviceId,
        connection: &Connection,
        profile_id: &str,
    ) -> Option<(SessionId, Vec<skylander_core::Event>)> {
        let mut map = self.sessions.write().await;
        if map.values().any(|s| s.device == device) {
            return None;
        }
        let sid = map
            .iter()
            .filter(|(_, s)| s.is_ghost() && s.profile_id.as_deref() == Some(profile_id))
            .min_by_key(|(_, s)| s.ghosted_at.expect("is_ghost guarantees Some"))
            .map(|(sid, _)| *sid)?;
        let s = map.get_mut(&sid).expect("just located");
        s.device = device;
        let replay = s.hand_to(connection);
        Some((sid, replay))
    }

    pub async fn get(&self, id: SessionId) -> Option<SessionState> {
        self.sessions.read().await.get(&id).cloned()
    }

    /// Blocks every registration and claim until the guard drops, so a test
    /// can look at a handshake that has gone no further.
    #[cfg(test)]
    pub(crate) async fn hold(&self) -> impl Drop + '_ {
        self.sessions.write().await
    }

    /// All currently-registered session ids. Useful for fan-out decisions.
    pub async fn all_ids(&self) -> Vec<SessionId> {
        self.sessions.read().await.keys().copied().collect()
    }

    pub async fn set_profile(&self, id: SessionId, profile_id: Option<String>) {
        let mut map = self.sessions.write().await;
        if let Some(s) = map.get_mut(&id) {
            s.profile_id = profile_id;
            // Unlock transition — clear any leftover Kaos schedule
            // from a prior unlock so the next kaos_enabled profile
            // starts a fresh 20-min warmup instead of inheriting
            // some stale fire-at from a profile switch.
            s.kaos_next_fire_at = None;
        }
    }

    /// Set or clear the next Kaos fire instant for this session
    /// (PLAN 8.2b.2). Passed through the registry so we don't need
    /// a separate lock around the schedule map. No-op if the session
    /// id isn't registered.
    pub async fn set_kaos_schedule(&self, id: SessionId, at: Option<Instant>) {
        let mut map = self.sessions.write().await;
        if let Some(s) = map.get_mut(&id) {
            s.kaos_next_fire_at = at;
        }
    }

    pub async fn profile_of(&self, id: SessionId) -> Option<String> {
        self.sessions
            .read()
            .await
            .get(&id)
            .and_then(|s| s.profile_id.clone())
    }

    /// Pre-seed the unlock that the *next* registered session will adopt.
    /// Intended for `test-hooks` flows; production code should route REST
    /// unlocks to a specific `SessionId`.
    pub async fn set_pending_unlock(&self, profile_id: Option<String>) {
        *self.pending_unlock.write().await = profile_id;
    }

    /// What is left of the cooldown the last forced eviction started.
    pub async fn forced_evict_cooldown_left(&self, now: Instant) -> Duration {
        self.last_forced_evict_at
            .read()
            .await
            .and_then(|at| FORCED_EVICT_COOLDOWN.checked_sub(now.saturating_duration_since(at)))
            .unwrap_or_default()
    }

    /// Clear the forced-eviction cooldown clock. Used by the `test-hooks`
    /// e2e suite to validate cooldown behaviour without real 60-second
    /// sleeps. Production code never calls this.
    pub async fn clear_forced_evict_cooldown(&self) {
        *self.last_forced_evict_at.write().await = None;
    }
}

// ---- Store: DB + argon2 + lockout ----------------------------------------

/// Thin wrapper over the sqlite pool with the PIN hashing helpers and all
/// profile CRUD. Construct once at startup via [`ProfileStore::open`].
#[derive(Clone)]
pub struct ProfileStore {
    pub pool: Pool<Sqlite>,
    pub lockouts: Arc<Lockouts>,
}

impl ProfileStore {
    pub async fn open(db_path: &Path) -> Result<Self> {
        let opts = SqliteConnectOptions::new()
            .filename(db_path)
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(opts)
            .await
            .with_context(|| format!("open sqlite at {}", db_path.display()))?;

        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .context("run migrations")?;

        Ok(Self {
            pool,
            lockouts: Arc::new(Lockouts::default()),
        })
    }

    /// In-memory pool for tests. Gated loosely (exposed for the
    /// `tests/profiles.rs` integration test) — no data-loss risk since
    /// callers must explicitly opt in.
    pub async fn open_in_memory() -> Result<Self> {
        let opts = SqliteConnectOptions::new()
            .in_memory(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await?;
        sqlx::migrate!("./migrations").run(&pool).await?;
        Ok(Self {
            pool,
            lockouts: Arc::new(Lockouts::default()),
        })
    }

    pub async fn list(&self) -> Result<Vec<ProfileRow>> {
        let rows = sqlx::query_as::<_, ProfileRow>(
            "SELECT id, display_name, pin_hash, color, created_at, kaos_enabled FROM profiles ORDER BY created_at ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn count(&self) -> Result<i64> {
        let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM profiles")
            .fetch_one(&self.pool)
            .await?;
        Ok(n)
    }

    /// Return `(figure_id, last_used_at_rfc3339)` for every row the given
    /// profile owns. Empty map when the profile has no usage yet.
    pub async fn fetch_usage(&self, profile_id: &str) -> Result<HashMap<String, String>> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT figure_id, last_used_at FROM figure_usage WHERE profile_id = ?1",
        )
        .bind(profile_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    /// Update `figure_usage.last_used_at` for this (profile_id, figure_id)
    /// pair. Creates the row on first use. Called from `load_slot` after a
    /// successful working-copy resolve (PLAN 3.11.2).
    pub async fn record_figure_usage(&self, profile_id: &str, figure_id: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO figure_usage (profile_id, figure_id, last_used_at) \
             VALUES (?1, ?2, ?3) \
             ON CONFLICT (profile_id, figure_id) \
             DO UPDATE SET last_used_at = excluded.last_used_at",
        )
        .bind(profile_id)
        .bind(figure_id)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Internal UPSERT for `sessions.last_portal_layout_json`. `layout` is
    /// `Some(json)` for save, `None` to NULL the column out (start-fresh
    /// path). The save and clear public APIs are thin wrappers; both
    /// fan into here so the SQL UPSERT lives in one place.
    async fn write_session_layout(&self, profile_id: &str, layout: Option<&str>) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO sessions (profile_id, last_portal_layout_json, updated_at) \
             VALUES (?1, ?2, ?3) \
             ON CONFLICT (profile_id) \
             DO UPDATE SET last_portal_layout_json = excluded.last_portal_layout_json, \
                           updated_at = excluded.updated_at",
        )
        .bind(profile_id)
        .bind(layout)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Read + write `sessions.last_portal_layout_json` for a profile. The
    /// layout is an opaque JSON blob (the 8-slot array, serialised via
    /// `serde_json`) — shape is enforced by the caller, not the DB.
    pub async fn save_portal_layout(&self, profile_id: &str, layout_json: &str) -> Result<()> {
        self.write_session_layout(profile_id, Some(layout_json))
            .await
    }

    pub async fn load_portal_layout(&self, profile_id: &str) -> Result<Option<String>> {
        let row: Option<(Option<String>,)> =
            sqlx::query_as("SELECT last_portal_layout_json FROM sessions WHERE profile_id = ?1")
                .bind(profile_id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.and_then(|(json,)| json))
    }

    /// Drop the saved layout for a profile so the next unlock won't fire
    /// `Event::ResumePrompt`. Used by the phone's "Start Fresh" handler
    /// (PLAN 4.20.x papercut) — the modal previously only dismissed
    /// itself client-side, leaving the server's saved layout intact, so
    /// every subsequent unlock re-offered the same resume. NULL-ing the
    /// JSON column makes `load_portal_layout` return `None` and the
    /// build_resume_prompt path bails before sending the event.
    pub async fn clear_portal_layout(&self, profile_id: &str) -> Result<()> {
        self.write_session_layout(profile_id, None).await
    }

    pub async fn get(&self, id: &str) -> Result<Option<ProfileRow>> {
        let row = sqlx::query_as::<_, ProfileRow>(
            "SELECT id, display_name, pin_hash, color, created_at, kaos_enabled FROM profiles WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }

    /// Create a profile. Returns the new id. Caller must have already
    /// enforced `count() < MAX_PROFILES`.
    pub async fn create(&self, display_name: &str, pin: &str, color: &str) -> Result<String> {
        validate_pin(pin)?;
        validate_name(display_name)?;
        validate_color(color)?;
        let id = ulid::Ulid::new().to_string();
        let hash = hash_pin(pin)?;
        let created_at = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO profiles (id, display_name, pin_hash, color, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .bind(&id)
        .bind(display_name)
        .bind(&hash)
        .bind(color)
        .bind(&created_at)
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    pub async fn delete(&self, id: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM profiles WHERE id = ?1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    /// PLAN 8.2b.1 — toggle a profile's Kaos opt-in. `true` arms the
    /// swap timer for this profile's sessions; `false` keeps it
    /// dormant. `Ok(false)` (no-op) is returned if the id doesn't
    /// match a profile.
    pub async fn set_kaos_enabled(&self, id: &str, enabled: bool) -> Result<bool> {
        let res = sqlx::query("UPDATE profiles SET kaos_enabled = ?1 WHERE id = ?2")
            .bind(enabled)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    /// `false` when there is no such profile.
    pub async fn reset_pin(&self, id: &str, new_pin: &str) -> Result<bool> {
        validate_pin(new_pin)?;
        let hash = hash_pin(new_pin)?;
        let res = sqlx::query("UPDATE profiles SET pin_hash = ?1 WHERE id = ?2")
            .bind(&hash)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    /// Verify a plaintext PIN against the stored hash. Does **not** consult
    /// or update the lockout — callers combine these so tests can drive the
    /// lockout with injected `Instant`s.
    pub async fn verify_pin(&self, id: &str, pin: &str) -> Result<bool> {
        let row = match self.get(id).await? {
            Some(r) => r,
            None => return Ok(false),
        };
        Ok(verify_hash(pin, &row.pin_hash))
    }

    // ---- Display-mode persistence (PLAN 4.20.x) ---------------------
    //
    // Per-game preferred display mode, captured after each successful
    // boot stabilises. Read on the next launch so the launcher can
    // pre-set Windows' primary display BEFORE spawning RPCS3 — keeps
    // the boot from triggering a display-mode flicker that would
    // mask egui-side animations.

    /// Look up the saved mode for a game serial. `None` if we've
    /// never captured a mode for this serial yet (first launch).
    pub async fn get_display_mode(
        &self,
        serial: &str,
    ) -> Result<Option<crate::display_mode::DisplayMode>> {
        let row: Option<(i64, i64, i64)> = sqlx::query_as(
            "SELECT width, height, refresh_hz FROM game_display_modes WHERE serial = ?1",
        )
        .bind(serial)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(w, h, r)| crate::display_mode::DisplayMode {
            width: w as u32,
            height: h as u32,
            refresh_hz: r as u32,
        }))
    }

    /// Save (or overwrite) the captured mode for a serial.
    pub async fn save_display_mode(
        &self,
        serial: &str,
        mode: crate::display_mode::DisplayMode,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO game_display_modes (serial, width, height, refresh_hz, captured_at) \
             VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT (serial) DO UPDATE SET \
                width = excluded.width, \
                height = excluded.height, \
                refresh_hz = excluded.refresh_hz, \
                captured_at = excluded.captured_at",
        )
        .bind(serial)
        .bind(mode.width as i64)
        .bind(mode.height as i64)
        .bind(mode.refresh_hz as i64)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

// ---- Argon2 helpers -------------------------------------------------------

pub fn hash_pin(pin: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(pin.as_bytes(), &salt)
        .map_err(|e| anyhow::anyhow!("argon2 hash: {e}"))?
        .to_string();
    Ok(hash)
}

pub fn verify_hash(pin: &str, hash: &str) -> bool {
    let parsed = match PasswordHash::new(hash) {
        Ok(p) => p,
        Err(_) => return false,
    };
    Argon2::default()
        .verify_password(pin.as_bytes(), &parsed)
        .is_ok()
}

// ---- Validators -----------------------------------------------------------

/// A value a profile can't have. The text is for whoever typed it.
#[derive(Debug)]
pub struct Invalid(pub &'static str);

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Invalid {}

fn validate_pin(pin: &str) -> Result<()> {
    if pin.len() != 4 || !pin.chars().all(|c| c.is_ascii_digit()) {
        return Err(Invalid("A PIN is 4 numbers. Try again.").into());
    }
    Ok(())
}

fn validate_name(name: &str) -> Result<()> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(Invalid("Type a name first.").into());
    }
    // Bytes: the phone's box stops at 16 characters, and 16 of a script that
    // takes three bytes each are too long here.
    if trimmed.len() > 32 {
        return Err(Invalid("That name is too long. Pick a shorter one.").into());
    }
    Ok(())
}

fn validate_color(color: &str) -> Result<()> {
    if !(color.starts_with('#')
        && (color.len() == 7 || color.len() == 4)
        && color[1..].chars().all(|c| c.is_ascii_hexdigit()))
    {
        return Err(Invalid("That color can't be used. Pick another one.").into());
    }
    Ok(())
}

// ---- Tests ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2_roundtrip() {
        let h = hash_pin("1234").unwrap();
        assert!(verify_hash("1234", &h));
        assert!(!verify_hash("1235", &h));
        assert!(!verify_hash("", &h));
    }

    #[test]
    fn argon2_distinct_hashes_same_pin() {
        // Two calls produce different hashes (salted) but both verify.
        let a = hash_pin("0000").unwrap();
        let b = hash_pin("0000").unwrap();
        assert_ne!(a, b);
        assert!(verify_hash("0000", &a));
        assert!(verify_hash("0000", &b));
    }

    #[tokio::test]
    async fn lockout_three_strikes_then_freeze() {
        let l = Lockouts::default();
        let t0 = Instant::now();

        assert_eq!(l.check("p", t0).await, LockoutCheck::Allowed);
        assert!(!l.record_failure("p", t0).await); // strike 1
        assert!(!l.record_failure("p", t0).await); // strike 2
        assert!(l.record_failure("p", t0).await); // strike 3 → lockout

        match l.check("p", t0).await {
            LockoutCheck::LockedOut { retry_after } => {
                assert!(retry_after <= LOCKOUT_DURATION);
                assert!(retry_after > Duration::from_millis(100));
            }
            other => panic!("expected lockout, got {other:?}"),
        }

        // Still locked partway through the window.
        assert!(matches!(
            l.check("p", t0 + Duration::from_secs(2)).await,
            LockoutCheck::LockedOut { .. }
        ));
        // Cleared once the window elapses.
        assert_eq!(
            l.check("p", t0 + LOCKOUT_DURATION + Duration::from_millis(1))
                .await,
            LockoutCheck::Allowed
        );
    }

    #[tokio::test]
    async fn lockout_success_clears_strikes() {
        let l = Lockouts::default();
        let t0 = Instant::now();
        l.record_failure("p", t0).await;
        l.record_failure("p", t0).await;
        l.record_success("p").await;
        // A third failure after success starts fresh — should NOT lock out.
        assert!(!l.record_failure("p", t0).await);
    }

    #[tokio::test]
    async fn crud_and_pin_verify() {
        let s = ProfileStore::open_in_memory().await.unwrap();
        assert_eq!(s.count().await.unwrap(), 0);
        let id = s.create("Alice", "1234", "#ff00aa").await.unwrap();
        assert_eq!(s.count().await.unwrap(), 1);
        assert!(s.verify_pin(&id, "1234").await.unwrap());
        assert!(!s.verify_pin(&id, "0000").await.unwrap());

        s.reset_pin(&id, "9999").await.unwrap();
        assert!(!s.verify_pin(&id, "1234").await.unwrap());
        assert!(s.verify_pin(&id, "9999").await.unwrap());

        assert!(s.delete(&id).await.unwrap());
        assert_eq!(s.count().await.unwrap(), 0);
    }

    #[tokio::test]
    async fn rejects_bad_pin_and_color() {
        let s = ProfileStore::open_in_memory().await.unwrap();
        assert!(s.create("A", "12", "#ffffff").await.is_err());
        assert!(s.create("A", "abcd", "#ffffff").await.is_err());
        assert!(s.create("A", "1234", "red").await.is_err());
        assert!(s.create("", "1234", "#ffffff").await.is_err());
    }

    // ---- SessionRegistry (3.10a) ----

    fn sid(outcome: &RegistrationOutcome) -> SessionId {
        match outcome {
            RegistrationOutcome::Admitted(s) => *s,
            RegistrationOutcome::AdmittedByEvicting { session, .. } => *session,
            RegistrationOutcome::Resumed { session, .. } => *session,
            RegistrationOutcome::RejectedByCooldown { .. } => {
                panic!("expected admission, got RejectedByCooldown")
            }
        }
    }

    #[tokio::test]
    async fn registry_admits_up_to_two_without_eviction() {
        let reg = SessionRegistry::default();
        let a = sid(&reg
            .register(DeviceId::random(), &Connection::default())
            .await);
        let b = sid(&reg
            .register(DeviceId::random(), &Connection::default())
            .await);
        assert_ne!(a, b);
        let ids = reg.all_ids().await;
        assert_eq!(ids.len(), 2);
    }

    #[tokio::test]
    async fn registry_third_connection_evicts_oldest() {
        let reg = SessionRegistry::default();
        let base = Instant::now();
        let a = sid(&reg
            .register_at(DeviceId::random(), &Connection::default(), base)
            .await);
        let b = sid(&reg
            .register_at(
                DeviceId::random(),
                &Connection::default(),
                base + Duration::from_secs(1),
            )
            .await);

        let outcome = reg
            .register_at(
                DeviceId::random(),
                &Connection::default(),
                base + Duration::from_secs(FORCED_EVICT_COOLDOWN.as_secs() + 2),
            )
            .await;
        match outcome {
            RegistrationOutcome::AdmittedByEvicting {
                session,
                evicted,
                evicted_ghost_profile,
            } => {
                assert_eq!(evicted, a, "oldest (a) should be evicted, not b");
                assert_ne!(session, a);
                assert_ne!(session, b);
                assert_eq!(
                    evicted_ghost_profile, None,
                    "evicting a live session reports None for the ghost-profile field",
                );
                let ids = reg.all_ids().await;
                assert!(ids.contains(&b));
                assert!(ids.contains(&session));
                assert!(!ids.contains(&a));
            }
            other => panic!("expected AdmittedByEvicting, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn registry_forced_eviction_triggers_cooldown() {
        let reg = SessionRegistry::default();
        let base = Instant::now();
        let _a = sid(&reg
            .register_at(DeviceId::random(), &Connection::default(), base)
            .await);
        let _b = sid(&reg
            .register_at(
                DeviceId::random(),
                &Connection::default(),
                base + Duration::from_secs(1),
            )
            .await);
        // Third — evicts a.
        let _c = sid(&reg
            .register_at(
                DeviceId::random(),
                &Connection::default(),
                base + Duration::from_secs(2),
            )
            .await);

        // Fourth immediately after: still 2 seats, and within cooldown → reject.
        let outcome = reg
            .register_at(
                DeviceId::random(),
                &Connection::default(),
                base + Duration::from_secs(3),
            )
            .await;
        match outcome {
            RegistrationOutcome::RejectedByCooldown { retry_after } => {
                assert!(retry_after.as_secs() > 50 && retry_after.as_secs() <= 60);
            }
            other => panic!("expected RejectedByCooldown, got {other:?}"),
        }

        // After the cooldown elapses, a fresh forced evict succeeds.
        let outcome = reg
            .register_at(
                DeviceId::random(),
                &Connection::default(),
                base + Duration::from_secs(2 + FORCED_EVICT_COOLDOWN.as_secs() + 1),
            )
            .await;
        assert!(matches!(
            outcome,
            RegistrationOutcome::AdmittedByEvicting { .. }
        ));
    }

    #[tokio::test]
    async fn registry_polite_disconnect_frees_seat_without_cooldown() {
        let reg = SessionRegistry::default();
        let base = Instant::now();
        let a = sid(&reg
            .register_at(DeviceId::random(), &Connection::default(), base)
            .await);
        let _b = sid(&reg
            .register_at(
                DeviceId::random(),
                &Connection::default(),
                base + Duration::from_secs(1),
            )
            .await);
        reg.remove(a).await;

        let outcome = reg
            .register_at(
                DeviceId::random(),
                &Connection::default(),
                base + Duration::from_secs(2),
            )
            .await;
        assert!(matches!(outcome, RegistrationOutcome::Admitted(_)));
    }

    #[tokio::test]
    async fn registry_set_profile_is_scoped_to_one_session() {
        let reg = SessionRegistry::default();
        let a = sid(&reg
            .register(DeviceId::random(), &Connection::default())
            .await);
        let b = sid(&reg
            .register(DeviceId::random(), &Connection::default())
            .await);
        reg.set_profile(a, Some("alpha".into())).await;
        assert_eq!(reg.profile_of(a).await.as_deref(), Some("alpha"));
        assert_eq!(reg.profile_of(b).await, None);
        reg.set_profile(a, None).await;
        assert_eq!(reg.profile_of(a).await, None);
    }

    #[tokio::test]
    async fn registry_pending_unlock_applies_to_next_session_only() {
        let reg = SessionRegistry::default();
        reg.set_pending_unlock(Some("alpha".into())).await;
        let a = sid(&reg
            .register(DeviceId::random(), &Connection::default())
            .await);
        let b = sid(&reg
            .register(DeviceId::random(), &Connection::default())
            .await);
        assert_eq!(reg.profile_of(a).await.as_deref(), Some("alpha"));
        assert_eq!(reg.profile_of(b).await, None);
    }
}
