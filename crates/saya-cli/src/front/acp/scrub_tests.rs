use super::scrub::replace_spellings;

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
