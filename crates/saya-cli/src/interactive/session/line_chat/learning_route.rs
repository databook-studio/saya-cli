//! Which model a session's post-turn learning pass calls.

use std::sync::Arc;

use crate::chat::ChatFront;
use crate::config::runtime::RuntimeConfig;
use crate::data_hold::{DataHold, Guarded, Withheld};
use crate::data_replay::data_allowed;

/// The provider (and model, when the side role moved it) the post-turn
/// learning pass calls: only a session whose memory mode is on has one, so a
/// memory-off run extracts nothing and says nothing. `[ai.roles] side` — or
/// the session's own side choice — moves the pass to that endpoint over any
/// provider with its own key; an endpoint that cannot be built keeps the pass
/// on the main route, said once.
pub(super) fn learning_route(
    config: &RuntimeConfig,
    (effective, hold, payer): (
        &saya_config::ResolvedAi,
        &Arc<DataHold>,
        crate::spending::Payer,
    ),
    main: Box<dyn saya_agent::ChatProvider>,
    overrides: &crate::agent::turn_config::PromptOverrides,
    front: &dyn ChatFront,
) -> (Option<Arc<dyn saya_agent::ChatProvider>>, Option<String>) {
    if config.resolved.memory.mode == saya_config::MemoryMode::Off {
        return (None, None);
    }
    let side = crate::agent::endpoint_ai::side_ai(
        &config.resolved,
        effective,
        overrides.side_endpoint.as_deref(),
    );
    if let Some(ai) = side {
        match crate::agent::provider::build(&ai, &config.secret_resolver(), payer) {
            Ok(provider) => {
                let mut provider: Arc<dyn saya_agent::ChatProvider> = Arc::from(provider);
                if !data_allowed(&ai) && data_allowed(effective) {
                    provider = Arc::new(Guarded {
                        preferred: provider,
                        gate: Withheld::gate(hold, "side", &ai.model),
                        own: Arc::from(main),
                        own_model: effective.side_model().to_owned(),
                    });
                }
                return (Some(provider), Some(ai.model));
            }
            Err(error) => front.emit(crate::chat::ChatEvent::Notice {
                message: format!("memory learning stays on the main model: {error}"),
            }),
        }
    }
    (Some(Arc::from(main)), None)
}
