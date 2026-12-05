//! An unsupported host is refused before any project path is validated, so a
//! path the container mount rejects (a Windows drive letter) still gets the
//! platform message. Host-independent: the verdict is injected.

use std::{fs, time::Duration};

use saya_agent::CancellationToken;

use super::{
    NpmCheckAction, NpmCheckRequest, NpmCheckSource, NpmRuntimeError, npm_check, platform,
};

#[tokio::test]
async fn npm_check_refuses_an_unsupported_host_before_validating_the_project_path() {
    // A comma is rejected by the mount validation on every OS, like a drive colon.
    let root = std::env::temp_dir().join(format!("saya-order,{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir(&root).expect("test root");
    let project = crate::workspace::Workspace::open(&root).expect("project opens");
    let cancellation = CancellationToken::new();
    let source_sha256 = "a".repeat(64);
    let state_root = root.join("state");

    let result = npm_check::run_on(
        platform::check("windows", "x86_64"),
        NpmCheckRequest {
            state_root: &state_root,
            project: &project,
            source_sha256: &source_sha256,
            source: NpmCheckSource::OperatorProject,
            action: NpmCheckAction::TestCi,
            timeout: Duration::from_secs(30),
            cancellation: &cancellation,
        },
    )
    .await;

    assert!(
        matches!(result, Err(NpmRuntimeError::UnsupportedPlatform(_))),
        "{result:?}"
    );
    assert!(!state_root.exists(), "the refusal creates no state root");
    drop(project);
    fs::remove_dir_all(root).unwrap();
}
