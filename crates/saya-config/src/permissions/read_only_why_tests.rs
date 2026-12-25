//! The line that says why a normally quiet command is asked about. It is for
//! display: nothing here changes what is asked.

use std::path::Path;

use super::read_only_cases::{ASKING, QUALIFYING};
use super::read_only_fixture::Workspace;
use super::{CommandDecision, CommandRules, ReadOnlySet, ShellPlace, decide_at, why_asks};

fn why(root: &Path, command: &str, git_is_quiet: bool) -> Option<&'static str> {
    let git = move |_: &Path, _: &Path| git_is_quiet;
    let place = ShellPlace {
        git: &git,
        ..ShellPlace::new(Some(root))
    };
    why_asks(&CommandRules::default(), command, &place)
}

fn says(root: &Path, command: &str, git_is_quiet: bool, word: &str) {
    let reason = why(root, command, git_is_quiet);
    assert!(
        reason.is_some_and(|reason| reason.contains(word)),
        "{command}: {reason:?} should mention {word}"
    );
}

#[test]
fn each_thing_that_holds_a_quiet_command_back_is_named() {
    let workspace = Workspace::new("why");
    let root = workspace.path();
    says(root, "cat notes.txt > copy.txt", true, "redirects");
    says(root, "cat /etc/hosts", true, "out of this folder");
    says(root, "cat .env", true, "private");
    says(root, "cd / && ls", true, "changes folder");
    says(root, "ls $HOME", true, "rewrite");
    says(root, "cat a\u{202e}b", true, "cannot be read");
    says(root, "LC_ALL=C ls", true, "wraps");
    says(root, "find . -delete", true, "option");
    says(root, "git status", false, "Git settings or hooks");
    // A path is the reason even where the repository also could not be checked.
    says(root, "git log -- /etc", false, "out of this folder");
}

#[cfg(unix)]
#[test]
fn a_link_that_leads_out_is_named_as_a_path() {
    let workspace = Workspace::new("why-link");
    std::os::unix::fs::symlink("/etc/hosts", workspace.path().join("hosts")).unwrap();
    says(workspace.path(), "cat hosts", true, "link");
}

#[test]
fn a_command_that_is_asked_for_what_it_is_has_no_reason() {
    let workspace = Workspace::new("why-none");
    let root = workspace.path();
    for command in [
        "cargo test",
        "cargo test > log",
        "ls && rm notes.txt",
        "git commit -m x",
        "",
    ] {
        assert_eq!(why(root, command, false), None, "{command}");
    }
}

/// A reason is only ever said of a command that is in fact asked about, and
/// never of one the set answers.
#[test]
fn no_reason_is_given_for_a_command_that_runs_unasked() {
    let workspace = Workspace::new("why-quiet");
    for dir in ["src", "crates"] {
        std::fs::create_dir(workspace.path().join(dir)).unwrap();
    }
    let rules = CommandRules::default();
    let git = |_: &Path, _: &Path| true;
    let place = ShellPlace {
        git: &git,
        ..ShellPlace::new(Some(workspace.path()))
    };
    for command in QUALIFYING.iter().chain(ASKING.iter()) {
        if decide_at(&rules, command, &place) == CommandDecision::ReadOnly {
            assert_eq!(why_asks(&rules, command, &place), None, "{command}");
        }
    }
}

#[test]
fn a_set_the_user_turned_off_gives_no_reason() {
    let workspace = Workspace::new("why-off");
    let rules = CommandRules {
        read_only_set: ReadOnlySet::Off,
        ..CommandRules::default()
    };
    let place = ShellPlace::new(Some(workspace.path()));
    assert_eq!(why_asks(&rules, "cat /etc/hosts", &place), None);
}
