//! What a server's process is handed besides its entry's own variables: the
//! search path and a fixed list of system settings, never the whole
//! environment. One rule for the start and for the statement the person reads.

use std::ffi::{OsStr, OsString};

#[cfg(test)]
#[path = "environment_tests.rs"]
mod tests;

/// What Windows programs need to run at all, to find the profile and temporary
/// folders, and to start other programs. None of these is a credential.
const WINDOWS: [&str; 19] = [
    "SystemRoot",
    "windir",
    "SystemDrive",
    "ComSpec",
    "PATHEXT",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "OS",
];

/// Launcher scripts read `$HOME` themselves. Runtimes find the home folder,
/// the temporary folder and the text encoding without being told.
const ELSEWHERE: [&str; 1] = ["HOME"];

/// The variables a server is started with, apart from its entry's own: `path`
/// as `PATH`, then each listed name `parent` has. A name in `own` is left to
/// the entry.
pub(crate) fn inherited(
    windows: bool,
    parent: &[(OsString, OsString)],
    path: Option<OsString>,
    own: &[String],
) -> Vec<(&'static str, OsString)> {
    let same = |name: &str, other: &OsStr| {
        if windows {
            other.eq_ignore_ascii_case(name)
        } else {
            other == name
        }
    };
    let list: &[&str] = if windows { &WINDOWS } else { &ELSEWHERE };
    let found = list.iter().filter_map(|&name| {
        let (_, value) = parent.iter().find(|(other, _)| same(name, other))?;
        Some((name, value.clone()))
    });
    path.map(|path| ("PATH", path))
        .into_iter()
        .chain(found)
        .filter(|(name, _)| !own.iter().any(|one| same(name, OsStr::new(one))))
        .collect()
}

/// [`inherited`] from this process's own environment.
pub(crate) fn of_process(path: Option<OsString>, own: &[String]) -> Vec<(&'static str, OsString)> {
    let parent: Vec<_> = std::env::vars_os().collect();
    inherited(cfg!(windows), &parent, path, own)
}

/// The names of `variables`, as shown.
pub(crate) fn names(variables: &[(&'static str, OsString)]) -> Vec<String> {
    variables
        .iter()
        .map(|(name, _)| (*name).to_owned())
        .collect()
}

/// Those of `names` that are the usual system settings: the search path and
/// the fixed list. A statement marks them, so that a host can tell them apart
/// from anything else without a list of its own.
pub(crate) fn usual(windows: bool, names: &[String]) -> Vec<String> {
    let list: &[&str] = if windows { &WINDOWS } else { &ELSEWHERE };
    let known = |name: &String| name == "PATH" || list.contains(&name.as_str());
    names.iter().filter(|name| known(name)).cloned().collect()
}
