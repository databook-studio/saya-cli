use super::*;

/// 1. `read` returns a digest of the file state it was measured
/// against, so a caller can name that state in `expected_digest`.
#[tokio::test]
async fn a_read_returns_a_digest_that_matches_the_file_state() {
    let sandbox = Sandbox::new("digest-matches");
    sandbox
        .ws
        .write("notes.md", b"hello workspace\n")
        .expect("seed write must succeed");
    let tools = sandbox.tools();
    let result = tools
        .execute("read", serde_json::json!({"path": "notes.md"}))
        .await
        .expect("a contained read must succeed");
    let digest = result
        .get("digest")
        .and_then(serde_json::Value::as_str)
        .expect("the read result carries a digest");
    assert_eq!(digest.len(), 64, "the digest is a sha256 hex string");
    assert_eq!(
        digest,
        sha256_hex(b"hello workspace\n"),
        "the digest names the file state the read measured"
    );
}

/// 2. The guarded edit round-trips: the digest from the read satisfies the
/// edit precondition, and a stale digest whose anchor still resolves exactly
/// once re-anchors onto the current content with a note. (Zero or several
/// matches still refuse; see the `workspace_edit_tests` moved rows.)
#[tokio::test]
async fn an_edit_guarded_by_that_digest_succeeds_and_a_stale_one_reanchors() {
    let sandbox = Sandbox::new("digest-guard");
    sandbox
        .ws
        .write("notes.md", b"hello anchor world\n")
        .expect("seed write must succeed");
    let tools = sandbox.tools();
    let read = tools
        .execute("read", serde_json::json!({"path": "notes.md"}))
        .await
        .expect("a contained read must succeed");
    let digest = read["digest"]
        .as_str()
        .expect("the read result carries a digest")
        .to_owned();
    let result = tools
        .execute(
            "edit",
            serde_json::json!({
                "path": "notes.md",
                "old_text": "anchor",
                "new_text": "ANCHOR",
                "expected_digest": digest,
            }),
        )
        .await
        .expect("the digest from the fresh read guards the edit");
    assert_eq!(result["path"], "notes.md");
    let second = tools
        .execute(
            "edit",
            serde_json::json!({
                "path": "notes.md",
                "old_text": "ANCHOR",
                "new_text": "anchor",
                "expected_digest": "f".repeat(64),
            }),
        )
        .await
        .expect("a unique anchor on the current content must re-anchor");
    assert!(
        second["note"]
            .as_str()
            .is_some_and(|note| note.contains("the file changed since you read it")),
        "the result must say the file moved: {second}"
    );
    assert_eq!(
        fs::read(sandbox.ws_root().join("notes.md")).expect("file must exist"),
        b"hello anchor world\n",
        "the second edit applies to the current content"
    );
}

/// 3. A ~1 MiB file is located (the `grep` tool), read (truncated prefix +
/// digest), and edited — while no model-facing call serves the file whole.
/// The absence proof is on real tool payloads: every file byte the model
/// would receive (grep hit lines + read content) is measured from the actual
/// results and must total far less than the file size, and the read must
/// report `truncated: true`. A workflow that served the file whole fails
/// these assertions even though the edit itself succeeds.
#[tokio::test]
async fn a_large_file_is_edited_without_reading_it_whole() {
    let sandbox = Sandbox::new("large-no-whole-read");
    // Over 1 MiB of filler — four times the read bound — with one unique
    // anchor line near the middle.
    let filler = "filler line 0123456789abcdef\n".repeat(40_000);
    let anchor_line = "UNIQUE_ANCHOR_LINE target here\n";
    let mid = filler.len() / 2;
    let seed = format!("{}{}{}", &filler[..mid], anchor_line, &filler[mid..]);
    let file_size = u64::try_from(seed.len()).expect("seed fits");
    assert!(
        file_size > WORKSPACE_READ_MAX_BYTES * 4,
        "the seed must dwarf the read bound"
    );
    sandbox
        .ws
        .write("big.txt", seed.as_bytes())
        .expect("seed write must succeed");

    let tools = sandbox.tools();
    // Locate the anchor through the model-facing search: the file exceeds
    // the read bound, so only a search horizon that covers edit targets can
    // name the line — a capped prefix read never sees it.
    let located = tools
        .execute("grep", serde_json::json!({"pattern": "UNIQUE_ANCHOR_LINE"}))
        .await
        .expect("grep over the large file must succeed");
    assert_eq!(
        located["coverage_complete"],
        serde_json::Value::Bool(true),
        "the search was cut short: {located}"
    );
    assert_eq!(
        located["files_skipped"].as_u64(),
        Some(0),
        "the large file must be searched, not skipped whole"
    );
    assert_eq!(located["files_scanned"].as_u64(), Some(1));
    let hits = located["matches"].as_array().expect("matches array");
    assert_eq!(hits.len(), 1, "the anchor line is located exactly once");
    let hit_bytes = hits[0]["text"].as_str().expect("hit text").len() as u64;

    // The fresh read that produces the guarding digest: truncated prefix
    // plus a whole-file digest — the digest must not cost a whole-file read
    // at the model layer.
    let read = tools
        .execute("read", serde_json::json!({"path": "big.txt"}))
        .await
        .expect("a bounded read of the large file must succeed");
    assert_eq!(
        read["truncated"],
        serde_json::Value::Bool(true),
        "the large file is never served whole"
    );
    assert_eq!(read["size"].as_u64(), Some(file_size));
    let content = unnumbered(read["content"].as_str().expect("content must be a string"));
    let content_bytes = content.len() as u64;
    assert!(content_bytes > 0);
    assert!(content_bytes <= WORKSPACE_READ_MAX_BYTES);
    assert!(seed.as_bytes().starts_with(content.as_bytes()));
    let direct_call = saya_agent::shape_tool_result(
        &read,
        saya_agent::AgentLimits::default().context_byte_budget,
    );
    assert!(
        !direct_call.truncated,
        "the direct-call projection must fit"
    );
    let digest = read["digest"]
        .as_str()
        .expect("the read result carries a digest")
        .to_owned();
    assert_eq!(digest.len(), 64);
    assert_eq!(digest, sha256_hex(seed.as_bytes()));

    // The edit commits against the digest without serving the file whole:
    // the result carries only size and digest, never content.
    let result = tools
        .execute(
            "edit",
            serde_json::json!({
                "path": "big.txt",
                "old_text": "UNIQUE_ANCHOR_LINE target here",
                "new_text": "UNIQUE_ANCHOR_LINE edited here",
                "expected_digest": digest,
            }),
        )
        .await
        .expect("the digest-guarded edit of the large file must succeed");
    assert_eq!(result["path"], "big.txt");
    assert_eq!(result["size"].as_u64(), Some(file_size));

    // The absence proof: every file byte the model received across the whole
    // workflow — the bounded hit line plus the capped prefix — totals far
    // less than the file. Had any call served the file whole, this fails.
    let served = hit_bytes + content_bytes;
    assert!(
        served < file_size / 2,
        "the workflow must never serve the file whole: served {served} of {file_size} bytes"
    );
    let after = fs::read(sandbox.ws_root().join("big.txt")).expect("file must exist");
    assert!(
        after
            .windows(anchor_line.len())
            .any(|window| window == b"UNIQUE_ANCHOR_LINE edited here\n"),
        "the anchor line was replaced"
    );
}
