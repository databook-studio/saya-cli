//! The words about packages, shared by every adapter: plain text with no
//! colour, so the CLI prints it as is and the TUI card wraps it.

use super::lock::Entry;
use super::ops::{AddPlan, Row, Status};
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
            item.name, item.description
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
