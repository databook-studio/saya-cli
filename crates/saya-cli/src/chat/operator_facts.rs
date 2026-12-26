//! What an operator question shows: the facts body of a call, and the grant
//! token of an MCP call, split from [`super::operator`].

use serde_json::Value;

use crate::agent::tools::shell_policy::{SANDBOX_FACT, sanitise_prompt_text};

/// The longest command, working directory, path or URL one question shows, in
/// characters. A longer one is refused before anybody is asked: the cut tail of
/// a command could carry anything, and the operator would be approving text it
/// never saw.
const MAX_FACTS_CHARS: usize = 2048;

/// The key under which an MCP lane wraps a call it puts to the operator: its
/// own arguments could carry any key (`command`, `path`) a built-in tool's
/// facts and grants are read from, so they are never offered bare.
pub(crate) const MCP_CALL: &str = "mcp_call";

/// The "yes for this session" token of an MCP call: the tool, by exposed name.
pub(super) fn mcp_grant(arguments: &Value) -> Option<String> {
    let tool = arguments.get(MCP_CALL)?.get("tool")?.as_str()?;
    Some(format!("mcp:{tool}"))
}

/// A shell call's facts: where it runs, whether that is the sandbox, and the
/// command. The directory is held to one line, so it cannot pose as the next.
pub(crate) fn command_facts(arguments: &Value, workdir: &str, command: &str) -> String {
    let lane = if arguments.get("sandbox") == Some(&Value::Bool(true)) {
        format!("{SANDBOX_FACT}\n")
    } else {
        String::new()
    };
    format!(
        "in: {}\n{lane}$ {}",
        sanitise_prompt_text(workdir).replace('\n', " "),
        sanitise_prompt_text(command)
    )
}

/// The facts body the operator reads before answering: the call's own target —
/// a shell's command and working directory, a query and the connection it runs
/// on, a plan, a path, or a URL — sanitised and bounded, in the shapes every
/// approval prompt of this crate states. `None` for a call that names no target
/// this operator can show in full: refusing is the safe answer, and the model is
/// free to send a shorter one.
pub(super) fn facts(arguments: &Value) -> Option<String> {
    if let Some(call) = arguments.get(MCP_CALL) {
        // A server's tool takes whatever arguments it declares, so the call
        // is shown as the compact JSON the server will receive.
        let shown = call
            .get("arguments")
            .map_or_else(String::new, Value::to_string);
        if shown.chars().count() > MAX_FACTS_CHARS {
            return None;
        }
        let words = |key: &str| {
            let words = call.get(key).and_then(Value::as_str)?;
            Some(sanitise_prompt_text(words).replace('\n', " "))
        };
        let mut said = format!(
            "{} with {}",
            words("tool")?,
            sanitise_prompt_text(&saya_types::redact(&shown))
        );
        if let Some(server) = words("server") {
            let place = words("host").map_or_else(
                || "a program on this computer".to_owned(),
                |host| format!("at {host}"),
            );
            said.push_str(&format!("\nMCP server: {server}, {place}"));
        }
        if let Some(title) = words("title") {
            said.push_str(&format!("\nthe server calls this tool: {title}"));
        }
        return Some(said);
    }
    if let Some(command) = arguments.get("command").and_then(Value::as_str) {
        let workdir = arguments
            .get("workdir")
            .and_then(Value::as_str)
            .unwrap_or(".");
        if command.chars().count() > MAX_FACTS_CHARS || workdir.chars().count() > MAX_FACTS_CHARS {
            return None;
        }
        return Some(command_facts(arguments, workdir, command));
    }
    if let Some(sql) = arguments.get("sql").and_then(Value::as_str) {
        // The SQL safety layer bounds a statement well below this, so the check
        // is a shape guard rather than a bound the operator meets.
        if sql.chars().count() > MAX_FACTS_CHARS {
            return None;
        }
        // A call that names no connection runs on the primary one, and the
        // question says which database it is the primary of: that is the name
        // the answer's grant is recorded under.
        let connection = arguments
            .get("connection")
            .and_then(Value::as_str)
            .unwrap_or("the primary connection");
        if connection.chars().count() > MAX_FACTS_CHARS {
            return None;
        }
        return Some(format!(
            "on: {}\n{}",
            sanitise_prompt_text(connection),
            sanitise_prompt_text(sql)
        ));
    }
    if let Some(plan) = arguments.get("plan").and_then(Value::as_str) {
        // The plan gate caps a plan at the same number of characters this
        // question can show, so the check is a shape guard rather than a bound
        // the operator ever meets.
        if plan.chars().count() > MAX_FACTS_CHARS {
            return None;
        }
        return Some(sanitise_prompt_text(plan));
    }
    if let Some(path) = arguments.get("path").and_then(Value::as_str) {
        // The workspace tools bound a path well below this, so the check is a
        // shape guard here too.
        if path.chars().count() > MAX_FACTS_CHARS {
            return None;
        }
        return Some(format!("path: {}", sanitise_prompt_text(path)));
    }
    let url = arguments.get("url").and_then(Value::as_str)?;
    if url.chars().count() > MAX_FACTS_CHARS {
        return None;
    }
    Some(format!("GET {}", sanitise_prompt_text(url)))
}
