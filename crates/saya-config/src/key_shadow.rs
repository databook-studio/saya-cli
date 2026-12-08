//! Which preset key variable `SAYA_API_KEY` is hiding, for diagnostics.

use std::collections::BTreeMap;

use saya_types::SecretRef;

use crate::ResolvedAi;

const OVERRIDE_VAR: &str = "SAYA_API_KEY";

/// The key variable the resolved provider preset names, when `SAYA_API_KEY`
/// supplies the key instead and that preset variable is also set to a
/// non-empty value. `env` is the merged environment (env file and process).
/// Precedence is unchanged; this only reports. It returns a variable name,
/// never a value.
pub fn shadowed_preset_key(
    ai: &ResolvedAi,
    env: &BTreeMap<String, String>,
) -> Option<&'static str> {
    let preset = crate::preset(ai.preset?)?;
    let in_use = matches!(&ai.api_key, Some(SecretRef::Env { env }) if env == OVERRIDE_VAR);
    let set = |name: &str| env.get(name).is_some_and(|value| !value.is_empty());
    (in_use && preset.key_env != OVERRIDE_VAR && set(preset.key_env) && set(OVERRIDE_VAR))
        .then_some(preset.key_env)
}
