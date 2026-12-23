//! The skills plugin: folders of instructions the model loads on demand.
//!
//! A skill is a folder holding a `SKILL.md` — front matter with a `name` and a
//! `description`, then a Markdown body — and any other files the body refers
//! to. Two places are read, in this order: the user's own
//! `<config home>/skills/<name>/` (trusted), then the workspace's
//! `.saya/skills/<name>/` (**untrusted input**: it comes from the repository).
//! The user's skill keeps a name both define, exactly as a user command does.
//!
//! A skill is text. Loading one reads files and nothing else: it grants no
//! permission, changes no mode and no tool list, and nothing in it runs. The
//! plugin's whole request cost is
//!
//! - nothing at all with no skill present — it is not even registered, so the
//!   request bytes are exactly what they were;
//! - with skills, one context block of each skill's name and a short form of its
//!   description, and one tool, `skill`, appended after every other tool. The
//!   body of a skill rides a request only when the model asks for it.
//!
//! Bounds are explicit: [`MAX_SKILLS`] skills, [`MAX_SKILL_FILE_BYTES`] per file,
//! [`MAX_NAME_CHARS`] in a name, [`MAX_DESCRIPTION_BYTES`] in a description, and
//! [`MAX_LISTING_BYTES`] for the listing the model sees. A skill that breaks one
//! is skipped with a diagnostic, never truncated into something else.

mod files;
mod invoke;
mod listing;
mod load;
mod parse;
mod plugin;
mod tool;
mod worker;

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use super::packages::provided::PackageSet;

pub(crate) use listing::list_text;
pub(crate) use parse::is_safe_name;
pub(crate) use plugin::{job_plugins, plugin};
#[cfg(all(test, feature = "databases"))]
pub(crate) use tool::definition as tool_definition;
pub(crate) use worker::{check_worker_skills, worker_block};

/// Reads one `SKILL.md`: its name and description, or the reason it is refused.
/// The package validator uses the loader's own reader.
pub(crate) fn parse_skill(text: &str) -> Result<(String, String), String> {
    parse::parse(text).map(|parsed| (parsed.name, parsed.description))
}

/// Reads one regular file under the skill byte cap, following no symlink.
/// `Ok(None)` when it does not exist; `Err` is the reason it is refused. The
/// package store and lock reuse the skills' own reader.
pub(crate) fn read_capped(path: &std::path::Path) -> Result<Option<String>, String> {
    match files::read_text(path) {
        Ok(text) => Ok(Some(text)),
        Err(files::ReadError::Missing) => Ok(None),
        Err(files::ReadError::Refused(reason)) => Err(reason),
    }
}

/// At most this many skills load, across both places.
pub(crate) const MAX_SKILLS: usize = 50;
/// Byte ceiling for one `SKILL.md` (and for any other file a skill serves). A
/// larger file is refused, never truncated.
pub(crate) const MAX_SKILL_FILE_BYTES: usize = 64 * 1024;
/// Character ceiling for a skill name.
pub(crate) const MAX_NAME_CHARS: usize = 64;
/// Byte ceiling for a description.
pub(crate) const MAX_DESCRIPTION_BYTES: usize = 1024;
/// The most bytes of the listing block the model sees on a request.
pub(crate) const MAX_LISTING_BYTES: usize = 6 * 1024;
/// How much of one description the listing keeps; the whole text is one
/// `skill` call away.
pub(crate) const LISTED_DESCRIPTION_BYTES: usize = 160;
/// At most this many load diagnostics are kept.
const MAX_NOTICES: usize = 16;
/// The most directory entries one skills directory is scanned for.
const MAX_SCANNED_ENTRIES: usize = 256;

/// Where a skill was read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SkillSource {
    /// `<config home>/skills/` — the user's own folders.
    User,
    /// `<workspace>/.saya/skills/` — the repository's folders. Untrusted.
    Project,
    /// An installed package's `skills/` folder, read after the other two.
    Package,
}

impl SkillSource {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Project => "project",
            Self::Package => "package",
        }
    }
}

/// One loaded skill: its name and description, and the folder it lives in. The
/// body is read when the model asks for it, never held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Skill {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) source: SkillSource,
    pub(crate) dir: PathBuf,
    /// Which package a [`SkillSource::Package`] skill came from.
    pub(crate) package: Option<PackageRef>,
}

/// The package a skill was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackageRef {
    /// `<name>@<short commit>`.
    pub(crate) origin: String,
    /// From a project lock: repository text, untrusted.
    pub(crate) project: bool,
}

impl Skill {
    /// How the user is told where it came from: `user`, `project`, or
    /// `package <name>@<short commit>`.
    pub(crate) fn label(&self) -> String {
        match &self.package {
            Some(package) => format!("package {}", package.origin),
            None => self.source.label().to_owned(),
        }
    }

    /// Whether the text comes from a repository rather than from the user.
    pub(crate) fn is_untrusted(&self) -> bool {
        self.source == SkillSource::Project || self.package.as_ref().is_some_and(|p| p.project)
    }
}

/// One thing the loader skipped: the line said about it, and for a file it
/// refused, that file and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    pub(crate) line: String,
    pub(crate) path: Option<PathBuf>,
    pub(crate) reason: String,
}

/// What one directory contributed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Loaded {
    skills: Vec<Skill>,
    notices: Vec<Notice>,
}

/// The skills loaded for a session, and what the loader said about the files it
/// skipped. The two places are kept apart so a session resumed over another
/// folder swaps the project's skills without touching the user's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Skills {
    user: Loaded,
    project: Loaded,
    package: Loaded,
    set: PackageSet,
}

impl Skills {
    /// Reads the user's skills from `config_home`, then the workspace's.
    pub(crate) fn load(config_home: &std::path::Path, workspace: Option<&std::path::Path>) -> Self {
        Self::load_with(config_home, workspace, &PackageSet::default())
    }

    /// The same, with installed packages as the third source: they load last,
    /// so they never displace a skill the user or the repository defines.
    pub(crate) fn load_with(
        config_home: &std::path::Path,
        workspace: Option<&std::path::Path>,
        packages: &PackageSet,
    ) -> Self {
        let mut skills = Self {
            user: load::read_dir(SkillSource::User, &config_home.join("skills"), &[]),
            project: Loaded::default(),
            package: Loaded::default(),
            set: packages.clone(),
        };
        skills.project = load::project(workspace, &skills.user.skills);
        skills.package = load::packages(packages, &skills.earlier());
        skills
    }

    /// The user's and the project's skills: what a package's must not displace.
    fn earlier(&self) -> Vec<Skill> {
        self.user
            .skills
            .iter()
            .chain(&self.project.skills)
            .cloned()
            .collect()
    }

    /// The same user skills over another workspace.
    pub(crate) fn rebased(&self, workspace: Option<&std::path::Path>) -> Self {
        let set = self.set.user_scope();
        let mut skills = Self {
            user: self.user.clone(),
            project: load::project(workspace, &self.user.skills),
            package: Loaded::default(),
            set,
        };
        skills.package = load::packages(&skills.set, &skills.earlier());
        skills
    }

    /// Every loaded skill, the user's first.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Skill> {
        self.user
            .skills
            .iter()
            .chain(&self.project.skills)
            .chain(&self.package.skills)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Skill> {
        self.iter().find(|skill| skill.name == name)
    }

    /// The loader's diagnostics, in load order.
    pub(crate) fn notices(&self) -> impl Iterator<Item = &String> {
        self.skipped().map(|notice| &notice.line)
    }

    /// The same, with the file and reason of each one that has a file.
    pub(crate) fn skipped(&self) -> impl Iterator<Item = &Notice> {
        self.user
            .notices
            .iter()
            .chain(&self.project.notices)
            .chain(&self.package.notices)
    }

    /// The one line said at startup when something was skipped.
    pub(crate) fn startup_note(&self) -> Option<String> {
        let skipped = self.notices().count();
        (skipped > 0).then(|| format!("skills: {skipped} skipped; /skills says why"))
    }
}
