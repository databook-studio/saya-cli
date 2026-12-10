//! `saya package add|list|verify|remove`: the CLI adapter over the package
//! operations in `plugins::packages::ops`. It parses arguments, asks the one
//! confirmation, and prints the shared wording; no policy lives here.

use std::path::PathBuf;

use crate::cli::PackageCommand;
use crate::commands::output::{failure_message, result};
use crate::plugins::packages::fetch::{Fetcher, Source, source::SourceError};
use crate::plugins::packages::registry::Roots;
use crate::plugins::packages::registry::Scope;
use crate::plugins::packages::{ops, render};
use crate::render::RenderFormat;

/// Exit code for an expected package failure.
pub(crate) const EXIT_PACKAGE_ERROR: i32 = 1;

/// Everything the adapter touches, so a test can run it over a temporary home.
pub(crate) struct Env<'a> {
    pub(crate) roots: Roots,
    /// The project folder a `--project` action means, when there is one.
    pub(crate) workspace: Option<PathBuf>,
    pub(crate) fetcher: Fetcher,
    pub(crate) parse: &'a dyn Fn(&str) -> Result<Source, SourceError>,
    /// Asks a yes/no question; `None` when nobody can be asked.
    pub(crate) confirm: &'a mut dyn FnMut(&str) -> Option<bool>,
}

/// The real folders, fetcher and terminal.
pub(crate) fn run(
    command: PackageCommand,
    format: RenderFormat,
) -> Result<i32, Box<dyn std::error::Error>> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let workspace = crate::interactive::session_workspace::resolve_root(None, &cwd)
        .ok()
        .flatten();
    let roots = Roots::current();
    let fetcher = Fetcher::new(roots.state_dir.join("packages-tmp"));
    let mut confirm = ask_on_terminal;
    let mut env = Env {
        roots,
        workspace,
        fetcher,
        parse: &Source::parse,
        confirm: &mut confirm,
    };
    run_with(command, format, &mut env)
}

/// Prints the question on stderr and reads one line, when stdin is a terminal.
fn ask_on_terminal(text: &str) -> Option<bool> {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return None;
    }
    eprint!("{text}\nInstall it? [y/N] ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).ok()?;
    Some(matches!(line.trim(), "y" | "Y" | "yes"))
}

pub(crate) fn run_with(
    command: PackageCommand,
    format: RenderFormat,
    env: &mut Env<'_>,
) -> Result<i32, Box<dyn std::error::Error>> {
    match command {
        PackageCommand::Add {
            source,
            project,
            yes,
        } => add(&source, project, yes, format, env),
        PackageCommand::List => {
            let (rows, problems) = ops::rows(&env.roots, env.workspace.as_deref());
            result(render::list_text(&rows, &problems), format)
        }
        PackageCommand::Show { name } => {
            match ops::show(
                &env.roots,
                env.workspace.as_deref(),
                &name,
                env!("CARGO_PKG_VERSION"),
            ) {
                Ok(details) => {
                    let text = render::show_text(&details);
                    if details
                        .iter()
                        .any(|d| matches!(d.content, ops::Content::Failed(_)))
                    {
                        failure_message(EXIT_PACKAGE_ERROR, text, format)
                    } else {
                        result(text, format)
                    }
                }
                Err(error) => failure_message(EXIT_PACKAGE_ERROR, error.to_string(), format),
            }
        }
        PackageCommand::Verify => {
            let (rows, problems) = ops::rows(&env.roots, env.workspace.as_deref());
            let (text, ok) = render::verify_text(&rows, &problems);
            if ok {
                result(text, format)
            } else {
                failure_message(EXIT_PACKAGE_ERROR, text, format)
            }
        }
        PackageCommand::Update { name, project, yes } => update(name, project, yes, format, env),
        PackageCommand::Remove { name, project } => {
            let scope = scope_of(project);
            match ops::remove(&env.roots, scope, env.workspace.as_deref(), &name) {
                Ok(entry) => result(format!("Removed {}.", entry.name), format),
                Err(error) => failure_message(EXIT_PACKAGE_ERROR, error.to_string(), format),
            }
        }
    }
}

fn scope_of(project: bool) -> Scope {
    if project { Scope::Project } else { Scope::User }
}

fn add(
    spec: &str,
    project: bool,
    yes: bool,
    format: RenderFormat,
    env: &mut Env<'_>,
) -> Result<i32, Box<dyn std::error::Error>> {
    let scope = scope_of(project);
    let fail = |message: String| failure_message(EXIT_PACKAGE_ERROR, message, format);
    if scope == Scope::Project && env.workspace.is_none() {
        return fail(ops::OpError::NoWorkspace.to_string());
    }
    let source = match (env.parse)(spec) {
        Ok(source) => source,
        Err(error) => return fail(error.to_string()),
    };
    if let Err(error) = ops::ensure_room(&env.roots, scope, env.workspace.as_deref()) {
        return fail(error.to_string());
    }
    let plan = match ops::plan_add(&env.fetcher, source, env!("CARGO_PKG_VERSION")) {
        Ok(plan) => plan,
        Err(error) => return fail(error.to_string()),
    };
    let summary = render::summary(&plan);
    if !yes {
        match (env.confirm)(&summary) {
            Some(true) => {}
            Some(false) => return fail("Not installed; nothing was changed.".into()),
            None => {
                return fail(format!(
                    "{summary}\nThere is no terminal to ask on; nothing was changed. \
                     Run it again with --yes to install."
                ));
            }
        }
    }
    match ops::install(&env.roots, scope, env.workspace.as_deref(), &plan) {
        Ok(entry) => {
            let line = render::installed_line(&entry, scope);
            result(
                if yes {
                    format!("{summary}\n{line}")
                } else {
                    line
                },
                format,
            )
        }
        Err(error) => fail(error.to_string()),
    }
}

#[cfg(test)]
mod show_tests;
#[cfg(all(test, unix))]
mod tests;
#[cfg(all(test, unix))]
mod update_tests;

/// `saya package update`: for each package, show what the ref points at now
/// and re-pin only on a yes. One failure does not stop the others.
fn update(
    name: Option<String>,
    project: bool,
    yes: bool,
    format: RenderFormat,
    env: &mut Env<'_>,
) -> Result<i32, Box<dyn std::error::Error>> {
    let scope = scope_of(project);
    let version = env!("CARGO_PKG_VERSION");
    let names = match name {
        Some(name) => vec![name],
        None => {
            let (rows, _) = ops::rows(&env.roots, env.workspace.as_deref());
            rows.into_iter()
                .filter(|row| row.scope == scope)
                .map(|row| row.entry.name)
                .collect()
        }
    };
    if names.is_empty() {
        return result("No packages to update.".into(), format);
    }
    let (mut lines, mut failed) = (Vec::new(), false);
    for name in names {
        let outcome = ops::plan_update(
            &env.roots,
            scope,
            env.workspace.as_deref(),
            &env.fetcher,
            &name,
            version,
        );
        let plan = match outcome {
            Ok(ops::Outcome::UpToDate(entry)) => {
                lines.push(format!("{} is up to date.", entry.name));
                continue;
            }
            Ok(ops::Outcome::Plan(plan)) => plan,
            Err(error) => {
                failed = true;
                lines.push(format!("{name}: {error}"));
                continue;
            }
        };
        let text = render::update_text(&plan);
        let go = yes
            || match (env.confirm)(&text) {
                Some(answer) => answer,
                None => {
                    failed = true;
                    lines.push(format!(
                        "{text}\n{name}: no terminal to ask on; left as it was. Use --yes."
                    ));
                    continue;
                }
            };
        if !go {
            failed = true;
            lines.push(format!("{name}: left as it was."));
            continue;
        }
        match ops::apply_update(&env.roots, env.workspace.as_deref(), &plan) {
            Ok(entry) => lines.push(format!(
                "{}Updated {} to {}.",
                if yes {
                    format!("{text}\n")
                } else {
                    String::new()
                },
                entry.name,
                &entry.commit[..7]
            )),
            Err(error) => {
                failed = true;
                lines.push(format!("{name}: {error}"));
            }
        }
    }
    let text = lines.join("\n");
    if failed {
        failure_message(EXIT_PACKAGE_ERROR, text, format)
    } else {
        result(text, format)
    }
}
