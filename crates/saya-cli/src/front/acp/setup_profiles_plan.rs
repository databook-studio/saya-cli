//! What a `_saya/setup/plan` says about model profiles and phase roles
//! (plan v3): the request's `profiles` and `roles` checked into the edits the
//! setup's own file editor applies (`crate::setup::user_profiles`).

use saya_config::{AiProvider, ProviderName};
use serde_json::Value;

use crate::front::acp::setup::{BAD_PARAMS, base_url, field};
use crate::front::acp::setup_plan_v2::Refusal;
use crate::setup::user_profiles::{ProfileEdits, Upsert};

fn bad(message: impl Into<String>) -> Refusal {
    (BAD_PARAMS, message.into())
}

/// The most profiles one plan may set or remove.
const MAX_ROWS: usize = 16;

/// The conventional environment variable of a key provider; `None` for a
/// provider that needs no key (a local runtime) or names no variable.
fn conventional_variable(provider: ProviderName) -> Option<&'static str> {
    let row = provider
        .preset()
        .or_else(|| saya_config::preset(provider.as_str()))?;
    Some(row.key_env).filter(|var| !var.is_empty())
}

fn upsert(row: &Value) -> Result<Upsert, Refusal> {
    let text = |name: &str| field(row, name).map_err(bad);
    let name = text("name")?.ok_or_else(|| bad("a profile needs a name"))?;
    if !saya_types::is_name_shaped(name) || name == saya_config::ORCHESTRATOR_ROLE {
        return Err(bad(format!(
            "profile name {name:?} must be a short lowercase name other than orchestrator"
        )));
    }
    let provider = text("provider")?.ok_or_else(|| bad("a profile needs a provider"))?;
    let provider = ProviderName::parse(provider)
        .filter(|name| name.preset().is_none_or(|row| row.cloud.is_none()))
        .ok_or_else(|| {
            bad("provider is not one a profile may use (cloud routes need [ai.cloud])")
        })?;
    let model = text("model")?.ok_or_else(|| bad("a profile needs a model"))?;
    let base = text("baseUrl")?;
    if let Some(url) = base {
        base_url(url).map_err(bad)?;
    }
    let key = match text("keyName")? {
        Some(key) if saya_config::validate_new_key_name(key).is_ok() => {
            Some(format!("{{ keyring = \"{key}\" }}"))
        }
        Some(_) => {
            return Err(bad(
                "keyName must be 1 to 64 characters of letters, digits, '_', '.' or '-'",
            ));
        }
        None if provider.protocol() == AiProvider::Ollama => None,
        None => conventional_variable(provider).map(|var| format!("{{ env = \"{var}\" }}")),
    };
    let description = text("description")?;
    if description
        .is_some_and(|words| words.chars().count() > saya_config::MAX_ENDPOINT_DESCRIPTION_CHARS)
    {
        return Err(bad("description is at most 200 characters"));
    }
    Ok(Upsert {
        name: name.to_owned(),
        provider: provider.as_str(),
        model: model.to_owned(),
        base_url: base.map(str::to_owned),
        key,
        description: description.map(str::to_owned),
    })
}

/// The profile and role edits a plan request names; none when it names none.
pub(super) fn edits(params: &Value) -> Result<ProfileEdits, Refusal> {
    let mut edits = ProfileEdits::default();
    if let Some(profiles) = params.get("profiles") {
        let rows = |key: &str| {
            profiles.get(key).map_or(Ok(&[][..]), |rows| {
                rows.as_array()
                    .map(Vec::as_slice)
                    .ok_or_else(|| bad(format!("profiles.{key} must be a list")))
            })
        };
        let (upserts, removes) = (rows("upsert")?, rows("remove")?);
        if upserts.len() + removes.len() > MAX_ROWS {
            return Err(bad(format!(
                "a plan sets or removes at most {MAX_ROWS} profiles"
            )));
        }
        for row in upserts {
            edits.upsert.push(upsert(row)?);
        }
        for name in removes {
            let name = name
                .as_str()
                .ok_or_else(|| bad("profiles.remove holds names"))?;
            edits.remove.push(name.to_owned());
        }
    }
    if let Some(given) = params.get("roles") {
        let roles = given
            .as_object()
            .ok_or_else(|| bad("roles must be an object"))?;
        for (role, value) in roles {
            if role == "fallback" {
                edits.fallback = Some(fallback_chain(value)?);
                continue;
            }
            let Some(known) = saya_config::ROLE_NAMES.iter().find(|known| *known == role) else {
                let shown: String = role.chars().take(32).collect();
                return Err(bad(format!(
                    "{shown} is not a role: plan, build, side, review, escalate or fallback"
                )));
            };
            let name = match value {
                Value::Null => None,
                Value::String(_) => Some(
                    field(given, role)
                        .map_err(bad)?
                        .ok_or_else(|| bad("a role names a profile or null"))?
                        .to_owned(),
                ),
                _ => return Err(bad("a role names a profile or null")),
            };
            edits.roles.push((known, name));
        }
    }
    edits.review_auto = setting(params, "review", "auto", &["off", "after_changes"])?;
    edits.escalation_when = setting(params, "escalation", "when", &["off", "ask", "auto"])?;
    Ok(edits)
}

/// The fallback chain a plan states: a list of profile names (at most
/// `MAX_FALLBACK_CHAIN`), or null to clear it. Names are checked against the
/// profiles in force when the plan is verified, as every role is.
fn fallback_chain(value: &Value) -> Result<Vec<String>, Refusal> {
    let items = match value {
        Value::Null => return Ok(Vec::new()),
        Value::Array(items) => items,
        _ => return Err(bad("fallback is a list of profile names or null")),
    };
    if items.len() > saya_config::MAX_FALLBACK_CHAIN {
        return Err(bad(format!(
            "fallback lists at most {} profiles",
            saya_config::MAX_FALLBACK_CHAIN
        )));
    }
    items
        .iter()
        .map(|item| {
            item.as_str()
                .filter(|name| saya_types::is_name_shaped(name))
                .map(str::to_owned)
                .ok_or_else(|| bad("fallback holds profile names"))
        })
        .collect()
}

/// One value of a settings object (`review.auto`, `escalation.when`), which
/// must be one of `allowed`; `None` when the plan does not state it.
fn setting(
    params: &Value,
    table: &str,
    key: &str,
    allowed: &[&str],
) -> Result<Option<String>, Refusal> {
    let Some(given) = params.get(table) else {
        return Ok(None);
    };
    let object = given
        .as_object()
        .ok_or_else(|| bad(format!("{table} must be an object")))?;
    if let Some(other) = object.keys().find(|name| *name != key) {
        let shown: String = other.chars().take(32).collect();
        return Err(bad(format!("{table}.{shown} is not a setting: {key}")));
    }
    let Some(value) = object.get(key) else {
        return Ok(None);
    };
    value
        .as_str()
        .filter(|text| allowed.contains(text))
        .map(|text| Some(text.to_owned()))
        .ok_or_else(|| bad(format!("{table}.{key} is one of: {}", allowed.join(", "))))
}
