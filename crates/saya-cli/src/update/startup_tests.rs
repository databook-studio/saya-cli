use super::startup::{Cache, disabled_by_env, plan};

const DAY: u64 = 24 * 60 * 60;
const HINT: &str = "Run `saya update`.";

fn cache(checked_at: u64, latest: Option<&str>, notified: Option<&str>) -> Cache {
    Cache {
        checked_at,
        latest: latest.map(str::to_owned),
        notified: notified.map(str::to_owned),
    }
}

#[test]
fn a_first_run_has_nothing_to_say_and_asks_for_a_refresh() {
    let plan = plan(None, 1000, "0.5.2", HINT);
    assert_eq!(plan.line, None);
    assert!(plan.refresh);
}

#[test]
fn a_fresh_cache_is_not_refreshed() {
    let plan = plan(Some(cache(1000, None, None)), 1000 + DAY - 1, "0.5.2", HINT);
    assert!(!plan.refresh, "a check within 24 h is not repeated");
    let plan = super::startup::plan(Some(cache(1000, None, None)), 1000 + DAY, "0.5.2", HINT);
    assert!(plan.refresh, "a 24 h old cache is refreshed");
}

#[test]
fn a_cache_dated_in_the_future_is_refreshed() {
    assert!(plan(Some(cache(5000, None, None)), 1000, "0.5.2", HINT).refresh);
}

#[test]
fn a_newer_cached_version_is_announced_once() {
    let first = plan(Some(cache(1000, Some("0.5.3"), None)), 2000, "0.5.2", HINT);
    let line = first.line.expect("a line");
    assert!(
        line.contains("0.5.3") && line.contains("0.5.2") && line.contains(HINT),
        "{line}"
    );
    assert!(!line.contains('\n'), "one quiet line");
    assert_eq!(first.cache.notified.as_deref(), Some("0.5.3"));
    let second = plan(Some(first.cache), 3000, "0.5.2", HINT);
    assert_eq!(second.line, None, "shown once per version");
    let newer = plan(
        Some(cache(1000, Some("0.5.4"), Some("0.5.3"))),
        3000,
        "0.5.2",
        HINT,
    );
    assert!(newer.line.is_some(), "a still newer release is news again");
}

#[test]
fn the_same_or_an_older_cached_version_says_nothing() {
    assert_eq!(
        plan(Some(cache(1, Some("0.5.2"), None)), 2, "0.5.2", HINT).line,
        None
    );
    assert_eq!(
        plan(Some(cache(1, Some("0.4.0"), None)), 2, "0.5.2", HINT).line,
        None
    );
}

#[test]
fn the_environment_switch_reads_like_the_other_boolean_switches() {
    assert!(!disabled_by_env(None));
    assert!(!disabled_by_env(Some("")));
    assert!(!disabled_by_env(Some("0")));
    assert!(!disabled_by_env(Some("false")));
    assert!(disabled_by_env(Some("1")));
    assert!(disabled_by_env(Some("true")));
    assert!(disabled_by_env(Some("YES")));
}
