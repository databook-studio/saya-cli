//! Shared fixtures for the team-tool tests: a recording mailbox, a team over
//! the fixture's job, and root tools composed with or without team tools.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::sync::{Arc, Mutex};

use saya_agent::{SteeringError, ToolExecutor};
use serde_json::Value;

use super::TeamTools;
use super::direct::RootTools;
use super::direct_tools::DirectCodingTools;
use super::owner_denial::DenialTally;
use super::parent::CodingTools;
use crate::agent::tools::child::tests_root_compose_fixture as fixture;
use crate::commands::coding::HelperFacts;
use crate::commands::coding::team::{TeamHub, WorkerMail};

#[derive(Default)]
pub(super) struct Mail(pub(super) Mutex<Vec<String>>);
#[async_trait::async_trait]
impl WorkerMail for Mail {
    fn send_from(&self, sender: &str, text: &str) -> Result<(), SteeringError> {
        self.0
            .lock()
            .unwrap()
            .push(format!("From {sender}: {text}"));
        Ok(())
    }
    fn pause(&self) -> Result<u64, SteeringError> {
        Ok(1)
    }
    fn resume(&self) -> Result<(), SteeringError> {
        Ok(())
    }
    fn is_paused(&self, _ticket: u64) -> bool {
        false
    }
    async fn wait_paused(&self, _ticket: u64) -> bool {
        false
    }
}

pub(super) fn hub(case: &fixture::Fixture) -> Arc<TeamHub> {
    Arc::clone(case.delegate_job.handles().team())
}

pub(super) fn worker(hub: &TeamHub, id: &str) -> Arc<Mail> {
    let mail = Arc::new(Mail::default());
    let facts = HelperFacts {
        background: true,
        profile: "wone".into(),
        provider: "openai_compatible".into(),
        model: "worker-model".into(),
        agent_type: "explore".into(),
        ..HelperFacts::default()
    };
    hub.register(id, &format!("task of {id}"), &facts, mail.clone());
    mail
}

pub(super) async fn direct(case: &fixture::Fixture, team: Option<TeamTools>) -> DirectCodingTools {
    let workspace =
        super::direct_tests::compose_root_data(case, saya_config::ResolvedTools::default(), None)
            .await;
    let mut direct = DirectCodingTools::new(
        CodingTools {
            job: Arc::clone(&case.delegate_job),
            databases: None,
            denials: DenialTally::default(),
        },
        workspace.tools,
        workspace.definitions,
        workspace.approval,
        None,
        &saya_config::HelperAgents::default(),
        None,
        None,
        None,
        String::new(),
        saya_config::ResolvedTools::default(),
    );
    if let Some(team) = team {
        direct.attach_team(team);
    }
    direct
}

pub(super) fn names(direct: &DirectCodingTools) -> Vec<String> {
    direct
        .advertised_definitions()
        .into_iter()
        .map(|definition| definition.name)
        .collect()
}

pub(super) async fn lead(case: &fixture::Fixture) -> DirectCodingTools {
    direct(case, Some(TeamTools::lead(Arc::clone(&case.delegate_job)))).await
}

pub(super) async fn call(
    root: DirectCodingTools,
    name: &str,
    args: Value,
) -> Result<Value, String> {
    RootTools::WorkingCheckout(Box::new(root))
        .execute(name, args)
        .await
        .map_err(|error| error.to_string())
}
