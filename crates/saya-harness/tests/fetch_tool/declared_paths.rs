use super::*;

// --- beyond the required five: the positive paths and the declaration -------

/// A declared redirect chain is followed hop by hop — each hop re-judged —
/// and the final body is delivered, with the outcome naming the final URL.
#[tokio::test]
async fn follows_a_declared_redirect_and_delivers_the_final_body() {
    let (site, tool, _pulls) = fixture(
        vec![
            ("/start", redirect("/final")),
            ("/final", ok(vec![b"the redirected body"])),
        ],
        FetchLimits::default(),
    )
    .await;
    let outcome = tool
        .fetch("https://corpus.example.org/start")
        .await
        .expect("declared chain");
    assert_eq!(outcome.url, "https://corpus.example.org/final");
    assert_eq!(outcome.block.body, "the redirected body");
    assert!(!outcome.block.truncated);
    assert_eq!(
        site.served(),
        vec!["/start".to_owned(), "/final".to_owned()]
    );
}
