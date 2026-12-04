//! The prompt, the grant, the per-call journal.
//!
//! Each test below names a seam: the host prompt body, the name-only
//! grant, the job shell's command key, and the allow-side journal event.

#[path = "host_red_tests/grammar.rs"]
mod grammar;
#[path = "host_red_tests/shell_grant.rs"]
mod shell_grant;

use crate::approval_facts::{ApprovalFacts, HostFacts};

/// The fixed facts the host prompt states.
fn host_facts() -> ApprovalFacts {
    ApprovalFacts {
        host: Some(HostFacts),
        ..ApprovalFacts::default()
    }
}
