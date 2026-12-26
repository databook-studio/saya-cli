//! Skills on a job's run (`saya -p` and the other job surfaces): the request a
//! run sends with a project skill, and with none.

#![cfg(unix)]

use std::sync::Arc;

use saya_agent::NoopEventSink;

use super::TurnInputs;
use super::parent_turn_fixture::in_place;
use super::parent_turn_provider::{Reply, Scripted};
use crate::plugins::skills::Skills;

fn project_skill(folder: &std::path::Path) {
    let skill = folder.join(".saya/skills/deploy");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---\nname: deploy\ndescription: Ship the release\n---\nBODY-OF-THE-DEPLOY-SKILL\n",
    )
    .unwrap();
}

fn tool_names(body: &str) -> Vec<String> {
    let body: serde_json::Value = serde_json::from_str(body).expect("a request body is JSON");
    body["tools"]
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .filter_map(|tool| tool["function"]["name"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

async fn headless(case: &str, with_skill: bool, script: Vec<Reply>) -> Vec<String> {
    let provider = Scripted::start_with_script(script);
    let fixture = in_place(case, &provider.endpoint).await;
    let config = tempfile::tempdir().unwrap();
    if with_skill {
        project_skill(&fixture.root.join("repo"));
    }
    let skills = fixture.job.load_skills_from(config.path());
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(120),
        fixture.job.run_as_session_seeded(
            Arc::new(NoopEventSink),
            Vec::new(),
            "ship it".into(),
            skills,
            Arc::default(),
        ),
    )
    .await
    .expect("the run settles")
    .expect("the run answers");
    assert!(!output.answer.is_empty());
    provider.bodies()
}

#[tokio::test]
async fn a_headless_run_offers_the_project_skill_and_its_listing() {
    let bodies = headless("jobskill-some", true, vec![Reply::Text("done")]).await;
    let names = tool_names(&bodies[0]);
    assert_eq!(names.last().map(String::as_str), Some("skill"), "{names:?}");
    assert!(
        bodies[0].contains("- deploy: Ship the release"),
        "{}",
        bodies[0]
    );
    assert!(!bodies[0].contains("BODY-OF-THE-DEPLOY-SKILL"));
}

#[tokio::test]
async fn a_headless_model_loads_the_skill_and_sees_it_marked_untrusted() {
    let script = vec![
        Reply::Call {
            name: "skill",
            arguments: serde_json::json!({"name": "deploy"}),
        },
        Reply::Text("done"),
    ];
    let bodies = headless("jobskill-call", true, script).await;
    assert!(
        bodies[1].contains("BODY-OF-THE-DEPLOY-SKILL"),
        "{}",
        bodies[1]
    );
    assert!(bodies[1].contains("untrusted"), "{}", bodies[1]);
}

#[tokio::test]
async fn a_headless_run_with_no_skills_carries_nothing_of_the_feature() {
    let bodies = headless("jobskill-none", false, vec![Reply::Text("done")]).await;
    assert!(!tool_names(&bodies[0]).iter().any(|name| name == "skill"));
    assert!(!bodies[0].contains("Skills you can load"), "{}", bodies[0]);
    let none = Arc::new(Skills::default());
    assert!(
        TurnInputs::for_job(Vec::new(), &none, &Arc::default())
            .plugins
            .is_none(),
        "no skills, no plugin registry: the request is the one it always was"
    );
}
