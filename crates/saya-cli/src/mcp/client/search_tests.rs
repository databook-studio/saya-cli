//! The search is a total function over untrusted text: bounded in, bounded
//! out, deterministic, and it changes nothing but the loaded set.

use serde_json::{Value, json};

use super::{MAX_LOADED, MAX_QUERY_CHARS, MAX_RESULTS, McpSearch, SEARCH_TOOL};

fn catalogue(count: usize) -> McpSearch {
    McpSearch::new((0..count).map(|index| {
        (
            format!("mcp__srv__tool_{index:03}"),
            format!("[MCP server \"srv\"] does job number {index}"),
        )
    }))
}

fn names(result: &Value) -> Vec<String> {
    result["matches"]
        .as_array()
        .expect("matches is a list")
        .iter()
        .map(|hit| hit["name"].as_str().expect("a name").to_owned())
        .collect()
}

#[test]
fn matches_are_case_insensitive_over_name_and_description() {
    let search = McpSearch::new([
        (
            "mcp__a__create_issue".into(),
            "Open a tracker ticket".into(),
        ),
        ("mcp__b__list_files".into(), "List files in a Folder".into()),
        ("mcp__b__ping".into(), "Check liveness".into()),
    ]);
    let by_name = search.search(&json!({"query": "ISSUE"})).unwrap();
    assert_eq!(names(&by_name), ["mcp__a__create_issue"]);
    let by_description = search.search(&json!({"query": "folder"})).unwrap();
    assert_eq!(names(&by_description), ["mcp__b__list_files"]);
    let none = search.search(&json!({"query": "zebra"})).unwrap();
    assert!(names(&none).is_empty());
}

#[test]
fn results_are_bounded_ordered_by_score_then_catalogue_order() {
    let search = catalogue(40);
    let result = search.search(&json!({"query": "job"})).unwrap();
    let found = names(&result);
    assert_eq!(found.len(), MAX_RESULTS);
    assert_eq!(found[0], "mcp__srv__tool_000", "ties keep catalogue order");
    let mut sorted = found.clone();
    sorted.sort();
    assert_eq!(found, sorted);
    // A tool matching more of the words outranks earlier ones matching fewer.
    let ranked = search.search(&json!({"query": "job number 37"})).unwrap();
    assert_eq!(names(&ranked)[0], "mcp__srv__tool_037");
    // Deterministic: the same query answers the same.
    let again = catalogue(40)
        .search(&json!({"query": "job number 37"}))
        .unwrap();
    assert_eq!(names(&ranked), names(&again));
}

#[test]
fn every_result_line_is_one_bounded_line() {
    let long = format!("first line {}\nsecond line", "x".repeat(5_000));
    let search = McpSearch::new([("mcp__s__t".into(), long)]);
    let result = search.search(&json!({"query": "first"})).unwrap();
    let line = result["matches"][0]["description"].as_str().unwrap();
    assert!(!line.contains('\n'), "one line: {line:?}");
    assert!(
        line.chars().count() <= 161,
        "bounded: {}",
        line.chars().count()
    );
}

#[test]
fn searching_loads_the_matches_and_only_them() {
    let search = catalogue(40);
    assert!(search.loaded().is_empty());
    let result = search.search(&json!({"query": "tool_005"})).unwrap();
    assert_eq!(names(&result), ["mcp__srv__tool_005"]);
    assert!(search.is_loaded("mcp__srv__tool_005"));
    assert!(!search.is_loaded("mcp__srv__tool_006"));
    assert!(search.knows("mcp__srv__tool_006"));
    assert!(!search.knows("mcp__other__thing"));
}

#[test]
fn the_loaded_set_is_capped_and_drops_the_oldest() {
    let search = catalogue(MAX_LOADED + 10);
    for index in 0..MAX_LOADED + 10 {
        search
            .search(&json!({"query": format!("tool_{index:03}")}))
            .unwrap();
    }
    let loaded = search.loaded();
    assert_eq!(loaded.len(), MAX_LOADED);
    assert!(
        !search.is_loaded("mcp__srv__tool_000"),
        "the oldest was dropped"
    );
    assert!(search.is_loaded(&format!("mcp__srv__tool_{:03}", MAX_LOADED + 9)));
}

#[test]
fn a_reloaded_tool_becomes_the_newest() {
    let search = catalogue(MAX_LOADED + 2);
    for index in 0..MAX_LOADED {
        search
            .search(&json!({"query": format!("tool_{index:03}")}))
            .unwrap();
    }
    search.search(&json!({"query": "tool_000"})).unwrap();
    search.search(&json!({"query": "tool_020"})).unwrap();
    assert!(search.is_loaded("mcp__srv__tool_000"), "refreshed, so kept");
    assert!(!search.is_loaded("mcp__srv__tool_001"), "now the oldest");
}

#[test]
fn hostile_queries_are_total() {
    let search = catalogue(5);
    for query in [
        "".to_owned(),
        "   ".to_owned(),
        "%%%%".to_owned(),
        "\0\u{202e}\n\t".to_owned(),
        "é".repeat(MAX_QUERY_CHARS * 20),
        "a ".repeat(10_000),
    ] {
        let outcome = search.search(&json!({ "query": query }));
        if let Ok(result) = &outcome {
            assert!(names(result).len() <= MAX_RESULTS);
        }
    }
    assert!(search.search(&json!({})).is_err());
    assert!(search.search(&json!({"query": 7})).is_err());
    assert!(search.search(&json!("query")).is_err());
}

#[test]
fn the_definition_is_short_local_and_unconsented() {
    let definition = McpSearch::definition();
    assert_eq!(definition.name, SEARCH_TOOL);
    assert!(definition.read_only);
    assert!(!definition.effect.external_side_effect);
    assert!(!definition.effect.requires_approval);
    assert!(
        definition.description.len() <= 300,
        "{}",
        definition.description
    );
}

#[test]
fn the_search_step_states_its_own_completion_not_the_database_wording() {
    let definition = McpSearch::definition();
    assert!(definition.read_only);
    assert_eq!(definition.completion.as_deref(), Some("MCP tools searched"));
}
