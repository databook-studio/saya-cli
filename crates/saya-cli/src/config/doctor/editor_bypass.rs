//! Doctor's line for `[permissions] allow_bypass_in_editors`.

use crate::config::runtime::{RuntimeConfig, allow_bypass_in_editors};

/// One line: whether an editor may offer Bypass permissions. It is on only
/// from the user's own config file.
pub(super) fn lines(runtime: &RuntimeConfig) -> Vec<String> {
    let said = if allow_bypass_in_editors(runtime) {
        "editor bypass: allowed (user config) - editors may offer Bypass permissions"
    } else {
        "editor bypass: off - set [permissions] allow_bypass_in_editors = true in your user config to allow"
    };
    vec![said.to_owned()]
}
