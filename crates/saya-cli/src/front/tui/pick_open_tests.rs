//! What a bare `/model` or `/provider` offers, built where the surface builds
//! it: from the session's own state, with the provider's listing fetched only
//! now, only from the endpoint the session is on.

use std::time::Duration;

use super::ops::{Asked, perform};
use super::ops_fixture::{Fixture, command};
use super::pick_open::build;
use crate::chat::pick::fake_endpoint::{json, serve};
use crate::chat::pick::{PickKind, PickList};

const WAIT: Duration = Duration::from_secs(5);

fn session_on(fixture: &Fixture, provider: &str, endpoint: Option<String>) {
    let mut state = fixture.state();
    state.provider = provider.into();
    state.provider_endpoint = endpoint;
    state.provider_endpoint_bound = true;
}

fn values(list: &PickList) -> Vec<&str> {
    list.entries
        .iter()
        .map(|entry| entry.value.as_str())
        .collect()
}

#[test]
fn bare_model_and_provider_ask_for_a_picker_and_typed_forms_are_unchanged() {
    let fixture = Fixture::new("pick-ops");
    assert_eq!(
        perform(&fixture.deps, command("/model")),
        Asked::Pick(PickKind::Model)
    );
    assert_eq!(
        perform(&fixture.deps, command("/provider")),
        Asked::Pick(PickKind::Provider)
    );
    assert!(matches!(
        perform(&fixture.deps, command("/model chosen")),
        Asked::Roll { .. }
    ));
    assert!(matches!(
        perform(&fixture.deps, command("/provider anthropic")),
        Asked::Roll { .. }
    ));
}

#[tokio::test]
async fn the_model_list_is_the_catalogue_then_what_the_provider_lists() {
    let fixture = Fixture::new("pick-models");
    let (base, server) = serve(
        json("200 OK", r#"{"data":[{"id":"gpt-4o"},{"id":"zz-extra"}]}"#),
        false,
    );
    session_on(&fixture, "openai", Some(base));
    let list = build(&fixture.deps, PickKind::Model, WAIT).await;
    let names = values(&list);
    assert_eq!(names.last(), Some(&"zz-extra"), "{names:?}");
    assert_eq!(names.iter().filter(|name| **name == "gpt-4o").count(), 1);
    assert!(list.note.is_none(), "{:?}", list.note);
    let extra = list.entries.last().unwrap();
    assert_eq!(extra.detail, "window unknown · price unknown");
    assert!(server.join().unwrap().starts_with("get /v1/models "));
}

#[tokio::test]
async fn a_failed_listing_falls_back_to_the_catalogue_with_the_reason() {
    let fixture = Fixture::new("pick-failure");
    let (base, _server) = serve(json("500 Internal Server Error", "{}"), false);
    session_on(&fixture, "openai", Some(base));
    let list = build(&fixture.deps, PickKind::Model, WAIT).await;
    assert!(values(&list).contains(&"gpt-4o"));
    assert!(list.note.unwrap().contains("HTTP 500"));
}

#[tokio::test]
async fn a_protocol_without_a_listing_sends_nothing_and_says_so() {
    let fixture = Fixture::new("pick-anthropic");
    session_on(&fixture, "anthropic", Some("http://127.0.0.1:9".into()));
    let list = build(&fixture.deps, PickKind::Model, WAIT).await;
    assert!(values(&list).iter().all(|name| name.starts_with("claude")));
    assert!(list.note.unwrap().contains("catalogue"));
}

#[tokio::test]
async fn the_provider_list_needs_no_network_and_marks_the_one_in_force() {
    let fixture = Fixture::new("pick-providers");
    session_on(&fixture, "anthropic", None);
    let list = build(&fixture.deps, PickKind::Provider, WAIT).await;
    assert!(values(&list).contains(&"groq"));
    let current: Vec<&str> = list
        .entries
        .iter()
        .filter(|entry| entry.current)
        .map(|entry| entry.value.as_str())
        .collect();
    assert_eq!(current, ["anthropic"]);
}
