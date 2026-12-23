/// A first word that is a path is part of a message, not a command.
#[test]
fn a_line_that_starts_with_a_path_is_a_message() {
    for line in [
        "/usr/bin/env what does this do?",
        "  /etc/hosts\nwhat is in it",
        "// a comment to explain",
    ] {
        assert_eq!(parse_slash_command(line), Ok(None), "{line}");
    }
    // One segment names something that exists.
    #[cfg(unix)]
    assert_eq!(parse_slash_command("/tmp is it writable?"), Ok(None));
}

/// A plain unknown word is still refused, and a lone slash is not a path.
#[test]
fn a_plain_unknown_word_is_still_refused() {
    for line in ["/no-such-thing-here", "/zzzzzzzz now", "/"] {
        let error = parse_slash_command(line).unwrap_err();
        assert!(error.0.contains("unknown command"), "{line}: {}", error.0);
    }
}

/// The hint names only commands the surface can run.
#[test]
fn the_suggestion_names_only_commands_the_surface_runs() {
    let error = crate::slash::parse_slash_command_where("/setu", |name| name != "setup")
        .unwrap_err();
    assert!(!error.0.contains("/setup"), "{}", error.0);
    let error = crate::slash::parse_slash_command_where("/setu", |_| true).unwrap_err();
    assert!(error.0.contains("did you mean /setup"), "{}", error.0);
}
