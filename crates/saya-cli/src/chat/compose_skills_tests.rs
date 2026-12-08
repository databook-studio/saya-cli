//! Skills on the chat surface: what a run's requests carry with none, and with
//! some.
//!
//! The cost rule is the whole feature: with no skill the request is the one it
//! always was, and with skills it grows by one short block of names and
//! descriptions plus one tool appended after every other. A skill's body rides
//! a request only when the model calls the tool.

#![cfg(unix)]

use std::sync::Arc;
use std::time::Duration;

use saya_agent::{ApprovalPolicy, NoopEventSink};

use super::compose::RunComposition;
use super::compose_fixture::{self, RootGuard};
use super::operator_front_fixture;
use crate::commands::coding::parent_turn_provider::{Reply, Scripted};
use crate::plugins::skills::Skills;

/// Load ceiling, not a product bound: how long one scripted turn may take.
const RUN: Duration = Duration::from_secs(120);

/// A config home and a workspace holding one user skill and one project skill.
struct Skillful {
    config: tempfile::TempDir,
}

impl Skillful {
    fn new() -> Self {
        let config = tempfile::tempdir().expect("a config home");
        let skill = config.path().join("skills/review");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: review\ndescription: Review a diff for problems\n---\nBODY-OF-THE-REVIEW-SKILL\n",
        )
        .unwrap();
        std::fs::write(skill.join("checklist.md"), "CHECKLIST").unwrap();
        Self { config }
    }

    fn skills(&self, workspace: &std::path::Path) -> Arc<Skills> {
        let project = workspace.join(".saya/skills/deploy");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(
            project.join("SKILL.md"),
            "---\nname: deploy\ndescription: Ship the release\n---\nBODY-OF-THE-DEPLOY-SKILL\n",
        )
        .unwrap();
        Arc::new(Skills::load(self.config.path(), Some(workspace)))
    }
}

/// Every request body the run sent for `script`, with the skills the session
/// loaded (none when `skills` is `None`).
async fn run(
    case: &str,
    skills: Option<&Skillful>,
    script: Vec<Reply>,
    message: &str,
) -> (Vec<String>, RootGuard) {
    let provider = Scripted::start_with_script(script);
    let fixture = compose_fixture::in_place(case, &provider.endpoint).await;
    let front = operator_front_fixture::non_interactive();
    let mut composed = fixture.into_parts(front.front(), case, ApprovalPolicy::Ask);
    if let Some(skills) = skills {
        composed.run.skills = skills.skills(&composed.root.checkout_root());
    }
    let composition = RunComposition::compose(composed.application, composed.run)
        .await
        .expect("the session's run composes");
    composition.open().await.expect("the run opens");
    let turn = tokio::time::timeout(
        RUN,
        composition.job().run_next_turn(&NoopEventSink, message),
    )
    .await
    .expect("the turn settles");
    assert!(turn.is_ok(), "the turn must run: {turn:?}");
    (provider.bodies(), composed.root)
}

fn tool_names(body: &str) -> Vec<String> {
    let body: serde_json::Value = serde_json::from_str(body).expect("a request body is JSON");
    body["tools"]
        .as_array()
        .expect("a request advertises its tools")
        .iter()
        .filter_map(|tool| tool["function"]["name"].as_str().map(str::to_owned))
        .collect()
}

#[tokio::test]
async fn with_no_skills_the_request_carries_nothing_of_the_feature() {
    let (bodies, _root) = run("skills-none", None, vec![Reply::Text("hi")], "hello").await;
    assert!(!tool_names(&bodies[0]).iter().any(|name| name == "skill"));
    assert!(!bodies[0].contains("Skills you can load"), "{}", bodies[0]);
}

#[tokio::test]
async fn with_skills_the_tool_is_last_and_the_listing_has_names_and_descriptions_only() {
    let (baseline, _a) = run("skills-base", None, vec![Reply::Text("hi")], "hello").await;
    let skills = Skillful::new();
    let (bodies, _b) = run(
        "skills-some",
        Some(&skills),
        vec![Reply::Text("hi")],
        "hello",
    )
    .await;
    let mut expected = tool_names(&baseline[0]);
    expected.push("skill".to_owned());
    assert_eq!(
        tool_names(&bodies[0]),
        expected,
        "`skill` is appended after every tool the request already carried"
    );
    let body = &bodies[0];
    assert!(
        body.contains("- review: Review a diff for problems"),
        "{body}"
    );
    assert!(body.contains("- deploy: Ship the release"), "{body}");
    assert!(
        !body.contains("BODY-OF-THE"),
        "no body rides the request: {body}"
    );
    assert!(
        !body.contains("CHECKLIST"),
        "no file content rides it either"
    );
    let system = serde_json::from_str::<serde_json::Value>(body).unwrap()["messages"][0]["content"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(
        !system.contains("Ship the release"),
        "a project skill's text is never in the system prompt"
    );
}

#[tokio::test]
async fn the_model_loads_a_skill_by_calling_the_tool_and_only_then_sees_its_body() {
    let skills = Skillful::new();
    let script = vec![
        Reply::Call {
            name: "skill",
            arguments: serde_json::json!({"name": "deploy"}),
        },
        Reply::Text("done"),
    ];
    let (bodies, _root) = run("skills-call", Some(&skills), script, "ship it").await;
    assert_eq!(
        bodies.len(),
        2,
        "one request for the call, one for the answer"
    );
    assert!(!bodies[0].contains("BODY-OF-THE-DEPLOY-SKILL"));
    assert!(
        bodies[1].contains("BODY-OF-THE-DEPLOY-SKILL"),
        "{}",
        bodies[1]
    );
    assert!(
        bodies[1].contains("untrusted"),
        "a project skill says so: {}",
        bodies[1]
    );
    assert!(
        !bodies[1].contains("BODY-OF-THE-REVIEW-SKILL"),
        "only the one asked for"
    );
}
