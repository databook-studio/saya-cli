//! The record as a process holds it: shared, and kept when it cannot be saved.
//!
//! Tidying up may fail: Windows removes no file that is still open.

use super::*;
use crate::spending::test_support::scratch;
use saya_store::SpendingBasis;

fn day() -> SpendingDay {
    SpendingDay::new(2026, 12, 26)
}

fn call(micros: u64) -> SpendingEntry {
    SpendingEntry {
        day: day(),
        chat: "c".into(),
        call: "main",
        provider: "p".into(),
        model: "m".into(),
        basis: SpendingBasis::Reported,
        input_tokens: 1,
        output_tokens: 1,
        micros,
    }
}

#[test]
fn every_configuration_that_names_a_file_shares_its_ledger() {
    let root = scratch("shared");
    let path = root.join("spending.sqlite3");
    shared(&path).set_chat_limit("c", 5);
    assert_eq!(shared(&path).chat_limit("c"), Some(5));
    assert!(!path.exists(), "nothing is opened before a call needs it");
}

/// The place for the file is a folder, as a stand-in for a disk that refuses:
/// nothing can be written, everything still counts, and it is said.
#[tokio::test]
async fn calls_that_cannot_be_saved_still_count_and_are_saved_later() {
    let root = scratch("unsaved");
    let path = root.join("spending.sqlite3");
    std::fs::create_dir(&path).unwrap();
    let ledger = shared(&path);
    let answer = ledger.add(call(70)).await;
    assert_eq!(answer.trouble, Some(Trouble::Unsaved));
    let answer = ledger.add(call(30)).await;
    assert_eq!(answer.totals.day.micros(), 100);
    assert_eq!(answer.totals.chat.micros(), 100);
    assert_eq!(answer.totals.month.calls, 2);
    let tomorrow = SpendingDay::new(2026, 12, 27);
    let next = ledger.totals(tomorrow, Some("c")).await;
    assert_eq!(
        (next.totals.day.micros(), next.totals.month.micros()),
        (0, 100)
    );

    std::fs::remove_dir(&path).unwrap();
    // As the program ends, or with the next call once the pause is over.
    settle_all(Duration::from_secs(5));
    let answer = ledger.totals(day(), Some("c")).await;
    assert_eq!(answer.trouble, None);
    assert_eq!(answer.totals.day.micros(), 100);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_newer_record_is_left_alone_and_said() {
    let root = scratch("newer");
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
    let ledger = shared(&path);
    let answer = ledger.add(call(9)).await;
    assert_eq!(answer.trouble, Some(Trouble::Newer));
    assert_eq!(answer.totals.day.micros(), 9);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_call_nobody_waits_for_is_written() {
    let root = scratch("detached");
    let ledger = shared(&root.join("spending.sqlite3"));
    ledger.add_detached(call(4), |_| ());
    assert_eq!(ledger.read(day(), Some("c")).totals.chat.micros(), 4);
    let _ = std::fs::remove_dir_all(root);
}

/// A title still being asked for, or a helper cut by the close, ends after the
/// delete: the amount counts, the id does not return.
#[tokio::test]
async fn a_call_in_flight_when_its_chat_is_deleted_counts_without_its_id() {
    let root = scratch("in-flight");
    let path = root.join("spending.sqlite3");
    let ledger = shared(&path);
    ledger.add(call(10)).await;
    assert!(crate::spending::forget_chats(&path, &["c".to_owned()]));
    ledger.add_detached(call(5), |_| ());
    let answer = ledger.add(call(1)).await;
    assert_eq!(answer.totals.day.micros(), 16);
    assert_eq!(ledger.read(day(), Some("c")).totals.chat.micros(), 0);
    let _ = std::fs::remove_dir_all(root);
}

/// Calls held in memory name the chat as well, and lose it as well.
#[tokio::test]
async fn a_delete_that_cannot_reach_the_file_says_so_and_works_later() {
    let root = scratch("forget-later");
    let path = root.join("spending.sqlite3");
    std::fs::create_dir(&path).unwrap();
    let ledger = shared(&path);
    ledger.add(call(10)).await;
    assert!(!ledger.forget(&["c".to_owned()]));
    std::fs::remove_dir(&path).unwrap();
    settle_all(Duration::from_secs(5));
    assert!(ledger.forget(&["c".to_owned()]));
    let answer = ledger.read(day(), Some("c"));
    assert_eq!(answer.totals.chat.micros(), 0);
    assert_eq!(answer.totals.day.micros(), 10);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_delete_where_nothing_was_ever_spent_makes_no_record() {
    let root = scratch("no-record");
    let path = root.join("spending.sqlite3");
    assert!(crate::spending::forget_chats(&path, &["c".to_owned()]));
    assert!(!path.exists());
}

/// The file is deleted under two programs that spend: each notices, makes it or
/// finds it made, and puts back what it spent, once.
#[cfg(unix)]
#[tokio::test]
async fn a_record_deleted_while_two_programs_run_is_made_again_with_what_both_spent() {
    let root = scratch("deleted");
    let path = root.join("spending.sqlite3");
    let program = || Ledger::new(Some(path.clone()), |_| Vec::new());
    let (first, second) = (program(), program());
    let of = |chat: &str, micros| SpendingEntry {
        chat: chat.into(),
        ..call(micros)
    };
    first.add(of("a", 100)).await;
    first.add(of("a", 20)).await;
    let before = second.add(of("b", 3)).await;
    assert_eq!((before.totals.day.micros(), before.trouble), (123, None));
    for _ in 0..2 {
        for suffix in ["", "-wal", "-shm"] {
            let file = saya_store::state_sidecar_path(&path, suffix);
            let _ = std::fs::remove_file(file);
        }
        let answer = first.totals(day(), Some("a")).await;
        assert!(path.exists());
        assert_eq!(answer.trouble, Some(Trouble::Remade));
        assert_eq!(answer.totals.chat.calls, 2);
        assert_eq!(answer.totals.day.micros(), 120);
        let answer = second.totals(day(), Some("b")).await;
        assert_eq!(answer.trouble, Some(Trouble::Remade));
        assert_eq!(answer.totals.day.micros(), 123);
    }
    let answer = first.add(of("a", 1)).await;
    assert_eq!(answer.totals.day.micros(), 124);
    let read = second.read(day(), Some("a")).totals;
    assert_eq!((read.chat.micros(), read.day.micros()), (121, 124));
    let _ = std::fs::remove_dir_all(root);
}

/// A chat deleted before the record was: its id does not come back with it.
#[cfg(unix)]
#[tokio::test]
async fn a_deleted_chat_is_not_named_in_a_record_that_is_made_again() {
    let root = scratch("deleted-chat");
    let path = root.join("spending.sqlite3");
    let ledger = shared(&path);
    ledger.add(call(10)).await;
    assert!(ledger.forget(&["c".to_owned()]));
    std::fs::remove_file(&path).unwrap();
    let answer = ledger.totals(day(), Some("c")).await;
    assert_eq!(answer.totals.chat.calls, 0);
    assert_eq!(answer.totals.day.micros(), 10);
    let _ = std::fs::remove_dir_all(root);
}

/// What an older version deletes keeps its id here. It is taken out with the
/// day's first call, once it has been idle; what it cost stays.
#[tokio::test]
async fn an_id_that_names_nothing_any_more_is_taken_out() {
    let root = scratch("left");
    let path = root.join("spending.sqlite3");
    let store = saya_store::SpendingStore::open(&path).await.unwrap();
    for (chat, date) in [("gone-old", 10), ("kept-old", 10), ("gone-new", 25)] {
        let entry = SpendingEntry {
            day: SpendingDay::new(2026, 12, date),
            chat: chat.into(),
            ..call(5)
        };
        store.add(&entry).await.unwrap();
    }
    let ledger = Ledger::new(Some(path), |mut ids| {
        ids.retain(|id| id.starts_with("gone"));
        ids
    });
    ledger.add(call(1)).await;
    let calls = |chat: &str| ledger.read(day(), Some(chat)).totals.chat.calls;
    assert_eq!(["gone-old", "kept-old", "gone-new"].map(calls), [0, 1, 1]);
    assert_eq!(ledger.read(day(), None).totals.month.micros(), 16);
    let _ = std::fs::remove_dir_all(root);
}

/// A refusal that is about one call and lasts, made here by a trigger: the calls
/// after it are saved, it still counts, and it is still said.
#[tokio::test]
async fn a_call_the_record_refuses_for_good_holds_up_no_other() {
    let root = scratch("refused");
    let path = root.join("spending.sqlite3");
    let store = saya_store::SpendingStore::open(&path).await.unwrap();
    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(&path);
    let other = sqlx::SqlitePool::connect_with(options).await.unwrap();
    sqlx::query(
        "CREATE TRIGGER refuse BEFORE INSERT ON spending WHEN NEW.model = 'refused' \
         BEGIN SELECT RAISE(ABORT, 'no'); END",
    )
    .execute(&other)
    .await
    .unwrap();
    let ledger = shared(&path);
    // More of them than one pass puts up with.
    for _ in 0..12 {
        let refused = SpendingEntry {
            model: "refused".into(),
            ..call(100)
        };
        ledger.add_detached(refused, |_| ());
    }
    for _ in 0..5 {
        ledger.add(call(1)).await;
    }
    let answer = ledger.add(call(1)).await;
    assert_eq!(answer.trouble, Some(Trouble::Unsaved));
    assert_eq!(answer.totals.day.micros(), 1_206);
    let saved = store.totals(&day(), Some("c")).await.unwrap();
    assert_eq!(saved.day.micros(), 6, "every other call is on the disk");
    let _ = std::fs::remove_dir_all(root);
}
