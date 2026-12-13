//! The hat a figure wears, kept in guacamole's store (openspec AS.2106): the
//! migration that adds it on a family's database, the store's rules for it
//! and the progress path that carries it. Every database here is built in
//! the test.

use std::path::Path;

use guac_server::instances::Caps;
use guac_server::profiles::ProfileStore;
use guac_server::progress::{Drainer, ProgressSink, ProgressionSlot};
use skylander_core::FigureId;
use skylander_rpcs3_control::FigureProgress;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Pool, Sqlite};

const THIS: &str = "20261210000001_figure_hats.sql";
const ERUPTOR: &str = "000009-0000";
const TREE_REX: &str = "000070-0000";
/// Hat 065's word (its number and one).
const HAT_65: u32 = 66;
const HAT_52: u32 = 53;

/// The migrations a build before this one ran: every one older than it.
fn migrations_before(into: &Path) -> usize {
    std::fs::create_dir_all(into).unwrap();
    let ours = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let mut copied = 0;
    for entry in std::fs::read_dir(&ours).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if name < THIS {
            std::fs::copy(&path, into.join(name)).unwrap();
            copied += 1;
        }
    }
    copied
}

async fn pool_at(db: &Path) -> Pool<Sqlite> {
    let opts = SqliteConnectOptions::new()
        .filename(db)
        .create_if_missing(true)
        .foreign_keys(true);
    SqlitePoolOptions::new().connect_with(opts).await.unwrap()
}

/// Every table but `_sqlx_migrations` and the one this migration adds, each
/// row as JSON.
async fn dump(pool: &Pool<Sqlite>) -> Vec<(String, Vec<String>)> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' \
         AND name NOT LIKE '_sqlx%' AND name <> 'figure_hats' ORDER BY name",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut out = Vec::new();
    for t in tables {
        let rows: Vec<String> = sqlx::query_scalar(&format!(
            "SELECT json_array(*) FROM (SELECT * FROM \"{t}\") ORDER BY 1"
        ))
        .fetch_all(pool)
        .await
        .unwrap();
        out.push((t, rows));
    }
    out
}

fn store_on(pool: &Pool<Sqlite>) -> ProfileStore {
    ProfileStore {
        pool: pool.clone(),
        lockouts: Default::default(),
        placed_hats: Default::default(),
    }
}

/// A family's database from before the hat (five migrations, two profiles,
/// their figures, a story save, settings) comes through this build's
/// migration with every row whole and every figure bare; and a build from
/// before it then refuses the database, as sqlx's migrator refuses one
/// holding a migration it doesn't know.
#[tokio::test]
async fn a_database_at_five_migrations_comes_through_with_every_figure_bare() {
    let tmp = tempfile::tempdir().unwrap();
    let earlier = tmp.path().join("migrations");
    assert_eq!(migrations_before(&earlier), 5);
    let before = sqlx::migrate::Migrator::new(earlier).await.unwrap();
    let pool = pool_at(&tmp.path().join("db.sqlite")).await;
    before.run(&pool).await.unwrap();
    for q in [
        "INSERT INTO profiles (id, display_name, pin_hash, color, created_at) \
         VALUES ('a', 'Alice', 'x', '#000000', 'now'), ('b', 'Bob', 'y', '#ffffff', 'then')",
        "INSERT INTO sessions (profile_id, last_portal_layout_json, updated_at) \
         VALUES ('a', '[\"000009-0000\"]', 'now')",
        "INSERT INTO figure_usage (profile_id, figure_id, last_used_at) \
         VALUES ('a', '000009-0000', 'now'), ('b', '000009-0000', 'then')",
        "INSERT INTO figure_instances \
         (profile_id, figure_id, xp, gold, playtime_secs, generation, created_at, updated_at) \
         VALUES ('a', '000009-0000', 1000, 25, 61, 3, 'now', 'now'), \
                ('b', '000009-0000', 96500, 65000, 7200, 4, 'then', 'then'), \
                ('a', '000070-0000', 0, 0, 0, 5, 'now', 'now')",
        "UPDATE figure_generation SET last = 5",
        "INSERT INTO settings (key, value) VALUES ('port', '8765')",
        "INSERT INTO story_saves (profile_id, game, layout, data, created_at, updated_at) \
         VALUES ('a', 'BLUS30968', 'giants-v1', '{\"chapter\":2}', 'now', 'now')",
    ] {
        sqlx::query(q).execute(&pool).await.unwrap();
    }
    let was = dump(&pool).await;

    guac_server::setup::MIGRATOR.run(&pool).await.unwrap();

    assert_eq!(dump(&pool).await, was, "a row or a table moved");
    let hats: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM figure_hats")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(hats, 0, "every figure comes through bare");
    let s = store_on(&pool);
    let row = s.instances().read("b", ERUPTOR).await.unwrap().unwrap();
    assert_eq!(
        (row.progress.xp, row.progress.generation, row.hat),
        (96_500, 4, 0)
    );
    assert_eq!(s.saves().all("a", "BLUS30968").await.unwrap().len(), 1);
    // The counter carried on.
    let fresh = s.instances().fresh("b", TREE_REX).await.unwrap();
    assert_eq!((fresh.progress.generation, fresh.hat), (6, 0));

    // A build from before this one refuses the database now.
    let err = before.run(&pool).await.unwrap_err();
    assert!(
        matches!(
            err,
            sqlx::migrate::MigrateError::VersionMissing(20261210000001)
        ),
        "{err}"
    );

    // The way back: this migration's row deleted, that build starts; a hat
    // worn meanwhile stays, and this build runs the migration again over the
    // table harmlessly, the hat whole.
    let a = s.instances().read("a", ERUPTOR).await.unwrap().unwrap();
    s.instances()
        .write("a", ERUPTOR, a.progress, Some(HAT_65), false, Caps::NONE)
        .await
        .unwrap()
        .unwrap();
    sqlx::query("DELETE FROM _sqlx_migrations WHERE version = 20261210000001")
        .execute(&pool)
        .await
        .unwrap();
    before.run(&pool).await.unwrap();
    guac_server::setup::MIGRATOR.run(&pool).await.unwrap();
    let back = s.instances().read("a", ERUPTOR).await.unwrap().unwrap();
    assert_eq!((back.progress.xp, back.hat), (1_000, HAT_65));
    pool.close().await;
}

/// The store's rules for the hat: a fresh row bare; a write with a hat
/// sets it, one without keeps the row's; the phone's edit keeps it; a write
/// under an older generation drops it; a reset (the row deleted, made
/// fresh) is bare; two profiles' copies of one figure wear their own.
#[tokio::test]
async fn the_store_keeps_each_profiles_hat_under_the_generation_rule() {
    let s = ProfileStore::open_in_memory(&guac_server::setup::MIGRATOR)
        .await
        .unwrap();
    let alice = s.create("Alice", "1234", "#e63946").await.unwrap();
    let bob = s.create("Bob", "1234", "#457b9d").await.unwrap();
    let row = s.instances().fresh(&alice, ERUPTOR).await.unwrap();
    assert_eq!(row.hat, 0);
    let worn = s
        .instances()
        .write(
            &alice,
            ERUPTOR,
            row.progress,
            Some(HAT_65),
            false,
            Caps::NONE,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(worn.hat, HAT_65);
    let more = FigureProgress {
        xp: 40,
        ..row.progress
    };
    let kept = s
        .instances()
        .write(&alice, ERUPTOR, more, None, false, Caps::NONE)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((kept.progress.xp, kept.hat), (40, HAT_65));

    // Bob's copy of the figure is his own.
    let bobs = s.instances().fresh(&bob, ERUPTOR).await.unwrap();
    assert_eq!(bobs.hat, 0);
    s.instances()
        .write(
            &bob,
            ERUPTOR,
            bobs.progress,
            Some(HAT_52),
            false,
            Caps::NONE,
        )
        .await
        .unwrap()
        .unwrap();
    let read = |p: String| {
        let s = s.clone();
        async move { s.instances().read(&p, ERUPTOR).await.unwrap().unwrap().hat }
    };
    assert_eq!(
        (read(alice.clone()).await, read(bob.clone()).await),
        (HAT_65, HAT_52)
    );

    // The phone's edit keeps it; a write from before the edit is dropped.
    let edited = s
        .instances()
        .set(&alice, ERUPTOR, 1_000, 5, Caps::NONE)
        .await
        .unwrap();
    assert_eq!(edited.hat, HAT_65);
    let stale = s
        .instances()
        .write(&alice, ERUPTOR, row.progress, Some(0), false, Caps::NONE)
        .await
        .unwrap();
    assert_eq!(stale, None);
    assert_eq!(read(alice.clone()).await, HAT_65);

    // The reset: the row deleted and made fresh at the next placement, bare.
    assert!(s.instances().delete(&alice, ERUPTOR).await.unwrap());
    let again = s.instances().fresh(&alice, ERUPTOR).await.unwrap();
    assert_eq!(again.hat, 0);
    assert_eq!(read(bob.clone()).await, HAT_52);

    // A profile deleted takes its figures' hats with its rows.
    assert!(s.delete(&bob).await.unwrap());
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM figure_hats WHERE profile_id = ?1")
        .bind(&bob)
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

/// The progress path: a hat the TV sends reaches the row at the drain; a
/// later send without one (his figure put back, the hat not moved since)
/// keeps it, before the drain and after; a send without one leaves a word
/// the TV couldn't wear (a later game's) as it was; one under an older
/// generation is dropped.
#[tokio::test]
async fn the_drain_writes_a_moved_hat_and_leaves_an_unmoved_one() {
    let store = ProfileStore::open_in_memory(&guac_server::setup::MIGRATOR)
        .await
        .unwrap();
    let alice = store.create("Alice", "1234", "#e63946").await.unwrap();
    let row = store.instances().fresh(&alice, ERUPTOR).await.unwrap();
    let (tx, _rx) = tokio::sync::broadcast::channel(64);
    let sink = ProgressSink::new();
    let mut drainer = Drainer::new(sink.clone(), store.clone(), tx, ProgressionSlot::default());
    let eruptor = FigureId::new(ERUPTOR);
    let hat = |store: ProfileStore, p: String| async move {
        store
            .instances()
            .read(&p, ERUPTOR)
            .await
            .unwrap()
            .unwrap()
            .hat
    };

    // A yes, then his figure lifted and put back before the drain.
    sink.send(&alice, &eruptor, row.progress, Some(HAT_65));
    sink.send_final(&alice, &eruptor, row.progress, None);
    drainer.drain().await;
    assert_eq!(hat(store.clone(), alice.clone()).await, HAT_65);
    // A later send without one, after the drain.
    let more = FigureProgress {
        gold: 9,
        ..row.progress
    };
    sink.send(&alice, &eruptor, more, None);
    drainer.drain().await;
    assert_eq!(hat(store.clone(), alice.clone()).await, HAT_65);
    // Taken off: the scripts' 0 is a hat moved like any other.
    sink.send(&alice, &eruptor, more, Some(0));
    drainer.drain().await;
    assert_eq!(hat(store.clone(), alice.clone()).await, 0);

    // A word the disc has no hat for, left by a later game.
    sqlx::query("UPDATE figure_hats SET hat = 500")
        .execute(&store.pool)
        .await
        .unwrap();
    let gold = FigureProgress {
        gold: 10,
        ..row.progress
    };
    sink.send_final(&alice, &eruptor, gold, None);
    drainer.drain().await;
    let after = store
        .instances()
        .read(&alice, ERUPTOR)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((after.progress.gold, after.hat), (10, 500));

    // An edit since: what was sent before it is dropped, hat and all.
    store
        .instances()
        .set(&alice, ERUPTOR, 0, 0, Caps::NONE)
        .await
        .unwrap();
    sink.send(&alice, &eruptor, row.progress, Some(HAT_52));
    drainer.drain().await;
    assert_eq!(hat(store.clone(), alice.clone()).await, 500);
}

/// A placement notes the row's hat for the TV under its generation alone.
#[test]
fn a_placed_hat_is_read_under_its_own_generation() {
    let sink = ProgressSink::new();
    let hats = sink.placed_hats();
    hats.note("alice", ERUPTOR, HAT_65, 7);
    assert_eq!(sink.placed_hats().get("alice", ERUPTOR, 7), Some(HAT_65));
    assert_eq!(sink.placed_hats().get("alice", ERUPTOR, 8), None);
    assert_eq!(sink.placed_hats().get("bob", ERUPTOR, 7), None);
}

/// A hat the store won't take costs the hat alone: the experience and gold
/// sent with it are written, and the hat waits in the drainer for the next
/// drain, where it lands once the store takes it (the review of AS.2106).
#[tokio::test]
async fn a_hat_that_wont_write_never_costs_the_values_beside_it() {
    let tmp = tempfile::tempdir().unwrap();
    let store = ProfileStore::open(&tmp.path().join("db.sqlite"), &guac_server::setup::MIGRATOR)
        .await
        .unwrap();
    let alice = store.create("Alice", "1234", "#e63946").await.unwrap();
    let row = store.instances().fresh(&alice, ERUPTOR).await.unwrap();
    sqlx::query(
        "CREATE TRIGGER no_hats BEFORE INSERT ON figure_hats \
         BEGIN SELECT RAISE(ABORT, 'refused'); END",
    )
    .execute(&store.pool)
    .await
    .unwrap();
    let earned = FigureProgress {
        xp: 500,
        gold: 7,
        ..row.progress
    };
    let written = store
        .instances()
        .write(&alice, ERUPTOR, earned, Some(HAT_52), false, Caps::NONE)
        .await
        .unwrap()
        .expect("the values written");
    assert_eq!(
        (written.progress.xp, written.progress.gold, written.hat),
        (500, 7, 0)
    );

    let (tx, _rx) = tokio::sync::broadcast::channel(64);
    let sink = ProgressSink::new();
    let mut drainer = Drainer::new(sink.clone(), store.clone(), tx, ProgressionSlot::default());
    let eruptor = FigureId::new(ERUPTOR);
    let more = FigureProgress { xp: 900, ..earned };
    sink.send(&alice, &eruptor, more, Some(HAT_65));
    drainer.drain().await;
    let read = || async {
        store
            .instances()
            .read(&alice, ERUPTOR)
            .await
            .unwrap()
            .unwrap()
    };
    let now = read().await;
    assert_eq!((now.progress.xp, now.hat), (900, 0));
    sqlx::query("DROP TRIGGER no_hats")
        .execute(&store.pool)
        .await
        .unwrap();
    // A later send without a hat still carries the one waiting.
    let later = FigureProgress { xp: 950, ..more };
    sink.send(&alice, &eruptor, later, None);
    drainer.drain().await;
    let now = read().await;
    assert_eq!((now.progress.xp, now.hat), (950, HAT_65));
    store.pool.close().await;
}

/// The TV's send and the phone's edit of one figure at once, on a file
/// database: the edit's values stand whichever commits first, and the hat
/// stands only when the send was in before the edit (the edit keeps it).
#[tokio::test(flavor = "multi_thread")]
async fn the_phones_edit_wins_over_a_send_racing_it() {
    let tmp = tempfile::tempdir().unwrap();
    let store = ProfileStore::open(&tmp.path().join("db.sqlite"), &guac_server::setup::MIGRATOR)
        .await
        .unwrap();
    let alice = store.create("Alice", "1234", "#e63946").await.unwrap();
    for _ in 0..50 {
        let row = store.instances().fresh(&alice, ERUPTOR).await.unwrap();
        let sent = FigureProgress {
            xp: 777,
            gold: 77,
            ..row.progress
        };
        let (tv, phone) = (store.clone(), store.clone());
        let (a, b) = (alice.clone(), alice.clone());
        let tv = tokio::spawn(async move {
            tv.instances()
                .write(&a, ERUPTOR, sent, Some(HAT_52), false, Caps::NONE)
                .await
                .unwrap()
                .is_some()
        });
        let phone = tokio::spawn(async move {
            phone
                .instances()
                .set(&b, ERUPTOR, 1_000, 5, Caps::NONE)
                .await
        });
        let tv_wrote = tv.await.unwrap();
        phone.await.unwrap().unwrap();
        let now = store
            .instances()
            .read(&alice, ERUPTOR)
            .await
            .unwrap()
            .unwrap();
        assert_eq!((now.progress.xp, now.progress.gold), (1_000, 5));
        assert_eq!(now.hat, if tv_wrote { HAT_52 } else { 0 });
        assert!(store.instances().delete(&alice, ERUPTOR).await.unwrap());
    }
    store.pool.close().await;
}

/// A reset while the figure stands on the portal wearing a hat: what the TV
/// sends after it, under the old generation, never writes the hat back,
/// before the next placement or after it.
#[tokio::test]
async fn a_send_after_a_reset_never_puts_the_hat_back() {
    let store = ProfileStore::open_in_memory(&guac_server::setup::MIGRATOR)
        .await
        .unwrap();
    let alice = store.create("Alice", "1234", "#e63946").await.unwrap();
    let row = store.instances().fresh(&alice, ERUPTOR).await.unwrap();
    let (tx, _rx) = tokio::sync::broadcast::channel(64);
    let sink = ProgressSink::new();
    let mut drainer = Drainer::new(sink.clone(), store.clone(), tx, ProgressionSlot::default());
    let eruptor = FigureId::new(ERUPTOR);
    sink.send(&alice, &eruptor, row.progress, Some(HAT_65));
    drainer.drain().await;
    assert!(store.instances().delete(&alice, ERUPTOR).await.unwrap());
    let late = FigureProgress {
        xp: 12,
        ..row.progress
    };
    sink.send(&alice, &eruptor, late, Some(HAT_65));
    drainer.drain().await;
    assert_eq!(store.instances().read(&alice, ERUPTOR).await.unwrap(), None);
    let again = store.instances().fresh(&alice, ERUPTOR).await.unwrap();
    sink.send_final(&alice, &eruptor, late, Some(HAT_65));
    drainer.drain().await;
    let now = store
        .instances()
        .read(&alice, ERUPTOR)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (now.progress.xp, now.hat, now.progress.generation),
        (0, 0, again.progress.generation)
    );
}

/// A yes reaches the store with no flush, the drainer running as boot runs
/// it: within a second, so a TV killed a second after the yes keeps it.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_reaches_the_store_without_a_flush() {
    let tmp = tempfile::tempdir().unwrap();
    let store = ProfileStore::open(&tmp.path().join("db.sqlite"), &guac_server::setup::MIGRATOR)
        .await
        .unwrap();
    let alice = store.create("Alice", "1234", "#e63946").await.unwrap();
    let row = store.instances().fresh(&alice, ERUPTOR).await.unwrap();
    let (tx, _rx) = tokio::sync::broadcast::channel(64);
    let sink = ProgressSink::new();
    let _drainer = guac_server::progress::spawn_drainer(
        sink.clone(),
        store.clone(),
        tx,
        ProgressionSlot::default(),
    );
    let since = std::time::Instant::now();
    sink.send(&alice, &FigureId::new(ERUPTOR), row.progress, Some(HAT_52));
    while store
        .instances()
        .read(&alice, ERUPTOR)
        .await
        .unwrap()
        .unwrap()
        .hat
        != HAT_52
    {
        assert!(
            since.elapsed() < std::time::Duration::from_secs(1),
            "not in the store a second after the yes"
        );
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
}
