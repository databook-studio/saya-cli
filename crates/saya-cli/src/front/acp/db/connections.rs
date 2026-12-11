//! Host-provided connections: `_meta.saya.connections` on `session/new` and
//! `session/load`, an array of `{name, kind, ...the profile's fields}`.
//!
//! The host owns the session's database set: when the key is present (even
//! empty) the session's connections ARE the host's, the first one primary and
//! the rest included, and the user's `connections.toml` profiles are not
//! reachable from that session. Every query still runs through the read-only
//! safety layer; a host cannot ask for a write mode.
//!
//! A secret is a reference in the engine's own syntax (`{env}`, `{file}`,
//! `{keyring}`, resolved here at connect) or an inline string. An inline value
//! is held only in the session's in-memory secret map, under a key no process
//! environment can carry, and the profile holds a reference to that key: it is
//! never logged, echoed, recorded or shown to the model, and a refusal names
//! the field and never its value.

use std::collections::BTreeMap;
use std::sync::Arc;

use saya_types::{DatabaseProfile, SecretRef};
use serde_json::{Map, Value, json};

use super::fields::{self, Field, Ty};
use crate::interactive::session::line_chat::LineSession;

/// The most connections one session may be given.
pub(in crate::front::acp) const MAX_CONNECTIONS: usize = 16;
const MAX_NAME_CHARS: usize = 64;
const MAX_TEXT_CHARS: usize = 1024;
/// An inline secret may be a service-account key or a private key.
const MAX_SECRET_BYTES: usize = 64 * 1024;
const PREFIX: &str = "_meta.saya.connections";

pub(in crate::front::acp) struct HostConnections {
    /// The profiles, in the host's order: the first is primary.
    pub(super) profiles: Vec<(String, DatabaseProfile)>,
    /// Inline secret values by the key their profile's reference names.
    pub(super) secrets: BTreeMap<String, String>,
}

/// The connections `params._meta.saya.connections` carries; `None` when the
/// key is absent. The refusal is a sentence for `-32602`.
pub(in crate::front::acp) fn parse(params: &Value) -> Result<Option<HostConnections>, String> {
    let Some(connections) = params.pointer("/_meta/saya/connections") else {
        return Ok(None);
    };
    let Some(list) = connections.as_array() else {
        return Err(format!("{PREFIX} must be an array"));
    };
    if list.len() > MAX_CONNECTIONS {
        return Err(format!(
            "{PREFIX}: at most {MAX_CONNECTIONS} connections per session"
        ));
    }
    let mut host = HostConnections {
        profiles: Vec::new(),
        secrets: BTreeMap::new(),
    };
    for (at, item) in list.iter().enumerate() {
        let (name, profile) = one(at, item, &mut host.secrets)?;
        if host.profiles.iter().any(|(taken, _)| *taken == name) {
            return Err(format!(
                "{PREFIX}[{at}].name: already used by another connection"
            ));
        }
        host.profiles.push((name, profile));
    }
    Ok(Some(host))
}

fn one(
    at: usize,
    item: &Value,
    secrets: &mut BTreeMap<String, String>,
) -> Result<(String, DatabaseProfile), String> {
    let place = |field: &str| format!("{PREFIX}[{at}].{field}");
    let Some(object) = item.as_object() else {
        return Err(format!("{PREFIX}[{at}] must be an object"));
    };
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if name.is_empty()
        || name.chars().count() > MAX_NAME_CHARS
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err(format!(
            "{}: 1 to {MAX_NAME_CHARS} letters, digits, `_`, `-` or `.`",
            place("name")
        ));
    }
    let Some(kind) = object
        .get("kind")
        .and_then(Value::as_str)
        .and_then(fields::kind)
    else {
        return Err(format!(
            "{}: one of {}",
            place("kind"),
            fields::KINDS.join(", ")
        ));
    };
    let table = fields::of(kind);
    if let Some(unknown) = object.keys().find(|key| {
        !matches!(key.as_str(), "name" | "kind") && table.iter().all(|f| f.name != **key)
    }) {
        return Err(format!(
            "{}: not a field of a {kind} connection",
            place(unknown)
        ));
    }
    let mut profile = Map::new();
    profile.insert("type".into(), json!(kind));
    for field in table {
        match object.get(field.name) {
            None | Some(Value::Null) if field.required => {
                return Err(format!("{}: required", place(field.name)));
            }
            None | Some(Value::Null) => {}
            Some(value) => {
                let converted = convert(field, value, name, secrets)
                    .map_err(|why| format!("{}: {why}", place(field.name)))?;
                profile.insert(field.name.into(), converted);
            }
        }
    }
    let profile = serde_json::from_value::<DatabaseProfile>(Value::Object(profile))
        .map_err(|_| format!("{PREFIX}[{at}]: not a valid {kind} connection"))?;
    Ok((name.to_owned(), profile))
}

/// One field's value as the profile reads it, or why it is refused. The reason
/// never quotes the value.
fn convert(
    field: &Field,
    value: &Value,
    connection: &str,
    secrets: &mut BTreeMap<String, String>,
) -> Result<Value, String> {
    let text = || {
        value
            .as_str()
            .filter(|s| !s.is_empty() && s.chars().count() <= MAX_TEXT_CHARS)
            .ok_or_else(|| format!("a text of 1 to {MAX_TEXT_CHARS} characters"))
    };
    match field.ty {
        Ty::Text => text().map(|t| json!(t)),
        Ty::Path => text()
            .ok()
            .filter(|path| std::path::Path::new(path).is_absolute())
            .map(|path| json!(path))
            .ok_or_else(|| "an absolute path".to_owned()),
        Ty::Port => value
            .as_u64()
            .filter(|port| (1..=65535).contains(port))
            .map(|port| json!(port))
            .ok_or_else(|| "an integer from 1 to 65535".to_owned()),
        Ty::Count => value
            .as_u64()
            .map(|count| json!(count))
            .ok_or_else(|| "a whole number".to_owned()),
        Ty::Flag => value
            .as_bool()
            .map(|flag| json!(flag))
            .ok_or_else(|| "true or false".to_owned()),
        Ty::ReadOnly => (value == &Value::Bool(true))
            .then_some(json!(true))
            .ok_or_else(|| "true: a host cannot open a connection for writing".to_owned()),
        Ty::Choice(words) => value
            .as_str()
            .filter(|word| words.contains(word))
            .map(|word| json!(word))
            .ok_or_else(|| format!("one of {}", words.join(", "))),
        Ty::Secret => secret(field.name, value, connection, secrets),
    }
}

/// A secret field: a reference passes through; an inline value is moved into
/// `secrets` and replaced by a reference to its key.
fn secret(
    field: &str,
    value: &Value,
    connection: &str,
    secrets: &mut BTreeMap<String, String>,
) -> Result<Value, String> {
    const WHAT: &str = "a text, or one of {env}, {file}, {keyring} naming a text";
    match value {
        Value::String(inline) if !inline.is_empty() && inline.len() <= MAX_SECRET_BYTES => {
            let key = format!("saya-host-connection/{connection}/{field}");
            secrets.insert(key.clone(), inline.clone());
            Ok(json!({ "env": key }))
        }
        Value::Object(reference) if reference.len() == 1 => {
            let (kind, named) = reference.iter().next().expect("one entry");
            let named = named
                .as_str()
                .filter(|n| !n.is_empty() && n.chars().count() <= MAX_TEXT_CHARS)
                .ok_or_else(|| WHAT.to_owned())?;
            let reference = match kind.as_str() {
                "env" => SecretRef::Env { env: named.into() },
                "file" => SecretRef::File { file: named.into() },
                "keyring" => SecretRef::Keyring {
                    keyring: named.into(),
                },
                _ => return Err(WHAT.to_owned()),
            };
            serde_json::to_value(reference).map_err(|_| WHAT.to_owned())
        }
        _ => Err(WHAT.to_owned()),
    }
}

/// Makes the host's connections the session's: its profiles replace the
/// user's, its inline secrets join the session's in-memory secret map, and the
/// first connection is the one the run opens on.
pub(in crate::front::acp) fn apply(parts: &mut LineSession, host: Option<&HostConnections>) {
    let Some(host) = host else { return };
    let runtime = Arc::make_mut(&mut parts.runtime);
    runtime.resolved.profile_name = None;
    runtime.resolved.profile = None;
    runtime.connections.profiles.clear();
    runtime.secret_values.extend(host.secrets.clone());
    parts.overrides.profile = host.profiles.first().map(|(name, _)| name.clone());
    parts.overrides.included_profiles = host
        .profiles
        .iter()
        .skip(1)
        .map(|(name, _)| name.clone())
        .collect();
    runtime.connections.profiles.extend(host.profiles.clone());
}

/// How each of the host's connections opened, in the order it sent them, for
/// `_meta.saya.connections` of the open's answer; `None` when it sent none.
/// A reason is one redacted line, and a value the host passed inline is
/// scrubbed from it whatever the connector said.
pub(in crate::front::acp) fn status(
    host: Option<&HostConnections>,
    skipped: &[(String, String)],
) -> Option<Value> {
    let host = host?;
    let failed = |name: &str| skipped.iter().find(|(n, _)| n == name);
    // When the primary does not open the engine tries no other connection.
    let primary_failed = host
        .profiles
        .first()
        .is_some_and(|(name, _)| failed(name).is_some());
    let one = |(name, _): &(String, DatabaseProfile)| match failed(name) {
        Some((_, reason)) => json!({"name": name, "status": "failed", "error": line(host, reason)}),
        None if primary_failed => json!({"name": name, "status": "failed",
            "error": "not opened: the primary connection failed"}),
        None => json!({"name": name, "status": "ready"}),
    };
    Some(Value::Array(host.profiles.iter().map(one).collect()))
}

/// A connector's reason as one redacted line with any inline secret the host
/// passed taken out of it.
fn line(host: &HostConnections, reason: &str) -> String {
    let mut said = reason.to_owned();
    for secret in host.secrets.values() {
        said = said.replace(secret.as_str(), "[redacted]");
    }
    super::super::updates::one_line(&said)
}
