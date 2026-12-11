//! Prompt-only packages: bundles of slash commands and skills installed from a
//! Git repository and pinned by commit.
//!
//! A package holds text for the model and nothing that runs: `package.toml`,
//! `commands/<name>.md` and `skills/<name>/…`, in files of a few text
//! extensions. No hook, server, setting, executable, symbolic link or submodule
//! is accepted, and nothing in a package grants a permission. Every bound is in
//! [`limits`].

pub(crate) mod fetch;
mod fsutil;
pub(crate) mod limits;
pub(crate) mod lock;
pub(crate) mod manifest;
pub(crate) mod names;
pub(crate) mod ops;
pub(crate) mod ops_show;
pub(crate) mod ops_update;
pub(crate) mod provided;
pub(crate) mod refusal;
pub(crate) mod registry;
pub(crate) mod render;
pub(crate) mod session;
pub(crate) mod store;
pub(crate) mod tree;
pub(crate) mod trust;

#[cfg(test)]
mod tests;

/// Test fixtures other modules' tests build on.
#[cfg(all(test, unix))]
pub(crate) mod test_support {
    pub(crate) use super::tests::repo_fixture::Repo;
}
