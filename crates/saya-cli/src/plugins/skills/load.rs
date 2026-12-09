//! Reading the skills directories. The order is fixed and matters: the user's
//! own directory first, so a project folder can never displace a skill the user
//! wrote.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::files::{ReadError, read_text};
use super::parse::{is_safe_name, parse};
use super::{
    Loaded, MAX_NAME_CHARS, MAX_NOTICES, MAX_SCANNED_ENTRIES, MAX_SKILLS, PackageRef, Skill,
    SkillSource,
};
use crate::plugins::packages::provided::PackageSet;

/// The workspace's `.saya/skills/`. A repository may hold anything, so the
/// directory itself must not be a symbolic link — nor `.saya` above it.
pub(super) fn project(workspace: Option<&Path>, user: &[Skill]) -> Loaded {
    let Some(root) = workspace else {
        return Loaded::default();
    };
    let saya = root.join(".saya");
    let dir = saya.join("skills");
    for path in [&saya, &dir] {
        if fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            let mut loaded = Loaded::default();
            notice(
                &mut loaded,
                format!(
                    "refused {}: it is a symlink, which the project's skills cannot be",
                    path.display()
                ),
            );
            return loaded;
        }
    }
    read_dir(SkillSource::Project, &dir, user)
}

/// Loads every skill folder directly inside `dir`, after the `earlier` ones.
pub(super) fn read_dir(source: SkillSource, dir: &Path, earlier: &[Skill]) -> Loaded {
    let mut loaded = Loaded::default();
    let candidates = match candidates(source, dir, &mut loaded) {
        Ok(candidates) => candidates,
        Err(message) => {
            notice(&mut loaded, message);
            return loaded;
        }
    };
    for (name, path) in candidates {
        if earlier.len() + loaded.skills.len() >= MAX_SKILLS {
            notice(
                &mut loaded,
                format!("{}: at most {MAX_SKILLS} skills load", dir.display()),
            );
            break;
        }
        match load_one(source, &name, &path, earlier, &loaded.skills) {
            Ok(Some(skill)) => loaded.skills.push(skill),
            Ok(None) => {}
            Err(reason) => notice(
                &mut loaded,
                format!("refused {}: {reason}", path.join("SKILL.md").display()),
            ),
        }
    }
    loaded
}

/// The folders to consider, name-ordered. A missing directory is the normal
/// case and is not an error. A name starting with `.` is never entered.
fn candidates(
    source: SkillSource,
    dir: &Path,
    loaded: &mut Loaded,
) -> Result<Vec<(String, PathBuf)>, String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("could not read {}: {error}", dir.display())),
    };
    let mut found = Vec::new();
    for entry in entries.filter_map(Result::ok).take(MAX_SCANNED_ENTRIES) {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        let folder = if kind.is_symlink() {
            // The user's own folder may be a link (a dotfiles manager makes
            // them); a repository's never is.
            if source != SkillSource::User {
                notice(
                    loaded,
                    format!(
                        "refused {}: it is a symlink, which a skill folder cannot be",
                        path.display()
                    ),
                );
                continue;
            }
            path.is_dir()
        } else {
            kind.is_dir()
        };
        if folder {
            found.push((name, path));
        }
    }
    found.sort();
    Ok(found)
}

/// One folder: `Ok(None)` when it holds no `SKILL.md` and so is not a skill.
fn load_one(
    source: SkillSource,
    folder: &str,
    path: &Path,
    earlier: &[Skill],
    loaded: &[Skill],
) -> Result<Option<Skill>, String> {
    if !is_safe_name(folder) {
        return Err(format!(
            "a skill folder's name uses lowercase letters, digits, and `-`, \
             at most {MAX_NAME_CHARS} characters"
        ));
    }
    let text = match read_text(&path.join("SKILL.md")) {
        Ok(text) => text,
        Err(ReadError::Missing) => return Ok(None),
        Err(ReadError::Refused(reason)) => return Err(reason),
    };
    let parsed = parse(&text)?;
    if parsed.name != folder {
        return Err(format!(
            "its name `{}` does not match its folder `{folder}`",
            parsed.name
        ));
    }
    if let Some(existing) = earlier
        .iter()
        .chain(loaded)
        .find(|skill| skill.name == folder)
    {
        return Err(format!(
            "`{folder}` is already defined by the {}'s skill at {}",
            existing.label(),
            existing.dir.display()
        ));
    }
    Ok(Some(Skill {
        name: parsed.name,
        description: parsed.description,
        source,
        dir: path.to_path_buf(),
        package: None,
    }))
}

/// Records one diagnostic, bounded: a hostile directory cannot flood a
/// session's startup with them.
fn notice(loaded: &mut Loaded, message: String) {
    match loaded.notices.len() {
        count if count < MAX_NOTICES => loaded.notices.push(message),
        MAX_NOTICES => loaded.notices.push(format!(
            "further skill diagnostics were suppressed (at most {MAX_NOTICES} are kept)"
        )),
        _ => {}
    }
}

/// Loads every installed package's skills after `earlier` (the user's and the
/// project's), in package order. A package's skill never displaces an earlier
/// one: it is skipped with a diagnostic naming both.
pub(super) fn packages(set: &PackageSet, earlier: &[Skill]) -> Loaded {
    let mut out = Loaded::default();
    for note in &set.notices {
        notice(&mut out, note.clone());
    }
    for package in &set.provided {
        let before: Vec<Skill> = earlier.iter().chain(&out.skills).cloned().collect();
        let loaded = read_dir(SkillSource::Package, &package.skills_dir, &before);
        for mut skill in loaded.skills {
            skill.package = Some(PackageRef {
                origin: package.origin.clone(),
                project: package.project,
            });
            out.skills.push(skill);
        }
        for note in loaded.notices {
            notice(&mut out, format!("package {}: {note}", package.origin));
        }
    }
    out
}
