use super::*;
use serde_json::json;

fn numbered(count: usize, width: usize) -> String {
    (1..=count)
        .map(|n| format!("line {n:04} {}", "x".repeat(width)))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_short_text_passes_through_unchanged() {
    assert_eq!(bound("a\nb\nc"), "a\nb\nc");
}

#[test]
fn many_lines_keep_head_and_tail_around_a_count() {
    let out = bound(&numbered(100, 4));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), MAX_UI_OUTPUT_LINES + 1, "{out}");
    assert_eq!(lines[0], "line 0001 xxxx");
    assert_eq!(lines[HEAD_LINES], "[... 60 lines cut ...]");
    assert_eq!(lines[MAX_UI_OUTPUT_LINES], "line 0100 xxxx");
}

#[test]
fn the_exact_line_limit_is_not_cut() {
    let text = numbered(MAX_UI_OUTPUT_LINES, 4);
    assert_eq!(bound(&text), text);
}

#[test]
fn long_lines_are_cut_by_bytes_within_the_bound() {
    let out = bound(&numbered(30, 400));
    assert!(out.len() <= MAX_UI_OUTPUT_BYTES, "{}", out.len());
    assert!(out.contains("bytes cut"), "{out}");
    assert!(out.starts_with("line 0001 "));
    assert!(out.ends_with(&"x".repeat(100)));
}

#[test]
fn one_enormous_line_and_multibyte_text_stay_bounded_and_valid() {
    for text in [
        "é".repeat(50_000),
        "x".repeat(1_000_000),
        "日本\n".repeat(9_000),
    ] {
        let out = bound(&text);
        assert!(out.len() <= MAX_UI_OUTPUT_BYTES, "{}", out.len());
        assert!(out.lines().count() <= MAX_UI_OUTPUT_LINES + 1);
    }
}

#[test]
fn a_result_reads_as_stdout_then_stderr_and_silence_is_none() {
    let both = json!({"stdout": "out\n", "stderr": "err\n"});
    assert_eq!(ui_output(&both).as_deref(), Some("out\nstderr:\nerr"));
    assert_eq!(ui_output(&json!({"stderr": "err"})).as_deref(), Some("err"));
    assert_eq!(ui_output(&json!({"stdout": "  \n", "stderr": ""})), None);
    assert_eq!(ui_output(&json!({"rows": [1, 2]})), None);
    assert_eq!(ui_output(&json!("plain")).as_deref(), Some("plain"));
}

#[test]
fn secrets_are_redacted_before_the_cut() {
    let out = ui_output(&json!({"stdout": "token=abc123 ok"})).expect("text");
    assert!(!out.contains("abc123"), "{out}");
}
