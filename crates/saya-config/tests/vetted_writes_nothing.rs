//! "Vetted" means a command only reads. Short commands are generated from the
//! pieces shells treat specially, and every one the set answers for is run in
//! each shell present: no file may appear, vanish or change.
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
    fn new() -> Self {
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let folder = Self(temp.join(format!("saya-vetted-{}", std::process::id())));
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

#[test]
fn a_vetted_command_writes_nothing_in_any_shell() {
    let folder = Folder::new();
    let before = folder.contents();
    let shells: Vec<&str> = ["/bin/sh", "/bin/bash", "/bin/dash", "/bin/zsh"]
        .into_iter()
        .filter(|shell| Path::new(shell).exists())
        .collect();
    let vetted: Vec<String> = commands()
        .into_iter()
        .filter(|command| vetted(&folder.0, command))
        .collect();
    eprintln!("{} vetted commands", vetted.len());
    assert!(vetted.len() > 200, "only {} were vetted", vetted.len());
    // One run of many commands, each in its own shell, finds a writer fast;
    // the writer is then named one command at a time.
    for shell in shells {
        for batch in vetted.chunks(100) {
            for command in batch {
                run(shell, &folder.0, command);
                if folder.contents() != before {
                    panic!(
                        "{shell} wrote for {command:?}: {:?}",
                        folder.contents().keys()
                    );
                }
            }
        }
    }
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
