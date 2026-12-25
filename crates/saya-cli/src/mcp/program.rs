//! Which file a server's `command` runs, and what its search path gains: one
//! rule for the statement the person reads and for the start itself.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

#[cfg(test)]
#[path = "program_tests.rs"]
mod tests;

/// The extensions Windows starts by a bare name, in its default order.
const STARTABLE: [&str; 4] = [".com", ".exe", ".bat", ".cmd"];

/// The system's own settings the lookup reads.
pub(crate) struct Search {
    pub(crate) path: Option<OsString>,
    /// `PATHEXT` on Windows; `None` where a name is the file's name.
    pub(crate) extensions: Option<Vec<String>>,
}

impl Search {
    /// This process's own, which is what a server is started with.
    pub(crate) fn of_process() -> Self {
        Self {
            path: std::env::var_os("PATH"),
            extensions: cfg!(windows).then(|| startable(std::env::var("PATHEXT").ok().as_deref())),
        }
    }
}

/// `PATHEXT` cut to what can be started, its order kept.
pub(crate) fn startable(pathext: Option<&str>) -> Vec<String> {
    let stated: Vec<String> = pathext
        .unwrap_or_default()
        .split(';')
        .map(str::to_ascii_lowercase)
        .filter(|one| STARTABLE.contains(&one.as_str()))
        .collect();
    if stated.is_empty() {
        return STARTABLE.map(str::to_owned).to_vec();
    }
    stated
}

/// What starting `command` comes to.
#[derive(Debug)]
pub(crate) struct Program {
    /// What the system is asked to start.
    pub(crate) run: OsString,
    /// The file that will run, when one is there.
    pub(crate) found_at: Option<PathBuf>,
    /// The folder put first on the server's search path.
    pub(crate) adds: Option<PathBuf>,
    /// The server's search path.
    pub(crate) path: Option<OsString>,
}

/// Whether `file` is one the system would start.
fn runnable(file: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(file) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    meta.is_file()
}

/// `file` as named, or with the first startable extension that exists.
fn file_at(file: &Path, extensions: Option<&[String]>) -> Option<PathBuf> {
    let Some(extensions) = extensions else {
        return runnable(file).then(|| file.to_owned());
    };
    let name = file.to_string_lossy().to_ascii_lowercase();
    if extensions.iter().any(|one| name.ends_with(one.as_str())) {
        return runnable(file).then(|| file.to_owned());
    }
    extensions.iter().find_map(|one| {
        let mut with = file.as_os_str().to_owned();
        with.push(one);
        let with = PathBuf::from(with);
        runnable(&with).then_some(with)
    })
}

/// Whether anyone on this machine may put files in `folder`. Windows states
/// that in access lists, which are not read here.
fn anyone_writes(folder: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(folder).map_or(true, |meta| meta.permissions().mode() & 0o002 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = folder;
        false
    }
}

/// Looks `command` up as it will be started from `folder`.
pub(crate) fn resolve(command: &str, folder: &Path, search: &Search) -> Program {
    let mut program = Program {
        run: OsStr::new(command).to_owned(),
        found_at: None,
        adds: None,
        path: search.path.clone(),
    };
    let extensions = search.extensions.as_deref();
    let entries: Vec<PathBuf> = search
        .path
        .as_deref()
        .map(|path| std::env::split_paths(path).collect())
        .unwrap_or_default();
    if !command.contains(['/', '\\']) {
        program.found_at = entries
            .iter()
            .find_map(|dir| file_at(&dir.join(command), extensions));
        // The system tries only `.exe` for a bare name, so where it has other
        // kinds the found file is named to it. A file found through a relative
        // entry is left to the system.
        if extensions.is_some()
            && let Some(found) = program
                .found_at
                .as_ref()
                .filter(|found| found.is_absolute())
        {
            program.run = found.as_os_str().to_owned();
        }
        return program;
    }
    let named = Path::new(command);
    program.found_at = file_at(&folder.join(named), extensions);
    let Some(found) = program.found_at.clone() else {
        return program;
    };
    if !named.is_absolute() {
        return program;
    }
    if extensions.is_some() {
        program.run = found.as_os_str().to_owned();
    }
    // A program named by its path brings the programs beside it, such as the
    // interpreter a launcher script asks for.
    if let Some(beside) = found.parent()
        && !entries.iter().any(|entry| entry == beside)
        && !anyone_writes(beside)
        && let Ok(joined) =
            std::env::join_paths(std::iter::once(beside.to_owned()).chain(entries.iter().cloned()))
    {
        program.adds = Some(beside.to_owned());
        program.path = Some(joined);
    }
    program
}
