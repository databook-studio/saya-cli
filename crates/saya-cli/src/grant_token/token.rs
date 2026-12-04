//! The per-family token builders: what each tool call's grant would record.

use super::SQL_FAMILY;
use super::shell::shell_token;
use crate::approval_facts::ApprovalFacts;
use saya_agent::WORKSPACE_WRITE_TOKEN;
use saya_types::{Destination, is_name_shaped};
use serde_json::Value;

/// The narrowest `--allow` grammar token a session grant for this tool call
/// would record, or `None` when this module does not grant the tool (which
/// means it keeps asking every call). `primary` is the turn's primary
/// connection, bound by the turn that owns the decider; the SQL family
/// names it when the call itself names no connection. `facts` is the
/// surface's composition — a token is suggested only when the composition
/// carries what it names.
///
/// Failure contract, per family: `workspace-write` only when a workspace
/// root is bound; `fetch:` only when a fetch member is composed;
/// `command:` and `shell:` only when the host route is composed; `sql:` only
/// for a call-named (or primary-bound) connection. `command:` names a
/// program and `shell:` a command prefix — two families, never a stand-in
/// for each other.
pub(crate) fn grant_token(
    tool: &str,
    arguments: &Value,
    primary: Option<&str>,
    facts: &ApprovalFacts,
) -> Option<String> {
    match tool {
        "write" | "edit" => facts
            .workspace_root
            .is_some()
            .then(|| WORKSPACE_WRITE_TOKEN.to_owned()),
        "http_fetch" | "http_download" | "web_fetch" => facts
            .fetch
            .is_some()
            .then(|| fetch_token(arguments))
            .flatten(),
        "shell" => shell_token(arguments, facts.host.as_ref()),
        name if SQL_FAMILY.contains(&name) => sql_token(arguments, primary),
        // Every other tool — the fan-out, the never-asked read tools —
        // keeps asking.
        _ => None,
    }
}

/// `sql:<connection>` from the call's `connection` argument, or — when the
/// call names no connection (absent or empty, the registry's own
/// "primary" spelling) — the turn's primary, named by its real registry
/// name so `/grants` shows the database the user actually approved. The
/// payload is judged by the same name-shape rule `endpoint:` payloads
/// are; a name that fails it yields `None` — never a guessed token.
pub(crate) fn sql_token(arguments: &Value, primary: Option<&str>) -> Option<String> {
    let connection = match arguments.get("connection") {
        // Absent or empty — the registry's own "primary" spellings.
        None => primary?,
        Some(Value::String(name)) if name.is_empty() => primary?,
        // A named connection is the token's payload.
        Some(Value::String(name)) => name,
        // A malformed call names nothing: never a guessed token.
        Some(_) => return None,
    };
    if !is_name_shaped(connection) {
        return None;
    }
    Some(format!("sql:{connection}"))
}

/// `fetch:<scheme>+<host>` from the call's URL argument, spelled the way the
/// run engine normalises a destination: the URL parser's scheme and host
/// (host only, no port, lowercased), judged by the grammar's `Destination`
/// rule. A URL that does not parse, names no host, or fails the grammar's
/// shape yields `None` — never a guessed token.
fn fetch_token(arguments: &Value) -> Option<String> {
    let url = arguments.get("url")?.as_str()?;
    let parsed = url::Url::parse(url).ok()?;
    let destination = Destination::new(
        parsed.scheme().to_ascii_lowercase(),
        parsed.host_str()?.to_ascii_lowercase(),
    )
    .ok()?;
    Some(format!("fetch:{}+{}", destination.scheme, destination.host))
}
