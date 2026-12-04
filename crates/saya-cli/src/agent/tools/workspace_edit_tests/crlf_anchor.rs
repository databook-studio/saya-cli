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

/// The batch form resolves each entry the same way: two bare-newline anchors
/// edit a CRLF file and every line keeps its CRLF ending.
#[tokio::test]
async fn a_batch_of_newline_anchors_edits_a_crlf_file() {
    let sandbox = Sandbox::new("crlf-batch");
    sandbox
        .ws
        .write("lib.rs", b"fn a() {\r\n    1\r\n}\r\nfn b() {\r\n    2\r\n}\r\n")
        .expect("seed write must succeed");
    sandbox
        .tools()
        .execute(
            "edit",
            serde_json::json!({
                "path": "lib.rs",
                "expected_digest": observed_digest(&sandbox, "lib.rs"),
                "edits": [
                    {"old_text": "fn a() {\n    1\n}", "new_text": "fn a() {\n    10\n    // a\n}"},
                    {"old_text": "fn b() {\n    2\n}", "new_text": "fn b() {\n    20\n}"}
                ]
            }),
        )
        .await
        .expect("newline anchors resolve against a CRLF file in a batch");
    assert_eq!(
        fs::read(sandbox.ws_root().join("lib.rs")).expect("file must exist"),
        b"fn a() {\r\n    10\r\n    // a\r\n}\r\nfn b() {\r\n    20\r\n}\r\n".as_slice(),
        "every line of the batch result keeps its CRLF ending"
    );
}
