//! One warning line when `SAYA_API_KEY` hides the key variable a provider
//! preset names. Variable names only; no value is read into the line.

use std::collections::BTreeMap;

use saya_config::ResolvedAi;

pub(super) fn key_shadow_lines(ai: &ResolvedAi, env: &BTreeMap<String, String>) -> Vec<String> {
    saya_config::shadowed_preset_key(ai, env)
        .map(|var| {
            format!(
                "warning: SAYA_API_KEY is in use instead of {var}; \
                 unset SAYA_API_KEY to use {var}."
            )
        })
        .into_iter()
        .collect()
}
