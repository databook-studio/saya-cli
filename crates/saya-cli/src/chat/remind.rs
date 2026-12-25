//! The host's reminders as a session can reach them. The host owns the list and
//! the clock: the engine keeps no reminder and tells the time only from what the
//! host answers.

use async_trait::async_trait;
use serde_json::{Map, Value};

#[async_trait]
pub(crate) trait ReminderHost: Send + Sync {
    /// Sends one checked request and returns the host's raw answer, which the
    /// caller checks before anything reads it.
    async fn remind(&self, request: Map<String, Value>) -> Result<Value, String>;
}
