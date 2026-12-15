//! What the lead chooses for one helper beyond its type: the endpoint profile it
//! runs on and the skills it is given. The choices are checked once, at
//! admission, against what the session offers, and kept by the helper's id for
//! its composition. A call that names neither is the helper a call always made.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use saya_config::{ORCHESTRATOR_ROLE, ResolvedEndpoint};

use super::{CodingError, HelperFacts, NativeCodingJob};
use crate::plugins::skills::Skills;

/// The most skills one helper is given.
pub(crate) const MAX_HELPER_SKILLS: usize = 4;
/// A profile's description, cut to this many characters in the offer.
const OFFER_DESCRIPTION_CHARS: usize = 60;

/// One helper's choices.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct HelperExtras {
    pub(crate) profile: Option<String>,
    pub(crate) skills: Vec<String>,
}

/// The choices the session holds, by helper id, and the skills it offers.
#[derive(Default)]
pub(crate) struct HelperChoices {
    extras: Mutex<BTreeMap<String, HelperExtras>>,
    skills: Mutex<Option<Arc<Skills>>>,
}

/// One usable profile, as the `helpers` description states it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProfileOffer {
    pub(crate) name: String,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) description: Option<String>,
}

impl ProfileOffer {
    /// `` `name`: provider/model — description``, the description cut short.
    pub(crate) fn line(&self) -> String {
        let head = format!("`{}`: {}/{}", self.name, self.provider, self.model);
        match self.description.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => {
                let cut: String = text.chars().take(OFFER_DESCRIPTION_CHARS).collect();
                format!("{head} \u{2014} {cut}")
            }
            _ => head,
        }
    }
}

/// What the `helpers` tool may offer beyond the helper types: the usable
/// profiles (only when there are at least two) and the skills (only when any
/// exist). Empty means the tool is advertised exactly as it always was.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct HelperOffers {
    pub(crate) profiles: Vec<ProfileOffer>,
    pub(crate) skills: Vec<String>,
}

impl HelperOffers {
    pub(crate) fn is_empty(&self) -> bool {
        self.profiles.is_empty() && self.skills.is_empty()
    }
}

impl HelperChoices {
    fn extras(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, HelperExtras>> {
        self.extras.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn offer_skills(&self, skills: Arc<Skills>) {
        *self.skills.lock().unwrap_or_else(PoisonError::into_inner) = Some(skills);
    }

    pub(crate) fn skills(&self) -> Option<Arc<Skills>> {
        self.skills
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// States the choices of helper `agent`, replacing any an earlier helper of
    /// the same id left: a helper with none is the helper a call always made.
    pub(crate) fn keep(&self, agent: &str, extras: HelperExtras) {
        if extras == HelperExtras::default() {
            self.extras().remove(agent);
        } else {
            self.extras().insert(agent.to_owned(), extras);
        }
    }

    pub(crate) fn of(&self, agent: &str) -> HelperExtras {
        self.extras().get(agent).cloned().unwrap_or_default()
    }
}

/// A name the model sent, cut short before it is said back.
fn echoed(text: &str) -> String {
    text.chars().take(64).collect()
}

fn refuse(words: String) -> CodingError {
    CodingError::HelperChoice(words)
}

impl NativeCodingJob {
    /// States the skills this session offers its helpers.
    pub(crate) fn offer_skills(&self, skills: Arc<Skills>) {
        self.handles.choices().offer_skills(skills);
    }

    /// The profiles a helper may run on: every configured profile whose key
    /// resolves, by name. The job's own `[ai]` route is not a profile.
    pub(crate) fn usable_profiles(&self) -> Vec<ResolvedEndpoint> {
        let runtime = self.runtime_config();
        let resolved = &runtime.resolved;
        if resolved.endpoints.len() < 3 {
            return Vec::new();
        }
        let resolver = runtime.secret_resolver();
        let usable = |endpoint: &&ResolvedEndpoint| {
            endpoint.name != ORCHESTRATOR_ROLE
                && crate::interactive::session::phase::unusable(resolved, &resolver, endpoint)
                    .is_none()
        };
        resolved
            .endpoints
            .values()
            .filter(usable)
            .cloned()
            .collect()
    }

    /// What the `helpers` tool offers this session (see [`HelperOffers`]).
    pub(crate) fn helper_offers(&self) -> HelperOffers {
        let usable = self.usable_profiles();
        let profiles = if usable.len() >= 2 {
            usable
                .iter()
                .map(|endpoint| ProfileOffer {
                    name: endpoint.name.clone(),
                    provider: endpoint.provider.as_str().to_owned(),
                    model: endpoint.model.clone(),
                    description: endpoint.description.clone(),
                })
                .collect()
        } else {
            Vec::new()
        };
        let skills = self
            .handles
            .choices()
            .skills()
            .map(|skills| skills.iter().map(|skill| skill.name.clone()).collect())
            .unwrap_or_default();
        HelperOffers { profiles, skills }
    }

    /// Checks one call's `profile` and `skills` against what is offered. A name
    /// outside it is refused in a sentence that lists the valid ones, before
    /// anything is staged.
    pub(super) fn check_choices(
        &self,
        profile: Option<&str>,
        skills: &[String],
    ) -> Result<HelperExtras, CodingError> {
        let offers = self.helper_offers();
        if let Some(name) = profile {
            if offers.profiles.is_empty() {
                return Err(refuse(
                    "`profile` is not offered here: fewer than two usable profiles are configured"
                        .to_owned(),
                ));
            }
            if !offers.profiles.iter().any(|offer| offer.name == name) {
                let known: Vec<&str> = offers.profiles.iter().map(|o| o.name.as_str()).collect();
                return Err(refuse(format!(
                    "unknown profile `{}`: the usable profiles are {}",
                    echoed(name),
                    known.join(", ")
                )));
            }
        }
        if skills.len() > MAX_HELPER_SKILLS {
            return Err(refuse(format!(
                "a helper takes at most {MAX_HELPER_SKILLS} skills"
            )));
        }
        for name in skills {
            if !offers.skills.contains(name) {
                let known = if offers.skills.is_empty() {
                    "none are available".to_owned()
                } else {
                    format!("the skills are {}", offers.skills.join(", "))
                };
                return Err(refuse(format!("unknown skill `{}`: {known}", echoed(name))));
            }
        }
        let mut kept = Vec::new();
        for name in skills {
            if !kept.contains(name) {
                kept.push(name.clone());
            }
        }
        if let Some(skills) = self.handles.choices().skills() {
            crate::plugins::skills::check_worker_skills(&skills, &kept).map_err(refuse)?;
        }
        Ok(HelperExtras {
            profile: profile.map(str::to_owned),
            skills: kept,
        })
    }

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
