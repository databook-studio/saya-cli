//! Every `saya …` command line a reference page shows in a shell block must
//! parse against the real clap surface. The pages are prose, so lines with
//! placeholders (`<id>`), pipes, shell variables, or elisions are skipped —
//! they are not a command a reader can run as written. A stale subcommand or
//! flag in a runnable example fails here.

use clap::Parser;
use clap::error::ErrorKind;
use saya_cli::Cli;

/// The reference pages whose shell blocks are executable claims.
const PAGES: &[(&str, &str)] = &[
    (
        "docs/reference/cli.md",
        include_str!("../../../../docs/reference/cli.md"),
    ),
    (
        "docs/reference/cli-setup.md",
        include_str!("../../../../docs/reference/cli-setup.md"),
    ),
    (
        "docs/reference/cli-headless.md",
        include_str!("../../../../docs/reference/cli-headless.md"),
    ),
    (
        "docs/reference/slash-commands.md",
        include_str!("../../../../docs/reference/slash-commands.md"),
    ),
    (
        "docs/reference/configuration.md",
        include_str!("../../../../docs/reference/configuration.md"),
    ),
    (
        "docs/reference/config-providers.md",
        include_str!("../../../../docs/reference/config-providers.md"),
    ),
    (
        "docs/reference/config-model-requests.md",
        include_str!("../../../../docs/reference/config-model-requests.md"),
    ),
    (
        "docs/reference/config-limits.md",
        include_str!("../../../../docs/reference/config-limits.md"),
    ),
    (
        "docs/reference/config-tools.md",
        include_str!("../../../../docs/reference/config-tools.md"),
    ),
    (
        "docs/reference/config-interface-and-state.md",
        include_str!("../../../../docs/reference/config-interface-and-state.md"),
    ),
    (
        "docs/using/coding.md",
        include_str!("../../../../docs/using/coding.md"),
    ),
    (
        "docs/using/sessions.md",
        include_str!("../../../../docs/using/sessions.md"),
    ),
    (
        "docs/using/investigations.md",
        include_str!("../../../../docs/using/investigations.md"),
    ),
    (
        "docs/using/approvals-and-modes.md",
        include_str!("../../../../docs/using/approvals-and-modes.md"),
    ),
    (
        "docs/capabilities/files-and-shell.md",
        include_str!("../../../../docs/capabilities/files-and-shell.md"),
    ),
    (
        "docs/capabilities/helpers-and-jobs.md",
        include_str!("../../../../docs/capabilities/helpers-and-jobs.md"),
    ),
    (
        "docs/capabilities/jobs-lifecycle.md",
        include_str!("../../../../docs/capabilities/jobs-lifecycle.md"),
    ),
    (
        "docs/capabilities/mcp.md",
        include_str!("../../../../docs/capabilities/mcp.md"),
    ),
    (
        "docs/capabilities/hooks.md",
        include_str!("../../../../docs/capabilities/hooks.md"),
    ),
    (
        "docs/capabilities/web.md",
        include_str!("../../../../docs/capabilities/web.md"),
    ),
    (
        "docs/capabilities/memory.md",
        include_str!("../../../../docs/capabilities/memory.md"),
    ),
    (
        "docs/capabilities/databases.md",
        include_str!("../../../../docs/capabilities/databases.md"),
    ),
    (
        "docs/capabilities/databases-connections.md",
        include_str!("../../../../docs/capabilities/databases-connections.md"),
    ),
    (
        "docs/installation.md",
        include_str!("../../../../docs/installation.md"),
    ),
    (
        "docs/providers.md",
        include_str!("../../../../docs/providers.md"),
    ),
    (
        "docs/getting-started.md",
        include_str!("../../../../docs/getting-started.md"),
    ),
    (
        "docs/using/analysis.md",
        include_str!("../../../../docs/using/analysis.md"),
    ),
];

/// Split one shell word sequence, honouring single and double quotes.
fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for ch in line.chars() {
        match (quote, ch) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => current.push(c),
            (None, '\'' | '"') => quote = Some(ch),
            (None, c) if c.is_whitespace() => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            (None, c) => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// The runnable `saya` lines in the page's ```bash / ```sh blocks, with
/// backslash continuations joined and trailing comments removed.
fn runnable_lines(page: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut in_shell = false;
    let mut pending = String::new();
    for raw in page.lines() {
        let trimmed = raw.trim();
        if let Some(fence) = trimmed.strip_prefix("```") {
            in_shell = !in_shell && matches!(fence, "bash" | "sh");
            continue;
        }
        if !in_shell {
            continue;
        }
        let mut line = trimmed.to_string();
        if pending.is_empty() && !line.starts_with("saya ") {
            continue;
        }
        if let Some((before, _)) = line.split_once(" #") {
            line.truncate(before.len());
        }
        let continued = line.ends_with('\\');
        if continued {
            line.pop();
            line.push(' ');
            pending.push_str(line.trim_end());
            pending.push(' ');
            continue;
        }
        pending.push_str(line.trim());
        lines.push(std::mem::take(&mut pending));
    }
    lines
}

fn is_runnable(line: &str) -> bool {
    !line.contains('<')
        && !line.contains('>')
        && !line.contains("...")
        && !line.contains('|')
        && !line.contains('$')
        && !line.contains('\n')
}

#[test]
fn every_runnable_documented_command_parses() {
    let mut checked = 0;
    let mut failures = Vec::new();
    for (page, body) in PAGES {
        for line in runnable_lines(body) {
            if !is_runnable(&line) {
                continue;
            }
            checked += 1;
            let argv = words(&line);
            match Cli::try_parse_from(&argv) {
                Ok(_) => {}
                // `--version` and `--help` are successful parses that clap
                // reports as display errors.
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::DisplayVersion | ErrorKind::DisplayHelp
                    ) => {}
                Err(error) => failures.push(format!("{page}: `{line}`\n    {error}")),
            }
        }
    }
    assert!(
        failures.is_empty(),
        "documented commands that no longer parse:\n{}",
        failures.join("\n")
    );
    assert!(
        checked >= 20,
        "the scan must actually cover the reference pages; checked {checked}"
    );
}
