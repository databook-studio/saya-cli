//! The person behind the client, as the tool `ask_user` reaches them: one
//! `_saya/askUser` request to the host, whose answer is the person's words or
//! a dismissal.
//!
//! Only built when the client advertised `_meta.saya.askUser: true` at
//! `initialize`. The request runs nothing on either side: it hands the host a
//! question, and the host shows it.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};

use super::peer::Peer;
use super::updates::one_line;
use crate::chat::AskHost;
use crate::chat::ask::{Answered, UserQuestion};

/// The extension method the agent calls on the client.
pub(super) const METHOD: &str = "_saya/askUser";

pub(super) struct AcpAsker {
    peer: Arc<Peer>,
    session: String,
}

impl AcpAsker {
    pub(super) fn new(peer: Arc<Peer>, session: &str) -> Self {
        Self {
            peer,
            session: session.to_owned(),
        }
    }
}

/// The request's params.
fn params(session: &str, question: &UserQuestion) -> Value {
    let options: Vec<Value> = question
        .options
        .iter()
        .map(|option| json!({"label": option.label, "description": option.description}))
        .collect();
    json!({
        "sessionId": session,
        "question": question.question,
        "options": options,
        "allowFreeText": question.allow_free_text,
    })
}

#[async_trait]
impl AskHost for AcpAsker {
    async fn ask(&self, question: UserQuestion) -> Result<Answered, String> {
        let reply = self
            .peer
            .request(METHOD, params(&self.session, &question))
            .await
            .map_err(|error| {
                format!("the client answered an error: {}", one_line(&error.message))
            })?;
        if reply.get("cancelled").and_then(Value::as_bool) == Some(true) {
            return Ok(Answered::Cancelled);
        }
        reply
            .get("answer")
            .and_then(Value::as_str)
            .map(|words| Answered::Text(words.to_owned()))
            .ok_or_else(|| "the client's answer carried no answer".to_owned())
    }
}
