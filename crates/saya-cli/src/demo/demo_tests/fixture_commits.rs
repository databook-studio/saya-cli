/// The fixture is written in one transaction. Per-row autocommit made a
/// build cost ~1,200 synced commits, which timed out on slow-flush
/// filesystems; the commit count is the platform-independent proof.
#[tokio::test]
async fn fixture_is_written_in_one_commit() {
    use sqlx::{Connection, SqliteConnection};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let dir = temp_demo_dir("one-commit");
    fs::create_dir_all(&dir).unwrap();
    let options = SqliteConnectOptions::new()
        .filename(fixture::db_path(&dir))
        .create_if_missing(true);
    let mut connection = SqliteConnection::connect_with(&options).await.unwrap();
    static COMMITS: AtomicUsize = AtomicUsize::new(0);
    COMMITS.store(0, Ordering::SeqCst);
    connection.lock_handle().await.unwrap().set_commit_hook(|| {
        COMMITS.fetch_add(1, Ordering::SeqCst);
        true
    });
    super::populate::write_schema_and_rows(&mut connection)
        .await
        .unwrap();
    assert_eq!(
        COMMITS.load(Ordering::SeqCst),
        1,
        "schema and every row commit exactly once"
    );
    connection.close().await.unwrap();
    let _ = fs::remove_dir_all(&dir);
}
