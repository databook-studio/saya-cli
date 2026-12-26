//! The spending record on disk: sums, several processes at once, a file from
//! another version, and what is not in it.
//!
//! Tidying up may fail: Windows removes no file that is still open.

use saya_store::{
    AuditStore, SpendingBasis, SpendingDay, SpendingEntry, SpendingStore, SqliteStateStore,
    StoreError,
};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "saya-spending-{label}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn today() -> SpendingDay {
    SpendingDay::new(2026, 12, 26)
}

fn call(basis: SpendingBasis, micros: u64) -> SpendingEntry {
    SpendingEntry {
        day: today(),
        chat: "chat-1".into(),
        call: "main",
        provider: "openai".into(),
        model: "m".into(),
        basis,
        input_tokens: 10,
        output_tokens: 5,
        micros,
    }
}

#[tokio::test]
async fn a_day_a_month_and_a_chat_add_up_apart() {
    let root = temp("sums");
    let store = SpendingStore::open(&root.join("spending.sqlite3"))
        .await
        .unwrap();
    store
        .add(&call(SpendingBasis::Reported, 100))
        .await
        .unwrap();
    store
        .add(&call(SpendingBasis::ListPrice, 30))
        .await
        .unwrap();
    store.add(&call(SpendingBasis::Unknown, 0)).await.unwrap();
    store
        .add(&SpendingEntry {
            day: SpendingDay::new(2026, 12, 1),
            ..call(SpendingBasis::Reported, 1_000)
        })
        .await
        .unwrap();
    store
        .add(&SpendingEntry {
            day: SpendingDay::new(2025, 12, 26),
            chat: "chat-2".into(),
            ..call(SpendingBasis::Reported, 50_000)
        })
        .await
        .unwrap();
    let totals = store.totals(&today(), Some("chat-1")).await.unwrap();
    assert_eq!(totals.day.micros(), 130);
    assert_eq!(totals.day.reported_micros, 100);
    assert_eq!(totals.day.estimated_micros, 30);
    assert_eq!((totals.day.calls, totals.day.unknown_calls), (3, 1));
    assert_eq!(
        totals.month.micros(),
        1_130,
        "last year's December is not it"
    );
    assert_eq!(totals.chat.micros(), 1_130);
    let unpriced = store.unpriced(&today(), 8).await.unwrap();
    assert_eq!(unpriced.len(), 1);
    assert_eq!((unpriced[0].model.as_str(), unpriced[0].calls), ("m", 1));
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn an_amount_out_of_all_measure_neither_wraps_nor_fails() {
    let root = temp("huge");
    let store = SpendingStore::open(&root.join("spending.sqlite3"))
        .await
        .unwrap();
    let huge = SpendingEntry {
        input_tokens: u64::MAX,
        output_tokens: u64::MAX,
        ..call(SpendingBasis::Reported, u64::MAX)
    };
    for _ in 0..3 {
        store.add(&huge).await.unwrap();
    }
    let totals = store.totals(&today(), Some("chat-1")).await.unwrap();
    assert!(totals.month.micros() >= 1_000_000_000);
    assert_eq!(totals.day.calls, 3);
    let _ = std::fs::remove_dir_all(root);
}

/// The bytes of the record and what SQLite keeps beside it.
fn holds(path: &std::path::Path, text: &str) -> bool {
    ["", "-wal", "-shm"].iter().any(|suffix| {
        let file = saya_store::state_sidecar_path(path, suffix);
        let bytes = std::fs::read(file).unwrap_or_default();
        bytes.windows(text.len()).any(|at| at == text.as_bytes())
    })
}

#[tokio::test]
async fn a_deleted_chat_leaves_its_amounts_and_not_its_id() {
    let root = temp("forget");
    let path = root.join("spending.sqlite3");
    let store = SpendingStore::open(&path).await.unwrap();
    let of = |chat: &str, micros| SpendingEntry {
        chat: chat.into(),
        ..call(SpendingBasis::Reported, micros)
    };
    let unknown = SpendingEntry {
        chat: "chat-gone".into(),
        ..call(SpendingBasis::Unknown, 0)
    };
    for entry in [
        of("chat-gone", 100),
        of("chat-too", 20),
        of("", 3),
        of("stays", 7),
    ] {
        store.add(&entry).await.unwrap();
    }
    store.add(&unknown).await.unwrap();
    let before = store.totals(&today(), None).await.unwrap();
    let gone = ["chat-gone".to_owned(), "chat-too".to_owned()];
    store.forget(&gone).await.unwrap();
    // Again, as a delete that was interrupted does.
    store.forget(&gone).await.unwrap();
    let after = store.totals(&today(), Some("chat-gone")).await.unwrap();
    assert_eq!((after.day, after.month), (before.day, before.month));
    assert_eq!(after.chat, Default::default());
    let kept = store.totals(&today(), Some("stays")).await.unwrap();
    assert_eq!(kept.chat.micros(), 7);
    let merged = store.totals(&today(), Some("")).await.unwrap();
    assert_eq!((merged.chat.micros(), merged.chat.calls), (123, 4));
    assert!(!holds(&path, "chat-gone") && !holds(&path, "chat-too"));
    assert!(holds(&path, "stays"));
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_call_that_ends_after_its_chat_was_deleted_does_not_bring_the_id_back() {
    let root = temp("late");
    let path = root.join("spending.sqlite3");
    let store = SpendingStore::open(&path).await.unwrap();
    // The call is another process's: it knows nothing of the delete.
    let other = SpendingStore::open(&path).await.unwrap();
    store.forget(&["chat-1".to_owned()]).await.unwrap();
    other.add(&call(SpendingBasis::Reported, 5)).await.unwrap();
    let totals = store.totals(&today(), Some("chat-1")).await.unwrap();
    assert_eq!((totals.day.micros(), totals.chat.micros()), (5, 0));
    assert!(!holds(&path, "chat-1"));
    // A person who gives a new chat the same name has a chat that counts.
    store.opened("chat-1").await.unwrap();
    other.add(&call(SpendingBasis::Reported, 6)).await.unwrap();
    let totals = store.totals(&today(), Some("chat-1")).await.unwrap();
    assert_eq!(totals.chat.micros(), 6);
    let _ = std::fs::remove_dir_all(root);
}

const CHILD: &str = "SAYA_TEST_SPENDING_CHILD";
const CALLS: u64 = 40;

/// What the child processes of the next test run; alone it does nothing.
#[tokio::test]
async fn one_of_several_spending_processes() {
    let Some(path) = std::env::var_os(CHILD) else {
        return;
    };
    let store = SpendingStore::open(&PathBuf::from(path)).await.unwrap();
    for _ in 0..CALLS {
        store.add(&call(SpendingBasis::Reported, 7)).await.unwrap();
    }
    store.close().await;
}

#[tokio::test]
async fn processes_that_spend_at_once_lose_no_entry() {
    let root = temp("processes");
    let path = root.join("spending.sqlite3");
    // They also race to create the file.
    let children: Vec<_> = (0..4)
        .map(|_| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "one_of_several_spending_processes"])
                .env(CHILD, &path)
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    let store = SpendingStore::open(&path).await.unwrap();
    let totals = store.totals(&today(), Some("chat-1")).await.unwrap();
    assert_eq!(totals.day.calls, 4 * CALLS);
    assert_eq!(totals.day.micros(), 4 * CALLS * 7);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn an_older_installation_gains_the_record_and_its_state_store_is_left_alone() {
    let root = temp("upgrade");
    let state = root.join("state.sqlite3");
    let old = SqliteStateStore::new(&state);
    old.recent_audit(1).await.unwrap();
    old.close().await;
    let before = std::fs::read(&state).unwrap();
    let store = SpendingStore::open(&root.join("spending.sqlite3"))
        .await
        .unwrap();
    store.add(&call(SpendingBasis::Local, 0)).await.unwrap();
    assert_eq!(std::fs::read(&state).unwrap(), before);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_record_of_a_newer_version_or_no_record_at_all_is_refused_and_kept() {
    let root = temp("newer");
    let path = root.join("spending.sqlite3");
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true);
    let newer = sqlx::SqlitePool::connect_with(options).await.unwrap();
    sqlx::query("PRAGMA user_version = 99")
        .execute(&newer)
        .await
        .unwrap();
    newer.close().await;
    let refused = SpendingStore::open(&path).await.err();
    assert_eq!(refused, Some(StoreError::VersionUnsupported));
    let broken = root.join("broken.sqlite3");
    std::fs::write(&broken, "not a database, but long enough to be read as one").unwrap();
    assert_eq!(
        SpendingStore::open(&broken).await.err(),
        Some(StoreError::OpenFailed)
    );
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(unix)]
#[tokio::test]
async fn only_the_owner_can_read_the_record() {
    use std::os::unix::fs::PermissionsExt;
    let root = temp("mode");
    let path = root.join("spending.sqlite3");
    let store = SpendingStore::open(&path).await.unwrap();
    store.add(&call(SpendingBasis::Reported, 1)).await.unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let _ = std::fs::remove_dir_all(root);
}

/// For a record that was made again: what is missing comes back once, and what
/// is there is not counted twice.
#[tokio::test]
async fn a_row_can_be_brought_up_to_its_sums_without_counting_twice() {
    let root = temp("at-least");
    let store = SpendingStore::open(&root.join("spending.sqlite3"))
        .await
        .unwrap();
    let own = call(SpendingBasis::Reported, 300);
    for _ in 0..2 {
        store.at_least(&own, 3).await.unwrap();
    }
    let unknown = call(SpendingBasis::Unknown, 0);
    store.at_least(&unknown, 2).await.unwrap();
    store.add(&call(SpendingBasis::Reported, 50)).await.unwrap();
    store.at_least(&own, 3).await.unwrap();
    let sum = store.totals(&today(), Some("chat-1")).await.unwrap().chat;
    assert_eq!((sum.calls, sum.unknown_calls), (6, 2));
    assert_eq!(sum.reported_micros, 350);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn an_id_is_idle_once_it_has_cost_nothing_for_two_days() {
    let root = temp("idle");
    let store = SpendingStore::open(&root.join("spending.sqlite3"))
        .await
        .unwrap();
    for (chat, days) in [
        ("old", vec![1]),
        ("yesterday", vec![25]),
        ("back", vec![2, 26]),
    ] {
        for day in days {
            let entry = SpendingEntry {
                day: SpendingDay::new(2026, 12, day),
                chat: chat.into(),
                ..call(SpendingBasis::Reported, 1)
            };
            store.add(&entry).await.unwrap();
        }
    }
    assert_eq!(store.idle(&today(), 10).await.unwrap(), ["old"]);
    let first = SpendingDay::new(2027, 1, 1);
    let then = store.idle(&first, 10).await.unwrap();
    assert_eq!(then, ["old", "yesterday", "back"], "across the year");
    let _ = std::fs::remove_dir_all(root);
}
