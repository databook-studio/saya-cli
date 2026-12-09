//! `saya acp` as the binary runs it: the real configuration and state, over the
//! process's stdio.

use std::sync::Arc;

use super::server::{Settings, serve_stdio};
use crate::cli::GlobalOptions;

/// Serves the editor protocol on stdin and stdout until stdin closes; the exit
/// code. A session's folder is loaded the way every other surface loads one:
/// the global options are the user's layer, the folder's `.saya` the project's.
pub(crate) fn serve_process(options: &GlobalOptions) -> i32 {
    let options = options.clone();
    serve_stdio(Settings {
        runtime: Arc::new(move |cwd| {
            crate::config::runtime::load(&options, cwd).map_err(|error| error.to_string())
        }),
        store: saya_store::SqliteStateStore::new(crate::state_path::state_db_path()),
        state_root: None,
        config_home: crate::config::sources::user_config_dir(),
    })
}
