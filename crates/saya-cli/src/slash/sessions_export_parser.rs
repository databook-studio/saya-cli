/// The parsed `/sessions export` tail: where to write (default
/// `./saya-session-<id>.md`) and whether an existing file may be replaced.
/// The same two inputs `saya sessions export --output/--overwrite` takes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SessionsExportRequest {
    pub path: Option<String>,
    pub overwrite: bool,
}

/// Parses what follows `/sessions export`: at most one path (words joined
/// with single spaces) and the `--overwrite` flag in any position.
fn parse_sessions_export(tail: &str) -> Result<SessionsExportRequest, SlashParseError> {
    let mut overwrite = false;
    let mut words: Vec<&str> = Vec::new();
    for word in tail.split_whitespace() {
        match word {
            "--overwrite" => overwrite = true,
            flag if flag.starts_with("--") => {
                return Err(SlashParseError(format!(
                    "unknown /sessions export option: {flag} \
                     (usage: /sessions export [<path>] [--overwrite])"
                )));
            }
            other => words.push(other),
        }
    }
    let path = (!words.is_empty()).then(|| words.join(" "));
    Ok(SessionsExportRequest { path, overwrite })
}
