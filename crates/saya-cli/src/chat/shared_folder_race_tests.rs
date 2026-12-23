//! A folder taken between a session reading its shape and its run taking the
//! lease: the session still opens, reading the folder.

#![cfg(unix)]

use std::sync::Arc;

use saya_agent::ApprovalPolicy;
use saya_harness::coding::local::LocalRoot;

use super::compose::RunComposition;
use super::compose_fixture::{self, Composed};
use super::folder_access::OPENED_IN_USE;
use super::operator_front_fixture;
use crate::commands::coding::parent_turn_provider::Scripted;

#[tokio::test]
async fn a_folder_taken_after_its_shape_was_read_opens_read_only() {
    let provider = Scripted::start();
    let fixture = compose_fixture::in_place("lease-race", &provider.endpoint).await;
    let front = operator_front_fixture::non_interactive();
    let Composed {
        application,
        run,
        root: _root,
    } = fixture.into_parts(front.front(), "race", ApprovalPolicy::Ask);
    // The shape the fixture states is writable; another process takes the
    // folder before the run is composed.
    let state = application.state_root().to_path_buf();
    let folder = LocalRoot::open(application.root_path(), &state).expect("an in-place root");
    let leases = state.join("inplace-leases");
    std::fs::create_dir_all(&leases).unwrap();
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&leases, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let elsewhere = std::fs::File::create(leases.join(format!("{}.lock", folder.id().as_str())))
        .expect("the lock file opens");
    elsewhere.try_lock().expect("the other process takes it");

    let composed = RunComposition::compose(Arc::clone(&application), run)
        .await
        .expect("the session still opens");

    assert!(!composed.job().writes_folder());
    assert!(!composed.job().holds_folder_lease());
    let reason = composed.held_reason().expect("a reason");
    assert_ne!(reason, OPENED_IN_USE);
    assert_eq!(reason, "another SAYA process is working in this folder");
}
