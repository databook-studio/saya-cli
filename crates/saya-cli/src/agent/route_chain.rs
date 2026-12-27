//! A run's provider chain from `[ai.roles]`: the provider the run starts on,
//! its ordered fallbacks and the escalate endpoint, each built exactly as a
//! run endpoint is. With none of them usable the provider stays the plain one,
//! so a configuration that names no fallback or escalation changes nothing.

use std::sync::Arc;

use crate::data_hold::{DataHold, Withheld};
use async_trait::async_trait;
use saya_agent::{
    ChatProvider, EscalationAsker, EscalationMode, EscalationTrigger, RouteChange, RouteMember,
    SwitchingProvider,
};
use saya_config::{EscalationWhen, ResolvedAi, ResolvedConfig, ResolvedEndpoint, SecretResolver};

use super::{endpoint_ai::endpoint_ai, provider};
use crate::agent::tools::consent::Operator;
use crate::chat::EscalationAsk;
use crate::spending::{Payer, SpendCall};

/// The chain, and the endpoints the doctor-style note says were left out.
pub(crate) struct Composed {
    pub(crate) provider: Box<dyn ChatProvider>,
    /// Whether the provider can move between endpoints at all.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) switching: bool,
    /// `(endpoint, why)` for each named endpoint that cannot serve.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) skipped: Vec<(String, String)>,
}

/// Puts a stuck run's offer to the person through the run's operator.
struct OperatorAsker(Arc<dyn Operator>);

#[async_trait]
impl EscalationAsker for OperatorAsker {
    async fn allow(&self, target: &RouteChange, trigger: EscalationTrigger) -> bool {
        self.0
            .escalate(&EscalationAsk {
                profile: target.label.clone(),
                provider: target.provider.clone(),
                model: target.model.clone(),
                reason: trigger.reason().to_owned(),
            })
            .await
    }
}

fn same_route(ai: &ResolvedAi, endpoint: &ResolvedEndpoint) -> bool {
    ai.provider == endpoint.provider
        && ai.base_url == endpoint.base_url
        && ai.model == endpoint.model
}

/// A route member for `endpoint`, or why it cannot serve.
fn member(
    resolved: &ResolvedConfig,
    resolver: &dyn SecretResolver,
    endpoint: &ResolvedEndpoint,
    (role, hold): (&'static str, &Arc<DataHold>),
    payer: Payer,
) -> Result<RouteMember, String> {
    let ai = endpoint_ai(&resolved.ai, endpoint);
    if let Some(problem) = crate::agent::missing_key::unavailable(&ai, resolver) {
        return Err(problem);
    }
    let built = provider::build(&ai, resolver, payer).map_err(|error| error.to_string())?;
    let member = RouteMember::new(
        Some(endpoint.name.clone()),
        endpoint.provider.as_str().to_owned(),
        endpoint.model.clone(),
        built,
    );
    Ok(match crate::data_replay::data_allowed(&ai) {
        true => member,
        false => member.gated(Withheld::gate(hold, role, &ai.model)),
    })
}

/// Wraps `primary` (the provider of `ai`, what the run starts on) with the
/// fallbacks and the escalate endpoint `resolved.roles` name.
pub(crate) fn compose(
    primary: Box<dyn ChatProvider>,
    ai: &ResolvedAi,
    resolved: &ResolvedConfig,
    resolver: &dyn SecretResolver,
    operator: Option<Arc<dyn Operator>>,
    review_flag: Arc<std::sync::atomic::AtomicBool>,
    (hold, payer): (&Arc<DataHold>, &Payer),
) -> Composed {
    let roles = &resolved.roles;
    let mut skipped = Vec::new();
    let mut fallbacks = Vec::new();
    for name in &roles.fallback {
        let Some(endpoint) = resolved.endpoints.get(name) else {
            continue;
        };
        if same_route(ai, endpoint) {
            continue;
        }
        match member(
            resolved,
            resolver,
            endpoint,
            ("fallback", hold),
            payer.clone(),
        ) {
            Ok(member) => fallbacks.push(member),
            Err(why) => skipped.push((name.clone(), why)),
        }
    }
    let mut escalation = None;
    if let Some(name) = roles.escalate.as_deref()
        && roles.escalation_when != EscalationWhen::Off
        && let Some(endpoint) = resolved.endpoints.get(name)
    {
        let mode = match (roles.escalation_when, operator) {
            (EscalationWhen::Auto, _) => Some(EscalationMode::Auto),
            (_, Some(operator)) => Some(EscalationMode::Ask(Arc::new(OperatorAsker(operator)))),
            (_, None) => {
                skipped.push((
                    name.to_owned(),
                    "nobody to ask here; set [ai.escalation] when = \"auto\" to escalate unasked"
                        .to_owned(),
                ));
                None
            }
        };
        if let Some(mode) = mode {
            match member(
                resolved,
                resolver,
                endpoint,
                ("escalation", hold),
                payer.clone(),
            ) {
                Ok(member) => escalation = Some((member, mode)),
                Err(why) => skipped.push((name.to_owned(), why)),
            }
        }
    }
    let mut review = None;
    if let Some(name) = roles.review.as_deref()
        && let Some(endpoint) = resolved.endpoints.get(name)
        && !same_route(ai, endpoint)
    {
        match member(
            resolved,
            resolver,
            endpoint,
            ("review", hold),
            payer.for_call(SpendCall::Review),
        ) {
            Ok(member) => review = Some(member),
            Err(why) => skipped.push((name.to_owned(), why)),
        }
    }
    if fallbacks.is_empty() && escalation.is_none() && review.is_none() {
        return Composed {
            provider: primary,
            switching: false,
            skipped,
        };
    }
    let start = RouteMember::new(
        None,
        ai.provider.as_str().to_owned(),
        ai.model.clone(),
        primary,
    );
    let mut chain = SwitchingProvider::new(start, fallbacks);
    if let Some((member, mode)) = escalation {
        chain = chain.with_escalation(member, mode);
    }
    if let Some(member) = review {
        chain = chain.with_review(member, review_flag);
    }
    Composed {
        provider: Box::new(chain),
        switching: true,
        skipped,
    }
}

#[cfg(test)]
#[path = "route_chain_tests.rs"]
mod tests;
