//! The leading `cd <dir>` the matcher strips before it compares prefixes.

use std::path::{Component, Path};

use super::scan::{Scan, tokens};

/// Strips one leading `cd <dir>` segment when it is the first of several and
/// the directory stays inside the workspace (or is relative with no `..`), and
/// reports the directory it stripped: a command that changes where it runs is
/// read against the repository it changes to.
pub(super) fn strip_leading_cd(
    scan: &mut Scan,
    workspace: Option<&Path>,
) -> Option<String> {
    if scan.segments.len() < 2 {
        return None;
    }
    let first = tokens(&scan.segments[0]);
    if first.len() == 2 && first[0] == "cd" && cd_within(&first[1], workspace) {
        scan.segments.remove(0);
        scan.seps.remove(0);
        return Some(first[1].clone());
    }
    None
}

fn cd_within(dir: &str, workspace: Option<&Path>) -> bool {
    // `cd -`, `cd ~`, and a shell expansion are not known to stay inside the
    // workspace, so the segment is not stripped and must match a rule itself.
    if dir == "-" || dir.contains('$') || dir.contains('~') {
        return false;
    }
    let path = Path::new(dir);
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return false;
    }
    // Rooted is not the same as absolute: `/tmp` has no drive letter and so is
    // not absolute on Windows, but it is still anchored, never a relative
    // directory the workspace contains.
    let rooted = path
        .components()
        .any(|component| matches!(component, Component::Prefix(_) | Component::RootDir));
    if rooted {
        let Some(root) = workspace else {
            return false;
        };
        return path
            .canonicalize()
            .map(|path| path.starts_with(root))
            .unwrap_or(false);
    }
    true
}
