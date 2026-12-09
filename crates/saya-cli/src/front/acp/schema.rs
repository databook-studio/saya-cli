//! The typed edges of the protocol: what `initialize` answers and what the
//! requests this server handles carry. One file, so the hand-written wire could
//! be swapped for the upstream schema crate without touching the logic above
//! it (see [`super::protocol`] for the pinned version).

use serde_json::{Value, json};

/// The one protocol version this server speaks.
pub(crate) const PROTOCOL_VERSION: u64 = 1;

/// The version offered by `initialize`, or why the params are not valid.
pub(crate) fn offered_version(params: &Value) -> Result<u64, &'static str> {
    match params.get("protocolVersion").and_then(Value::as_u64) {
        Some(version) if version <= u64::from(u16::MAX) => Ok(version),
        _ => Err("protocolVersion must be an integer"),
    }
}

/// The `initialize` result. The agent answers its own latest version whatever
/// the client offered: the client disconnects if it cannot speak it.
///
/// Prompt content is text only until content blocks land, and the server
/// delegates nothing to the client (no `fs/*`, no `terminal/*`) and takes no
/// client MCP servers, so it advertises exactly that.
pub(crate) fn initialize_result() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "agentCapabilities": {
            "loadSession": false,
            "promptCapabilities": {
                "image": false,
                "audio": false,
                "embeddedContext": false,
            },
            "mcpCapabilities": { "http": false, "sse": false },
        },
        "authMethods": [],
        "agentInfo": {
            "name": "saya",
            "title": "Saya",
            "version": env!("CARGO_PKG_VERSION"),
        },
    })
}

/// The folder a `session/new` asks for: absolute, and a folder that exists.
pub(crate) fn session_folder(params: &Value) -> Result<std::path::PathBuf, String> {
    let Some(cwd) = params.get("cwd").and_then(Value::as_str) else {
        return Err("cwd is required".to_owned());
    };
    let path = std::path::Path::new(cwd);
    if !path.is_absolute() {
        return Err("cwd must be an absolute path".to_owned());
    }
    match std::fs::canonicalize(path) {
        Ok(real) if real.is_dir() => Ok(real),
        _ => Err("cwd is not an existing folder".to_owned()),
    }
}

/// The text of a `session/prompt`: its `text` blocks joined by a blank line.
/// Any other block is refused by name, and a prompt over `cap` bytes is refused.
pub(crate) fn prompt_text(params: &Value, cap: usize) -> Result<String, String> {
    let Some(blocks) = params.get("prompt").and_then(Value::as_array) else {
        return Err("prompt must be an array of content blocks".to_owned());
    };
    let mut parts = Vec::new();
    let mut bytes = 0usize;
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                let text = block
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                bytes = bytes.saturating_add(text.len());
                if bytes > cap {
                    return Err(format!("the prompt is over {cap} bytes"));
                }
                parts.push(text);
            }
            Some(other) => {
                let other: String = other.chars().take(32).collect();
                return Err(format!("content block `{other}` is not supported yet"));
            }
            None => return Err("a content block has no type".to_owned()),
        }
    }
    if parts.is_empty() {
        return Err("the prompt has no text".to_owned());
    }
    Ok(parts.join("\n\n"))
}
