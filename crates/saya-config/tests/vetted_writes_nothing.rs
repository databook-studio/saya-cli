//! "Vetted" means a command only reads. Short commands are generated from the
//! pieces shells treat specially, and every one the set answers for is run in
//! each shell present: no file may appear, vanish or change. One test per shell:
//! each starts thousands of processes, and together they outlast a test's time
//! limit.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use saya_config::{CommandDecision, CommandRules, ShellPlace, decide_at};

const HEADS: &[&str] = &["cat a.txt", "ls", "echo hi", "echo"];

/// Redirect and word pieces; a command is a head and a few of these.
const PIECES: &[&str] = &[
    " ",
    " ",
    "\t",
    ">",
    ">",
    ">>",
    "<",
    "&",
    "&",
    "1",
    "2",
    "-",
    "x",
    "a.txt",
    "/dev/null",
    "|",
    ";",
    "\n",
    "\r",
    "'",
    "\"",
    "\\",
    "#",
    "$",
    "=",
    "!",
    "{",
    "}",
    "(",
    ")",
    "~",
    "^",
    "@",
    "+",
    ",",
    ":",
    ".",
    "%",
    "]",
    "\u{a0}",
    "é",
];

fn vetted(root: &Path, command: &str) -> bool {
    let mut place = ShellPlace::new(Some(root));
    place.git = &|_, _| false;
    let rules = CommandRules::default();
    matches!(
        decide_at(&rules, command, &place),
        CommandDecision::ReadOnly
    )
}

/// Every command of a head, up to two pieces around a redirect, and a seeded
/// sample of longer ones.
fn commands() -> Vec<String> {
    let mut all = Vec::new();
    for head in ["echo hi ", "ls "] {
        for redirect in [
            ">", ">>", "1>", "2>", ">&", "1>&", "<&", "&>", ">|", "<>", ">!",
        ] {
            for first in PIECES {
                for second in PIECES.iter().chain([&""]) {
                    all.push(format!("{head}{redirect}{first}{second}"));
                    all.push(format!("{head}{redirect}1{first}{second}"));
                }
            }
        }
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |bound: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % bound as u64) as usize
    };
    for _ in 0..60_000 {
        let mut command = HEADS[next(HEADS.len())].to_owned();
        for _ in 0..1 + next(7) {
            command.push_str(PIECES[next(PIECES.len())]);
        }
        all.push(command);
    }
    all
}

struct Folder(PathBuf);

impl Folder {
    fn new(label: &str) -> Self {
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let name = format!("saya-vetted-{label}-{}", std::process::id());
        let folder = Self(temp.join(name));
        folder.reset();
        folder
    }

    fn reset(&self) {
        let _ = fs::remove_dir_all(&self.0);
        fs::create_dir_all(&self.0).unwrap();
        fs::write(self.0.join("a.txt"), "a\n").unwrap();
        fs::write(self.0.join("x"), "x\n").unwrap();
    }

    fn contents(&self) -> BTreeMap<String, Vec<u8>> {
        fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let name = entry.file_name().to_string_lossy().into_owned();
                (name, fs::read(entry.path()).unwrap_or_default())
            })
            .collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Every vetted command, each in its own `shell`. A shell this machine does
/// not have is not run.
fn writes_nothing_in(shell: &str) {
    if !Path::new(shell).exists() {
        return;
    }
    let folder = Folder::new(shell.rsplit('/').next().unwrap_or("shell"));
    let before = folder.contents();
    let vetted: Vec<String> = commands()
        .into_iter()
        .filter(|command| vetted(&folder.0, command))
        .collect();
    eprintln!("{} vetted commands", vetted.len());
    assert!(vetted.len() > 200, "only {} were vetted", vetted.len());
    for command in &vetted {
        run(shell, &folder.0, command);
        if folder.contents() != before {
            panic!(
                "{shell} wrote for {command:?}: {:?}",
                folder.contents().keys()
            );
        }
    }
}

#[test]
fn a_vetted_command_writes_nothing_in_sh() {
    writes_nothing_in("/bin/sh");
}

#[test]
fn a_vetted_command_writes_nothing_in_bash() {
    writes_nothing_in("/bin/bash");
}

#[test]
fn a_vetted_command_writes_nothing_in_dash() {
    writes_nothing_in("/bin/dash");
}

#[test]
fn a_vetted_command_writes_nothing_in_zsh() {
    writes_nothing_in("/bin/zsh");
}

fn run(shell: &str, dir: &Path, command: &str) {
    let mut child = Command::new(shell);
    if shell.ends_with("zsh") {
        child.arg("-f");
    }
    let _ = child
        .arg("-c")
        .arg(command)
        .current_dir(dir)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}
