//! The registry's own rules: the cap, the place a refused launch gives back,
//! and the short elapsed text a notice carries.
use super::{BackgroundHelpers, elapsed_text};
use crate::commands::coding::CodingError;
use std::time::Duration;

fn registry(cap: usize) -> BackgroundHelpers {
    let agents = saya_config::ResolvedAgents {
        max_background: cap,
        ..saya_config::ResolvedAgents::default()
    };
    BackgroundHelpers::new(&agents)
}

/// A place under the cap with an assigned id.
fn take(helpers: &BackgroundHelpers) -> Result<super::Place<'_>, CodingError> {
    let start = saya_types::AgentId::parse("helper-1").unwrap();
    helpers.reserve_id(&start, true).map(|(place, _)| place)
}

fn id(text: &str) -> saya_types::AgentId {
    saya_types::AgentId::parse(text).unwrap()
}

#[test]
fn two_assigned_ids_asked_for_together_are_distinct() {
    let helpers = registry(3);
    let (first, a) = helpers.reserve_id(&id("helper-1"), true).unwrap();
    let (second, b) = helpers.reserve_id(&id("helper-1"), true).unwrap();
    assert_eq!((a.as_str(), b.as_str()), ("helper-1", "helper-2"));
    drop((first, second));
}

#[test]
fn a_foreground_claim_and_a_background_place_never_share_an_id() {
    let helpers = registry(1);
    let (claim, a) = helpers.claim_id(&id("helper-1"), true).unwrap();
    let (place, b) = helpers.reserve_id(&id("helper-1"), true).unwrap();
    assert_eq!((a.as_str(), b.as_str()), ("helper-1", "helper-2"));
    assert_eq!(helpers.running(), 1, "a foreground claim takes no place");
    let (second, c) = helpers.claim_id(&id("helper-1"), true).unwrap();
    assert_eq!(c.as_str(), "helper-3");
    drop((claim, place, second));
    helpers.claim_id(&id("helper-1"), false).unwrap();
}

#[test]
fn a_foreground_claim_is_not_held_to_the_background_cap_and_refuses_a_taken_id() {
    let helpers = registry(0);
    let (held, _) = helpers.claim_id(&id("scout"), false).unwrap();
    let refused = helpers.claim_id(&id("scout"), false).err();
    assert!(matches!(refused, Some(CodingError::InvalidRequest)));
    drop(held);
    helpers.claim_id(&id("scout"), false).unwrap();
}

#[test]
fn a_duplicate_explicit_id_is_refused_and_a_dropped_place_frees_its_id() {
    let helpers = registry(3);
    let (first, _) = helpers.reserve_id(&id("scout"), false).unwrap();
    let refused = helpers.reserve_id(&id("scout"), false).err();
    assert!(matches!(refused, Some(CodingError::InvalidRequest)));
    assert_eq!(helpers.running(), 1, "the refusal took no place");
    drop(first);
    assert_eq!(helpers.running(), 0);
    helpers.reserve_id(&id("scout"), false).unwrap();
}

#[test]
fn a_launch_over_the_cap_is_refused_and_says_how_many_run() {
    let helpers = registry(2);
    let first = take(&helpers).unwrap();
    let second = take(&helpers).unwrap();
    let refused = take(&helpers).err().expect("a third place is refused");
    assert!(matches!(refused, CodingError::BackgroundCap { running: 2 }));
    assert_eq!(
        refused.to_string(),
        "2 background helpers are already running"
    );
    drop((first, second));
}

#[test]
fn a_place_dropped_without_a_launch_is_given_back() {
    let helpers = registry(1);
    drop(take(&helpers).unwrap());
    assert_eq!(helpers.running(), 0);
    take(&helpers).unwrap();
}

#[test]
fn the_cap_never_exceeds_the_child_bound() {
    let agents = saya_config::ResolvedAgents {
        max_background: 3,
        max_children: 1,
        ..saya_config::ResolvedAgents::default()
    };
    let helpers = BackgroundHelpers::new(&agents);
    let _first = take(&helpers).unwrap();
    assert!(take(&helpers).is_err());
}

#[test]
fn elapsed_text_is_short() {
    assert_eq!(elapsed_text(Duration::from_secs(7)), "7s");
    assert_eq!(elapsed_text(Duration::from_secs(72)), "1m12s");
    assert_eq!(elapsed_text(Duration::from_secs(3720)), "1h02m");
}
