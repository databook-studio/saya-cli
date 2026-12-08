//! The per-family token builders: what each tool call's grant would record.

use saya_types::is_name_shaped;
use serde_json::Value;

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

#[cfg(test)]
mod tests {
    use super::sql_token;
    use serde_json::json;

    #[test]
    fn a_named_or_primary_connection_is_the_token_payload() {
        assert_eq!(
            sql_token(&json!({"connection": "analytics"}), None).as_deref(),
            Some("sql:analytics")
        );
        assert_eq!(
            sql_token(&json!({}), Some("main")).as_deref(),
            Some("sql:main")
        );
        assert_eq!(sql_token(&json!({}), None), None);
        assert_eq!(sql_token(&json!({"connection": 3}), Some("main")), None);
    }
}
