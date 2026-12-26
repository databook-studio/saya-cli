use std::ffi::OsString;

use super::{inherited, names, usual};

fn parent(names: &[&str]) -> Vec<(OsString, OsString)> {
    names
        .iter()
        .map(|name| (OsString::from(name), OsString::from(format!("v-{name}"))))
        .collect()
}

const SECRETS: [&str; 6] = [
    "OPENAI_API_KEY",
    "DATABASE_URL",
    "AWS_SECRET_ACCESS_KEY",
    "GITHUB_TOKEN",
    "SSH_AUTH_SOCK",
    "HTTPS_PROXY",
];

#[test]
fn nothing_outside_the_list_is_passed_on_any_system() {
    let parent = parent(&[&SECRETS[..], &["PATH", "HOME", "SystemRoot"]].concat());
    for windows in [false, true] {
        let passed = names(&inherited(windows, &parent, None, &[]));
        for secret in SECRETS {
            assert!(!passed.iter().any(|name| name == secret), "{passed:?}");
        }
    }
}

#[test]
fn elsewhere_than_windows_only_home_joins_the_search_path() {
    let parent = parent(&["HOME", "TMPDIR", "LANG", "USER", "SystemRoot", "home"]);
    let passed = inherited(false, &parent, Some("/bin".into()), &[]);
    assert_eq!(names(&passed), ["PATH", "HOME"]);
    assert_eq!(passed[1].1, "v-HOME");
}

#[test]
fn windows_names_compare_without_case_and_keep_the_listed_spelling() {
    let parent = parent(&["SYSTEMROOT", "comspec", "Temp", "PROGRAMFILES(X86)", "HOME"]);
    let passed = inherited(true, &parent, None, &[]);
    assert_eq!(
        names(&passed),
        ["SystemRoot", "ComSpec", "TEMP", "ProgramFiles(x86)"]
    );
    assert_eq!(passed[0].1, "v-SYSTEMROOT");
}

#[test]
fn only_what_the_parent_has_is_named() {
    assert!(inherited(true, &[], None, &[]).is_empty());
}

#[test]
fn the_entrys_own_variable_wins() {
    let parent = parent(&["SystemRoot", "TEMP", "HOME"]);
    let own = vec!["temp".to_owned(), "Path".to_owned()];
    let passed = inherited(true, &parent, Some("p".into()), &own);
    assert_eq!(names(&passed), ["SystemRoot"]);
    // Elsewhere another spelling is another variable.
    let passed = inherited(false, &parent, Some("p".into()), &own);
    assert_eq!(names(&passed), ["PATH", "HOME"]);
    let own = vec!["HOME".to_owned(), "PATH".to_owned()];
    assert!(inherited(false, &parent, Some("p".into()), &own).is_empty());
}

#[test]
fn the_usual_settings_are_told_apart_from_anything_else() {
    let names = ["PATH", "SystemRoot", "GITHUB_TOKEN", "HOME", "home"].map(String::from);
    assert_eq!(usual(true, &names), ["PATH", "SystemRoot"]);
    assert_eq!(usual(false, &names), ["PATH", "HOME"]);
}
