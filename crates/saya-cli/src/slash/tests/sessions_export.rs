/// `/sessions export [<path>] [--overwrite]` is the saved-session export.
#[test]
fn test_parse_sessions_export_forms() {
    assert_eq!(
        parse_slash_command("/sessions export"),
        Ok(Some(SlashCommand::SessionsExport(
            SessionsExportRequest::default()
        )))
    );
    assert_eq!(
        parse_slash_command("/sessions export notes/out.md"),
        Ok(Some(SlashCommand::SessionsExport(SessionsExportRequest {
            path: Some("notes/out.md".into()),
            overwrite: false,
        })))
    );
    assert_eq!(
        parse_slash_command("/sessions export --overwrite out.md"),
        Ok(Some(SlashCommand::SessionsExport(SessionsExportRequest {
            path: Some("out.md".into()),
            overwrite: true,
        })))
    );
}

/// An unknown option is a usage error naming the form, never a path.
#[test]
fn test_parse_sessions_export_rejects_unknown_options() {
    let error = parse_slash_command("/sessions export --force out.md").unwrap_err();
    assert!(error.0.contains("usage: /sessions export"), "{}", error.0);
}

/// The `/sessions` usage error names `export` among the valid forms.
#[test]
fn test_sessions_usage_names_export() {
    let error = parse_slash_command("/sessions bogus").unwrap_err();
    assert!(error.0.contains("/sessions export"), "{}", error.0);
}
