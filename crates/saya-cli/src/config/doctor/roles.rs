//! The doctor's lines for `[ai.roles]`: which endpoint serves each phase and,
//! when one cannot, the reason in one line (never a key).

use crate::config::runtime::RuntimeConfig;

/// One `ai role <phase>:` line per configured role, the fallback chain with
/// the entries that cannot serve, and when review and escalation run; none
/// when nothing is set.
pub(super) fn lines(runtime: &RuntimeConfig) -> Vec<String> {
    let mut lines = role_lines(runtime);
    lines.extend(fallback_lines(runtime));
    let roles = &runtime.resolved.roles;
    if roles.review_auto != saya_config::ReviewAuto::Off {
        lines.push("ai review auto: after_changes".to_owned());
    }
    if roles.escalate.is_some() {
        let when = match roles.escalation_when {
            saya_config::EscalationWhen::Off => "off",
            saya_config::EscalationWhen::Ask => "ask",
            saya_config::EscalationWhen::Auto => "auto",
        };
        lines.push(format!("ai escalation: {when}"));
    }
    lines
}

/// `ai role fallback: a, b` and, for an entry that cannot serve, one
/// `ai role fallback skipped:` warning with its reason (never a key).
fn fallback_lines(runtime: &RuntimeConfig) -> Vec<String> {
    let resolved = &runtime.resolved;
    if resolved.roles.fallback.is_empty() {
        return Vec::new();
    }
    let resolver = runtime.secret_resolver();
    let mut lines = vec![format!(
        "ai role fallback: {}",
        resolved.roles.fallback.join(", ")
    )];
    for name in &resolved.roles.fallback {
        let Some(endpoint) = resolved.endpoints.get(name) else {
            continue;
        };
        let ai = crate::agent::endpoint_ai::endpoint_ai(&resolved.ai, endpoint);
        if let Some(problem) = crate::agent::missing_key::unavailable(&ai, &resolver) {
            lines.push(format!("ai role fallback skipped: {name} - {problem}"));
        }
    }
    lines
}

fn role_lines(runtime: &RuntimeConfig) -> Vec<String> {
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
