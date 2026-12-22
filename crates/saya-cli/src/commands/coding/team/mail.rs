//! Where a worker's mail goes, and how the worker is held or let go.

use async_trait::async_trait;
use saya_agent::{AgentSteering, SteeringError};
use saya_harness::coding::child::ChildControl;

/// Where a worker's mail goes and how it is held or let go: its child's
/// control for a reader, its own job's steering for a writer.
#[async_trait]
pub(crate) trait WorkerMail: Send + Sync {
    fn send_from(&self, sender: &str, text: &str) -> Result<(), SteeringError>;
    fn pause(&self) -> Result<u64, SteeringError>;
    fn resume(&self) -> Result<(), SteeringError>;
    /// Whether the worker has reached the pause asked for as `ticket`.
    fn is_paused(&self, ticket: u64) -> bool;
    /// Waits until it does; false when the pause was undone or the worker ended.
    async fn wait_paused(&self, ticket: u64) -> bool;
}

#[async_trait]
impl WorkerMail for ChildControl {
    fn send_from(&self, sender: &str, text: &str) -> Result<(), SteeringError> {
        ChildControl::send_from(self, sender, text)
    }
    fn pause(&self) -> Result<u64, SteeringError> {
        ChildControl::pause(self)
    }
    fn resume(&self) -> Result<(), SteeringError> {
        ChildControl::resume(self)
    }
    fn is_paused(&self, ticket: u64) -> bool {
        ChildControl::is_paused(self, ticket)
    }
    async fn wait_paused(&self, ticket: u64) -> bool {
        ChildControl::wait_paused(self, ticket).await
    }
}

#[async_trait]
impl WorkerMail for AgentSteering {
    fn send_from(&self, sender: &str, text: &str) -> Result<(), SteeringError> {
        AgentSteering::send_from(self, sender, text)
    }
    fn pause(&self) -> Result<u64, SteeringError> {
        AgentSteering::pause(self)
    }
    fn resume(&self) -> Result<(), SteeringError> {
        AgentSteering::resume(self)
    }
    fn is_paused(&self, ticket: u64) -> bool {
        AgentSteering::is_paused(self, ticket)
    }
    async fn wait_paused(&self, ticket: u64) -> bool {
        AgentSteering::wait_paused(self, ticket).await
    }
}
