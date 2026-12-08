//! `background` joins the `helpers` schema only where a result can be delivered
//! later; every other surface advertises the bytes it always did.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::sync::Arc;

use saya_agent::ToolDefinition;

use super::direct::RootTools;
use super::direct_tests::working_checkout_root_with_request;
use crate::agent::tools::child::tests_root_compose_fixture as fixture;

const ASKED: &str = "delegate the checks to a helper";

async fn helpers_of(case: &fixture::Fixture, request: &str) -> Option<ToolDefinition> {
    let root: RootTools = working_checkout_root_with_request(
        case,
        None,
        None,
        request.to_owned(),
        saya_config::ResolvedTools::default(),
    )
    .await;
    root.definitions()
        .into_iter()
        .find(|definition| definition.name == "helpers")
}

#[tokio::test]
async fn a_surface_that_cannot_deliver_advertises_the_helpers_it_always_did() {
    let case = fixture::Fixture::new("background-ad-silent", &["tracked.txt"]).await;
    let helpers = helpers_of(&case, ASKED).await.expect("helpers asked for");
    let plain = super::task_tool::definition(&saya_config::HelperAgents::default());
    assert_eq!(helpers.description, plain.description);
    assert_eq!(helpers.parameters, plain.parameters);
}

#[tokio::test]
async fn a_delivering_surface_offers_background_only_when_helpers_are_advertised() {
    let case = fixture::Fixture::new("background-ad-delivering", &["tracked.txt"]).await;
    case.delegate_job
        .deliver_background_through(Arc::new(|_| {}));
    let helpers = helpers_of(&case, ASKED).await.expect("helpers asked for");
    assert_eq!(
        helpers.parameters["properties"]["background"]["type"],
        "boolean"
    );
    assert!(
        helpers
            .description
            .ends_with("Set background=true for slow read-only work you do not need yet.")
    );
    assert!(
        helpers_of(&case, "inspect the repository").await.is_none(),
        "a request that never asks for helpers advertises neither the tool nor the argument"
    );
}
