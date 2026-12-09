//! Why a package tree is refused. One typed reason per rule, so a test names
//! the rule it proves and the user reads which file broke it.

use super::limits::{MAX_COMMANDS, MAX_DEPTH, MAX_FILES, MAX_PACKAGE_SKILLS};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Refusal {
    #[error("the package has {0} files; at most {MAX_FILES} are allowed")]
    TooManyFiles(usize),
    #[error("the package is {0} bytes in all, over the {max}-byte limit", max = super::limits::MAX_TOTAL_BYTES)]
    TotalTooLarge(u64),
    #[error("{path} is {size} bytes, over its {max}-byte limit")]
    FileTooLarge { path: String, size: u64, max: u64 },
    #[error("{path} is deeper than {MAX_DEPTH} levels")]
    TooDeep { path: String },
    #[error("{path} is a symbolic link, which a package cannot hold")]
    Symlink { path: String },
    #[error("{path} is a submodule, which a package cannot hold")]
    Submodule { path: String },
    #[error("{path} is executable, which a package file cannot be")]
    Executable { path: String },
    #[error("{path} is not a regular file")]
    NotRegular { path: String },
    #[error("{path} is not an allowed path: {why}")]
    BadPath { path: String, why: &'static str },
    #[error("{path} has an extension a package cannot carry")]
    Extension { path: String },
    #[error("{first} and {second} differ only in case or form, and would collide on some systems")]
    Collision { first: String, second: String },
    #[error("{path} is outside package.toml, commands/ and skills/")]
    Layout { path: String },
    #[error("the package has no package.toml")]
    MissingManifest,
    #[error("package.toml is refused: {0}")]
    Manifest(String),
    #[error("the package needs Saya {0} or newer")]
    NeedsNewerSaya(String),
    #[error("the package has more than {MAX_COMMANDS} commands")]
    TooManyCommands,
    #[error("the package has more than {MAX_PACKAGE_SKILLS} skills")]
    TooManySkills,
    #[error("the skill folder {0} has no SKILL.md")]
    SkillWithoutFile(String),
    #[error("the tree listing is larger than any allowed package")]
    ListingTooLarge,
    #[error("the package holds no command and no skill")]
    Empty,
    #[error("{path} is refused: {reason}")]
    Content { path: String, reason: String },
}
