//! Shared fixtures for the helper-choice tests: scripted endpoints, a job over
//! them, a helper call, and the skill and observer helpers.
#![cfg(unix)]

use super::delegate_direct_fixture::{Fixture, fixture_tweaked};
use super::parent_turn_provider::Scripted;
use super::{CostStop, HelperEnd, HelperFacts, HelperObserver};
use saya_config::{AiProvider, OpenAiApi, ResolvedEndpoint};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub(super) const RUN: Duration = Duration::from_secs(60);

pub(super) fn endpoint(
    name: &str,
    provider: &Scripted,
    model: &str,
    description: Option<&str>,
) -> ResolvedEndpoint {
    ResolvedEndpoint {
        name: name.to_owned(),
        provider: AiProvider::OpenaiCompatible,
        preset: None,
        model: model.to_owned(),
        base_url: Some(provider.endpoint.clone()),
        api_key: None,
        api: OpenAiApi::Chat,
        description: description.map(str::to_owned),
    }
}

/// A job whose lead answers on `lead`, with `profiles` configured and `build`
/// naming the build role's profile, when it does.
pub(super) async fn job(
    label: &str,
    lead: &Scripted,
    profiles: Vec<ResolvedEndpoint>,
    build: Option<&str>,
) -> Fixture {
    let build = build.map(str::to_owned);
    let f = fixture_tweaked(label, &lead.endpoint, &move |runtime| {
        for profile in &profiles {
            runtime
                .resolved
                .endpoints
                .insert(profile.name.clone(), profile.clone());
        }
        runtime.resolved.roles.build.clone_from(&build);
    })
    .await;
    f.job.ensure_root_checkout().await.unwrap();
    f
}

pub(super) fn call(profile: Option<&str>, skills: &[&str]) -> Value {
    let mut args = json!({
        "description": "look around",
        "prompt": "look around the folder",
        "subagent_type": "explore",
        "agent_id": "helper-1",
    });
    if let Some(profile) = profile {
        args["profile"] = json!(profile);
    }
    if !skills.is_empty() {
        args["skills"] = json!(skills);
    }
    args
}

pub(super) fn models(provider: &Scripted) -> Vec<String> {
    provider
        .bodies()
        .iter()
        .filter_map(|body| serde_json::from_str::<Value>(body).ok())
        .filter_map(|body| body["model"].as_str().map(str::to_owned))
        .collect()
}

pub(super) fn task_records(f: &Fixture) -> usize {
    std::fs::read_to_string(f.job.records.join("tasks.jsonl"))
        .map_or(0, |text| text.lines().count())
}

pub(super) fn two_profiles(a: &Scripted, b: &Scripted) -> Vec<ResolvedEndpoint> {
    vec![
        endpoint("alpha", a, "alpha-model", Some("cheap and quick")),
        endpoint("beta", b, "beta-model", None),
    ]
}

pub(super) fn write_skill(f: &Fixture, name: &str, body: &str) {
    let dir = f.root.join("skills").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: about {name}\n---\n{body}\n"),
    )
    .unwrap();
}

pub(super) fn offer_skills(f: &Fixture) {
    let skills = crate::plugins::skills::Skills::load(&f.root, None);
    f.job.offer_skills(Arc::new(skills));
}

#[derive(Default)]
pub(super) struct Watch(pub(super) Mutex<Vec<String>>);

impl HelperObserver for Watch {
    fn started(&self, agent: &str, description: &str, _prompt: &str, facts: &HelperFacts) {
        self.0
            .lock()
            .unwrap()
            .push(format!("started {agent} {description} {facts:?}"));
    }

    fn finished(&self, agent: &str, end: HelperEnd, report: &str, _: Option<&CostStop>) {
        self.0
            .lock()
            .unwrap()
            .push(format!("finished {agent} {end:?} {report}"));
    }
}
