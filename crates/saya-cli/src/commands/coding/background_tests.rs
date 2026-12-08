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

#[test]
fn a_launch_over_the_cap_is_refused_and_says_how_many_run() {
    let helpers = registry(2);
    let first = helpers.reserve().unwrap();
    let second = helpers.reserve().unwrap();
    let refused = helpers.reserve().err().expect("a third place is refused");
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
    drop(helpers.reserve().unwrap());
    assert_eq!(helpers.running(), 0);
    helpers.reserve().unwrap();
}

#[test]
fn the_cap_never_exceeds_the_child_bound() {
    let agents = saya_config::ResolvedAgents {
        max_background: 3,
        max_children: 1,
        ..saya_config::ResolvedAgents::default()
    };
    let helpers = BackgroundHelpers::new(&agents);
    let _first = helpers.reserve().unwrap();
    assert!(helpers.reserve().is_err());
}

#[test]
fn elapsed_text_is_short() {
    assert_eq!(elapsed_text(Duration::from_secs(7)), "7s");
    assert_eq!(elapsed_text(Duration::from_secs(72)), "1m12s");
    assert_eq!(elapsed_text(Duration::from_secs(3720)), "1h02m");
}
