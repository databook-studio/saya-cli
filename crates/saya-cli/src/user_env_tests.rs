//! A test build must not be able to reach the user's own folders.

use std::path::Path;

#[test]
fn a_test_build_never_resolves_into_the_users_own_folders() {
    let temp = std::env::temp_dir();
    let real = std::fs::canonicalize(&temp).unwrap_or_else(|_| temp.clone());
    let resolved = [
        ("state", crate::state_path::state_db_path()),
        ("config", crate::config::sources::user_config_dir()),
        (
            "sessions",
            crate::interactive::session::lifecycle::paths::default_session_dir(),
        ),
        ("runs", crate::commands::run::runs_dir()),
    ];
    for (which, path) in resolved {
        assert!(
            path.starts_with(Path::new(&temp)) || path.starts_with(&real),
            "the {which} folder is outside the temp directory: {}",
            path.display()
        );
    }
}

/// Even a temporary `HOME` is the runner's, not the test's: following it would
/// let every test that shares the run see what the others left there.
#[test]
fn a_test_build_never_follows_the_inherited_home() {
    if std::env::var_os("SAYA_TEST_HOME").is_none() {
        assert_ne!(crate::user_env::var_os("HOME"), std::env::var_os("HOME"));
    }
}
