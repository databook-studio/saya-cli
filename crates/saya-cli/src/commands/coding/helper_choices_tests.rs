//! The lead's choices for one helper: the profile it runs on and the skills it
//! is given. Each helper runs against scripted providers on loopback, one per
//! profile, so a test sees which endpoint a request reached.
#![cfg(unix)]

use super::delegate_direct_fixture::{Fixture, fixture_tweaked};
use super::parent_turn_provider::Scripted;
use super::{CodingError, HelperEnd, HelperFacts, HelperObserver};
use saya_config::{AiProvider, OpenAiApi, ResolvedEndpoint, SecretRef};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const RUN: Duration = Duration::from_secs(60);

fn endpoint(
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
async fn job(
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

fn call(profile: Option<&str>, skills: &[&str]) -> Value {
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

fn models(provider: &Scripted) -> Vec<String> {
    provider
        .bodies()
        .iter()
        .filter_map(|body| serde_json::from_str::<Value>(body).ok())
        .filter_map(|body| body["model"].as_str().map(str::to_owned))
        .collect()
}

fn task_records(f: &Fixture) -> usize {
    std::fs::read_to_string(f.job.records.join("tasks.jsonl"))
        .map_or(0, |text| text.lines().count())
}

fn two_profiles(a: &Scripted, b: &Scripted) -> Vec<ResolvedEndpoint> {
    vec![
        endpoint("alpha", a, "alpha-model", Some("cheap and quick")),
        endpoint("beta", b, "beta-model", None),
    ]
}

#[tokio::test]
async fn a_profile_runs_the_helper_on_that_endpoint() {
    let (lead, a, b) = (Scripted::start(), Scripted::start(), Scripted::start());
    let f = job("choice-profile", &lead, two_profiles(&a, &b), None).await;
    tokio::time::timeout(RUN, f.job.task_run(call(Some("beta"), &[])))
        .await
        .expect("the helper settles")
        .expect("the helper runs");
    assert_eq!(models(&b), ["beta-model"]);
    assert_eq!(a.arrived() + lead.arrived(), 0, "only beta was asked");
}

#[tokio::test]
async fn a_call_with_no_profile_runs_on_the_jobs_own_endpoint() {
    let (lead, a, b) = (Scripted::start(), Scripted::start(), Scripted::start());
    let f = job("choice-default", &lead, two_profiles(&a, &b), None).await;
    f.job.task_run(call(None, &[])).await.unwrap();
    assert_eq!(lead.arrived(), 1);
    assert_eq!(a.arrived() + b.arrived(), 0);
}

#[tokio::test]
async fn the_build_roles_profile_is_the_default() {
    let (lead, a, b) = (Scripted::start(), Scripted::start(), Scripted::start());
    let f = job("choice-build", &lead, two_profiles(&a, &b), Some("alpha")).await;
    f.job.task_run(call(None, &[])).await.unwrap();
    assert_eq!(models(&a), ["alpha-model"]);
    assert_eq!(lead.arrived() + b.arrived(), 0);
}

#[tokio::test]
async fn an_unknown_profile_is_refused_naming_the_usable_ones_and_stages_nothing() {
    let (lead, a, b) = (Scripted::start(), Scripted::start(), Scripted::start());
    let f = job("choice-unknown", &lead, two_profiles(&a, &b), None).await;
    let refused = f.job.task_run(call(Some("gamma"), &[])).await.unwrap_err();
    assert!(
        matches!(refused, CodingError::HelperChoice(_)),
        "{refused:?}"
    );
    assert_eq!(
        refused.to_string(),
        "unknown profile `gamma`: the usable profiles are alpha, beta"
    );
    assert_eq!(task_records(&f), 0);
    assert_eq!(lead.arrived() + a.arrived() + b.arrived(), 0);
}

#[tokio::test]
async fn fewer_than_two_usable_profiles_offer_no_profile() {
    let (lead, a) = (Scripted::start(), Scripted::start());
    let one = vec![endpoint("alpha", &a, "alpha-model", None)];
    let f = job("choice-one", &lead, one, None).await;
    assert!(f.job.helper_offers().profiles.is_empty());
    let refused = f.job.task_run(call(Some("alpha"), &[])).await.unwrap_err();
    assert!(refused.to_string().contains("fewer than two"), "{refused}");
}

#[tokio::test]
async fn a_profile_whose_key_is_missing_is_not_usable() {
    let (lead, a, b, c) = (
        Scripted::start(),
        Scripted::start(),
        Scripted::start(),
        Scripted::start(),
    );
    let mut profiles = two_profiles(&a, &b);
    let mut keyless = endpoint("gamma", &c, "gamma-model", None);
    keyless.api_key = Some(SecretRef::Env {
        env: "SAYA_TEST_R8E6_NEVER_SET".to_owned(),
    });
    profiles.push(keyless);
    let f = job("choice-keyless", &lead, profiles, None).await;
    let names: Vec<String> = f
        .job
        .helper_offers()
        .profiles
        .into_iter()
        .map(|offer| offer.name)
        .collect();
    assert_eq!(names, ["alpha", "beta"]);
    let refused = f.job.task_run(call(Some("gamma"), &[])).await.unwrap_err();
    assert!(refused.to_string().contains("alpha, beta"), "{refused}");
}

#[tokio::test]
async fn an_offer_is_one_line_with_the_description_cut_to_sixty_characters() {
    let (lead, a, b) = (Scripted::start(), Scripted::start(), Scripted::start());
    let long = "d".repeat(90);
    let profiles = vec![
        endpoint("alpha", &a, "alpha-model", Some(&long)),
        endpoint("beta", &b, "beta-model", None),
    ];
    let f = job("choice-lines", &lead, profiles, None).await;
    let lines: Vec<String> = f
        .job
        .helper_offers()
        .profiles
        .iter()
        .map(super::helper_choices::ProfileOffer::line)
        .collect();
    assert_eq!(
        lines[0],
        format!(
            "`alpha`: openai_compatible/alpha-model \u{2014} {}",
            "d".repeat(60)
        )
    );
    assert_eq!(lines[1], "`beta`: openai_compatible/beta-model");
}

fn write_skill(f: &Fixture, name: &str, body: &str) {
    let dir = f.root.join("skills").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: about {name}\n---\n{body}\n"),
    )
    .unwrap();
}

fn offer_skills(f: &Fixture) {
    let skills = crate::plugins::skills::Skills::load(&f.root, None);
    f.job.offer_skills(Arc::new(skills));
}

#[tokio::test]
async fn skills_are_offered_only_when_some_exist() {
    let lead = Scripted::start();
    let f = job("choice-skills-none", &lead, vec![], None).await;
    offer_skills(&f);
    assert!(f.job.helper_offers().is_empty());
    write_skill(&f, "review", "Check every changed line.");
    offer_skills(&f);
    assert_eq!(f.job.helper_offers().skills, ["review"]);
}

#[tokio::test]
async fn a_helper_is_given_its_skills_instructions() {
    let lead = Scripted::start();
    let f = job("choice-skills-body", &lead, vec![], None).await;
    write_skill(&f, "review", "Check every changed line. MARKER-R8E6-BODY");
    offer_skills(&f);
    f.job.task_run(call(None, &["review"])).await.unwrap();
    let sent = lead.bodies().join("\n");
    assert!(
        sent.contains("MARKER-R8E6-BODY"),
        "the skill text rode the request"
    );
    assert!(sent.contains("grants no authority"));
}

#[tokio::test]
async fn an_unknown_skill_or_too_many_are_refused_in_a_sentence() {
    let lead = Scripted::start();
    let f = job("choice-skills-refuse", &lead, vec![], None).await;
    for name in ["a", "b", "c", "d", "e"] {
        write_skill(&f, name, "text");
    }
    offer_skills(&f);
    let unknown = f.job.task_run(call(None, &["ghost"])).await.unwrap_err();
    assert_eq!(
        unknown.to_string(),
        "unknown skill `ghost`: the skills are a, b, c, d, e"
    );
    let many = f
        .job
        .task_run(call(None, &["a", "b", "c", "d", "e"]))
        .await
        .unwrap_err();
    assert_eq!(many.to_string(), "a helper takes at most 4 skills");
    assert_eq!(task_records(&f), 0);
    assert_eq!(lead.arrived(), 0);
}

#[derive(Default)]
struct Watch(Mutex<Vec<String>>);

impl HelperObserver for Watch {
    fn started(&self, agent: &str, description: &str, _prompt: &str, facts: &HelperFacts) {
        self.0
            .lock()
            .unwrap()
            .push(format!("started {agent} {description} {facts:?}"));
    }

    fn finished(&self, agent: &str, end: HelperEnd, report: &str) {
        self.0
            .lock()
            .unwrap()
            .push(format!("finished {agent} {end:?} {report}"));
    }
}

#[tokio::test]
async fn the_observer_is_told_what_the_helper_was_composed_as() {
    let (lead, a, b) = (Scripted::start(), Scripted::start(), Scripted::start());
    let f = job("choice-facts", &lead, two_profiles(&a, &b), None).await;
    write_skill(&f, "review", "text");
    offer_skills(&f);
    let watch = Arc::new(Watch::default());
    f.job.handles().set_observer(watch.clone());
    f.job
        .task_run(call(Some("alpha"), &["review"]))
        .await
        .unwrap();
    let seen = watch.0.lock().unwrap().clone();
    let facts = HelperFacts {
        background: false,
        profile: "alpha".into(),
        provider: "openai_compatible".into(),
        model: "alpha-model".into(),
        agent_type: "explore".into(),
        skills: vec!["review".into()],
        allow_write: false,
    };
    assert_eq!(seen[0], format!("started helper-1 look around {facts:?}"));
    assert!(seen[1].starts_with("finished helper-1 Done"), "{seen:?}");
}

#[tokio::test]
async fn a_background_helper_is_started_and_ended_to_the_observer() {
    let (lead, a, b) = (Scripted::start(), Scripted::start(), Scripted::start());
    let f = job("choice-background", &lead, two_profiles(&a, &b), None).await;
    f.job.deliver_background_through(Arc::new(|_| {}));
    let watch = Arc::new(Watch::default());
    f.job.handles().set_observer(watch.clone());
    let mut args = call(Some("beta"), &[]);
    args["background"] = json!(true);
    f.job.task_run(args).await.unwrap();
    tokio::time::timeout(RUN, async {
        while f.job.background_running() > 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the helper ends");
    let seen = watch.0.lock().unwrap().clone();
    assert!(
        seen[0].contains("background: true") && seen[0].contains("profile: \"beta\""),
        "{seen:?}"
    );
    assert!(seen[1].starts_with("finished helper-1 Done"), "{seen:?}");
    assert_eq!(models(&b), ["beta-model"]);
}
