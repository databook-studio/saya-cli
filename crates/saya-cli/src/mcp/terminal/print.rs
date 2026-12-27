//! A statement as lines of text. Every string in it was already made safe to
//! show by the statement itself.

use serde_json::Value;

use crate::mcp::client::Offered;
use crate::mcp::manage::Forgotten;

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn words(statement: &Value) -> String {
    let args = statement["args"].as_array().into_iter().flatten();
    std::iter::once(text(statement, "command"))
        .chain(args.filter_map(Value::as_str))
        .map(|word| {
            if word.is_empty() || word.contains([' ', '"', '\'']) {
                format!("{word:?}")
            } else {
                word.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The program or the address on one line.
pub(super) fn target(statement: &Value) -> String {
    if statement["kind"] == "web" {
        text(statement, "url").to_owned()
    } else {
        words(statement)
    }
}

fn keys(out: &mut String, rows: &Value) {
    for row in rows.as_array().into_iter().flatten() {
        let whose = if row["ownKey"] == true {
            "this server's key"
        } else {
            "NOT this server's own key"
        };
        let there = match row.get("resolves").and_then(Value::as_bool) {
            Some(true) => ", set",
            Some(false) => ", not set",
            None => "",
        };
        out.push_str(&format!(
            "    {}  from {} {} ({whose}{there})\n",
            text(row, "name"),
            text(row, "from"),
            text(row, "key"),
        ));
    }
}

fn warning(reason: &str) -> &str {
    match reason {
        "hidden-characters" => "holds characters that cannot be shown",
        "non-ascii-letters" => "has letters that can look like others",
        "hidden-secret" => "reads as a key and is not repeated",
        other => other,
    }
}

pub(super) fn statement(statement: &Value) -> String {
    let mut out = format!("{}\n", text(statement, "name"));
    if statement["kind"] == "web" {
        let encrypted = if statement["encrypted"] == true {
            "encrypted"
        } else {
            "NOT encrypted"
        };
        out.push_str(&format!(
            "  address: {} ({}, {encrypted})\n",
            text(statement, "url"),
            text(statement, "reach"),
        ));
        if statement["signIn"] == true {
            out.push_str("  signs in: yes (`saya mcp login`)\n");
        }
        if statement["headers"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
        {
            out.push_str("  headers:\n");
            keys(&mut out, &statement["headers"]);
        }
    } else {
        out.push_str(&format!("  command: {}\n", words(statement)));
        let runs = statement.get("foundAt").and_then(Value::as_str);
        out.push_str(&format!("  runs: {}\n", runs.unwrap_or("NOT FOUND")));
        out.push_str(&format!("  started in: {}\n", text(statement, "folder")));
        match statement.get("pathAdds").and_then(Value::as_str) {
            Some(added) => out.push_str(&format!("  handed: PATH, with {added} put first\n")),
            None => out.push_str("  handed: PATH\n"),
        }
        keys(&mut out, &statement["env"]);
    }
    for found in statement["warnings"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "  warning: {} {}\n",
            text(found, "field"),
            warning(text(found, "reason")),
        ));
    }
    out
}

/// Keys a change leaves stored with nothing naming them: said, not deleted.
pub(super) fn unused(keys: &[String]) -> String {
    keys.iter()
        .map(|key| {
            format!("Nothing uses the stored key {key} now; delete it with `saya config key delete {key}`.\n")
        })
        .collect()
}

/// What became of the sign-in of a server that went or moved.
pub(super) fn forgotten(forgotten: &Forgotten) -> String {
    let mut out = String::new();
    if !forgotten.names.is_empty() {
        out.push_str("Its sign-in was forgotten.\n");
    }
    for name in &forgotten.left {
        out.push_str(&format!(
            "Its sign-in could not be removed from the key store (mcp-oauth:{name}:*).\n"
        ));
    }
    out
}

pub(super) fn offered(offered: &Offered) -> String {
    let count = offered.tools.len();
    let tools = if count == 1 { "tool" } else { "tools" };
    let mut out = format!("The server offers {count} {tools}.\n");
    for (name, description) in &offered.tools {
        out.push_str(&format!("  {name}  {description}\n"));
    }
    for why in &offered.dropped {
        out.push_str(&format!("  left out: {why}\n"));
    }
    out
}
