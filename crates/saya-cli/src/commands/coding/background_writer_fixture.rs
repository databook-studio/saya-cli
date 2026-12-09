//! The fixture the writing-background-helper tests share: a Git folder whose
//! session job delivers background results, a scripted provider that makes the
//! helper write one file, and the readers of what the helper left behind.
#![cfg(unix)]

use super::direct_root_fixture::{
    RootFixture, fixture_with_endpoint_and_agent_files, fixture_with_endpoint_and_operator,
};
use super::parent_turn_provider::Scripted;
use super::{CodingApplication, CodingError};
use crate::cli::CodingCommand;
use serde_json::{Value, json};
use std::{
    ops::Deref,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

const RUN: Duration = Duration::from_secs(60);

pub(super) struct Case {
    inner: RootFixture,
    notes: Arc<Mutex<Vec<String>>>,
}

impl Deref for Case {
    type Target = RootFixture;
    fn deref(&self) -> &RootFixture {
        &self.inner
    }
}

impl Case {
    /// The user's own folder: the Git repository the session works over.
    pub(super) fn repository(&self) -> PathBuf {
        self.inner.root.join("repo")
    }

    /// What the surface would have shown, in order.
    pub(super) fn notes(&self) -> Vec<String> {
        self.notes.lock().unwrap().clone()
    }
}

/// A delivering session job over a Git folder, its endpoint the scripted
/// provider, so every model request is the writing helper's own.
pub(super) async fn job(label: &str, provider: &Scripted, agents: &str) -> Case {
    job_with_files(label, provider, agents, &[]).await
}

/// The same, with the helper types the agent files declare.
pub(super) async fn job_with_files(
    label: &str,
    provider: &Scripted,
    agents: &str,
    files: &[(saya_config::AgentFileSource, saya_config::AgentMarkdown)],
) -> Case {
    let inner = fixture_with_endpoint_and_agent_files(
        label,
        vec!["tracked.txt".into()],
        &provider.endpoint,
        agents,
        files,
    )
    .await;
    let notes = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&notes);
    inner
        .job
        .deliver_background_through(Arc::new(move |line| sink.lock().unwrap().push(line)));
    Case { inner, notes }
}

/// The same job with an operator of the test's own, so what a writer asks is
/// what the test reads.
pub(super) async fn job_with_operator(
    label: &str,
    provider: &Scripted,
    operator: Arc<dyn crate::agent::tools::consent::Operator>,
) -> Case {
    let inner = fixture_with_endpoint_and_operator(
        label,
        vec!["tracked.txt".into()],
        &provider.endpoint,
        operator,
    )
    .await;
    let notes = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&notes);
    inner
        .job
        .deliver_background_through(Arc::new(move |line| sink.lock().unwrap().push(line)));
    Case { inner, notes }
}

/// One background `helpers` call of type `kind`.
pub(super) fn call(kind: &str, agent: &str, background: bool) -> Value {
    json!({
        "description": format!("write {agent}"),
        "prompt": format!("write {agent}"),
        "subagent_type": kind,
        "agent_id": agent,
        "background": background,
    })
}

pub(super) async fn until(what: &str, mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(RUN, async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
}

/// The folder's Git status, untracked files included.
pub(super) fn git_status(repository: &Path) -> String {
    let output = std::process::Command::new("git")
        .args(["-C"])
        .arg(repository)
        .args(["status", "--porcelain=v1", "-uall"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// What a finished writer delivered, read from the queued result the model
/// would be sent.
pub(super) struct Written {
    pub(super) files: usize,
    pub(super) paths: Vec<String>,
    pub(super) checkout: PathBuf,
    pub(super) job: String,
    pub(super) message: String,
}

impl Written {
    pub(super) fn of(case: &Case) -> Self {
        let results = case.job.background_results();
        results.set_turn(2);
        let mut messages = Vec::new();
        results.deliver(&mut messages);
        let message = messages.remove(0).content;
        let start = message.find('{').expect("the result carries its body");
        let body: Value = serde_json::Deserializer::from_str(&message[start..])
            .into_iter()
            .next()
            .unwrap()
            .unwrap();
        let changes = &body["changes"];
        Self {
            files: usize::try_from(changes["files"].as_u64().unwrap()).unwrap(),
            paths: changes["paths"]
                .as_array()
                .unwrap()
                .iter()
                .map(|path| path.as_str().unwrap().to_owned())
                .collect(),
            checkout: PathBuf::from(changes["checkout"].as_str().unwrap()),
            job: changes["job"].as_str().unwrap().to_owned(),
            message,
        }
    }

    /// Runs one job verb over the writer's job record, the way `/job` does.
    pub(super) async fn run(
        &self,
        application: &Arc<CodingApplication>,
        command: impl FnOnce(String) -> CodingCommand,
    ) -> Result<Value, CodingError> {
        super::cli_mutations::run(application, command(self.job.clone())).await
    }
}

/// A writer that still runs: its checkout, found from its job id alone.
pub(super) struct Held {
    pub(super) checkout: PathBuf,
}

impl Held {
    pub(super) fn of(case: &Case) -> Self {
        let agent = saya_types::AgentId::parse("helper-1").unwrap();
        let job = case
            .job
            .background
            .writer_job(&agent)
            .expect("a writer row");
        let identity = super::create::digest(format!("{}:root", job.as_str()).as_bytes()).unwrap();
        let id =
            saya_types::ManagedCheckoutId::parse(&format!("work-{}", &identity.as_str()[..32]))
                .unwrap();
        let path = case
            .job
            .application()
            .service
            .managed_path(&id)
            .unwrap()
            .as_str()
            .to_owned();
        Self {
            checkout: PathBuf::from(path),
        }
    }
}
