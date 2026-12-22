#[cfg(feature = "databases")]
#[test]
fn test_parse_chart_command() {
    assert_eq!(
        parse_slash_command("/chart"),
        Ok(Some(SlashCommand::Db(crate::slash::db::DbSlash::Chart("".into()))))
    );
    assert_eq!(
        parse_slash_command("/chart foo"),
        Ok(Some(SlashCommand::Db(crate::slash::db::DbSlash::Chart("foo".into()))))
    );
}

#[cfg(feature = "databases")]
#[test]
fn test_parse_explain_command() {
    assert_eq!(
        parse_slash_command("/explain"),
        Ok(Some(SlashCommand::Db(crate::slash::db::DbSlash::Explain("".into()))))
    );
    assert_eq!(
        parse_slash_command("/explain SELECT 1"),
        Ok(Some(SlashCommand::Db(crate::slash::db::DbSlash::Explain("SELECT 1".into()))))
    );
}

#[cfg(feature = "databases")]
#[test]
fn test_parse_columns_command() {
    assert_eq!(
        parse_slash_command("/columns"),
        Ok(Some(SlashCommand::Db(crate::slash::db::DbSlash::Columns(None))))
    );
    assert_eq!(
        parse_slash_command("/columns id, total"),
        Ok(Some(SlashCommand::Db(crate::slash::db::DbSlash::Columns(Some("id, total".into())))))
    );
    assert_eq!(
        parse_slash_command("/columns all"),
        Ok(Some(SlashCommand::Db(crate::slash::db::DbSlash::Columns(Some("all".into())))))
    );
}

#[cfg(feature = "databases")]
#[test]
fn test_unknown_command_suggestion() {
    let err = parse_slash_command("/conect prod").unwrap_err();
    assert!(
        err.0.contains("did you mean /connect"),
        "expected suggestion in error message, got: {}",
        err.0
    );

    let err = parse_slash_command("/zzzzzzzz").unwrap_err();
    assert!(
        !err.0.contains("did you mean"),
        "unexpected suggestion in error message, got: {}",
        err.0
    );

    assert_eq!(
        parse_slash_command("/connect prod"),
        Ok(Some(SlashCommand::Db(crate::slash::db::DbSlash::Connect("prod".into()))))
    );
}

/// `/history` and `/sessions` are both still known commands, and
/// `exit`/`quit` are a
/// deliberate conventional alias pair. The typo suggester
/// must still resolve anything it resolved before for names that still
/// exist — so a near-miss on each lands on the kept name, never on a
/// removed one.
#[test]
fn kept_alias_pairs_still_parse_and_suggest() {
    // Both names still parse.
    assert_eq!(
        parse_slash_command("/history"),
        Ok(Some(SlashCommand::Sessions(SessionsRequest::history())))
    );
    assert_eq!(
        parse_slash_command("/sessions"),
        Ok(Some(SlashCommand::Sessions(SessionsRequest::default())))
    );
    assert_eq!(parse_slash_command("/exit"), Ok(Some(SlashCommand::Exit)));
    assert_eq!(parse_slash_command("/quit"), Ok(Some(SlashCommand::Exit)));

    // A one-char typo on a kept name suggests that name, not something else.
    assert_eq!(registry::closest_command("histor"), Some("history"));
    assert_eq!(registry::closest_command("session"), Some("sessions"));
    // `quit` is a deliberate alias of `exit`; a near-miss still lands on a
    // known name (the suggester picks the closest, never a removed one).
    assert_eq!(registry::closest_command("exi"), Some("exit"));
}

/// `/run` keeps its tail verbatim — the nested child's parser is the
/// authority on it — and `/run cancel <id>` is the subcommand form, the
/// same disambiguation the headless `saya run` grammar gives.
#[test]
fn test_parse_run_and_run_cancel() {
    assert_eq!(
        parse_slash_command("/run survey the data --allow workspace-write"),
        Ok(Some(SlashCommand::Run(
            "survey the data --allow workspace-write".into()
        )))
    );
    assert_eq!(
        parse_slash_command("/run resume r-1"),
        Ok(Some(SlashCommand::Run("resume r-1".into())))
    );
    assert_eq!(
        parse_slash_command("/run cancel r-1"),
        Ok(Some(SlashCommand::RunCancel("r-1".into())))
    );
    assert_eq!(
        parse_slash_command("/run  cancel  r-1 "),
        Ok(Some(SlashCommand::RunCancel("r-1".into())))
    );
    // A bare /run and a cancelless id are usage errors with guidance.
    assert!(parse_slash_command("/run").is_err());
    assert!(parse_slash_command("/run cancel").is_err());
}

/// `/runs` lists without an id and shows one with it.
#[test]
fn test_parse_runs() {
    assert_eq!(
        parse_slash_command("/runs"),
        Ok(Some(SlashCommand::Runs(None)))
    );
    assert_eq!(
        parse_slash_command("/runs r-1"),
        Ok(Some(SlashCommand::Runs(Some("r-1".into()))))
    );
}

/// `/allow` carries the scopes as stated, whitespace-separated, and
/// `/allow` alone is not a listing — it is a usage error pointing at
/// the one view (`/permissions`), and its alias `/grants` parses bare.
#[test]
fn test_parse_allow_and_permissions() {
    assert_eq!(
        parse_slash_command("/allow sql:analytics"),
        Ok(Some(SlashCommand::Allow(vec!["sql:analytics".into()])))
    );
    assert_eq!(
        parse_slash_command("/allow sql:analytics runner:report"),
        Ok(Some(SlashCommand::Allow(vec![
            "sql:analytics".into(),
            "runner:report".into()
        ])))
    );
    assert_eq!(
        parse_slash_command("/permissions"),
        Ok(Some(SlashCommand::Permissions(
            PermissionsRequest::permissions()
        )))
    );
    assert_eq!(
        parse_slash_command("/grants"),
        Ok(Some(SlashCommand::Permissions(PermissionsRequest::grants())))
    );
    // Trailing arguments are ignored, like /doctor's.
    assert_eq!(
        parse_slash_command("/grants now"),
        Ok(Some(SlashCommand::Permissions(PermissionsRequest::grants())))
    );
    assert_eq!(
        parse_slash_command("/permissions now"),
        Ok(Some(SlashCommand::Permissions(
            PermissionsRequest::permissions()
        )))
    );
    assert_eq!(
        parse_slash_command("/permissions saved"),
        Ok(Some(SlashCommand::Permissions(PermissionsRequest::saved(
            SavedRulesRequest::List
        ))))
    );
    assert_eq!(
        parse_slash_command("/permissions forget  cargo   test"),
        Ok(Some(SlashCommand::Permissions(PermissionsRequest::saved(
            SavedRulesRequest::Forget("cargo test".into())
        ))))
    );
    assert!(parse_slash_command("/permissions forget").is_err());
    let error = parse_slash_command("/allow").unwrap_err();
    assert!(
        error.0.contains("not a listing") && error.0.contains("/permissions"),
        "the error points at the view, got: {error}"
    );
}

/// `/context` parses bare and ignores trailing text, like `/grants`.
#[test]
fn test_parse_context() {
    assert_eq!(
        parse_slash_command("/context"),
        Ok(Some(SlashCommand::Context))
    );
    assert_eq!(
        parse_slash_command("/context extra"),
        Ok(Some(SlashCommand::Context))
    );
}

/// `/mode` reports bare and switches through the session's one consent grammar
/// — the six values plus `build` as an alias for `ask` — and refuses anything
/// else naming every valid value. The parse is case-sensitive, so `Plan` is an
/// error, not a mode.
#[test]
fn test_parse_mode_reports_switches_and_refuses() {
    use saya_agent::PermissionMode;

    /// The request `/mode <value>` builds.
    fn stated(value: PermissionMode) -> SlashCommand {
        SlashCommand::Mode(crate::slash::ModeRequest {
            value: Some(value),
            ..Default::default()
        })
    }

    assert_eq!(
        parse_slash_command("/mode"),
        Ok(Some(SlashCommand::Mode(
            crate::slash::ModeRequest::default()
        )))
    );
    for (spelling, expected) in [
        ("plan", PermissionMode::Plan),
        ("accept-edits", PermissionMode::AcceptEdits),
        ("bypass", PermissionMode::Bypass),
        ("read-only", PermissionMode::ReadOnly),
        ("never", PermissionMode::Never),
    ] {
        assert_eq!(
            parse_slash_command(&format!("/mode {spelling}")),
            Ok(Some(stated(expected))),
            "/mode {spelling} must state {expected:?}"
        );
    }
    assert_eq!(
        parse_slash_command("/mode build"),
        Ok(Some(stated(PermissionMode::Ask))),
        "`build` is the old spelling of `ask`"
    );
    let error = parse_slash_command("/mode nonsense").unwrap_err();
    assert!(
        error.0.contains("ask")
            && error.0.contains("accept-edits")
            && error.0.contains("plan")
            && error.0.contains("bypass")
            && error.0.contains("read-only")
            && error.0.contains("never"),
        "the error names every valid value, got: {error}"
    );
    assert!(
        parse_slash_command("/mode Plan").is_err(),
        "the parse is case-sensitive"
    );
}
