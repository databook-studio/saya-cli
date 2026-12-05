//! Builds the list a bare `/model` or `/provider` opens its picker on.

use std::time::Duration;

use super::ops_deps::OpsDeps;
use crate::agent::turn_config::effective_ai;
use crate::chat::pick::{FetchSpec, PickKind, PickList, fetch_models, models, providers};
use crate::interactive::session::commands::pick_apply::model_source;
use saya_config::SecretResolver as _;

/// The longest the provider's model listing is waited for.
pub(crate) const LIST_TIMEOUT: Duration = Duration::from_secs(5);

/// The list for `kind`, from the session's own state. The model list asks the
/// endpoint the session is on for its models, once, bounded by `timeout`; the
/// provider list never touches the network.
pub(crate) async fn build(deps: &OpsDeps, kind: PickKind, timeout: Duration) -> PickList {
    let runtime = deps.runtime.current();
    // Everything the list needs is read under the lock; nothing is awaited
    // while it is held.
    let (source, overrides, provider, endpoint) = {
        let state = deps.state();
        (
            model_source(&state),
            state.prompt_overrides(),
            state.provider.clone(),
            state.provider_endpoint.clone(),
        )
    };
    match kind {
        PickKind::Provider => providers(&provider, endpoint.as_deref()),
        PickKind::Model => {
            let ai = effective_ai(&runtime.resolved.ai, &overrides);
            let key = ai
                .api_key
                .as_ref()
                .and_then(|reference| runtime.secret_resolver().resolve(reference).ok())
                .map(|secret| secret.expose().to_owned());
            let listing = fetch_models(&FetchSpec {
                protocol: source.protocol,
                base_url: ai.base_url,
                key,
                timeout,
            })
            .await;
            models(&source, listing)
        }
    }
}
