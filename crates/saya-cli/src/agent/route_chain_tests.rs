//! A run's provider chain from `[ai.roles]`: fallbacks that can serve, the
//! escalate endpoint with its ask, and the plain provider when none is named.

use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{ChatProvider, EscalationTrigger, ProviderError, RouteReason};
use saya_config::{
    ConfigFile, ConnectionsFile, MapSecretResolver, ResolutionInput, ResolvedConfig, resolve,
};
use serde_json::Value;

use super::compose;
use crate::agent::tools::consent::Operator;
use crate::chat::EscalationAsk;
use crate::spending::test_support::nobody;

const POOL: &str = "[ai]\nprovider = 'ollama'\nmodel = 'main'\n\n\
[[ai.endpoints]]\nname = 'backup'\nprovider = 'ollama'\nmodel = 'b'\n\n\
[[ai.endpoints]]\nname = 'keyed'\nprovider = 'anthropic'\nmodel = 'k'\n\
api_key = { env = 'ROUTE_TEST_KEY' }\n\n\
[[ai.endpoints]]\nname = 'strong'\nprovider = 'ollama'\nmodel = 's'\n";

fn config(extra: &str) -> ResolvedConfig {
    let file = ConfigFile::from_toml(&format!("{POOL}\n{extra}")).expect("parses");
    resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(file)).expect("resolves")
}

fn plain(resolved: &ResolvedConfig) -> Box<dyn ChatProvider> {
    super::provider::build(&resolved.ai, &MapSecretResolver::new([]), nobody())
        .expect("ollama builds")
}

struct Yes(bool);
#[async_trait]
impl Operator for Yes {
    async fn ask(&self, _: &str, _: &Value) -> bool {
        false
    }
    async fn escalate(&self, _: &EscalationAsk) -> bool {
        self.0
    }
}

fn composed(extra: &str, operator: Option<Arc<dyn Operator>>) -> super::Composed {
    let resolved = config(extra);
    let primary = plain(&resolved);
    compose(
        primary,
        &resolved.ai,
        &resolved,
        &MapSecretResolver::new([]),
        operator,
        std::sync::Arc::default(),
        (&std::sync::Arc::default(), &nobody()),
    )
}

#[test]
fn no_roles_leave_the_provider_plain() {
    let chain = composed("", None);
    assert!(!chain.switching);
    assert!(chain.skipped.is_empty());
}

#[test]
fn a_fallback_that_can_serve_is_part_of_the_chain() {
    let chain = composed("[ai.roles]\nfallback = ['backup']\n", None);
    assert!(chain.switching);
    let change = chain
        .provider
        .advance_route(&ProviderError::Unavailable("429".into()))
        .expect("the chain moves on an availability failure");
    assert_eq!(change.reason, RouteReason::Fallback);
    assert_eq!(change.label.as_deref(), Some("backup"));
    assert_eq!(change.model, "b");
    assert!(
        chain
            .provider
            .advance_route(&ProviderError::Request("401".into()))
            .is_none()
    );
}

#[test]
fn an_unusable_fallback_is_skipped_with_its_reason() {
    let chain = composed("[ai.roles]\nfallback = ['keyed']\n", None);
    assert!(!chain.switching, "nothing usable remains");
    assert_eq!(chain.skipped.len(), 1);
    assert_eq!(chain.skipped[0].0, "keyed");
    assert!(
        chain.skipped[0].1.contains("ROUTE_TEST_KEY"),
        "{:?}",
        chain.skipped
    );
}

#[tokio::test]
async fn an_asking_escalation_follows_the_operators_answer() {
    let yes: Arc<dyn Operator> = Arc::new(Yes(true));
    let chain = composed("[ai.roles]\nescalate = 'strong'\n", Some(yes));
    assert!(chain.switching);
    let change = chain
        .provider
        .escalate(EscalationTrigger::NoProgress)
        .await
        .expect("a yes moves");
    assert_eq!(change.reason, RouteReason::Escalate);
    assert_eq!(change.label.as_deref(), Some("strong"));

    let no: Arc<dyn Operator> = Arc::new(Yes(false));
    let chain = composed("[ai.roles]\nescalate = 'strong'\n", Some(no));
    assert!(
        chain
            .provider
            .escalate(EscalationTrigger::NoProgress)
            .await
            .is_none()
    );
}

#[tokio::test]
async fn escalation_that_asks_with_nobody_to_ask_stays_off_and_says_so() {
    let chain = composed("[ai.roles]\nescalate = 'strong'\n", None);
    assert!(!chain.switching);
    assert!(
        chain
            .skipped
            .iter()
            .any(|(name, why)| name == "strong" && why.contains("nobody"))
    );
}

#[tokio::test]
async fn an_automatic_escalation_needs_no_operator_and_off_means_off() {
    let auto = composed(
        "[ai.roles]\nescalate = 'strong'\n[ai.escalation]\nwhen = 'auto'\n",
        None,
    );
    assert!(
        auto.provider
            .escalate(EscalationTrigger::RepeatedFailure)
            .await
            .is_some()
    );
    let off = composed(
        "[ai.roles]\nescalate = 'strong'\n[ai.escalation]\nwhen = 'off'\n",
        None,
    );
    assert!(!off.switching);
    assert!(
        off.skipped.is_empty(),
        "an escalation turned off is not a problem"
    );
}

#[test]
fn a_fallback_naming_the_route_already_serving_is_not_repeated() {
    let chain = composed("[ai.roles]\nfallback = ['orchestrator']\n", None);
    assert!(!chain.switching);
}

#[test]
fn a_review_endpoint_joins_the_chain_and_follows_the_flag() {
    let resolved = config("[ai.roles]\nreview = 'backup'\n");
    let flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let chain = compose(
        plain(&resolved),
        &resolved.ai,
        &resolved,
        &MapSecretResolver::new([]),
        None,
        Arc::clone(&flag),
        (&Arc::default(), &nobody()),
    );
    assert!(chain.switching);
    assert!(chain.provider.begin_run().is_none());
    flag.store(true, std::sync::atomic::Ordering::Release);
    let started = chain
        .provider
        .begin_run()
        .expect("a review starts elsewhere");
    assert_eq!(started.reason, RouteReason::Review);
    assert_eq!(started.label.as_deref(), Some("backup"));
}
