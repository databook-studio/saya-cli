//! What a call printed rides its completion onto the step it settles.

use serde_json::json;

use super::reduce_fixture::{activity, completed, completed_with_output, fold, requested};

#[test]
fn a_completions_output_lands_on_the_step_it_settles() {
    let view = fold(&[
        requested("shell", json!({"command": "make test"})),
        requested("read", json!({"path": "a.rs"})),
        completed_with_output("shell", "exited 1", "FAILED test_a\n1 failed"),
        completed("read", "read 3 lines"),
    ]);
    let steps = &activity(&view.turns()[0]).steps;
    assert_eq!(steps[0].output.as_deref(), Some("FAILED test_a\n1 failed"));
    assert_eq!(
        steps[1].output, None,
        "a call that printed nothing has none"
    );
}
