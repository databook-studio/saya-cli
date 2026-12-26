//! `saya acp` as the binary runs it: the real configuration and state, over the
//! process's stdio.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use super::server::{Settings, serve_stdio};
use crate::cli::GlobalOptions;
use crate::config::runtime::{RuntimeConfig, load_with_sources};

/// Loads a session folder's configuration the way every surface does, except
/// that it never asks anything: stdin is the protocol, so an ambiguous provider
/// key is an error the editor shows, not a prompt on the terminal.
pub(super) fn load_runtime(
    options: &GlobalOptions,
    cwd: &Path,
    user_dir: &Path,
    env: BTreeMap<String, String>,
) -> Result<RuntimeConfig, String> {
    load_with_sources(options, cwd, user_dir, env).map_err(|error| {
        let words = error.to_string();
        format!("{words}; run `saya config doctor` to see what is configured")
    })
}

/// Serves the editor protocol on stdin and stdout until stdin closes; the exit
/// code. A session's folder is loaded the way every other surface loads one:
/// the global options are the user's layer, the folder's `.saya` the project's.
pub(crate) fn serve_process(options: &GlobalOptions) -> i32 {
    let options = options.clone();
    serve_stdio(Settings {
        runtime: Arc::new(move |cwd| {
            let user_dir = crate::config::sources::user_config_dir();
            load_runtime(
                &options,
                cwd,
                &user_dir,
                crate::config::sources::process_env(),
            )
        }),
        store: saya_store::SqliteStateStore::new(crate::state_path::state_db_path()),
        state_root: None,
        session_dir: crate::interactive::session::lifecycle::paths::default_session_dir(),
        config_home: crate::config::sources::user_config_dir(),
        keys: saya_config::os_key_store(),
        sign_in: super::server::SignInMeans {
            opener: Arc::new(crate::mcp::oauth::SystemOpener),
            limit: crate::mcp::oauth::LOGIN_WAIT,
        },
        close_wait: super::server::CLOSE_WAIT,
        close_gate: None,
        holds: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_provider_keys_are_an_error_not_a_prompt() {
        let env: BTreeMap<String, String> = [
            ("OPENAI_API_KEY", "a-key-for-the-test"),
            ("ANTHROPIC_API_KEY", "another-key-for-the-test"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
        let home = std::env::temp_dir().join("saya-acp-launch-home");
        let error = load_runtime(&GlobalOptions::default(), &home, &home, env)
            .expect_err("two keys and no stated provider is ambiguous");
        assert!(error.contains("config doctor"), "{error}");
        assert!(!error.contains("a-key-for-the-test"), "{error}");
    }
}
