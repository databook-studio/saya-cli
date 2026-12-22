use std::path::Path;

use serde_json::json;

use super::scrub::{path_in_value, replace_spellings};

const CANONICAL: &str = r"\\?\C:\Users\runneradmin\AppData\Local\Temp\saya-acp-x-1\repo";

#[test]
fn a_windows_folder_is_replaced_in_every_spelling() {
    let plain = r"C:\Users\runneradmin\AppData\Local\Temp\saya-acp-x-1\repo";
    let escaped = CANONICAL.replace('\\', "\\\\");
    let slashed = r"C:/Users/runneradmin/AppData/Local/Temp/saya-acp-x-1/repo";
    for (name, spelled) in [
        ("canonical", CANONICAL),
        ("plain", plain),
        ("json-escaped canonical", escaped.as_str()),
        ("slashed", slashed),
    ] {
        let text = format!("cwd {spelled} and {spelled}\\file.txt");
        let got = replace_spellings(&text, CANONICAL, "<folder>");
        assert!(!got.contains("Users"), "{name}: {got}");
        assert!(
            got.starts_with("cwd <folder> and <folder>"),
            "{name}: {got}"
        );
    }
}

#[test]
fn a_plain_folder_given_the_prefixed_spelling_is_still_found() {
    let plain = r"C:\Users\a\repo";
    let text = r#"{"cwd":"\\\\?\\C:\\Users\\a\\repo"}"#;
    assert_eq!(
        replace_spellings(text, plain, "<folder>"),
        r#"{"cwd":"<folder>"}"#
    );
}

#[test]
fn a_unix_folder_is_replaced_and_other_text_is_left() {
    let got = replace_spellings(
        "in /tmp/saya/repo and /tmp/saya/other",
        "/tmp/saya/repo",
        "<folder>",
    );
    assert_eq!(got, "in <folder> and /tmp/saya/other");
}

#[test]
fn a_tail_under_a_windows_folder_reads_with_forward_slashes() {
    let plain = r"C:\Users\a\repo";
    for (name, root) in [("canonical", CANONICAL), ("plain", plain)] {
        let value = json!({"rows": [{"path": format!(r"{root}\config\config.toml"), "n": 1}]});
        assert_eq!(
            path_in_value(value, Path::new(root), "<root>"),
            json!({"rows": [{"path": "<root>/config/config.toml", "n": 1}]}),
            "{name}"
        );
    }
}

#[test]
fn only_the_tails_after_a_placeholder_change_their_backslashes() {
    let root = Path::new(CANONICAL);
    let text = format!(r#"a\b {CANONICAL}\x\y c\d "{CANONICAL}\z" e\f {CANONICAL} g\h"#);
    assert_eq!(
        path_in_value(json!(text), root, "<root>"),
        json!(r#"a\b <root>/x/y c\d "<root>/z" e\f <root> g\h"#)
    );
}

#[test]
fn a_unix_tail_only_gains_the_placeholder() {
    let value = json!(r"/tmp/saya/repo/a/b.db and c\d");
    assert_eq!(
        path_in_value(value, Path::new("/tmp/saya/repo"), "<root>"),
        json!(r"<root>/a/b.db and c\d")
    );
}
