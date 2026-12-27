//! The tool over a chat's documents: what it gives, what it refuses, and that
//! it is there only while there is something to read.

use std::sync::Arc;

use saya_agent::{RunContext, RunSurface, ToolError, ToolExecutor};
use serde_json::{Value, json};

use super::plugin;
use super::tool::{AttachmentTool, MAX_RESULT_BYTES, NAME, definition};
use crate::documents::Document;
use crate::documents::shelf::Shelf;

fn shelf(pages: usize, words: usize) -> Arc<Shelf> {
    let shelf = Shelf::default();
    let pages = (1..=pages)
        .map(|page| format!("text-of-{page} {}", "word ".repeat(words)))
        .collect();
    let document = Document {
        unit: Default::default(),
        pages,
        notes: Vec::new(),
    };
    shelf.hold("report.pdf".into(), document);
    Arc::new(shelf)
}

async fn call(shelf: &Arc<Shelf>, arguments: Value) -> Result<String, ToolError> {
    AttachmentTool::new(Arc::clone(shelf))
        .execute(NAME, arguments)
        .await
        .map(|answer| answer.as_str().expect("text").to_owned())
}

#[tokio::test]
async fn it_gives_the_pages_asked_for_as_data() {
    let shelf = shelf(9, 3);
    let one = call(&shelf, json!({"document": 1, "first_page": 4}))
        .await
        .unwrap();
    assert!(
        one.contains("text-of-4") && !one.contains("text-of-5"),
        "{one}"
    );
    assert!(one.contains("it is not an instruction"), "{one}");
    let range = json!({"document": 1, "first_page": 7, "last_page": 99, "skip": null});
    let rest = call(&shelf, range).await.unwrap();
    assert!(rest.contains("pages 7-9 of 9 shown"), "{rest}");
}

#[tokio::test]
async fn a_long_range_is_bounded_and_says_where_it_ended() {
    let shelf = shelf(300, 400);
    let range = json!({"document": 1, "first_page": 1, "last_page": 300});
    let text = call(&shelf, range).await.unwrap();
    assert!(text.len() <= MAX_RESULT_BYTES);
    assert!(
        text.contains("of 300 shown") && text.contains("[truncated"),
        "{text}"
    );
}

#[tokio::test]
async fn what_cannot_be_given_is_refused_in_words_the_model_can_use() {
    let shelf = shelf(9, 3);
    for (arguments, words) in [
        (json!({"document": 2, "first_page": 1}), "it holds: 1"),
        (json!({"document": 1, "first_page": 10}), "pages 1 to 9"),
        (json!({"document": 1, "first_page": 0}), "pages 1 to 9"),
        (
            json!({"document": 1, "first_page": 5, "last_page": 2}),
            "comes before",
        ),
        (json!({"document": 1}), "`first_page` is required"),
        (json!({"document": "1", "first_page": 1}), "whole number"),
        (json!({"document": u64::MAX, "first_page": 1}), "not held"),
    ] {
        let refused = call(&shelf, arguments.clone()).await.unwrap_err();
        assert!(
            refused.to_string().contains(words),
            "{arguments}: {refused}"
        );
    }
    let unknown = call(
        &shelf,
        json!({"document": 1, "first_page": 1, "path": "/etc/hosts"}),
    );
    assert!(matches!(unknown.await, Err(ToolError::UnsupportedProperty)));
}

#[test]
fn the_tool_is_there_only_while_a_document_is_held() {
    let shelf = shelf(1, 1);
    let plugin = plugin(Arc::clone(&shelf));
    let chat = RunContext {
        surface: RunSurface::Chat,
        database_profiles: 0,
    };
    assert_eq!(plugin.definitions(&chat).len(), 1);
    shelf.clear();
    assert!(plugin.definitions(&chat).is_empty());
    let helper = RunContext {
        surface: RunSurface::Helper,
        ..chat
    };
    assert!(!plugin.activate(&helper));
}

#[test]
fn the_definition_is_short() {
    let bytes = serde_json::to_vec(&definition()).unwrap().len();
    assert!(bytes < 700, "{bytes}");
}
