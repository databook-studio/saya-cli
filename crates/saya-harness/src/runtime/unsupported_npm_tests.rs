//! On a host the managed Node runtime does not support, the npm entry points
//! refuse by naming the platform before any fetch, check, or state access.
//! Supported hosts cannot reach this order, so only other hosts run these.

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use saya_agent::CancellationToken;

use crate::{
    fetch::{FetchRequest, FetchTransport, FetchTransportError, WireResponse},
    runtime::{
        NpmCheckAction, NpmCheckRequest, NpmCheckSource, NpmInstallConsent, NpmRuntimeError,
        install_npm_inputs, run_npm_check,
    },
};

const MANIFEST: &str = r#"{"name":"unsupported-host","version":"1.0.0"}"#;
const LOCK: &str = r#"{"name":"unsupported-host","version":"1.0.0","lockfileVersion":3,"requires":true,"packages":{"":{"name":"unsupported-host","version":"1.0.0"}}}"#;

/// Fails the test if the refusal does not come before any request.
struct NeverFetch;

#[async_trait::async_trait]
impl FetchTransport for NeverFetch {
    async fn resolve(&self, _host: &str) -> Result<Vec<std::net::IpAddr>, FetchTransportError> {
        panic!("an unsupported host must refuse before resolving");
    }

    async fn get(&self, _request: FetchRequest) -> Result<WireResponse, FetchTransportError> {
        panic!("an unsupported host must refuse before fetching");
    }
}

fn project(case: &str) -> (PathBuf, crate::workspace::Workspace) {
    let root = std::env::temp_dir().join(format!("saya-unsupported-{case}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir(&root).expect("test root");
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).expect("private mode");
    let root = fs::canonicalize(root).expect("test root canonicalizes");
    fs::write(root.join("package.json"), MANIFEST).unwrap();
    fs::write(root.join("package-lock.json"), LOCK).unwrap();
    let workspace = crate::workspace::Workspace::open(&root).expect("test project opens");
    (root, workspace)
}

#[tokio::test]
async fn npm_install_refuses_the_platform_before_fetching_or_opening_state() {
    let (root, workspace) = project("install");
    let state_root = root.join("state");

    let result = install_npm_inputs(
        &state_root,
        &workspace,
        Some(NpmInstallConsent::Granted),
        &NeverFetch,
        &CancellationToken::new(),
    )
    .await;

    assert!(
        matches!(result, Err(NpmRuntimeError::UnsupportedPlatform(_))),
        "{result:?}"
    );
    assert!(!state_root.exists(), "the refusal creates no state root");
    drop(workspace);
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn npm_check_refuses_the_platform_before_running_or_opening_state() {
    let (root, workspace) = project("check");
    let state_root = root.join("state");
    let cancellation = CancellationToken::new();
    let source_sha256 = "a".repeat(64);

    let result = run_npm_check(NpmCheckRequest {
        state_root: &state_root,
        project: &workspace,
        source_sha256: &source_sha256,
        source: NpmCheckSource::OperatorProject,
        action: NpmCheckAction::TestCi,
        timeout: std::time::Duration::from_secs(30),
        cancellation: &cancellation,
    })
    .await;

    assert!(
        matches!(result, Err(NpmRuntimeError::UnsupportedPlatform(_))),
        "{result:?}"
    );
    assert!(!state_root.exists(), "the refusal creates no state root");
    drop(workspace);
    fs::remove_dir_all(root).unwrap();
}
