//! `/provider` and `/model` on the session's state: the typed forms, and the
//! bare forms' numbered lists.
//!
//! Choosing from a picker is the typed form (`PickKind::command`),
//! so a pick lands here exactly as a typed name does.

use saya_config::{AiProvider, ProviderName, accepted_names};

use super::SessionAction;
use crate::chat::pick::{ModelSource, providers, text};
use crate::interactive::session::state::SessionState;
use crate::setup::cloud_route::CloudChoice;

/// `/provider` with a name: a wire-protocol name keeps its meaning; a preset
/// name sets the preset's protocol, base URL and default model, and the key
/// comes from the preset's own variable when the turn is composed.
pub(super) fn set_provider(state: &mut SessionState, value: String) -> SessionAction {
    if let Some(route) = CloudChoice::named(&value) {
        // A route the configuration is already complete for switches like any
        // other provider; an incomplete one needs the questions that finish it.
        let Some(ready) = state.ready_routes.iter().find(|ready| ready.route == route) else {
            return SessionAction::Error(format!(
                "{} is not complete in your configuration: run `{}` in your shell \
                 to answer its questions (it writes [ai] and [ai.cloud] to config.toml), \
                 then `/reload`. The full-screen terminal asks them in place.",
                route.display(),
                route.command()
            ));
        };
        state.provider = ready.provider.clone();
        state.provider_preset = ready.preset.clone();
        state.provider_endpoint = ready.endpoint.clone();
        state.provider_endpoint_bound = true;
        state.model = ready.model.clone();
        return SessionAction::Message(format!(
            "Provider: {} ({}, model {})",
            route.name(),
            route.display(),
            state.model
        ));
    }
    let Some(name) = ProviderName::parse(&value) else {
        return SessionAction::Error(format!(
            "Unsupported provider: {value}. Use {}.",
            accepted_names()
        ));
    };
    let Some(row) = name
        .preset()
        .filter(|_| AiProvider::parse(&value).is_none())
    else {
        if state.provider != value {
            state.provider_endpoint = None;
            state.provider_endpoint_bound = true;
        }
        state.provider = value;
        state.provider_preset = None;
        return SessionAction::Message(format!("Provider: {}", state.provider));
    };
    if row.cloud.is_some() {
        return SessionAction::Error(format!(
            "{} needs [ai.cloud] settings: set `provider = \"{}\"` in config.toml \
             and run `saya config doctor`.",
            row.display, row.name
        ));
    }
    state.provider = row.protocol.as_str().to_owned();
    state.provider_preset = Some(row.name.to_owned());
    state.provider_endpoint = Some(row.base_url.to_owned());
    state.provider_endpoint_bound = true;
    state.model = row.model.to_owned();
    SessionAction::Message(format!(
        "Provider: {} ({}, model {}, key from {})",
        row.name, row.base_url, row.model, row.key_env
    ))
}

/// Bare `/provider`: the presets and the protocol names, numbered.
pub(super) fn provider_list(state: &SessionState) -> SessionAction {
    let list = providers(&state.provider, state.provider_endpoint.as_deref());
    SessionAction::Message(text(&list))
}

/// Bare `/model`: the catalogue's rows for the session's provider, numbered.
/// The provider's own listing is fetched only by a picker that can wait for it.
pub(super) fn model_list(state: &SessionState) -> SessionAction {
    SessionAction::Message(text(&crate::chat::pick::models(
        &model_source(state),
        crate::chat::pick::Listing::Unsupported,
    )))
}

/// What decides the catalogue rows and the current mark for this session.
pub(crate) fn model_source(state: &SessionState) -> ModelSource {
    let protocol = AiProvider::parse(&state.provider).unwrap_or(AiProvider::OpenaiCompatible);
    let preset = saya_config::PRESETS
        .iter()
        .filter(|row| AiProvider::parse(row.name).is_none())
        .find(|row| {
            row.protocol == protocol && state.provider_endpoint.as_deref() == Some(row.base_url)
        })
        .map(|row| row.name);
    ModelSource {
        protocol,
        preset,
        current: state.model.clone(),
    }
}
