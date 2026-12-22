//! `config doctor` states whether editors may offer Bypass permissions.

use super::tests::test_report;

fn line(toml: &str) -> String {
    test_report(toml)
        .lines
        .into_iter()
        .find(|line| line.starts_with("editor bypass:"))
        .unwrap_or_else(|| panic!("no editor bypass line for {toml:?}"))
}

#[test]
fn doctor_says_editors_may_not_offer_bypass_by_default() {
    assert!(line("").contains("off"), "{}", line(""));
}

#[test]
fn doctor_says_when_the_user_config_allows_it() {
    let on = line("[permissions]\nallow_bypass_in_editors = true\n");
    assert!(on.contains("allowed") && on.contains("user config"), "{on}");
}

#[test]
fn the_terminal_gate_does_not_open_the_editor_one() {
    let said = line("[permissions]\nallow_bypass = true\n");
    assert!(said.contains("off"), "{said}");
}
