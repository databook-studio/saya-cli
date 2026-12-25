//! How a command ended, as the operator is told it: the step's one-line
//! summary. The text the model reads is shaped elsewhere and is not this.

use serde_json::Value;

use super::reasoning_policy::exit_is_an_answer;

/// The summary of a finished `name` call that returned `result`. `finished` is
/// the tool's own completion line, kept for a call that did not fail. A command
/// that did not succeed reads `… failed, …`, the one mark every surface shows a
/// failure by; a search that found nothing is not one.
pub(super) fn summary(name: &str, arguments: &Value, result: &Value, finished: String) -> String {
    // `run_command` states its own program and exit.
    if !matches!(name, "shell" | "bash" | "shell_output") {
        return finished;
    }
    let ran_out = result.get("timed_out").and_then(Value::as_bool) == Some(true);
    let running = result.get("status").and_then(Value::as_str) == Some("running");
    let ended = match result.get("exit_code") {
        _ if running => return finished,
        Some(Value::Number(code)) if code.as_i64() == Some(0) => return finished,
        Some(Value::Number(code)) => {
            let code = code.as_i64().unwrap_or(-1);
            let command = arguments.get("command").and_then(Value::as_str);
            if command.is_some_and(|command| exit_is_an_answer(command, code)) {
                return finished;
            }
            format!("exited {code}")
        }
        _ if ran_out => "timed out".to_owned(),
        Some(Value::Null) => "was stopped by a signal".to_owned(),
        _ => return finished,
    };
    format!("workspace command failed, {ended}")
}

#[cfg(test)]
#[path = "command_outcome_tests.rs"]
mod tests;
