//! A helper type's instructions reach its child as a labelled context block and
//! change nothing else about the spec: not the assignment, not the authority.

use super::child_loop_lifecycle::support::{request, spec};
use saya_harness::coding::child::MAX_CHILD_HELPER_INSTRUCTION_BYTES;

#[test]
fn instructions_ride_a_context_block_and_leave_authority_and_prompt_alone() {
    let mut request = request();
    request.prompt = "assignment".to_owned();
    let spec = spec("agent-a", "invocation-a", request, 2);
    let writes = spec.authority().capabilities().workspace_write;
    let spec = spec
        .with_helper_instructions("Review for races.".to_owned())
        .unwrap();
    assert_eq!(spec.request().prompt, "assignment");
    assert_eq!(spec.authority().capabilities().workspace_write, writes);
    let blocks = &spec.request().context_blocks;
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].label, "helper-type-instructions");
    assert_eq!(blocks[0].body, "Review for races.");
}

#[test]
fn instructions_over_their_bound_are_refused() {
    let spec = spec("agent-a", "invocation-a", request(), 2);
    assert!(
        spec.with_helper_instructions("x".repeat(MAX_CHILD_HELPER_INSTRUCTION_BYTES + 1))
            .is_err()
    );
}
