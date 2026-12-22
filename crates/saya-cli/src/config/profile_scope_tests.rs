//! A profile the user's files name is selected in the database build and never
//! in a build without it, whatever layer names it.

use super::runtime::{RuntimeConfig, load_with_sources};
use crate::cli::GlobalOptions;
#[cfg(feature = "databases")]
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const CONFIG: &str = "default_profile = \"pagila\"\n";
const CONNECTIONS: &str = "[profiles.pagila]\ntype = \"sqlite\"\npath = \"pagila.db\"\n";

fn load_in(home: &Path, options: &GlobalOptions, env: &[(&str, &str)]) -> RuntimeConfig {
    let project = home.join("project");
    fs::create_dir_all(&project).unwrap();
    let process = env
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    load_with_sources(options, &project, home, process).expect("the config loads")
}

fn home_with(config: &str, connections: Option<&str>) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    fs::write(home.path().join("config.toml"), config).unwrap();
    if let Some(text) = connections {
        fs::write(home.path().join("connections.toml"), text).unwrap();
    }
    home
}

#[cfg(feature = "databases")]
#[test]
fn the_database_build_selects_the_default_profile() {
    let home = home_with(CONFIG, Some(CONNECTIONS));
    let loaded = load_in(home.path(), &GlobalOptions::default(), &[]);
    assert_eq!(loaded.resolved.profile_name.as_deref(), Some("pagila"));
}

#[cfg(feature = "databases")]
#[test]
fn the_database_build_still_refuses_a_default_profile_nobody_defines() {
    let home = home_with(CONFIG, None);
    let project = home.path().join("project");
    fs::create_dir_all(&project).unwrap();
    let Err(error) = load_with_sources(
        &GlobalOptions::default(),
        &project,
        home.path(),
        BTreeMap::new(),
    ) else {
        panic!("an undefined profile is refused");
    };
    assert!(error.to_string().contains("pagila"), "{error}");
}

#[cfg(not(feature = "databases"))]
#[test]
fn a_build_without_databases_never_resolves_a_profile() {
    // The config names a profile that no file defines, one that a file does
    // define, and the flag and the environment name more: none is consulted.
    for connections in [None, Some(CONNECTIONS)] {
        let home = home_with(CONFIG, connections);
        let options = GlobalOptions {
            profile: Some("flagged".into()),
            ..Default::default()
        };
        let env = [("SAYA_PROFILE", "from-env"), ("SAYA_DB_TYPE", "postgres")];
        let loaded = load_in(home.path(), &options, &env);
        assert_eq!(loaded.resolved.profile_name, None);
        assert!(loaded.resolved.profile.is_none());
    }
}
