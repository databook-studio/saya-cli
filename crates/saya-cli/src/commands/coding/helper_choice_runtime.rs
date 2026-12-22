//! How a helper's choices become its composition: the endpoint and model it
//! runs on, the facts a surface shows, the runtime it is given and the skills
//! whose instructions it receives.

use saya_config::{ORCHESTRATOR_ROLE, ResolvedEndpoint};

use super::helper_choices::{HelperExtras, refuse};
use super::{CodingError, HelperFacts, NativeCodingJob};

impl NativeCodingJob {
    /// The endpoint a helper composes on: the profile it was given, else the
    /// build role's profile when one is configured and usable, else the job's
    /// own route.
    pub(super) fn helper_endpoint(
        &self,
        extras: &HelperExtras,
    ) -> Result<ResolvedEndpoint, CodingError> {
        let resolved = &self.runtime_config().resolved;
        if let Some(name) = extras.profile.as_deref() {
            return self
                .usable_profiles()
                .into_iter()
                .find(|endpoint| endpoint.name == name)
                .ok_or_else(|| refuse(format!("profile `{name}` is no longer usable")));
        }
        let build = resolved
            .roles
            .build
            .as_deref()
            .and_then(|name| resolved.endpoints.get(name))
            .filter(|endpoint| {
                crate::interactive::session::phase::unusable(
                    resolved,
                    &self.runtime_config().secret_resolver(),
                    endpoint,
                )
                .is_none()
            });
        build
            .or_else(|| resolved.endpoints.get(ORCHESTRATOR_ROLE))
            .cloned()
            .ok_or(CodingError::InvalidRequest)
    }

    /// The model a helper of `agent_type` asks for on `endpoint`: the profile's
    /// own when the call named one (a call's `profile` wins over the type's
    /// `model`), else the type's, else the endpoint's.
    pub(super) fn helper_model(
        &self,
        extras: &HelperExtras,
        endpoint: &ResolvedEndpoint,
        type_model: Option<String>,
    ) -> String {
        match (&extras.profile, type_model) {
            (None, Some(model)) => model,
            _ => endpoint.model.clone(),
        }
    }

    /// What a helper is composed as, for the surface that watches it start.
    pub(super) fn helper_facts(
        &self,
        agent_type: &str,
        extras: &HelperExtras,
        background: bool,
    ) -> HelperFacts {
        let shape = super::helper_shape::helper_shape(
            self.helper_agents(),
            &crate::agent::endpoint_ai::helper_ai(&self.runtime_config().resolved),
            agent_type,
        )
        .ok();
        let endpoint = self.helper_endpoint(extras).ok();
        let model = endpoint
            .as_ref()
            .map(|endpoint| {
                self.helper_model(
                    extras,
                    endpoint,
                    shape.as_ref().and_then(|s| s.model.clone()),
                )
            })
            .unwrap_or_default();
        HelperFacts {
            background,
            profile: endpoint
                .as_ref()
                .map(|e| e.name.clone())
                .unwrap_or_default(),
            provider: endpoint
                .as_ref()
                .map(|e| e.provider.as_str().to_owned())
                .unwrap_or_default(),
            model,
            agent_type: agent_type.to_owned(),
            skills: extras.skills.clone(),
            allow_write: shape.is_some_and(|shape| shape.write),
        }
    }

    /// The runtime a writing helper's own job opens over: the job's, with the
    /// helper's endpoint standing as the route when it is not the job's own.
    pub(super) fn helper_runtime(
        &self,
        extras: &HelperExtras,
    ) -> Result<crate::config::runtime::RuntimeConfig, CodingError> {
        let mut runtime = self.application.runtime.clone();
        let endpoint = self.helper_endpoint(extras)?;
        if endpoint.name != ORCHESTRATOR_ROLE {
            let ai = crate::agent::endpoint_ai::endpoint_ai(&runtime.resolved.ai, &endpoint);
            runtime.resolved.ai = ai;
            let mut route = endpoint;
            route.name = ORCHESTRATOR_ROLE.to_owned();
            runtime
                .resolved
                .endpoints
                .insert(ORCHESTRATOR_ROLE.to_owned(), route);
        }
        Ok(runtime)
    }

    /// What a writing helper's root takes from the call's choices: the profile's
    /// own model over the type's, and the skills' text after the type's.
    pub(super) fn apply_choices(
        &self,
        hook: &mut super::background_writer::HelperTypeHook,
        extras: &HelperExtras,
    ) -> Result<(), CodingError> {
        if extras.profile.is_some() {
            hook.model = None;
        }
        if let Some(block) = self.skill_block(&extras.skills)? {
            hook.instructions = Some(match hook.instructions.take() {
                Some(own) => format!("{own}\n\n{block}"),
                None => block,
            });
        }
        Ok(())
    }

    /// The text of the skills a helper was given, or `None` for none.
    pub(super) fn skill_block(&self, names: &[String]) -> Result<Option<String>, CodingError> {
        if names.is_empty() {
            return Ok(None);
        }
        let skills = self
            .handles
            .choices()
            .skills()
            .ok_or_else(|| refuse("no skills are available".to_owned()))?;
        crate::plugins::skills::worker_block(&skills, names)
            .map(Some)
            .map_err(refuse)
    }
}
