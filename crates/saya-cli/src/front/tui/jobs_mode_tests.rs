//! A job started from this surface opens in the mode the session is in now,
//! not the one it was launched in.

use saya_agent::{ApprovalPolicy, PermissionMode};

use super::run_cmd::CmdPort;
use super::surface_fixture_launch::surface;

#[tokio::test]
async fn a_job_opens_in_the_mode_stated_since_the_launch() {
    let fixture = surface("job-mode").await;
    assert_eq!(fixture.port.job_deps().policy(), ApprovalPolicy::Ask);
    for mode in [PermissionMode::Plan, PermissionMode::ReadOnly] {
        fixture.port.switch_mode(mode);
        assert_eq!(
            fixture.port.job_deps().policy(),
            ApprovalPolicy::ReadOnly,
            "{mode:?}"
        );
    }
    fixture.port.switch_mode(PermissionMode::Ask);
    assert_eq!(fixture.port.job_deps().policy(), ApprovalPolicy::Ask);
}
