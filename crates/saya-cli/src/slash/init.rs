//! `/init`: the turn that drafts a project's first `AGENTS.md`.
//!
//! One operation behind every surface. The prompt is a built-in constant, sent
//! only when the user types `/init`: nothing here rides any other request and
//! no tool exists for it. The model looks at the workspace with its ordinary
//! read tools and writes the file with its ordinary write tools, so the usual
//! approvals for the current permission mode apply — there is no bypass.

use std::path::Path;

/// The one sentence a session with no bound workspace answers.
pub(crate) const NO_WORKSPACE: &str =
    "/init needs a workspace: this session has no bound folder to write AGENTS.md in";

/// What the session-state layer answers if `/init` ever reaches it: the
/// command is a turn, sent by the surface, never a state change.
pub(crate) const NOT_A_STATE: &str =
    "/init starts a model turn, so only a surface that sends turns can run it";

/// The prompt for a workspace that has no `AGENTS.md` yet.
pub(crate) const PROMPT_NEW: &str = "\
Draft a project instructions file for this workspace: AGENTS.md at the workspace root.

1. Look at the workspace with your read tools: the top-level layout, the manifests \
(Cargo.toml, package.json, pyproject.toml, Makefile and the like), CI configuration, \
and a few representative sources and tests.
2. Write a concise AGENTS.md of about 60 lines or fewer: what the project is, how it is \
laid out, the exact build, test, lint and run commands the manifests and CI show, and \
the conventions you saw in the code. Cover only what you verified; never guess a command, \
invent a rule, or copy a secret.
3. Create it with your normal file tools, so the usual approval applies.";

/// The prompt for a workspace whose `AGENTS.md` already exists.
pub(crate) const PROMPT_EXISTING: &str = "\
Improve this workspace's project instructions file: AGENTS.md at the workspace root already exists.

1. Read it first, then look at the workspace with your read tools: the layout, the manifests, \
CI configuration, and a few representative sources and tests.
2. Compare what you verified with what the file says, and propose improvements: fix what is stale \
or wrong, add the missing build, test, lint and run commands and conventions, and keep it \
concise. Never guess a command, invent a rule, or copy a secret.
3. Then edit it in place with your normal file tools, so the usual approval applies. Keep what \
is accurate; do not replace it wholesale.";

/// The words that introduce the user's own guidance.
pub(crate) const GUIDANCE_LEAD: &str = "\n\nAdditional guidance from the user: ";

/// The prompt `/init` sends, or the refusal that sends nothing.
///
/// `root` is the session's bound workspace root. An `AGENTS.md` that is a
/// regular file there selects the improve-in-place prompt; `extra` is the
/// user's own words, appended as guidance when there are any.
pub(crate) fn request(root: Option<&Path>, extra: &str) -> Result<String, String> {
    let root = root.ok_or_else(|| NO_WORKSPACE.to_owned())?;
    let mut prompt = if root.join("AGENTS.md").is_file() {
        PROMPT_EXISTING
    } else {
        PROMPT_NEW
    }
    .to_owned();
    let extra = extra.trim();
    if !extra.is_empty() {
        prompt.push_str(GUIDANCE_LEAD);
        prompt.push_str(extra);
    }
    Ok(prompt)
}

#[cfg(test)]
#[path = "init_tests.rs"]
mod tests;
