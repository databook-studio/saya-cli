//! What may choose a connection profile in this build.
//!
//! A build without the `databases` feature has no database to open, so nothing
//! that names a profile may reach resolution: not `default_profile` in either
//! config layer, not `--profile`, not `SAYA_PROFILE`, not the `SAYA_DB_*`
//! environment profile. A user config written for the database build then
//! loads here exactly as if it never named one. (Connection files are not read
//! at all in this build; see the loader.)

use super::sources::Paths;
use saya_config::ConfigFile;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The database build selects a profile from every layer: nothing changes.
#[cfg(feature = "databases")]
pub(super) fn ignore_in_this_build(
    _layers: [&mut Option<ConfigFile>; 2],
    _cli_profile: &mut Option<String>,
    _environments: [&mut BTreeMap<String, String>; 2],
) {
}

/// This build never selects a profile: every way of naming one is dropped from
/// the two config layers, the flag, and the process and file environments.
#[cfg(not(feature = "databases"))]
pub(super) fn ignore_in_this_build(
    layers: [&mut Option<ConfigFile>; 2],
    cli_profile: &mut Option<String>,
    environments: [&mut BTreeMap<String, String>; 2],
) {
    for file in layers.into_iter().flatten() {
        file.default_profile = None;
    }
    *cli_profile = None;
    for env in environments {
        env.retain(|key, _| key != "SAYA_PROFILE" && !key.starts_with("SAYA_DB_"));
    }
}

/// The connections file this build reads: the explicit one, else the project's,
/// else the user's, when it exists.
#[cfg(feature = "databases")]
pub(super) fn connections_path<'a>(
    paths: &'a Paths,
    explicit: Option<&'a PathBuf>,
) -> Option<&'a PathBuf> {
    explicit
        .or_else(|| {
            paths
                .project_connections
                .as_ref()
                .filter(|path| path.exists())
        })
        .or_else(|| paths.user_connections.as_ref().filter(|path| path.exists()))
}

/// This build has no database, so it reads no connections file: a file left by
/// another build is ignored, never parsed, and names nothing here.
#[cfg(not(feature = "databases"))]
pub(super) fn connections_path<'a>(
    _paths: &'a Paths,
    _explicit: Option<&'a PathBuf>,
) -> Option<&'a PathBuf> {
    None
}
