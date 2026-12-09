//! Validation of an in-memory package tree: pure, no file system, no network.
//! The fetcher lists a tree and checks the listing before it reads a blob
//! ([`check_listing`]); once the bytes are in hand [`validate`] checks them and
//! seals the result with a digest.

use sha2::{Digest, Sha256};

use super::limits::{
    MAX_COMMAND_FILE_BYTES, MAX_COMMANDS, MAX_FILE_BYTES, MAX_FILES, MAX_PACKAGE_SKILLS,
    MAX_TOTAL_BYTES,
};
use super::manifest::Manifest;
use super::names::{allowed_extension, check_collisions, components, shown};
use super::refusal::Refusal;
use crate::plugins::skills::{is_safe_name, parse_skill};
use crate::slash::user_commands::split_front_matter;

/// Top-level files a package may carry for readers: stored, never loaded.
const DOCUMENTS: &[&str] = &[
    "README.md",
    "README.txt",
    "LICENSE",
    "LICENSE.md",
    "LICENSE.txt",
];

/// What a Git tree entry is. Only [`Kind::File`] is accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    File,
    Executable,
    Symlink,
    Submodule,
    Other,
}

/// One entry as a listing states it, before any blob is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Meta {
    pub(crate) path: String,
    pub(crate) kind: Kind,
    pub(crate) size: u64,
}

/// One file with its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct File {
    pub(crate) path: String,
    pub(crate) kind: Kind,
    pub(crate) bytes: Vec<u8>,
}

/// A command or skill a package offers, with the first line of what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub(crate) name: String,
    pub(crate) description: String,
}

/// A tree that passed every rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Package {
    pub(crate) manifest: Manifest,
    /// Every file, path-ordered.
    pub(crate) files: Vec<File>,
    pub(crate) commands: Vec<Item>,
    pub(crate) skills: Vec<Item>,
    /// SHA-256 over the paths and contents: the package's identity.
    pub(crate) digest: String,
}

impl Package {
    pub(crate) fn total_bytes(&self) -> u64 {
        self.files.iter().map(|file| file.bytes.len() as u64).sum()
    }
}

/// Checks everything a listing can show: counts, sizes, kinds, paths, layout.
pub(crate) fn check_listing(entries: &[Meta]) -> Result<(), Refusal> {
    if entries.len() > MAX_FILES {
        return Err(Refusal::TooManyFiles(entries.len()));
    }
    let mut total = 0u64;
    for entry in entries {
        let path = shown(&entry.path);
        match entry.kind {
            Kind::File => {}
            Kind::Executable => return Err(Refusal::Executable { path }),
            Kind::Symlink => return Err(Refusal::Symlink { path }),
            Kind::Submodule => return Err(Refusal::Submodule { path }),
            Kind::Other => return Err(Refusal::NotRegular { path }),
        }
        if DOCUMENTS.contains(&entry.path.as_str()) {
            // Kept on disk for people, never loaded into a prompt.
            if entry.size > MAX_FILE_BYTES {
                return Err(Refusal::FileTooLarge {
                    path,
                    size: entry.size,
                    max: MAX_FILE_BYTES,
                });
            }
            total = total.saturating_add(entry.size);
            continue;
        }
        let parts = components(&entry.path)?;
        let file = parts.last().copied().unwrap_or_default();
        if !allowed_extension(file) {
            return Err(Refusal::Extension { path });
        }
        layout(&parts, &entry.path)?;
        let cap = if parts[0] == "commands" {
            MAX_COMMAND_FILE_BYTES
        } else {
            MAX_FILE_BYTES
        };
        if entry.size > cap {
            return Err(Refusal::FileTooLarge {
                path,
                size: entry.size,
                max: cap,
            });
        }
        total = total.saturating_add(entry.size);
    }
    if total > MAX_TOTAL_BYTES {
        return Err(Refusal::TotalTooLarge(total));
    }
    check_collisions(entries.iter().map(|entry| entry.path.as_str()))
}

/// Only `package.toml`, `commands/<name>.md` and `skills/<name>/…`.
fn layout(parts: &[&str], path: &str) -> Result<(), Refusal> {
    let outside = || Refusal::Layout { path: shown(path) };
    match parts {
        ["package.toml"] => Ok(()),
        ["commands", file] => match file.strip_suffix(".md") {
            Some(stem) if is_safe_name(stem) => Ok(()),
            _ => Err(outside()),
        },
        ["skills", name, _, ..] if is_safe_name(name) => Ok(()),
        _ => Err(outside()),
    }
}

/// Validates a whole tree and seals it.
pub(crate) fn validate(mut files: Vec<File>, saya_version: &str) -> Result<Package, Refusal> {
    let metas: Vec<Meta> = files
        .iter()
        .map(|file| Meta {
            path: file.path.clone(),
            kind: file.kind,
            size: file.bytes.len() as u64,
        })
        .collect();
    check_listing(&metas)?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let manifest = files
        .iter()
        .find(|file| file.path == "package.toml")
        .ok_or(Refusal::MissingManifest)?;
    let manifest =
        text_of(manifest).and_then(|text| Manifest::parse(text).map_err(Refusal::Manifest))?;
    if let Some(minimum) = &manifest.saya_min
        && manifest.needs_newer_than(saya_version)
    {
        return Err(Refusal::NeedsNewerSaya(minimum.clone()));
    }
    let (commands, skills) = items(&files)?;
    if commands.is_empty() && skills.is_empty() {
        return Err(Refusal::Empty);
    }
    for file in &files {
        text_of(file)?;
    }
    let digest = digest(&files);
    Ok(Package {
        manifest,
        files,
        commands,
        skills,
        digest,
    })
}

fn text_of(file: &File) -> Result<&str, Refusal> {
    let content = |reason: &str| Refusal::Content {
        path: shown(&file.path),
        reason: reason.to_owned(),
    };
    let text = std::str::from_utf8(&file.bytes).map_err(|_| content("it is not UTF-8"))?;
    if text.contains('\0') {
        return Err(content("it contains a NUL byte"));
    }
    Ok(text)
}

/// The commands and skills, each parsed with the loaders' own readers.
fn items(files: &[File]) -> Result<(Vec<Item>, Vec<Item>), Refusal> {
    let (mut commands, mut skills) = (Vec::new(), Vec::new());
    for file in files {
        let parts: Vec<&str> = file.path.split('/').collect();
        match parts.as_slice() {
            ["commands", name] => {
                let content = |reason: String| Refusal::Content {
                    path: shown(&file.path),
                    reason,
                };
                let (keys, body) = split_front_matter(text_of(file)?).map_err(content)?;
                if body.trim().is_empty() {
                    return Err(content("it has no prompt body".into()));
                }
                let given = keys
                    .iter()
                    .find(|(key, _)| key == "description")
                    .map(|(_, value)| value.clone())
                    .filter(|value| !value.is_empty());
                let description = given.unwrap_or_else(|| first_line(&body));
                let name = name.strip_suffix(".md").unwrap_or(name).to_owned();
                commands.push(Item { name, description });
            }
            ["skills", folder, "SKILL.md"] => {
                let parsed = parse_skill(text_of(file)?).map_err(|reason| Refusal::Content {
                    path: shown(&file.path),
                    reason,
                })?;
                if parsed.0 != *folder {
                    return Err(Refusal::Content {
                        path: shown(&file.path),
                        reason: format!("its name `{}` does not match its folder", parsed.0),
                    });
                }
                skills.push(Item {
                    name: parsed.0,
                    description: first_line(&parsed.1),
                });
            }
            _ => {}
        }
    }
    if commands.len() > MAX_COMMANDS {
        return Err(Refusal::TooManyCommands);
    }
    if skills.len() > MAX_PACKAGE_SKILLS {
        return Err(Refusal::TooManySkills);
    }
    for file in files {
        if let Some(folder) = file
            .path
            .strip_prefix("skills/")
            .and_then(|r| r.split('/').next())
            && !skills.iter().any(|skill| skill.name == folder)
        {
            return Err(Refusal::SkillWithoutFile(shown(folder)));
        }
    }
    Ok((commands, skills))
}

fn first_line(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    line.chars().take(100).collect()
}

/// The package's identity: a hash over each path and the hash of its content,
/// so renaming or editing any file changes it.
pub(crate) fn digest(files: &[File]) -> String {
    let mut sorted: Vec<&File> = files.iter().collect();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    let mut hasher = Sha256::new();
    hasher.update(b"saya-package-tree-v1\n");
    for file in sorted {
        hasher.update(file.path.as_bytes());
        hasher.update(b"\0");
        hasher.update(file.bytes.len().to_string().as_bytes());
        hasher.update(b"\0");
        hasher.update(Sha256::digest(&file.bytes));
        hasher.update(b"\n");
    }
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
