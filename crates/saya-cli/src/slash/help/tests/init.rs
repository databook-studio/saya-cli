
/// `/help init` says what the command does, and the listing and the popup show
/// the one catalogue description — three views, one source.
#[test]
fn help_init_describes_the_command() {
    let help = command_help("init").expect("/init has help");
    for need in ["AGENTS.md", "improvements", "approval", "workspace", "/init focus"] {
        assert!(help.contains(need), "/help init says {need}: {help}");
    }
    let description = description_for("init").expect("the popup lists /init");
    assert!(help_text().contains(&format!("/init [guidance] — {description}")));
}
