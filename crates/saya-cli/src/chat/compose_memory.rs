//! What a session's composition adds for `remember`: the plugin's inputs, and
//! the asker that notes what the person answers in their own words.

use std::sync::Arc;

use async_trait::async_trait;

use super::AskHost;
use super::ask::{Answered, UserQuestion};
use super::workspace_shape::WorkspaceShape;
use crate::commands::coding::CodingApplication;
use crate::plugins::memory::{Remembering, TypedWords};

/// `None` for a session with nobody typing, or with `[memory] choices` off.
pub(super) fn remembering(
    application: &CodingApplication,
    shape: &WorkspaceShape,
    typed: Option<Arc<TypedWords>>,
) -> Option<Remembering> {
    if !application.remembers_choices() {
        return None;
    }
    let root = match shape {
        WorkspaceShape::NoWorkspace { .. } => None,
        _ => Some(application.root_path().to_path_buf()),
    };
    Some(Remembering {
        typed: typed?,
        state: application.store().clone(),
        root,
    })
}

pub(super) fn listening(
    host: Option<Arc<dyn AskHost>>,
    typed: Option<&Arc<TypedWords>>,
) -> Option<Arc<dyn AskHost>> {
    match (host, typed) {
        (Some(host), Some(typed)) => Some(Arc::new(Listening {
            host,
            typed: Arc::clone(typed),
        })),
        (host, _) => host,
    }
}

struct Listening {
    host: Arc<dyn AskHost>,
    typed: Arc<TypedWords>,
}

#[async_trait]
impl AskHost for Listening {
    async fn ask(&self, question: UserQuestion) -> Result<Answered, String> {
        // Picked or typed, the answer is the person's choice. A dismissed
        // question says nothing.
        let asked = question.question.clone();
        let answered = self.host.ask(question).await;
        if let Ok(Answered::Text(answer)) = &answered {
            self.typed.record_answer(&asked, answer);
        }
        answered
    }
}
