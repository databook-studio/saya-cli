//! The escalation signals of the progress classifier: the same call failing
//! three times in a row, and a stop that is cleared when the run moves to a
//! stronger endpoint.

use serde_json::json;

use super::tests::{limits, observe, observe_failed};
use super::{ProgressClassifier, ProgressLimits};

#[test]
fn three_failures_of_the_same_call_in_a_row_raise_the_streak_once() {
    let mut classifier = ProgressClassifier::new(limits());
    let arguments = json!({"command": "cargo test"});
    let result = json!({"exit": 101});
    for _ in 0..2 {
        observe_failed(&mut classifier, "shell", &arguments, &result);
        assert!(!classifier.take_failure_streak());
    }
    observe_failed(&mut classifier, "shell", &arguments, &result);
    assert!(classifier.take_failure_streak());
    assert!(!classifier.take_failure_streak(), "it is taken once");
}

#[test]
fn a_success_or_a_different_call_breaks_the_streak() {
    let mut classifier = ProgressClassifier::new(limits());
    let test = json!({"command": "cargo test"});
    let other = json!({"command": "cargo build"});
    let result = json!({"exit": 1});
    observe_failed(&mut classifier, "shell", &test, &result);
    observe_failed(&mut classifier, "shell", &test, &result);
    observe_failed(&mut classifier, "shell", &other, &result);
    observe_failed(&mut classifier, "shell", &test, &result);
    assert!(!classifier.take_failure_streak());
    observe_failed(&mut classifier, "shell", &test, &result);
    observe(&mut classifier, "shell", &test, &json!({"exit": 0}));
    observe_failed(&mut classifier, "shell", &test, &result);
    assert!(!classifier.take_failure_streak());
}

#[test]
fn clearing_a_stop_gives_the_run_a_fresh_start_on_the_guards() {
    let mut classifier = ProgressClassifier::new(ProgressLimits {
        no_progress_turns: Some(2),
        ..limits()
    });
    assert!(classifier.finish_turn(None).is_none());
    assert!(
        classifier.finish_turn(None).is_some(),
        "two idle turns stop"
    );
    classifier.clear_stop();
    assert!(classifier.finish_turn(None).is_none());
    assert!(
        classifier.finish_turn(None).is_some(),
        "the count starts again"
    );
}
