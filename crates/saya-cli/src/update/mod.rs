//! `saya update` and the quiet new-version line.
//!
//! One release lookup (`release`), one archive reader (`archive`) and one
//! replacement routine (`replace`) serve both the explicit command (`run`) and
//! the start-up check (`startup`). The release files are the ones
//! `scripts/install.sh` reads: a `SHA256SUMS` manifest plus one archive per
//! target, so an archive is only used once its digest matches the manifest.

mod archive;
mod fetch;
mod install_kind;
mod release;
mod replace;
mod run;
pub(crate) mod startup;
mod version;

#[cfg(test)]
mod archive_tests;
#[cfg(test)]
mod archive_totality_tests;
#[cfg(test)]
mod install_kind_tests;
#[cfg(test)]
mod release_tests;
#[cfg(test)]
mod replace_tests;
#[cfg(test)]
mod run_tests;
#[cfg(test)]
mod startup_begin_tests;
#[cfg(test)]
mod startup_tests;

#[cfg(test)]
#[path = "../../tests/update_support/mod.rs"]
pub(crate) mod support;

pub(crate) use run::run_update;

/// Why an update stopped. Every variant means nothing was replaced.
#[derive(Debug, thiserror::Error)]
pub(crate) enum UpdateError {
    #[error("{0}")]
    Network(String),
    #[error("this platform has no prebuilt release")]
    UnsupportedPlatform,
    #[error("release has no archive for {0}")]
    NoAsset(String),
    #[error(
        "checksum mismatch for {name} (expected {expected}, got {actual}); nothing was changed"
    )]
    Checksum {
        name: String,
        expected: String,
        actual: String,
    },
    #[error("{0}; nothing was changed")]
    Archive(String),
    #[error("could not replace the binary: {0}")]
    Replace(String),
}
