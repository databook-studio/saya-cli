use clap::{CommandFactory, Parser};
use saya_cli::{Cli, Command, FormatArg, RenderFormat, TerminalEvent, render_event};
#[cfg(feature = "databases")]
use saya_cli::{SessionAction, SessionState, SlashCommand, parse_slash_command};

#[test]
fn help_exposes_interactive_and_automation_flags() {
    let help = Cli::command().render_help().to_string();
    for flag in [
        "--continue",
        "--resume",
        "--include-profile",
        "--approval-mode",
        "--env-file",
        "--allow-data-sharing",
        "--non-interactive",
    ] {
        assert!(help.contains(flag), "missing {flag}");
    }
}

#[test]
fn parser_is_public_and_testable() {
    let cli = Cli::try_parse_from([
        "saya",
        "--profile",
        "analytics",
        "--format",
        "json",
        "ask",
        "revenue",
    ])
    .unwrap();
    assert_eq!(cli.options.profile.as_deref(), Some("analytics"));
    assert_eq!(cli.options.format, FormatArg::Json);
    assert!(
        matches!(cli.command, Some(Command::Ask { prompt: Some(value), .. }) if value == "revenue")
    );
}

#[cfg(feature = "databases")]
#[test]
fn slash_commands_parse_and_state_transitions_are_deterministic() {
    let mut state = SessionState::new("one", None, "model-a");
    assert_eq!(
        parse_slash_command("/connect analytics").unwrap(),
        Some(SlashCommand::Db(saya_cli::DbSlash::Connect(
            "analytics".into()
        )))
    );
    let selected = state.apply(
        SlashCommand::Db(saya_cli::DbSlash::Connect("analytics".into())),
        &["analytics".into()],
    );
    assert!(
        matches!(selected, SessionAction::Message(ref message) if message == "Selected profile: analytics")
    );
    assert!(matches!(
        state.apply(
            SlashCommand::Db(saya_cli::DbSlash::Connect("unknown".into())),
            &["analytics".into()]
        ),
        SessionAction::Error(_)
    ));
    assert!(matches!(
        state.apply(
            SlashCommand::Db(saya_cli::DbSlash::Include("unknown".into())),
            &["analytics".into()]
        ),
        SessionAction::Error(_)
    ));
    state.apply(
        SlashCommand::Db(saya_cli::DbSlash::Include("staging".into())),
        &["analytics".into(), "staging".into()],
    );
    state.apply(SlashCommand::Privacy(Some(true)), &[]);
    // `/approvals never` is `/mode never`: the pure state layer hands the one
    // switch to the loop and moves nothing itself, and the request keeps the
    // spelling so the loop can say the alias is an alias.
    let applied = state.apply(
        parse_slash_command("/approvals never").unwrap().unwrap(),
        &[],
    );
    let SessionAction::Mode(request) = applied else {
        panic!("a named mode is handed to the loop as a switch, got {applied:?}");
    };
    assert_eq!(request.value, Some(saya_agent::PermissionMode::Never));
    assert!(
        request.via_approvals_alias,
        "the alias says it is the alias"
    );
    assert_eq!(state.profile.as_deref(), Some("analytics"));
    assert_eq!(state.included_profiles, vec!["staging"]);
    assert!(state.allow_data_sharing);
    assert_eq!(
        state.approval_mode, "ask",
        "the state moves in the switch, not in the pure apply"
    );
    assert!(matches!(
        state.apply(
            SlashCommand::Sessions(saya_cli::SessionsRequest {
                via_history_alias: true,
            }),
            &[]
        ),
        SessionAction::History(true)
    ));
    assert!(matches!(
        state.apply(SlashCommand::Db(saya_cli::DbSlash::Schema(false)), &[]),
        SessionAction::Db(saya_cli::DbSlash::Schema(false))
    ));
    assert_eq!(state.apply(SlashCommand::Exit, &[]), SessionAction::Exit);
}

#[test]
fn renderer_separates_diagnostics_and_emits_stable_envelopes() {
    let result = render_event(
        &TerminalEvent::Result {
            message: "ok".into(),
        },
        RenderFormat::Json,
    );
    assert_eq!(result.stderr, "");
    assert_eq!(result.stdout, "{\"event\":\"result\",\"message\":\"ok\"}\n");
    let diagnostic = render_event(
        &TerminalEvent::Diagnostic {
            message: "safe".into(),
        },
        RenderFormat::Ndjson,
    );
    assert_eq!(diagnostic.stdout, "");
    assert_eq!(
        diagnostic.stderr,
        "{\"event\":\"diagnostic\",\"message\":\"safe\"}\n"
    );
    let complete = render_event(&TerminalEvent::Complete, RenderFormat::Ndjson);
    assert_eq!(complete.stdout, "{\"event\":\"complete\"}\n");
    assert_eq!(complete.stderr, "");
}
