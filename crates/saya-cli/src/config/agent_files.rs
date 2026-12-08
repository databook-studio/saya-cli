//! Reads the helper-type files: `<config home>/agents/*.md` and
//! `<workspace>/.saya/agents/*.md`. The text is parsed and ruled on by
//! `saya-config`; this module only does the bounded, read-only file work.
//!
//! Only those two directories are read — never another tool's private
//! dot-directory — and a file is read only if it is a regular, non-symlink
//! `.md` file under the byte cap. Anything else is skipped with one note,
//! never fatal.

use saya_config::{
    AgentFileSource, AgentMarkdown, HelperAgents, MAX_AGENT_FILE_BYTES, parse_agent_markdown,
};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

/// At most this many files are considered per directory, in name order.
const MAX_AGENT_FILES: usize = 32;
/// At most this many notes are reported, so a hostile directory cannot flood
/// startup.
const MAX_NOTES: usize = 8;

/// Adds every helper type the two directories declare to `agents`, and returns
/// the notes for what was skipped or lost a clash.
pub(crate) fn merge_into(
    agents: &mut HelperAgents,
    user_dir: &Path,
    project_dir: &Path,
) -> Vec<String> {
    let mut notes = Vec::new();
    for (source, dir) in [
        (AgentFileSource::User, user_dir.join("agents")),
        (
            AgentFileSource::Project,
            project_dir.join(".saya").join("agents"),
        ),
    ] {
        let (files, read_notes) = read_dir(&dir);
        notes.extend(read_notes);
        notes.extend(agents.add_files(source, &files));
    }
    if notes.len() > MAX_NOTES {
        notes.truncate(MAX_NOTES);
        notes.push(format!(
            "further agent-file notes were suppressed (at most {MAX_NOTES} are reported)"
        ));
    }
    notes
}

fn read_dir(dir: &Path) -> (Vec<AgentMarkdown>, Vec<String>) {
    let mut notes = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return (Vec::new(), notes),
        Err(error) => {
            notes.push(format!("could not read {}: {error}", dir.display()));
            return (Vec::new(), notes);
        }
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
        .filter(|path| {
            !path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with('.'))
        })
        .collect();
    paths.sort();
    if paths.len() > MAX_AGENT_FILES {
        paths.truncate(MAX_AGENT_FILES);
        notes.push(format!(
            "{}: more than {MAX_AGENT_FILES} agent files; only the first {MAX_AGENT_FILES} in \
             name order are considered",
            dir.display()
        ));
    }
    let mut files = Vec::new();
    for path in paths {
        let parsed = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| "the file name is not UTF-8".to_owned())
            .and_then(|stem| {
                let text = read_text(&path)?;
                parse_agent_markdown(stem, &text)
            });
        match parsed {
            Ok(file) => files.push(file),
            Err(reason) => notes.push(format!("skipped {}: {reason}", path.display())),
        }
    }
    (files, notes)
}

/// One bounded read: a regular file only (no symlink, FIFO or device), never
/// truncated — a file over the cap is refused whole.
fn read_text(path: &Path) -> Result<String, String> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC);
    }
    let file = options
        .open(path)
        .map_err(|error| match error.raw_os_error() {
            #[cfg(unix)]
            Some(libc::ELOOP) => "it is a symlink, which an agent file cannot be".to_owned(),
            _ => format!("it could not be read: {error}"),
        })?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("it could not be read: {error}"))?;
    if !metadata.is_file() {
        return Err("it is not a regular file".to_owned());
    }
    let mut bytes = Vec::new();
    file.take(MAX_AGENT_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("it could not be read: {error}"))?;
    if bytes.len() > MAX_AGENT_FILE_BYTES {
        return Err(format!("it is over the {MAX_AGENT_FILE_BYTES}-byte limit"));
    }
    String::from_utf8(bytes).map_err(|_| "it is not UTF-8".to_owned())
}

#[cfg(test)]
#[path = "agent_files_tests.rs"]
mod tests;
