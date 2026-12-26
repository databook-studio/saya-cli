//! `create_document` at the root's own door: what it writes and where, and
//! everything it refuses.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::fs;

use saya_agent::{ToolError, ToolExecutor};
use serde_json::{Value, json};

use super::direct::RootTools;
use super::direct_tests::working_checkout_root_with_request;
use crate::agent::tools::child::tests_root_compose_fixture as fixture;
use crate::documents::reader::read;

const TOOL: &str = "create_document";

async fn root(case: &fixture::Fixture, request: &str) -> RootTools {
    let tools = saya_config::ResolvedTools::default();
    working_checkout_root_with_request(case, None, None, request.to_owned(), tools).await
}

async fn create(root: &RootTools, arguments: Value) -> Result<Value, ToolError> {
    root.execute(TOOL, arguments).await
}

#[tokio::test]
async fn a_file_is_made_and_what_it_lacks_is_told() {
    let case = fixture::Fixture::new("doc-make", &["tracked.txt"]).await;
    let root = root(&case, "put it in a spreadsheet").await;
    let made = create(
        &root,
        json!({"path": "costs.xlsx", "content": "# Costs\n| 2 |\n| =A1*2 |\n| =TODAY() |", "formulas": true}),
    )
    .await
    .unwrap();
    assert_eq!(made["holds"], "sheets: Costs (3 rows, 1 columns)");
    assert!(
        made["tell_the_person"][0]
            .as_str()
            .unwrap()
            .ends_with("Costs!A3")
    );
    let bytes = fs::read(case.checkout_path.join("costs.xlsx")).unwrap();
    assert_eq!(made["size"], bytes.len());
    assert!(read(bytes).unwrap().pages[0].contains("A2: 4 (=A1*2)"));
}

#[tokio::test]
async fn what_it_does_not_do_is_refused_with_the_reason_and_changes_nothing() {
    let case = fixture::Fixture::new("doc-refuse", &["tracked.txt"]).await;
    let root = root(&case, "make a Word document").await;
    let folder = &case.checkout_path;
    fs::write(folder.join("there.docx"), b"mine").unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), folder.join("out")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("x.docx"), folder.join("link.docx")).unwrap();
    for (path, content, why) in [
        ("there.docx", "new", "changing an existing document is not"),
        ("notes.md", "new", "must end in .docx"),
        ("old.doc", "new", "must end in .docx"),
        ("../up.docx", "new", ""),
        ("/tmp/saya-outside.docx", "new", ""),
        ("out/in.docx", "new", ""),
        ("link.docx", "new", ""),
        ("empty.docx", "  ", "holds nothing"),
        ("masked.docx", "key: [redacted]", "masked secret"),
    ] {
        let refused = create(&root, json!({"path": path, "content": content}))
            .await
            .expect_err(path);
        assert!(refused.to_string().contains(why), "{path}: {refused}");
        assert!(
            path == "there.docx" || !folder.join(path).is_file(),
            "{path}"
        );
    }
    assert_eq!(fs::read(folder.join("there.docx")).unwrap(), b"mine");
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    let large = json!({"path": "a.docx", "content": "x".repeat(1024 * 1024 + 1)});
    assert!(create(&root, large).await.is_err());
    let unknown = json!({"path": "a.docx", "content": "x", "expected_digest": "0"});
    assert!(create(&root, unknown).await.is_err());
}

#[tokio::test]
async fn nobody_asked_and_nobody_gets_it() {
    let case = fixture::Fixture::new("doc-quiet", &["tracked.txt"]).await;
    let quiet = root(&case, "fix the word count").await;
    let names = |root: &RootTools| -> Vec<String> {
        root.definitions()
            .into_iter()
            .map(|tool| tool.name)
            .collect()
    };
    let before = names(&quiet);
    assert!(!before.contains(&TOOL.to_owned()), "{before:?}");
    let refused = create(&quiet, json!({"path": "a.docx", "content": "x"})).await;
    assert!(refused.is_err());
    assert!(!case.checkout_path.join("a.docx").exists());
    quiet.note_office_file();
    let after = names(&quiet);
    assert_eq!(after.last().map(String::as_str), Some(TOOL));
    assert_eq!(after[..before.len()], before);
}

#[test]
fn the_definition_is_short() {
    let definition = crate::agent::tools::workspace::document_definition();
    let bytes = serde_json::to_vec(&definition).unwrap().len();
    assert!(bytes < 1_000, "{bytes}");
}
