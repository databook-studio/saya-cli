//! What a vetted command reaches on disk, and what its words really are.

use std::ffi::OsString;
use std::path::Path;

#[cfg(unix)]
use super::decide;
use super::read_only_fixture::Workspace;
use super::{CommandDecision, CommandRules, ShellPlace, decide_at};

fn vetted(place: &ShellPlace<'_>, command: &str) -> bool {
    decide_at(&CommandRules::default(), command, place) == CommandDecision::ReadOnly
}

fn quiet_git<'a>(root: &'a Path) -> ShellPlace<'a> {
    ShellPlace {
        git: &|_, _| true,
        ..ShellPlace::new(Some(root))
    }
}

fn check(place: &ShellPlace<'_>, commands: &[&str], expected: bool) {
    let wrong: Vec<&&str> = commands
        .iter()
        .filter(|command| vetted(place, command) != expected)
        .collect();
    assert!(wrong.is_empty(), "expected vetted={expected}: {wrong:?}");
}

/// A workspace holding a file, a directory, and links out of it, to a private
/// file, to nothing, and to another place inside it.
#[cfg(unix)]
fn linked() -> (Workspace, Workspace) {
    use std::os::unix::fs::symlink;
    let outside = Workspace::bare("reach-outside");
    std::fs::write(outside.path().join("x"), "x").unwrap();
    let workspace = Workspace::new("reach-inside");
    let root = workspace.path();
    std::fs::create_dir_all(root.join("sub/deep")).unwrap();
    std::fs::write(root.join("plain.txt"), "p").unwrap();
    std::fs::write(root.join("sub/in.txt"), "p").unwrap();
    std::fs::write(root.join(".env"), "k=v").unwrap();
    symlink(outside.path().join("x"), root.join("link.txt")).unwrap();
    symlink(outside.path(), root.join("away")).unwrap();
    symlink(".env", root.join("notes")).unwrap();
    symlink("nowhere", root.join("dangling")).unwrap();
    symlink("plain.txt", root.join("alias")).unwrap();
    symlink("sub/deep", root.join("shortcut")).unwrap();
    (workspace, outside)
}

#[cfg(unix)]
#[test]
fn a_path_is_judged_where_it_leads() {
    let (workspace, _outside) = linked();
    let place = quiet_git(workspace.path());
    check(
        &place,
        &[
            "cat link.txt",
            "cat away/x",
            "cat sub/../away/x",
            "cat shortcut/../../../x",
            "cat away/../plain.txt",
            "head -- link.txt",
            "head -n1 link.txt",
            "grep -f link.txt plain.txt",
            "grep -flink.txt plain.txt",
            "grep --file=link.txt plain.txt",
            "grep --exclude-from=link.txt p plain.txt",
            "cat < link.txt",
            "cat<link.txt",
            "cat 0<link.txt",
            "cat li\"\"nk.txt",
            "cat 'li'nk.txt",
            "cat notes",
            "cat dangling",
            "ls away",
            "wc -l away/x",
            "cat plain.txt link.txt",
            "cat plain.txt | grep p link.txt",
            "git -C away log",
            "git diff plain.txt link.txt",
            "git show HEAD:.env",
            "git blame --contents link.txt plain.txt",
            "cd away && cat x",
            "cd sub ; cat in.txt",
            "cd missing && cat plain.txt",
        ],
        false,
    );
    check(
        &place,
        &[
            "cat plain.txt",
            "cat alias",
            "cat shortcut/../in.txt",
            "cd sub && cat in.txt",
            "cd shortcut && ls",
            "git -C sub log",
            "ls -la sub",
            "cat nothing-here",
        ],
        true,
    );
}

#[cfg(unix)]
#[test]
fn the_calls_own_directory_is_where_names_are_read() {
    let (workspace, _outside) = linked();
    let at = |workdir| ShellPlace {
        workdir: Some(workdir),
        ..quiet_git(workspace.path())
    };
    check(&at("sub"), &["cat in.txt", "ls deep"], true);
    check(&at("away"), &["cat x", "ls"], false);
    check(&at("missing"), &["ls"], false);
}

#[test]
fn an_option_that_follows_links_or_reads_a_list_of_names_is_asked() {
    let workspace = Workspace::new("reach-options");
    std::fs::create_dir(workspace.path().join("d")).unwrap();
    check(
        &quiet_git(workspace.path()),
        &[
            "ls -RL",
            "ls --dereference",
            "du -L",
            "du -H .",
            "du --files0-from=list",
            "wc --files0-from=list",
            "sort --files0-from=list",
            "sort --outp=x list",
            "find -L . -name x",
            "find . -follow",
            "find -files0-from list",
            "tree -l",
            "file -f list",
            "file -z x",
            "rg --foll x",
            "rg --hostname-bin=x y",
            "grep -R x .",
            "grep --recurs x .",
            "grep -d recurse x .",
            "diff -r d d",
            "diff d d",
            "diff --recurs d d",
            "diff -l a b",
            "git diff --no-index a b",
            "git diff --no-ind a b",
            "git log --ext",
            "git log --textc",
            "git log --outp=x",
            "git log -p --submodule=diff",
        ],
        false,
    );
    check(
        &quiet_git(workspace.path()),
        &["diff a b", "git diff --text", "ls -la"],
        true,
    );
}

/// What the shell hands the program is what is judged: quotes join, comments
/// end, and braces make words of their own.
#[test]
fn words_are_read_the_way_the_shell_reads_them() {
    let workspace = Workspace::new("reach-words");
    check(
        &quiet_git(workspace.path()),
        &[
            "cat .e\"\"nv",
            "cat .e'n'v",
            "find . -ex\"\"ec id {} +",
            "sort -\"o\" x y",
            "ls #'\nrm -rf x\n#'",
            "cat {a,.env}",
            "cat a{1..3}",
            "cat <>new",
            "ls\u{b}x",
        ],
        false,
    );
    check(
        &quiet_git(workspace.path()),
        &[
            "cat \"with space\"",
            "git log --format='%h {x}'",
            "git show HEAD@{1}",
            "find . -name x",
            "ls # the files",
            "grep 'a,b' file",
            "ls > /dev/null 2>&1",
        ],
        true,
    );
}

/// The comment reading holds for the rules too: a quote in a comment does not
/// carry the next line under an allowed prefix.
#[cfg(unix)]
#[test]
fn a_comment_cannot_carry_a_second_command_under_a_rule() {
    let rules = CommandRules {
        allow: vec![super::CommandRule::parse("cargo test").unwrap()],
        ..CommandRules::default()
    };
    assert_eq!(
        decide(&rules, "cargo test #'\nrm -rf x\n#'", None),
        CommandDecision::Unmatched
    );
    assert_eq!(
        decide(&rules, "cargo test # all of it", None),
        CommandDecision::Allow
    );
}

#[test]
fn a_search_path_read_against_the_folder_is_asked() {
    let workspace = Workspace::new("reach-path");
    let absolute = std::env::temp_dir();
    for (entries, expected) in [
        (vec![absolute.clone()], true),
        (vec![absolute.clone(), "".into()], false),
        (vec![".".into(), absolute.clone()], false),
        (vec!["node_modules/.bin".into()], false),
    ] {
        let joined: OsString = std::env::join_paths(&entries).unwrap();
        let place = ShellPlace {
            search_path: Some(&joined),
            ..quiet_git(workspace.path())
        };
        assert_eq!(vetted(&place, "ls"), expected, "{entries:?}");
    }
}

#[test]
fn without_an_answer_about_the_repository_git_is_asked() {
    let workspace = Workspace::new("reach-unknown");
    check(
        &ShellPlace::new(Some(workspace.path())),
        &["git status", "git log", "git diff"],
        false,
    );
    check(&ShellPlace::new(None), &["ls", "cat a"], false);
}

#[cfg(unix)]
#[test]
fn a_program_the_path_finds_in_the_folder_is_asked() {
    let workspace = Workspace::new("reach-own-program");
    let bin = workspace.path().join(".venv/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("ls"), "").unwrap();
    let joined = std::env::join_paths([bin, "/bin".into(), "/usr/bin".into()]).unwrap();
    let place = ShellPlace {
        search_path: Some(&joined),
        ..quiet_git(workspace.path())
    };
    check(&place, &["ls", "pwd && ls"], false);
    check(&place, &["cat a", "git status"], true);
}

/// A shell passes over a same-named file it cannot run, and over an entry that
/// has none, so the folder's own program counts wherever its entry stands.
#[test]
fn a_program_later_on_the_path_is_asked_too() {
    let workspace = Workspace::new("reach-later-program");
    let first = Workspace::new("reach-first-entry");
    let bin = workspace.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(first.path().join("ls"), "not a program").unwrap();
    let name = if cfg!(windows) { "ls.exe" } else { "ls" };
    std::fs::write(bin.join(name), "").unwrap();
    let joined = std::env::join_paths([first.path(), &bin]).unwrap();
    let place = ShellPlace {
        search_path: Some(&joined),
        ..quiet_git(workspace.path())
    };
    check(&place, &["ls"], false);
    check(&place, &["cat a"], true);
}
