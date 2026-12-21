//! The lead's choice of skills for one helper, and what the observer is told
//! the helper was composed as.
#![cfg(unix)]

use super::HelperFacts;
use super::helper_choices_support::{
    RUN, Watch, call, job, models, offer_skills, task_records, two_profiles, write_skill,
};
use super::parent_turn_provider::Scripted;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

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
