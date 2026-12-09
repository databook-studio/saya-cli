//! The CLI adapter over a temporary home and a local repository.

use std::fs;

use super::{Env, run_with};
use crate::cli::PackageCommand;
use crate::commands::output::{capture_output_start, capture_output_take};
use crate::plugins::packages::fetch::{Fetcher, Source};
use crate::plugins::packages::lock::Lock;
use crate::plugins::packages::registry::{Roots, project_lock};
use crate::plugins::packages::store::Store;
use crate::plugins::packages::test_support::Repo;
use crate::render::RenderFormat;

pub(super) const PUBLIC: &str = "https://example.com/team/prompts.git";

pub(super) struct Home {
    serving: std::cell::RefCell<String>,
    config: tempfile::TempDir,
    state: tempfile::TempDir,
    work: tempfile::TempDir,
    scratch: tempfile::TempDir,
}

impl Home {
    pub(super) fn new() -> Self {
        Self {
            serving: std::cell::RefCell::new(String::new()),
            config: tempfile::tempdir().unwrap(),
            state: tempfile::tempdir().unwrap(),
            work: tempfile::tempdir().unwrap(),
            scratch: tempfile::tempdir().unwrap(),
        }
    }

    pub(super) fn serve(&self, repo: &Repo) {
        *self.serving.borrow_mut() = repo.url();
    }

    pub(super) fn roots(&self) -> Roots {
        Roots {
            config_home: self.config.path().into(),
            state_dir: self.state.path().into(),
        }
    }

    /// Runs one command; returns the exit code, stdout and stderr.
    pub(super) fn run(
        &self,
        command: PackageCommand,
        answer: Option<bool>,
    ) -> (i32, String, String, Vec<String>) {
        let mut asked = Vec::new();
        let mut confirm = |text: &str| {
            asked.push(text.to_owned());
            answer
        };
        // The local repository stands behind a public-looking spelling.
        let parse = |spec: &str| {
            crate::plugins::packages::fetch::source::Source::parse(spec).or_else(|error| {
                if spec.starts_with("file://") {
                    Ok(Source {
                        url: spec.to_owned(),
                        reference: None,
                    })
                } else {
                    Err(error)
                }
            })
        };
        let mut env = Env {
            roots: self.roots(),
            workspace: Some(self.work.path().into()),
            fetcher: Fetcher::serving_for_tests(
                self.scratch.path().into(),
                PUBLIC,
                &self.serving.borrow(),
            ),
            parse: &parse,
            confirm: &mut confirm,
        };
        capture_output_start();
        let code = run_with(command, RenderFormat::Text, &mut env).expect("no unexpected error");
        let (out, err) = capture_output_take();
        (code, out, err, asked)
    }
}

pub(super) fn add(source: &str, project: bool, yes: bool) -> PackageCommand {
    PackageCommand::Add {
        source: source.into(),
        project,
        yes,
    }
}

pub(super) fn repo() -> (Repo, String) {
    let repo = Repo::new();
    let commit = repo.good().commit();
    (repo, commit)
}

#[test]
fn add_shows_the_package_asks_once_and_installs() {
    let home = Home::new();
    let (repo, commit) = repo();
    home.serve(&repo);
    let (code, out, _err, asked) = home.run(add(PUBLIC, false, false), Some(true));
    assert_eq!(code, 0, "{out}");
    assert_eq!(asked.len(), 1);
    let card = &asked[0];
    for needle in [
        "team-prompts",
        PUBLIC,
        &commit,
        "/review - Review a diff",
        "review - Review a diff for correctness",
        "grants no permission",
    ] {
        assert!(card.contains(needle), "{needle} in {card}");
    }
    assert!(
        out.contains("Installed team-prompts@") && out.contains("user"),
        "{out}"
    );
    assert_eq!(
        Lock::read(&home.roots().user_lock()).unwrap().entries.len(),
        1
    );
}

#[test]
fn yes_skips_the_question_but_not_the_summary() {
    let home = Home::new();
    let (repo, commit) = repo();
    home.serve(&repo);
    let (code, out, _err, asked) = home.run(add(PUBLIC, false, true), None);
    assert_eq!(code, 0, "{out}");
    assert!(asked.is_empty());
    assert!(out.contains(&commit) && out.contains("/review"), "{out}");
}

#[test]
fn declining_or_having_nobody_to_ask_changes_nothing() {
    let home = Home::new();
    let (repo, _) = repo();
    home.serve(&repo);
    let (code, out, err, _) = home.run(add(PUBLIC, false, false), Some(false));
    assert_eq!(code, 1);
    assert!(
        format!("{out}{err}").contains("nothing was changed"),
        "{out}{err}"
    );
    let (code, out, err, _) = home.run(add(PUBLIC, false, false), None);
    assert_eq!(code, 1);
    assert!(format!("{out}{err}").contains("--yes"), "{out}{err}");
    assert!(!home.roots().user_lock().exists());
    assert!(!home.state.path().join("packages").exists());
}

#[test]
fn a_refused_source_or_package_is_a_failure_with_no_changes() {
    let home = Home::new();
    let (code, out, err, _) = home.run(add("http://example.com/a/b", false, true), None);
    assert_eq!(code, 1);
    assert!(format!("{out}{err}").contains("not allowed"), "{out}{err}");
    let bad = Repo::new();
    home.serve(&bad);
    bad.good().write("skills/review/run.sh", "echo").commit();
    let (code, out, err, _) = home.run(add(PUBLIC, false, true), None);
    assert_eq!(code, 1);
    assert!(format!("{out}{err}").contains("run.sh"), "{out}{err}");
    assert!(!home.roots().user_lock().exists());
}

#[test]
fn a_project_add_writes_the_project_lock_and_user_lock_stays_empty() {
    let home = Home::new();
    let (repo, _) = repo();
    home.serve(&repo);
    let (code, out, ..) = home.run(add(PUBLIC, true, true), None);
    assert_eq!(code, 0, "{out}");
    assert!(project_lock(home.work.path()).is_file());
    assert!(!home.roots().user_lock().exists());
    assert!(out.contains("project"), "{out}");
}

#[test]
fn list_and_verify_report_the_state_and_verify_fails_on_a_change() {
    let home = Home::new();
    let (code, out, ..) = home.run(PackageCommand::List, None);
    assert_eq!((code, out.trim()), (0, "No packages installed."));
    let (repo, commit) = repo();
    home.serve(&repo);
    home.run(add(PUBLIC, false, true), None);
    let (_, out, ..) = home.run(PackageCommand::List, None);
    assert!(
        out.contains("team-prompts") && out.contains(&commit[..7]) && out.contains("ok"),
        "{out}"
    );
    let (code, out, ..) = home.run(PackageCommand::Verify, None);
    assert_eq!(code, 0, "{out}");
    let lock = Lock::read(&home.roots().user_lock()).unwrap();
    let dir = Store::new(home.state.path()).dir(&lock.entries[0].digest);
    fs::write(
        dir.join("commands/review.md"),
        "---\ndescription: x\n---\nchanged\n",
    )
    .unwrap();
    let (code, out, err, _) = home.run(PackageCommand::Verify, None);
    let out = format!("{out}{err}");
    assert_eq!(code, 1);
    assert!(
        out.contains("team-prompts") && out.contains("CHANGED"),
        "{out}"
    );
}

#[test]
fn remove_unpins_and_reports_a_missing_name() {
    let home = Home::new();
    let (repo, _) = repo();
    home.serve(&repo);
    home.run(add(PUBLIC, false, true), None);
    let remove = |name: &str, project| PackageCommand::Remove {
        name: name.into(),
        project,
    };
    let (code, out, ..) = home.run(remove("team-prompts", false), None);
    assert_eq!(code, 0, "{out}");
    assert!(
        Lock::read(&home.roots().user_lock())
            .unwrap()
            .entries
            .is_empty()
    );
    let (code, out, err, _) = home.run(remove("team-prompts", false), None);
    assert_eq!(code, 1);
    assert!(
        format!("{out}{err}").contains("no package named team-prompts"),
        "{out}{err}"
    );
}

#[test]
fn project_scope_without_a_workspace_is_a_failure() {
    let home = Home::new();
    let (repo, _) = repo();
    home.serve(&repo);
    let mut asked = |_: &str| None;
    let parse = |spec: &str| {
        Ok(Source {
            url: spec.to_owned(),
            reference: None,
        })
    };
    let mut env = Env {
        roots: home.roots(),
        workspace: None,
        fetcher: Fetcher::local_for_tests(home.scratch.path().into()),
        parse: &parse,
        confirm: &mut asked,
    };
    capture_output_start();
    let code = run_with(add(PUBLIC, true, true), RenderFormat::Text, &mut env).unwrap();
    let (out, err) = capture_output_take();
    assert_eq!(code, 1);
    assert!(format!("{out}{err}").contains("workspace"), "{out}{err}");
}

#[test]
fn clap_parses_the_package_subcommands() {
    use clap::Parser;
    let parse = |args: &[&str]| {
        let mut full = vec!["saya", "package"];
        full.extend_from_slice(args);
        crate::cli::Cli::try_parse_from(full)
    };
    let cli = parse(&["add", "https://example.com/a/b@v1", "--project", "-y"]).unwrap();
    assert!(matches!(
        cli.command,
        Some(crate::cli::Command::Package {
            command: PackageCommand::Add {
                project: true,
                yes: true,
                ..
            }
        })
    ));
    assert!(parse(&["list"]).is_ok() && parse(&["verify"]).is_ok());
    assert!(parse(&["remove", "name", "--project"]).is_ok());
    assert!(parse(&["add"]).is_err() && parse(&["remove"]).is_err());
}

#[test]
fn add_at_the_lock_limit_is_refused_before_any_fetch() {
    use crate::plugins::packages::{limits::MAX_LOCK_ENTRIES, lock::Entry};
    let home = Home::new();
    // Nothing is served: a fetch would fail with a different message.
    let mut lock = Lock::default();
    for n in 0..MAX_LOCK_ENTRIES {
        lock.put(Entry {
            name: format!("filler-{n:02}"),
            url: "https://example.com/other/filler.git".into(),
            reference: None,
            commit: "a".repeat(40),
            digest: format!("{n:064x}"),
        });
    }
    let path = home.roots().user_lock();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    lock.write(&path).unwrap();
    let before = fs::read(&path).unwrap();
    let (code, out, err, asked) = home.run(add(PUBLIC, false, true), None);
    assert_eq!(code, 1);
    assert!(asked.is_empty());
    assert!(format!("{out}{err}").contains("32 packages"), "{out}{err}");
    assert_eq!(fs::read(&path).unwrap(), before);
}
