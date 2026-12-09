//! Prompt-only packages: bundles of slash commands and skills installed from a
//! Git repository and pinned by commit.
//!
//! A package holds text for the model and nothing that runs: `package.toml`,
//! `commands/<name>.md` and `skills/<name>/…`, in files of a few text
//! extensions. No hook, server, setting, executable, symbolic link or submodule
//! is accepted, and nothing in a package grants a permission. Every bound is in
//! [`limits`].

pub(crate) mod fetch;
pub(crate) mod limits;
pub(crate) mod manifest;
pub(crate) mod names;
pub(crate) mod refusal;
pub(crate) mod tree;

#[cfg(test)]
mod tests;
