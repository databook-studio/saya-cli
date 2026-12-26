//! What a worker's own calls tell the team: its current step, the files it
//! changes, the tests it runs; and what its report leaves open.

use serde_json::Value;

use super::TeamLink;

/// The line a worker's report ends with, asked for in its instructions.
pub(crate) const OPEN_ISSUES_INSTRUCTION: &str =
    "End your report with a line `Open issues:` naming what is left undone, or `none`.";

/// The arguments, in the order they say what a call is about, that a step
/// names. A message's text and a write's content are never among them.
const ABOUT: [&str; 7] = ["path", "pattern", "command", "query", "url", "name", "to"];

/// The step a call states: the tool and what it is about, in a few words.
pub(crate) fn step_of(name: &str, arguments: &Value) -> String {
    let about = ABOUT
        .iter()
        .find_map(|key| arguments.get(key).and_then(Value::as_str));
    match about {
        Some(about) => format!("{name} {about}"),
        None => name.to_owned(),
    }
}

/// The program (and subcommand) words that run a project's tests.
const RUNNERS: [&[&str]; 14] = [
    &["cargo", "test"],
    &["cargo", "nextest"],
    &["go", "test"],
    &["dotnet", "test"],
    &["swift", "test"],
    &["mix", "test"],
    &["make", "test"],
    &["make", "check"],
    &["python", "-m", "pytest"],
    &["python3", "-m", "pytest"],
    &["python", "-m", "unittest"],
    &["python3", "-m", "unittest"],
    &["bundle", "exec", "rspec"],
    &["npm", "run", "test"],
];
/// Programs that only run tests, and the package managers whose `test` does.
const TEST_PROGRAMS: [&str; 7] = [
    "pytest", "jest", "vitest", "ctest", "phpunit", "rspec", "tox",
];
const PACKAGE_MANAGERS: [&str; 4] = ["npm", "pnpm", "yarn", "bun"];

/// Whether a shell command runs a project's tests: any one command of it.
pub(crate) fn is_test_command(command: &str) -> bool {
    command
        .split(['\n', ';', '&', '|'])
        .any(|segment| runs_tests(segment.split_whitespace().collect()))
}

fn runs_tests(mut words: Vec<&str>) -> bool {
    while words
        .first()
        .is_some_and(|word| word.contains('=') || matches!(*word, "sudo" | "time" | "exec"))
    {
        words.remove(0);
    }
    let Some(first) = words.first() else {
        return false;
    };
    TEST_PROGRAMS.contains(first)
        || (PACKAGE_MANAGERS.contains(first) && words.get(1) == Some(&"test"))
        || RUNNERS.iter().any(|runner| words.starts_with(runner))
}

/// States a call of the worker's own to the team, before it runs.
pub(crate) fn note_call(link: &TeamLink, name: &str, arguments: &Value) {
    link.hub.note_step(&link.me, &step_of(name, arguments));
    let path = arguments.get("path").and_then(Value::as_str);
    match (name, path) {
        ("write" | "edit" | "notebook_edit" | "create_document" | "delete", Some(path)) => {
            link.hub.note_file(&link.me, path);
        }
        ("shell" | "run_command", _) => {
            let command = arguments.get("command").and_then(Value::as_str);
            if let Some(command) = command.filter(|command| is_test_command(command)) {
                link.hub.note_test(&link.me, command);
            }
        }
        _ => {}
    }
}

/// What the report says is left open, bounded: the items after the last
/// `Open issues:` line, on it (split at `;`) or in the list under it.
pub(crate) fn open_issues(report: &str) -> Vec<String> {
    const KEY: &str = "open issues:";
    let lines: Vec<&str> = report.lines().collect();
    let Some(at) = lines
        .iter()
        .rposition(|line| line.trim().to_lowercase().starts_with(KEY))
    else {
        return Vec::new();
    };
    let rest = lines[at].trim()[KEY.len()..].trim();
    let items: Vec<String> = if rest.is_empty() {
        lines[at + 1..]
            .iter()
            .map(|line| line.trim())
            .take_while(|line| line.starts_with(['-', '*', '\u{2022}']))
            .map(|line| {
                line.trim_start_matches(['-', '*', '\u{2022}', ' '])
                    .to_owned()
            })
            .collect()
    } else {
        rest.split(';').map(|item| item.trim().to_owned()).collect()
    };
    items
        .into_iter()
        .filter(|item| {
            let plain = item.trim_end_matches('.').to_lowercase();
            !plain.is_empty() && !matches!(plain.as_str(), "none" | "n/a" | "nothing")
        })
        .take(super::MAX_TAIL_ITEMS)
        .collect()
}
