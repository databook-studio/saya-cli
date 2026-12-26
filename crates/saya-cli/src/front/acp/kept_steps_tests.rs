//! A step reads the same live and in a loaded chat, but for the words of a
//! query, a search or an address, which are not kept.

use serde_json::json;

use super::*;

fn kept(tool: &str, arguments: &Value) -> String {
    let mut kept = Kept::default();
    kept.requested("call-1", tool, arguments);
    kept.take().0.remove(0).title
}

#[test]
fn a_kept_title_is_the_live_one() {
    let cases = [
        (
            "read_attachment",
            json!({"id": 1, "first_page": 20, "last_page": 21}),
        ),
        ("read_attachment", json!({"id": 1, "first_page": 3})),
        ("read", json!({"path": "a.txt"})),
        ("write", json!({"path": "a.txt", "content": "x"})),
        ("edit", json!({"path": "a.txt"})),
        ("notebook_edit", json!({"path": "a.ipynb"})),
        ("create_document", json!({"path": "a.docx", "content": "x"})),
        ("delete", json!({"path": "a.txt"})),
        ("shell", json!({"command": "ls"})),
        ("schema_discovery", json!({"connection": "shop"})),
        ("designate_answer", json!({})),
        (
            "helpers",
            json!({"agent_id": "helper-1", "description": "look around"}),
        ),
        ("skill", json!({"name": "notes"})),
        ("mcp__a__t", json!({"text": "x"})),
    ];
    for (tool, arguments) in cases {
        assert_eq!(kept(tool, &arguments), title_of(tool, &arguments), "{tool}");
    }
    let pages = json!({"id": 1, "first_page": 20, "last_page": 21});
    assert_eq!(
        kept("read_attachment", &pages),
        "Read attached document, pages 20-21"
    );
}

#[test]
fn what_was_asked_of_a_database_a_search_or_the_web_is_not_kept() {
    let word = "PRIVATE";
    for (tool, key) in [
        ("bounded_sql_query", "sql"),
        ("bounded_sql_query_all", "sql"),
        ("join_check", "sql"),
        ("contract_search", "query"),
        ("contract_read", "table"),
        ("grep", "pattern"),
        ("glob", "pattern"),
        ("web_search", "query"),
        ("web_fetch", "url"),
    ] {
        let title = kept(tool, &json!({key: format!("https://a.example/{word}")}));
        assert!(!title.contains(word), "{tool}: {title}");
    }
}
