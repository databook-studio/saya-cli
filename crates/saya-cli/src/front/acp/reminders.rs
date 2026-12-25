//! `_saya/reminder`: the client owns the reminders and the clock. Offered only
//! to a client that advertised them; an error answer is a failed tool call.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Map, Value};

use super::peer::Peer;
use super::updates::one_line;
use crate::chat::ReminderHost;

pub(super) const METHOD: &str = "_saya/reminder";

/// What `initialize` says this engine speaks.
pub(super) const VERSION: u32 = 1;

pub(super) struct AcpReminders {
    peer: Arc<Peer>,
    session: String,
}

impl AcpReminders {
    pub(super) fn new(peer: Arc<Peer>, session: &str) -> Self {
        Self {
            peer,
            session: session.to_owned(),
        }
    }
}

#[async_trait]
impl ReminderHost for AcpReminders {
    async fn remind(&self, mut request: Map<String, Value>) -> Result<Value, String> {
        request.insert("sessionId".into(), self.session.clone().into());
        self.peer
            .request(METHOD, Value::Object(request))
            .await
            .map_err(|error| format!("the client answered an error: {}", one_line(&error.message)))
    }
}
