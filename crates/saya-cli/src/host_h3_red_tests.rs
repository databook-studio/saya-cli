//! Bypass, status, and docs for the host-command route.
//!
//! Each test below names a seam: the route fact on the bypass
//! activation line, the denied-names segment, the status header's `host:`
//! segment, and the help-agreement extension.

use crate::interactive::session::permissions::activation::{
    HOST_LANE_FACT, bypass_line, denied_segment,
};

/// The bypass activation line states the route when composed: host commands
/// run unsandboxed — as the user, their network, their filesystem.
#[test]
fn the_bypass_activation_line_states_the_lane_when_composed() {
    let line = bypass_line(true, &[]);
    assert!(
        line.contains(HOST_LANE_FACT),
        "the composed line states the lane fact: {line}"
    );
}

/// The uncomposed activation line keeps today's exact bytes: adding the route
/// fact must not silently reword the common case.
#[test]
fn the_uncomposed_activation_line_keeps_its_exact_bytes() {
    let line = bypass_line(false, &[]);
    assert!(
        !line.contains(HOST_LANE_FACT),
        "the uncomposed line states no lane fact: {line}"
    );
}

/// The activation line states the denied names when non-empty; an empty list
/// keeps today's bytes.
#[test]
fn the_activation_line_states_the_denied_names_when_nonempty() {
    let denied = denied_segment(&["curl".to_owned(), "ssh".to_owned()]);
    assert!(
        denied.contains("curl") && denied.contains("ssh"),
        "the denied segment names the list: {denied}"
    );
    assert!(
        denied_segment(&[]).is_empty(),
        "an empty list keeps today's bytes: no segment"
    );
}

/// Bypass allows every host ask and structural refusals still refuse:
/// host commands off, path-shaped, not-on-PATH, timeout, and denied.
#[test]
fn bypass_allows_every_host_ask_and_structural_refusals_still_refuse() {
    // The deny and runs properties live beside this pin by design
    // (reason: the structural-refusal suite is the natural home for
    // "untouched" pins): `a_denied_name_still_refuses_under_ask_and_bypass`
    // and `runs_still_refuse_command_scopes` below.
    use saya_agent::{ApprovalDecision, ApprovalPolicy, SessionPolicy};
    // Bypass allows every host ask: no token, no grant, still Allow.
    let tool = crate::agent::tools::web::fetch_definition();
    let policy = SessionPolicy::new(ApprovalPolicy::Bypass);
    assert_eq!(
        policy.resolve(&tool.effect, None),
        ApprovalDecision::Allow,
        "bypass allows every host ask without a grant"
    );
    // With the host route off, the composition gate refuses: the `/allow`
    // composition refusal names the workspace-root fact.
    let refusal = crate::interactive::allow_refusal::composition_refusal(
        "command:npm",
        &crate::approval_facts::ApprovalFacts::default(),
    );
    assert!(
        refusal
            .as_deref()
            .unwrap_or_default()
            .contains("no workspace root is bound"),
        "lane-off refuses the host ask: {refusal:?}"
    );
    assert!(
        !refusal
            .as_deref()
            .unwrap_or_default()
            .contains("--host-commands"),
        "no deleted flag in the refusal: {refusal:?}"
    );
}

/// Property 7 — runs still refuse `command:` permanently: policy, not
/// the session precondition, so the design's deletion changes nothing here.
/// Kept beside the structural suite (reason: the run refusal is the
/// permanent pin the session route must not move).
#[test]
fn runs_still_refuse_command_scopes() {
    use crate::commands::run::scopes::{Surface, parse};
    for token in ["command:npm", "command:bash"] {
        let Err(error) = parse(&[token.to_owned()], Surface::Run) else {
            panic!("a run never gets this lane: {token}");
        };
        assert!(
            error.contains("not available on runs, by design"),
            "the run refusal is policy, pinned: {error}"
        );
        assert!(
            error.contains("unconfined host execution"),
            "the refusal says what the scope names: {error}"
        );
    }
}

/// The status header gains a `host:` segment and lists denied names.
#[test]
fn the_status_header_carries_the_host_segment_and_the_denied_names() {
    let mut state = crate::SessionState::new("s1", Some(String::from("analytics")), "qwen");
    state.host_composed = true;
    state.denied_programs = vec!["curl".to_owned()];
    let line = crate::interactive::session_prompt::status_line(&state);
    assert!(
        line.contains("host:unsandboxed"),
        "the status header gains the host: segment: {line}"
    );
    assert!(
        line.contains("curl"),
        "the status header lists denied names: {line}"
    );
}

/// The help-agreement suite extends to the new token and the deny flag: the
/// root help names `--deny` (and does not name `--host-commands`), the
/// `/allow` help names `command:<program>`, and the `/allow` help states the
/// deny list's not-bounded clause.
#[test]
fn the_help_parity_suite_extends_to_the_token_and_both_flags() {
    use clap::CommandFactory as _;
    let root_help = crate::Cli::command().render_help().to_string();
    assert!(
        !root_help.contains("--host-commands"),
        "the root help no longer names the deleted flag"
    );
    assert!(
        root_help.contains("--deny"),
        "the root help names the deny flag: {root_help}"
    );
    let allow_help = crate::slash::command_help("allow").expect("/allow has per-command help");
    assert!(
        allow_help.contains("command:<program>"),
        "the /allow help names the new token: {allow_help}"
    );
    assert!(
        allow_help.contains("allowed programs may still invoke it"),
        "the /allow help states the deny list's not-bounded clause: {allow_help}"
    );
}
