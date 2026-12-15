//! Where a worker's mail goes, and how the worker is held or let go.

use saya_agent::{AgentSteering, SteeringError};
use saya_harness::coding::child::ChildControl;

/// Where a worker's mail goes and how it is held or let go: its child's
/// control for a reader, its own job's steering for a writer.
pub(crate) trait WorkerMail: Send + Sync {
    fn send_from(&self, sender: &str, text: &str) -> Result<(), SteeringError>;
    fn pause(&self) -> Result<u64, SteeringError>;
    fn resume(&self) -> Result<(), SteeringError>;
}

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
}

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
}
