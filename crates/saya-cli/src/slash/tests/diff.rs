/// `/diff` is the whole-session view; `turn` names the per-turn one. No other
/// word and no second argument: a typo is named, never read as a view.
#[test]
fn diff_grammar_parses_both_views() {
    use crate::commands::recovery::RecoveryCommand;
    for line in ["/diff", "/diff session"] {
        assert_eq!(
            parse_slash_command(line),
            Ok(Some(SlashCommand::Recovery(RecoveryCommand::SessionDiff))),
            "{line}"
        );
    }
    assert_eq!(
        parse_slash_command("/diff turn"),
        Ok(Some(SlashCommand::Recovery(RecoveryCommand::TurnDiff)))
    );
}

#[test]
fn diff_malformed_forms_are_usage_errors() {
    for line in ["/diff bogus", "/diff turn extra", "/diff session turn"] {
        let error = parse_slash_command(line).unwrap_err();
        assert!(
            error.0.contains("/diff [session|turn]"),
            "{line}: the usage is named: {error}"
        );
    }
}
