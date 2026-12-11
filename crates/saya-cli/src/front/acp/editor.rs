//! The client's editor, as the tool `insert_into_editor` reaches it: one
//! `_saya/insertText` request to the host, whose answer says whether the text
//! was applied.
//!
//! Only built when the client advertised `_meta.saya.insertText: true` at
//! `initialize`, so the agent never calls an extension the client did not
//! offer. The request runs nothing on either side: it hands the host text, and
//! the host decides.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};

use super::peer::Peer;
use super::updates::one_line;
use crate::chat::EditorHost;
use crate::chat::editor::Insertion;

/// The extension method the agent calls on the client.
pub(super) const METHOD: &str = "_saya/insertText";

pub(super) struct AcpEditor {
    peer: Arc<Peer>,
    session: String,
}

impl AcpEditor {
    pub(super) fn new(peer: Arc<Peer>, session: &str) -> Self {
        Self {
            peer,
            session: session.to_owned(),
        }
    }
}

/// The request's params.
fn params(session: &str, insertion: &Insertion) -> Value {
    let mut params = json!({
        "sessionId": session,
        "text": insertion.text,
        "target": insertion.target.name(),
    });
    if let Some(language) = &insertion.language {
        params["language"] = json!(language);
    }
    params
}

#[async_trait]
impl EditorHost for AcpEditor {
    async fn insert(&self, insertion: Insertion) -> Result<bool, String> {
        let reply = self
            .peer
            .request(METHOD, params(&self.session, &insertion))
            .await
            .map_err(|error| {
                format!("the client answered an error: {}", one_line(&error.message))
            })?;
        reply
            .get("applied")
            .and_then(Value::as_bool)
            .ok_or_else(|| "the client's answer did not say whether it applied the text".to_owned())
    }
}
