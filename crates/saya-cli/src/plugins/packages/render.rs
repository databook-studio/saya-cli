//! The words about packages, shared by every adapter: plain text with no
//! colour, so the CLI prints it as is and the TUI card wraps it.

use super::lock::Entry;
use super::ops::{AddPlan, Change, Content, Details, Row, Status, UpdatePlan};
use super::registry::Scope;
use super::tree::Item;

fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

fn items(out: &mut String, title: &str, prefix: &str, list: &[Item]) {
    if list.is_empty() {
        return;
    }
    out.push_str(&format!("\n  {title} ({}):", list.len()));
    for item in list {
        out.push_str(&format!(
            "\n    {prefix}{} - {}",
            item.name,
            plain(&item.description)
        ));
    }
}

/// What a fetched package holds, for the confirmation before it is installed.
pub(crate) fn summary(plan: &AddPlan) -> String {
    let manifest = &plan.package.manifest;
    let pin = plan
        .source
        .reference
        .as_deref()
        .map_or(String::new(), |r| format!(" @ {r}"));
    let mut out = format!(
        "Package {} {}: {}\n  from {}{pin}\n  commit {}\n  {} files, {} bytes",
        manifest.name,
        manifest.version,
        manifest.description,
        plan.source.url,
        plan.commit,
        plan.package.files.len(),
        plan.package.total_bytes(),
    );
    items(&mut out, "commands", "/", &plan.package.commands);
    items(&mut out, "skills", "", &plan.package.skills);
    out.push_str("\nIt is text for the model: it grants no permission and nothing in it runs.");
    out
}

/// The lines of the TUI trust card for a project package that is not trusted
/// yet. Only what the lock states: nothing has been fetched.
pub(crate) fn card_lines(entry: &Entry) -> Vec<String> {
    vec![
        format!("This project asks to load the package {}.", entry.name),
        format!("From {} at commit {}.", entry.url, short(&entry.commit)),
        "Trusting it fetches that commit and adds its commands and skills to this session.".into(),
        "It is text for the model: it runs nothing and grants nothing.".into(),
    ]
}

fn scope_label(scope: Scope) -> &'static str {
    match scope {
        Scope::User => "user",
        Scope::Project => "project",
    }
}

fn status_label(status: &Status) -> String {
    match status {
        Status::Ok => "ok".into(),
        Status::Missing => "files missing".into(),
        Status::Changed(why) => format!("CHANGED ({why})"),
        Status::Untrusted => "not trusted".into(),
    }
}

fn problems(out: &mut String, problems: &[String]) {
    for line in problems {
        out.push_str(&format!("\n  {line}"));
    }
}

/// `saya package list`.
pub(crate) fn list_text(rows: &[Row], problem_lines: &[String]) -> String {
    let mut out = if rows.is_empty() {
        "No packages installed.".to_owned()
    } else {
        let width = rows.iter().map(|r| r.entry.name.len()).max().unwrap_or(0);
        let mut text = format!("Packages ({}):", rows.len());
        for row in rows {
            text.push_str(&format!(
                "\n  {:<width$}  {:<7}  {}  {}  {}",
                row.entry.name,
                scope_label(row.scope),
                short(&row.entry.commit),
                status_label(&row.status),
                row.entry.url
            ));
        }
        text
    };
    problems(&mut out, problem_lines);
    out
}

/// `saya package verify`: the text, and whether everything matched.
pub(crate) fn verify_text(rows: &[Row], problem_lines: &[String]) -> (String, bool) {
    let bad = rows.iter().filter(|r| r.status != Status::Ok).count() + problem_lines.len();
    let mut out = if rows.is_empty() && problem_lines.is_empty() {
        "No packages installed.".to_owned()
    } else {
        format!("{} package(s) checked, {bad} not ok.", rows.len())
    };
    for row in rows {
        out.push_str(&format!(
            "\n  {} ({}): {}",
            row.entry.name,
            scope_label(row.scope),
            status_label(&row.status)
        ));
    }
    problems(&mut out, problem_lines);
    (out, bad == 0)
}

/// The one line said after an install.
pub(crate) fn installed_line(entry: &Entry, scope: Scope) -> String {
    format!(
        "Installed {}@{} for the {}.",
        entry.name,
        short(&entry.commit),
        if scope == Scope::User {
            "user"
        } else {
            "project"
        }
    )
}

/// Most changed files listed before the rest are only counted.
const MAX_CHANGES_SHOWN: usize = 30;

/// What an update would change, for the confirmation before it re-pins.
pub(crate) fn update_text(plan: &UpdatePlan) -> String {
    let (added, removed, changed) =
        plan.changes
            .iter()
            .fold((0, 0, 0), |(a, r, c), change| match change {
                Change::Added(_) => (a + 1, r, c),
                Change::Removed(_) => (a, r + 1, c),
                Change::Changed(_) => (a, r, c + 1),
            });
    let mut out = format!(
        "{}: {} -> {}\n  from {}\n  {} added, {} removed, {} changed",
        plan.old.name,
        short(&plan.old.commit),
        plan.new.commit,
        plan.old.url,
        added,
        removed,
        changed
    );
    for change in plan.changes.iter().take(MAX_CHANGES_SHOWN) {
        let (mark, path) = match change {
            Change::Added(p) => ('+', p),
            Change::Removed(p) => ('-', p),
            Change::Changed(p) => ('~', p),
        };
        out.push_str(&format!("\n    {mark} {path}"));
    }
    if plan.changes.len() > MAX_CHANGES_SHOWN {
        out.push_str(&format!(
            "\n    ... and {} more",
            plan.changes.len() - MAX_CHANGES_SHOWN
        ));
    }
    items(&mut out, "commands now", "/", &plan.new.package.commands);
    items(&mut out, "skills now", "", &plan.new.package.skills);
    out
}

/// A description is one declared line; anything that could steer the terminal
/// is dropped.
fn plain(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

fn listed(out: &mut String, title: &str, prefix: &str, list: &[Item]) {
    if list.is_empty() {
        out.push_str(&format!("\n  {title}: none"));
        return;
    }
    items(out, title, prefix, list);
}

fn yes_no(flag: bool) -> &'static str {
    if flag { "yes" } else { "no" }
}

fn show_one(details: &Details) -> String {
    let entry = &details.entry;
    let mut out = format!(
        "Package {}\n  scope: {}\n  url: {}\n  commit: {}\n  digest: {}",
        entry.name,
        scope_label(details.scope),
        entry.url,
        entry.commit,
        entry.digest
    );
    if let Some(trusted) = details.trusted {
        out.push_str(&format!(
            "\n  trust: {}",
            if trusted { "trusted" } else { "not trusted" }
        ));
    }
    match &details.content {
        Content::Verified {
            version,
            commands,
            skills,
            readme,
            license,
        } => {
            out.push_str(&format!("\n  version: {}", plain(version)));
            listed(&mut out, "commands", "/", commands);
            listed(&mut out, "skills", "", skills);
            out.push_str(&format!(
                "\n  README: {}\n  LICENSE: {}",
                yes_no(*readme),
                yes_no(*license)
            ));
        }
        Content::Failed(why) => out.push_str(&format!(
            "\n  verification failed: {why}\n  nothing is listed from its files"
        )),
        Content::Withheld => out.push_str(
            "\n  not trusted in this project: its files are not read or listed until you trust it",
        ),
    }
    out
}

/// `saya package show`: one block per scope that holds the package.
pub(crate) fn show_text(details: &[Details]) -> String {
    details
        .iter()
        .map(show_one)
        .collect::<Vec<_>>()
        .join("\n\n")
}
