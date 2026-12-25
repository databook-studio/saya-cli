//! The one query a host's "test" button makes, over a fake wire.

use std::sync::Arc;

use saya_agent::CancellationToken;
use saya_config::ResolvedWebSearch;

use super::probe;
use crate::agent::tools::web::WebEgress;
use crate::agent::tools::web::fixture::{
    CannedNet, TEST_KEY, brave_backend, resolver, resolver_without_the_key,
};

const BODY: &str =
    r#"{"web":{"results":[{"title":"t","url":"https://e.example.com","description":"d"}]}}"#;

async fn run(net: Arc<CannedNet>, key: bool) -> Result<u64, String> {
    let resolved = ResolvedWebSearch {
        backend: Some(brave_backend()),
    };
    let resolver = if key {
        resolver()
    } else {
        resolver_without_the_key()
    };
    let egress = WebEgress::new(net, WebEgress::search_from(&resolved, resolver));
    probe(&egress, CancellationToken::new()).await
}

#[tokio::test]
async fn one_query_reaches_the_configured_service_with_its_key() {
    let net = Arc::new(CannedNet::serving(BODY).typed("application/json"));
    assert_eq!(run(Arc::clone(&net), true).await, Ok(1));
    let seen = net.seen();
    assert_eq!(seen.len(), 1);
    assert!(
        seen[0]
            .0
            .starts_with("https://api.search.brave.com/res/v1/web/search?q=")
    );
    assert!(seen[0].1.values().any(|value| value == TEST_KEY));
}

#[tokio::test]
async fn a_failure_is_a_sentence_without_the_key() {
    let unset = run(Arc::new(CannedNet::serving(BODY)), false)
        .await
        .unwrap_err();
    assert!(unset.contains("could not be resolved"), "{unset}");
    let odd = run(Arc::new(CannedNet::serving("not json")), true)
        .await
        .unwrap_err();
    assert!(!odd.contains(TEST_KEY), "{odd}");
}
