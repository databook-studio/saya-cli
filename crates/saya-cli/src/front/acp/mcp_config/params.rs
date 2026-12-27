//! What `params.mcp` of `_saya/setup/plan` may say: its JSON read into the
//! typed request [`crate::mcp::manage`] checks.

use serde_json::{Map, Value};

use super::{Refusal, bad, loaded};
use crate::front::acp::server::Settings;
use crate::front::acp::setup::{REFUSED, field};
use crate::front::acp::updates::one_line;
use crate::mcp::manage::{self, Given, KeySource, Wanted, WantedReach};
use crate::setup::user_mcp::McpChange;

fn refused(why: manage::Refusal) -> Refusal {
    match why {
        manage::Refusal::Invalid(words) => bad(words),
        manage::Refusal::Refused(words) => (REFUSED, words),
        manage::Refusal::KeyNotOwn { server, name } => (
            REFUSED,
            format!(
                "{name} would give {server} a key not stored for it (stored ones are named \
                 mcp.{server}.*): ask the person, then send chosen: true"
            ),
        ),
    }
}

fn string(what: &str, value: &Value) -> Result<String, Refusal> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| bad(format!("{what} must be a string")))
}

/// One variable's or header's `{"keyring": name}` or `{"env": variable}`.
fn key(name: &str, given: &Value) -> Result<Given, Refusal> {
    let shape = || {
        bad(format!(
            "{} takes {{\"keyring\": name}} or {{\"env\": variable}}, never a value",
            one_line(name)
        ))
    };
    let map = given.as_object().ok_or_else(shape)?;
    if map
        .keys()
        .any(|k| !["keyring", "env", "chosen"].contains(&k.as_str()))
    {
        return Err(shape());
    }
    let text = |key: &str| field(given, key).map_err(bad);
    let source = match (map.contains_key("keyring"), map.contains_key("env")) {
        (true, false) => KeySource::Keyring(text("keyring")?.ok_or_else(shape)?.to_owned()),
        (false, true) => KeySource::Env(text("env")?.ok_or_else(shape)?.to_owned()),
        _ => return Err(shape()),
    };
    let chosen = map.get("chosen") == Some(&Value::Bool(true));
    Ok(Given { source, chosen })
}

fn keys(given: Option<&Value>) -> Result<Vec<(String, Given)>, Refusal> {
    let Some(given) = given else {
        return Ok(Vec::new());
    };
    let map = given
        .as_object()
        .ok_or_else(|| bad("env and headers must be objects"))?;
    map.iter()
        .map(|(name, value)| Ok((name.clone(), key(name, value)?)))
        .collect()
}

fn reach(map: &Map<String, Value>) -> Result<Option<WantedReach>, Refusal> {
    let only = |known: &[&str]| {
        map.keys()
            .all(|key| known.contains(&key.as_str()))
            .then_some(())
            .ok_or_else(|| {
                bad("an mcp entry is name with command, args, env; or url, headers, signIn; or remove")
            })
    };
    if let Some(remove) = map.get("remove") {
        only(&["name", "remove"])?;
        if remove != &Value::Bool(true) {
            return Err(bad("remove must be true"));
        }
        Ok(None)
    } else if let Some(url) = map.get("url") {
        only(&["name", "url", "headers", "signIn"])?;
        let sign_in = map.get("signIn").map(|on| {
            let on = on.as_bool();
            on.ok_or_else(|| bad("signIn must be true or false"))
        });
        Ok(Some(WantedReach::Web {
            url: string("url", url)?,
            headers: keys(map.get("headers"))?,
            sign_in: sign_in.transpose()?,
        }))
    } else {
        only(&["name", "command", "args", "env"])?;
        let command = map
            .get("command")
            .ok_or_else(|| bad("command or url is required"))?;
        let args = match map.get("args") {
            None => Vec::new(),
            Some(args) => args
                .as_array()
                .ok_or_else(|| bad("args must be a list of strings"))?
                .iter()
                .map(|arg| string("an argument", arg))
                .collect::<Result<_, _>>()?,
        };
        Ok(Some(WantedReach::Program {
            command: string("command", command)?,
            args,
            env: keys(map.get("env"))?,
        }))
    }
}

fn one(given: &Value) -> Result<McpChange, Refusal> {
    let map = given
        .as_object()
        .ok_or_else(|| bad("each mcp entry is an object"))?;
    let name = map.get("name").and_then(Value::as_str).unwrap_or("");
    // A bad name is said first, whatever else the entry holds.
    let reach = if saya_config::is_valid_server_name(name) {
        reach(map)?
    } else {
        None
    };
    let wanted = Wanted {
        name: name.to_owned(),
        reach,
    };
    manage::validated(&wanted).map_err(refused)
}

/// What `params.mcp` asks for, refused for a server a stronger layer states.
pub(in crate::front::acp) fn changes(
    settings: &Settings,
    params: &Value,
) -> Result<Vec<McpChange>, Refusal> {
    let Some(given) = params.get("mcp") else {
        return Ok(Vec::new());
    };
    let list = given
        .as_array()
        .filter(|list| (1..=saya_config::MAX_MCP_SERVERS).contains(&list.len()))
        .ok_or_else(|| bad("mcp must be a list of 1 to 8 entries"))?;
    let changes: Vec<McpChange> = list.iter().map(one).collect::<Result<_, _>>()?;
    let runtime = loaded(settings, &settings.config_home)?;
    manage::permitted(&runtime, &changes).map_err(refused)?;
    Ok(changes)
}
