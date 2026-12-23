//! The operations over `MEMORY.md` behind every surface. What can be named is
//! what applies here: the everywhere section and this project's.

use std::path::Path;

use saya_store::{MemoryError, MemoryFile, MemoryItem, MemoryScope};
use saya_types::PreferenceId;

use super::{PreferenceOutcome, PreferenceRefusal};

/// The section an add goes to, or the refusal when there is no project here.
fn section(root: Option<&Path>, everywhere: bool) -> Result<MemoryScope, PreferenceRefusal> {
    match root {
        _ if everywhere => Ok(MemoryScope::Everywhere),
        Some(root) => Ok(crate::memory::project_scope(root)),
        None => Err(PreferenceRefusal::NoWorktree),
    }
}

fn refusal(error: MemoryError) -> PreferenceRefusal {
    match error {
        MemoryError::TextNotAccepted => PreferenceRefusal::TextNotAccepted,
        MemoryError::TooMany => PreferenceRefusal::TooMany,
        MemoryError::TooMuchText => PreferenceRefusal::TooMuchText,
        MemoryError::NotFound => PreferenceRefusal::NotFound,
        other => PreferenceRefusal::Unavailable(other.to_string()),
    }
}

fn applying(file: &MemoryFile, root: Option<&Path>) -> Result<Vec<MemoryItem>, PreferenceRefusal> {
    let items = file.items().map_err(refusal)?;
    Ok(crate::memory::applying(items, root))
}

pub(crate) fn list(file: &MemoryFile, root: Option<&Path>, everywhere: bool) -> PreferenceOutcome {
    let root = if everywhere { None } else { root };
    if !everywhere && root.is_none() {
        return PreferenceOutcome::Refused(PreferenceRefusal::NoWorktree);
    }
    match applying(file, root) {
        Ok(items) => PreferenceOutcome::Listed {
            file: file.path().to_path_buf(),
            root: root.map(Path::to_path_buf),
            items,
        },
        Err(refused) => PreferenceOutcome::Refused(refused),
    }
}

pub(crate) fn add(
    file: &MemoryFile,
    root: Option<&Path>,
    text: &str,
    everywhere: bool,
) -> PreferenceOutcome {
    let added =
        section(root, everywhere).and_then(|scope| file.add(&scope, text, None).map_err(refusal));
    match added {
        Ok(added) => PreferenceOutcome::Added(added.item),
        Err(refused) => PreferenceOutcome::Refused(refused),
    }
}

/// The item `id` names, if it applies here. The id shape is checked first.
fn named(
    file: &MemoryFile,
    root: Option<&Path>,
    id: &str,
) -> Result<(PreferenceId, bool), PreferenceRefusal> {
    let id = PreferenceId::parse(id).map_err(|_| PreferenceRefusal::InvalidId)?;
    let held = applying(file, root)?.iter().any(|item| item.id == id);
    Ok((id, held))
}

pub(crate) fn edit(
    file: &MemoryFile,
    root: Option<&Path>,
    id: &str,
    text: &str,
) -> PreferenceOutcome {
    let edited = named(file, root, id).and_then(|(id, held)| {
        if !held {
            return Err(PreferenceRefusal::NotFound);
        }
        file.edit(&id, text).map_err(refusal)
    });
    match edited {
        Ok(item) => PreferenceOutcome::Edited(item),
        Err(refused) => PreferenceOutcome::Refused(refused),
    }
}

pub(crate) fn forget(file: &MemoryFile, root: Option<&Path>, id: &str) -> PreferenceOutcome {
    let forgotten = named(file, root, id).and_then(|(id, held)| {
        let existed = held && file.forget(&id).map_err(refusal)?;
        Ok((existed, id))
    });
    match forgotten {
        Ok((existed, id)) => PreferenceOutcome::Forgotten {
            existed,
            id: id.as_str().to_owned(),
        },
        Err(refused) => PreferenceOutcome::Refused(refused),
    }
}

/// Forgets this project's section; the everywhere one is left alone.
pub(crate) fn forget_all(file: &MemoryFile, root: Option<&Path>) -> PreferenceOutcome {
    let forgotten = section(root, false).and_then(|scope| file.forget_all(&scope).map_err(refusal));
    match forgotten {
        Ok(removed) => PreferenceOutcome::ForgottenAll(removed),
        Err(refused) => PreferenceOutcome::Refused(refused),
    }
}
