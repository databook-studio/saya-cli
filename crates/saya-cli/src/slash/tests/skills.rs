/// `/skills` lists the loaded skills and takes no argument: a trailing word is a
/// mistake worth naming, never a silent list.
#[test]
fn skills_parses_bare_and_refuses_arguments() {
    assert_eq!(
        parse_slash_command("/skills"),
        Ok(Some(SlashCommand::Skills))
    );
    let error = parse_slash_command("/skills review").unwrap_err();
    assert!(
        error.0.contains("/skills takes no argument"),
        "the error says so, got: {error}"
    );
}

/// The command is in the one catalogue, the `/help` listing and the per-name
/// help, so no surface can offer it without the others knowing.
#[test]
fn skills_is_in_the_catalogue_and_the_help() {
    assert!(catalog::is_command("skills"));
    let listing = help_text();
    assert!(listing.contains("/skills — "), "{listing}");
    let none = crate::slash::user_commands::UserCommands::default();
    let help = help_for(Some("skills"), &none);
    assert!(help.contains("skills"), "{help}");
    assert!(!help.starts_with("No help for"), "{help}");
}
