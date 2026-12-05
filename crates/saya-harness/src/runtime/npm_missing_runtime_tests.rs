//! A supported host with no installed managed runtime refuses before any fetch
//! or check. Gated to supported hosts: elsewhere the platform refusal comes
//! first, and `unsupported_npm_tests.rs` proves that order.

use crate::runtime::{
    NpmCheckAction, NpmCheckRequest, NpmCheckSource, NpmInstallConsent, NpmRuntimeError,
    install_npm_inputs, run_npm_check,
};

use super::super::{integrity, project};
use super::CountingTransport;

#[tokio::test]
async fn npm_input_install_refuses_missing_runtime_before_fetching() {
    let (root, workspace) = project(
        "react-dashboard",
        "1.0.0",
        3,
        "https://registry.npmjs.org/saya-offline-probe/-/saya-offline-probe-1.0.0.tgz",
        &integrity(21),
    );
    let state_root = root.join("state");
    let transport = CountingTransport::default();

    let result = install_npm_inputs(
        &state_root,
        &workspace,
        Some(NpmInstallConsent::Granted),
        &transport,
        &saya_agent::CancellationToken::new(),
    )
    .await;

    assert_eq!(result, Err(NpmRuntimeError::NodeRuntimeNotReady));
    assert_eq!(transport.calls(), 0);
    drop(workspace);
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn native_check_refuses_missing_runtime_before_check_execution() {
    let (root, workspace) = project(
        "react-dashboard",
        "1.0.0",
        3,
        "https://registry.npmjs.org/saya-offline-probe/-/saya-offline-probe-1.0.0.tgz",
        &integrity(22),
    );
    let state_root = root.join("state");
    let cancellation = saya_agent::CancellationToken::new();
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

    assert_eq!(result, Err(NpmRuntimeError::NodeRuntimeNotReady));
    drop(workspace);
    std::fs::remove_dir_all(root).unwrap();
}
