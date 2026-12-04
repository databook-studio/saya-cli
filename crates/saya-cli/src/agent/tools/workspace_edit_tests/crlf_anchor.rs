/// A file checked out with CRLF line endings: the model sends a multi-line
/// anchor with bare newlines. The edit resolves it against the file's own
/// line ending and writes the replacement in that ending too.
#[tokio::test]
async fn a_multi_line_anchor_with_newlines_edits_a_crlf_file() {
    let sandbox = Sandbox::new("crlf-anchor");
    sandbox
        .ws
        .write("lib.rs", b"fn add() {\r\n    a - b\r\n}\r\n")
        .expect("seed write must succeed");
    let tools = sandbox.tools();
    tools
        .execute(
            "edit",
            serde_json::json!({
                "path": "lib.rs",
                "old_text": "fn add() {\n    a - b\n}",
                "new_text": "fn add() {\n    a + b\n    // done\n}",
                "expected_digest": observed_digest(&sandbox, "lib.rs"),
            }),
        )
        .await
        .expect("a newline anchor resolves against a CRLF file");
    assert_eq!(
        fs::read(sandbox.ws_root().join("lib.rs")).expect("file must exist"),
        b"fn add() {\r\n    a + b\r\n    // done\r\n}\r\n".as_slice(),
        "the replacement keeps the file's CRLF endings on every line"
    );
}

/// A byte-exact match always wins: in a file whose endings are mixed, an
/// anchor that matches as written is never rewritten to CRLF.
#[tokio::test]
async fn an_anchor_that_matches_as_written_is_never_translated() {
    let sandbox = Sandbox::new("crlf-exact");
    sandbox
        .ws
        .write("mixed.txt", b"one\ntwo\r\nthree\r\n")
        .expect("seed write must succeed");
    sandbox
        .tools()
        .execute(
            "edit",
            serde_json::json!({
                "path": "mixed.txt",
                "old_text": "one\ntwo",
                "new_text": "uno\ndos",
                "expected_digest": observed_digest(&sandbox, "mixed.txt"),
            }),
        )
        .await
        .expect("the as-written anchor matches");
    assert_eq!(
        fs::read(sandbox.ws_root().join("mixed.txt")).expect("file must exist"),
        b"uno\ndos\r\nthree\r\n".as_slice(),
        "the as-written match is replaced as written"
    );
}
