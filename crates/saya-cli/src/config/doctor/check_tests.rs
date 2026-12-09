//! `[job.check]` runs a command the user stated; doctor says what will run
//! and never prints its arguments.

use super::check_lines;

fn resolved(argv: &str) -> saya_config::ResolvedCheck {
    let text = format!("[job.check]\nargv = [{argv}]\n");
    let file = saya_config::ConfigFile::from_toml(&text).unwrap();
    let input =
        saya_config::ResolutionInput::new(saya_config::ConnectionsFile::default()).with_user(file);
    saya_config::resolve(input).unwrap().coding.check.unwrap()
}

#[test]
fn doctor_names_the_program_bounds_and_hides_arguments() {
    let report = check_lines(Some(&resolved(r#""cargo", "--token=private-arg""#))).join("\n");
    assert!(
        report.contains("cargo") && report.contains("60s"),
        "{report}"
    );
    assert!(report.contains("user config"), "{report}");
    assert!(!report.contains("private-arg"), "{report}");
}

#[test]
fn doctor_is_silent_without_a_check() {
    assert!(check_lines(None).is_empty());
}
