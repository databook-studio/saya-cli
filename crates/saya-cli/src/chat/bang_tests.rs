//! `!command`: how a line is read, when it is refused, and what a command
//! leaves behind — bounded, redacted, and worded the way a step is.

use saya_agent::PermissionMode;
use serde_json::json;

use super::{Bang, End, HINT, PLAN_REFUSAL, Ran, admit, parse};

#[test]
fn a_bang_line_is_the_command_after_it() {
    assert_eq!(parse("!git status"), Some(Bang::Run("git status".into())));
    assert_eq!(
        parse("!cargo test -p saya-cli "),
        Some(Bang::Run("cargo test -p saya-cli".into()))
    );
}

#[test]
fn leading_spaces_do_not_hide_a_bang() {
    assert_eq!(parse("   !ls -la"), Some(Bang::Run("ls -la".into())));
    assert_eq!(parse("\t! pwd"), Some(Bang::Run("pwd".into())));
}

#[test]
fn a_bare_bang_is_the_hint() {
    assert_eq!(parse("!"), Some(Bang::Hint));
    assert_eq!(parse("!    "), Some(Bang::Hint));
    assert_eq!(parse("  !"), Some(Bang::Hint));
    assert!(
        HINT.contains("!git status"),
        "the hint shows a command: {HINT}"
    );
}

#[test]
fn an_escaped_bang_is_the_literal_text() {
    assert_eq!(
        parse("\\!important: read this"),
        Some(Bang::Literal("!important: read this".into()))
    );
    assert_eq!(parse("  \\!x"), Some(Bang::Literal("!x".into())));
}

#[test]
fn anything_else_is_not_a_bang() {
    for line in ["", "hello", "what does !x do", "/sql select 1", "a!b"] {
        assert_eq!(parse(line), None, "{line:?} is a message or a slash line");
    }
}

#[test]
fn plan_mode_refuses_in_the_words_of_the_run_refusal_and_every_other_mode_admits() {
    let refused = admit(PermissionMode::Plan).expect_err("plan runs no command");
    assert_eq!(refused, PLAN_REFUSAL);
    assert!(
        refused.contains("Plan mode") && refused.contains("/mode build"),
        "{refused}"
    );
    for mode in [
        PermissionMode::Ask,
        PermissionMode::AcceptEdits,
        PermissionMode::Bypass,
        PermissionMode::ReadOnly,
        PermissionMode::Never,
    ] {
        assert_eq!(
            admit(mode),
            Ok(()),
            "{mode:?} leaves the decision to the shell's policy"
        );
    }
}

#[test]
fn an_exit_code_is_the_step_s_summary_and_a_failure_says_failed() {
    let ok = Ran::from_result("true", &json!({"exit_code": 0, "stdout": "", "stderr": ""}));
    assert_eq!(
        (ok.summary().as_str(), ok.failed(), ok.ran()),
        ("exit 0", false, true)
    );
    let bad = Ran::from_result(
        "false",
        &json!({"exit_code": 2, "stdout": "", "stderr": "boom"}),
    );
    assert_eq!(bad.end, End::Exited(2));
    assert!(bad.failed() && bad.summary().contains("failed") && bad.summary().contains('2'));
    let timed = Ran::from_result(
        "sleep 999",
        &json!({"exit_code": null, "timed_out": true, "stdout": "", "stderr": ""}),
    );
    assert_eq!(timed.end, End::TimedOut);
    let moved = Ran::from_result(
        "sleep 999",
        &json!({"id": "r1", "status": "running", "timed_out": true, "notice": "moved to background after 120 s; read it with `shell_output`", "stdout": "", "stderr": ""}),
    );
    assert!(matches!(moved.end, End::Detached(_)), "{moved:?}");
    assert!(!moved.failed());
}

#[test]
fn a_secret_looking_value_in_the_output_or_the_command_is_redacted() {
    let ran = Ran::from_result(
        "env | grep KEY && curl -d password=hunter2 x",
        &json!({"exit_code": 0, "stdout": "OPENAI_API_KEY=sk-live-0123456789\nDONE", "stderr": ""}),
    );
    let output = ran.output.expect("it printed");
    assert!(
        !output.contains("sk-live-0123456789") && output.contains("DONE"),
        "{output}"
    );
    assert!(!ran.command.contains("hunter2"), "{}", ran.command);
}

#[test]
fn the_output_is_cut_to_forty_lines_and_four_kib_around_a_marker() {
    let many: String = (0..500).map(|n| format!("line {n}\n")).collect();
    let ran = Ran::from_result(
        "seq",
        &json!({"exit_code": 0, "stdout": many, "stderr": ""}),
    );
    let output = ran.output.expect("it printed");
    assert!(
        output.contains("lines cut"),
        "head and tail around a marker: {output}"
    );
    assert!(
        output.starts_with("line 0\n") && output.ends_with("line 499"),
        "{output}"
    );
    assert!(
        output.lines().count() <= 41 && output.len() <= 4096,
        "{} lines, {} bytes",
        output.lines().count(),
        output.len()
    );
    let wide = "x".repeat(20_000);
    let ran = Ran::from_result(
        "yes",
        &json!({"exit_code": 0, "stdout": wide, "stderr": ""}),
    );
    assert!(
        ran.output.expect("it printed").len() <= 4096,
        "bytes are bounded too"
    );
}

#[test]
fn the_block_is_the_command_its_output_and_how_it_ended() {
    let ran = Ran::from_result(
        "git status",
        &json!({"exit_code": 0, "stdout": "clean", "stderr": ""}),
    );
    assert_eq!(ran.block_text(), "$ git status\nclean\n[exit 0]");
    let refused = Ran::refused(
        "rm -rf x",
        "the command is denied by the permission rule `rm`",
    );
    assert!(!refused.ran());
    assert_eq!(
        refused.block_text(),
        "$ rm -rf x\nthe command is denied by the permission rule `rm`"
    );
}
