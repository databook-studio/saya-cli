
/// `/help review` says what the command does, and the listing and the popup show
/// the one catalogue description — three views, one source.
#[test]
fn help_review_describes_the_command() {
    let help = command_help("review").expect("/review has help");
    for need in ["read-only", "git diff", "severity", "file:line", "git workspace", "/review focus"] {
        assert!(help.contains(need), "/help review says {need}: {help}");
    }
    let description = description_for("review").expect("the popup lists /review");
    assert!(help_text().contains(&format!("/review [guidance] — {description}")));
}
