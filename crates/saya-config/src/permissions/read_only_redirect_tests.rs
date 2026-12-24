//! The redirects the set answers for, and the ones that only look like them.

use super::read_only_fixture::Workspace;
use super::{CommandDecision, CommandRules, decide};

fn vetted(workspace: &Workspace, command: &str) -> bool {
    let rules = CommandRules::default();
    decide(&rules, command, Some(workspace.path())) == CommandDecision::ReadOnly
}

#[test]
fn only_the_null_device_and_a_descriptor_are_harmless() {
    let workspace = Workspace::new("redirects");
    for command in [
        "ls >/dev/null",
        "ls > /dev/null",
        "ls >>/dev/null",
        "ls 2>/dev/null | wc -l",
        "ls >&2",
        "ls 2>&1",
        "ls 2>&-",
        "ls >&1;pwd",
        "ls >&2\necho done",
    ] {
        assert!(vetted(&workspace, command), "{command:?} writes nothing");
    }
    for command in [
        "cat a >&1x",
        "cat a 1>&2x",
        "ls >&1b",
        "ls >&1\r",
        "ls >&-x",
        "ls >&\"1\"x",
        "ls >& 1",
        "ls >&$X",
        "ls >&1\\\nx",
        "ls >|/dev/null",
        "ls >!/dev/null",
        "ls >>|/dev/null",
        "ls >>&1",
        "ls <>file",
        "ls &>/dev/null",
        "ls &>>/dev/null",
        "ls {fd}>/dev/null",
        "ls >'/dev/null'",
        "ls >\\/dev/null",
        "ls >/dev/nullx",
        "ls >/dev/null\r",
        "ls >out",
    ] {
        assert!(!vetted(&workspace, command), "{command:?} is asked");
    }
}

#[test]
fn a_character_the_reading_does_not_follow_is_asked() {
    let workspace = Workspace::new("unknown");
    for command in [
        "cat a\r",
        "cat a\u{a0}b",
        "cat =ls",
        "echo (x)",
        "ls\u{b}x",
        "cd a\\ b && ls",
    ] {
        assert!(!vetted(&workspace, command), "{command:?}");
    }
    assert!(vetted(&workspace, "cat café.txt 'a\u{a0}b' x=y"));
}
