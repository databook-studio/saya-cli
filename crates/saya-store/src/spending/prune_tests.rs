//! The two bounds of the record, at sizes a test can fill.
//!
//! Tidying up may fail: Windows removes no file that is still open.

use super::{SpendingBasis, SpendingDay, SpendingEntry, SpendingStore, rows};

fn entry(day: SpendingDay, chat: &str) -> SpendingEntry {
    SpendingEntry {
        day,
        chat: chat.to_owned(),
        call: "main",
        provider: "openai".into(),
        model: "m".into(),
        basis: SpendingBasis::Reported,
        input_tokens: 1,
        output_tokens: 1,
        micros: 1,
    }
}

async fn days(store: &SpendingStore) -> Vec<String> {
    sqlx::query_scalar("SELECT DISTINCT day FROM spending ORDER BY day")
        .fetch_all(&store.pool)
        .await
        .unwrap()
}

async fn filled(
    name: &str,
    days: &[SpendingDay],
    chats: u32,
) -> (std::path::PathBuf, SpendingStore) {
    let dir = std::env::temp_dir().join(format!("saya-spend-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = SpendingStore::open(&dir.join("spending.sqlite3"))
        .await
        .unwrap();
    for day in days {
        for chat in 0..chats {
            store
                .add(&entry(day.clone(), &format!("c{chat}")))
                .await
                .unwrap();
        }
    }
    (dir, store)
}

#[tokio::test]
async fn the_newest_days_stay_and_the_running_month_always() {
    let recorded: Vec<_> = (1..=5)
        .map(|month| SpendingDay::new(2026, month, 3))
        .chain((1..=4).map(|day| SpendingDay::new(2026, 6, day)))
        .collect();
    let (dir, store) = filled("days", &recorded, 1).await;
    rows::prune(&store.pool, "2026-06-01", 6, 1_000)
        .await
        .unwrap();
    assert_eq!(
        days(&store).await,
        [
            "2026-04-03",
            "2026-05-03",
            "2026-06-01",
            "2026-06-02",
            "2026-06-03",
            "2026-06-04"
        ]
    );
    rows::prune(&store.pool, "2026-06-01", 1, 1_000)
        .await
        .unwrap();
    assert_eq!(
        days(&store).await.len(),
        4,
        "the running month is kept whole"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn whole_days_go_until_the_rows_fit() {
    let recorded: Vec<_> = (1..=4)
        .map(|month| SpendingDay::new(2026, month, 3))
        .collect();
    let (dir, store) = filled("rows", &recorded, 10).await;
    rows::prune(&store.pool, "2026-05-01", 100, 25)
        .await
        .unwrap();
    assert_eq!(days(&store).await, ["2026-03-03", "2026-04-03"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_clock_that_jumped_ahead_once_costs_one_day_of_the_record() {
    let recorded = [
        SpendingDay::new(2026, 6, 1),
        SpendingDay::new(2026, 6, 2),
        SpendingDay::new(2031, 1, 1),
    ];
    let (dir, store) = filled("clock", &recorded, 1).await;
    // Pruned while the clock is wrong, and again once it is right.
    store.prune(&recorded[2]).await.unwrap();
    store.prune(&recorded[1]).await.unwrap();
    let totals = store.totals(&recorded[1], None).await.unwrap();
    assert_eq!((totals.day.micros(), totals.month.micros()), (1, 2));
    let _ = std::fs::remove_dir_all(dir);
}
