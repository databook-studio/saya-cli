use super::*;

/// An ask's job is saved under the coding state root under its name. Two asks
/// that start together must not share one: the second to publish its snapshot
/// would be refused.
#[tokio::test]
async fn two_asks_that_start_together_both_answer() {
    let root = temp_root();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (base_url, source) = candidate_source(requests, &[ANSWER_RESPONSE, ANSWER_RESPONSE]);
    let runtime = runtime_with_sqlite(&root, base_url).await;
    let ask = async || {
        let cancellation = CancellationToken::new();
        run_with_candidates(
            &runtime,
            "Count the orders.",
            ApprovalPolicy::ReadOnly,
            false,
            PromptOverrides::default(),
            root.clone(),
            crate::render::RenderFormat::Text,
            Arc::new(RecordingSink(Arc::default())),
            QuestionScope::session(&runtime, cancellation),
            Some(saya_store::SqliteStateStore::new(
                root.join("state.sqlite3"),
            )),
            1,
        )
        .await
        .map(|output| output.answer)
    };
    let (first, second) = tokio::time::timeout(RUN_GUARD, async { tokio::join!(ask(), ask()) })
        .await
        .expect("both asks settle");

    assert_eq!(first.expect("the first answers"), "The query returned one.");
    assert_eq!(
        second.expect("the second answers"),
        "The query returned one."
    );
    source
        .join()
        .expect("candidate source thread joins")
        .expect("candidate source serves both asks");
    let _ = std::fs::remove_dir_all(root);
}
