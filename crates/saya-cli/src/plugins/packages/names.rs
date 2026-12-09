//! Path and name rules for a package tree. Names are ASCII-only on purpose:
//! Unicode normalisation and case folding are the usual way two paths that look
//! different land on one file, so nothing outside `[a-z0-9._-]` gets that far.
//! The one uppercase name is the literal `SKILL.md`, which skills require.

use std::collections::BTreeMap;

use super::limits::{EXTENSIONS, MAX_COMPONENT_BYTES, MAX_DEPTH, MAX_PATH_BYTES};
use super::refusal::Refusal;

/// Device names Windows reserves, with or without an extension.
const RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// The components of a path, or why the path is refused.
pub(super) fn components(path: &str) -> Result<Vec<&str>, Refusal> {
    let bad = |why| Refusal::BadPath {
        path: shown(path),
        why,
    };
    if path.is_empty() || path.len() > MAX_PATH_BYTES {
        return Err(bad("empty or too long"));
    }
    if !path.is_ascii() {
        return Err(bad("only ASCII names are allowed"));
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() > MAX_DEPTH {
        return Err(Refusal::TooDeep { path: shown(path) });
    }
    for part in &parts {
        component(part).map_err(bad)?;
    }
    Ok(parts)
}

fn component(part: &str) -> Result<(), &'static str> {
    if part.is_empty() {
        return Err("an empty component");
    }
    if part.len() > MAX_COMPONENT_BYTES {
        return Err("a component is too long");
    }
    if part.starts_with('.') {
        return Err("a component starts with `.`");
    }
    if part.ends_with('.') {
        return Err("a component ends with `.`");
    }
    if part == "SKILL.md" {
        return Ok(());
    }
    if !part
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err("names use lowercase letters, digits, `.`, `_` and `-`");
    }
    let stem = part.split('.').next().unwrap_or(part);
    if RESERVED.contains(&stem) {
        return Err("a reserved device name");
    }
    Ok(())
}

/// The file's extension when the package may carry it.
pub(super) fn allowed_extension(file: &str) -> bool {
    file.rsplit_once('.')
        .is_some_and(|(_, extension)| EXTENSIONS.contains(&extension))
}

/// Refuses two paths that fold to one on a case-insensitive file system.
pub(super) fn check_collisions<'a>(paths: impl Iterator<Item = &'a str>) -> Result<(), Refusal> {
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    for path in paths {
        if let Some(first) = seen.insert(path.to_ascii_lowercase(), path) {
            return Err(Refusal::Collision {
                first: shown(first),
                second: shown(path),
            });
        }
    }
    Ok(())
}

/// A path as it may be echoed in a message: bounded and free of control bytes.
pub(crate) fn shown(path: &str) -> String {
    let clean: String = path
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .take(80)
        .collect();
    if path.chars().count() > 80 {
        format!("{clean}…")
    } else {
        clean
    }
}
