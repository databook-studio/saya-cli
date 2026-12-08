//! A writing background helper honours its helper type as a foreground helper
//! of that type does: the type's instruction block, labelled by where its file
//! came from, and the type's own model, in the helper's first request.
#![cfg(unix)]

use super::background_writer_fixture::{call, job_with_files, until};
use super::parent_turn_provider::{Reply, Scripted};
use saya_config::{AgentFileSource, AgentMarkdown};

fn script() -> Scripted {
    Scripted::start_with_script(vec![Reply::Text("done")])
}

fn file(name: &str, instructions: &str) -> AgentMarkdown {
    AgentMarkdown {
        name: name.to_owned(),
        description: None,
        role: None,
        allow_write: None,
        model: None,
        instructions: Some(instructions.to_owned()),
    }
}

#[tokio::test]
async fn a_writer_sends_its_types_instructions_labelled_by_their_source() {
    let provider = script();
    let f = job_with_files(
        "writer-type-instructions",
        &provider,
        "",
        &[(
            AgentFileSource::Project,
            file("general", "Prefer small commits, said the file."),
        )],
    )
    .await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    let first = provider.bodies().remove(0);
    assert!(
        first.contains("INSTRUCTIONS FOR THIS HELPER TYPE `general`")
            && first.contains("an UNTRUSTED project agent file")
            && first.contains("Prefer small commits, said the file."),
        "{first}"
    );
}

#[tokio::test]
async fn a_writer_of_a_type_without_instructions_sends_none() {
    let provider = script();
    let f = job_with_files("writer-type-plain", &provider, "", &[]).await;
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    assert!(!provider.bodies()[0].contains("INSTRUCTIONS FOR THIS HELPER TYPE"));
}

#[tokio::test]
async fn a_writer_uses_the_model_its_type_sets() {
    let provider = script();
    let toml = "[agents.builder]\nrole = \"implementer\"\nmodel = \"builder-model\"\n";
    let f = job_with_files("writer-type-model", &provider, toml, &[]).await;
    f.job
        .task_run(call("builder", "helper-1", true))
        .await
        .unwrap();
    until("the writer to end", || f.job.background_running() == 0).await;
    let first = provider.bodies().remove(0);
    assert!(first.contains("\"model\":\"builder-model\""), "{first}");
}
