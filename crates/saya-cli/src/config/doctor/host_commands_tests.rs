//! `[host_commands]` shaped a lane that is withdrawn. A user who still states
//! it keeps a parsing config and learns, once, what replaced it.

use super::host_commands_lines;

fn stated() -> saya_config::ResolvedHostCommands {
    saya_config::ResolvedHostCommands {
        pass_env: vec!["CI_TOKEN".to_owned()],
        stated: true,
        ..Default::default()
    }
}

#[test]
fn doctor_names_the_replacement_for_a_stated_section() {
    let report = host_commands_lines(&stated()).join("\n");
    assert!(
        report.contains("[host_commands]") && report.contains("`shell`"),
        "doctor must name the section and its replacement: {report}"
    );
}

#[test]
fn doctor_is_silent_without_a_stated_section() {
    assert!(host_commands_lines(&saya_config::ResolvedHostCommands::default()).is_empty());
}
