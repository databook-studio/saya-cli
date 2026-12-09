//! An old run is read, never continued: `list` and `show` still answer for a
//! run on disk, `resume` and `cancel` refuse in one line that says how to
//! start the goal as a job, and none of it creates a run directory.

use super::{lock_env, restore_runs_dir, runtime_at, seed_run, set_runs_dir, store_at, temp_root};
use saya_cli::{
    RenderFormat, RunCommand, capture_output_start, capture_output_take, run_management,
};
use std::fs;

async fn manage(
    command: RunCommand,
    runtime: &saya_cli::RuntimeConfig,
    store: &saya_store::SqliteStateStore,
) -> (i32, String, String) {
    capture_output_start();
    let code = run_management(command, runtime, RenderFormat::Text, store)
        .await
        .unwrap();
    let (out, err) = capture_output_take();
    (code, out, err)
}

#[tokio::test]
async fn an_old_run_is_listed_and_shown_but_not_resumed_or_cancelled() {
    let _env = lock_env().await;
    let root = temp_root("old-runs");
    unsafe { set_runs_dir(&root.join("runs")) };
    let runtime = runtime_at(&root);
    let store = store_at(&root).await;
    seed_run(&root, &store, "r-old", &super::seeded_events()).await;
    let before: Vec<_> = fs::read_dir(root.join("runs")).unwrap().collect();

    let (code, out, _) = manage(RunCommand::List, &runtime, &store).await;
    assert_eq!(code, 0);
    assert!(out.contains("r-old"), "the old run is listed: {out}");
    let show = RunCommand::Show {
        run_id: "r-old".into(),
    };
    let (code, out, _) = manage(show, &runtime, &store).await;
    assert_eq!(code, 0);
    assert!(out.contains("the seeded run's goal"), "{out}");

    let resume = RunCommand::Resume {
        run_id: "r-old".into(),
        retry_incomplete: false,
    };
    let cancel = RunCommand::Cancel {
        run_id: "r-old".into(),
    };
    for refused in [resume, cancel] {
        let (code, _, err) = manage(refused, &runtime, &store).await;
        assert_eq!(code, 2, "stderr: {err}");
        assert!(
            err.contains("read but not resumed") && err.contains("as a job"),
            "{err}"
        );
        assert_eq!(err.trim().lines().count(), 1, "one line: {err}");
    }
    let after: Vec<_> = fs::read_dir(root.join("runs")).unwrap().collect();
    assert_eq!(before.len(), after.len(), "no run directory is created");

    unsafe { restore_runs_dir(None) };
    let _ = fs::remove_dir_all(root);
}
