//! The doctor's lines for `[ai.roles]`: which endpoint serves each phase and,
//! when one cannot, the reason in one line (never a key).

use crate::config::runtime::RuntimeConfig;

/// One `ai role <phase>:` line per configured role; none when no role is set.
pub(super) fn lines(runtime: &RuntimeConfig) -> Vec<String> {
    let resolved = &runtime.resolved;
    let resolver = runtime.secret_resolver();
    saya_config::ROLE_NAMES
        .iter()
        .filter_map(|role| {
            let name = resolved.roles.get(role)?;
            let endpoint = resolved.endpoints.get(name)?;
            let mut line = format!(
                "ai role {role}: {name} ({} {})",
                endpoint.provider.as_str(),
                endpoint.model
            );
            if let Some(description) = endpoint.description.as_deref() {
                line.push_str(&format!(" - {description}"));
            }
            let ai = crate::agent::endpoint_ai::endpoint_ai(&resolved.ai, endpoint);
            if let Some(problem) = crate::agent::missing_key::unavailable(&ai, &resolver) {
                line.push_str(&format!(" - problem: {problem}"));
            }
            Some(line)
        })
        .collect()
}
