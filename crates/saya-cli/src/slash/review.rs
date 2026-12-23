//! `/review`: the read-only turn that reviews the working diff.
//!
//! One operation behind every surface. The prompt is a built-in constant, sent
//! only when the user types `/review`: nothing here rides any other request and
//! no tool exists for it. The model reads the diff with its ordinary tools; the
//! turn runs under the read-only posture the session's `plan` mode states
//! ([`crate::chat::review_posture`]), so it can report but never edit.

use std::path::Path;

/// The one sentence a session with no bound workspace answers.
pub(crate) const NO_WORKSPACE: &str =
    "/review needs a workspace: this session has no bound folder to review";

/// The one sentence a workspace that is not a git checkout answers.
pub(crate) const NO_GIT: &str = "/review needs git, and git is not installed";
pub(crate) const NOT_GIT: &str =
    "/review needs a git workspace: this folder has no .git, so there is no diff to review";

/// What the session-state layer answers if `/review` ever reaches it: the
/// command is a turn, sent by the surface, never a state change.
pub(crate) const NOT_A_STATE: &str =
    "/review starts a model turn, so only a surface that sends turns can run it";

/// The prompt every review turn sends.
pub(crate) const PROMPT: &str = "\
Review the working changes in this git workspace.

1. Look at them with your normal tools: run `git status --short`, `git diff` and \
`git diff --staged`, list the untracked files, and read the changed files where the diff \
alone is not enough.
2. Report findings ranked by severity, most serious first, each as `file:line` with what is \
wrong and why it matters. Cover correctness, security, tests (missing or weak) and the \
repository's own conventions (AGENTS.md, if present).
3. This is a read-only review: make no edits and write no files. Report only what you \
verified in the diff or the code, never a guess; if nothing is wrong, say so plainly.";

/// The words that introduce the user's own guidance.
pub(crate) const GUIDANCE_LEAD: &str = "\n\nAdditional guidance from the user: ";

/// The prompt `/review` sends, or the refusal that sends nothing.
pub(crate) fn request(root: Option<&Path>, extra: &str) -> Result<String, String> {
    let root = root.ok_or_else(|| NO_WORKSPACE.to_owned())?;
    if saya_harness::coding::git::usable_git().is_none() {
        return Err(NO_GIT.to_owned());
    }
    // A checkout's `.git` is a directory; a linked worktree's is a file.
    if !root.join(".git").exists() {
        return Err(NOT_GIT.to_owned());
    }
    let mut prompt = PROMPT.to_owned();
    let extra = extra.trim();
    if !extra.is_empty() {
        prompt.push_str(GUIDANCE_LEAD);
        prompt.push_str(extra);
    }
    Ok(prompt)
}

#[cfg(test)]
#[path = "review_tests.rs"]
mod tests;
