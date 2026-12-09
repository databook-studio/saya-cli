//! In-memory package trees for the validator's tests.

use super::super::tree::{File, Kind};

pub(super) const SAYA: &str = "0.5.7";

pub(super) const MANIFEST: &str = "name = \"team-prompts\"\nversion = \"1.0.0\"\n\
description = \"Review prompts\"\nsaya_min = \"0.5.0\"\n";

pub(super) const COMMAND: &str = "---\ndescription: Review a diff\n---\nReview $ARGUMENTS\n";

pub(super) const SKILL: &str =
    "---\nname: review\ndescription: Review a diff for correctness\n---\nRead the diff.\n";

pub(super) fn file(path: &str, text: &str) -> File {
    File {
        path: path.into(),
        kind: Kind::File,
        bytes: text.as_bytes().to_vec(),
    }
}

pub(super) fn kind(path: &str, kind: Kind) -> File {
    File {
        path: path.into(),
        kind,
        bytes: b"x".to_vec(),
    }
}

/// A valid package: a manifest, one command and one skill.
pub(super) fn good() -> Vec<File> {
    vec![
        file("package.toml", MANIFEST),
        file("commands/review.md", COMMAND),
        file("skills/review/SKILL.md", SKILL),
    ]
}

/// The valid package plus one more file.
pub(super) fn with(extra: File) -> Vec<File> {
    let mut files = good();
    files.push(extra);
    files
}
