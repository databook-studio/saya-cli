//! How a writing helper's calls for the operator read: its job asks as a job
//! root would ("Run a shell command for job j-1"), and the surface lists and
//! holds a background helper's asks by the helper's own line ("Helper
//! helper-3 wants to run a shell command for job j-1"). This wrapper only
//! rewords the subject; the answer, the grants and the order are the
//! operator's own.

use super::JobSlot;
use crate::agent::tools::consent::{Answer, Operator};
use crate::chat::Checkout;
use async_trait::async_trait;
use saya_agent::SessionGrants;
use saya_types::AgentId;
use serde_json::Value;
use std::sync::Arc;

pub(super) struct AsHelper {
    inner: Arc<dyn Operator>,
    agent: AgentId,
    /// The writer's own job: where its tools execute is read from it at the
    /// time of each ask, so a card names the checkout the call runs in.
    job: JobSlot,
}

impl AsHelper {
    pub(super) fn new(inner: Arc<dyn Operator>, agent: AgentId, job: JobSlot) -> Self {
        Self { inner, agent, job }
    }

    /// The checkout this helper's calls happen in, as its executor states it.
    fn checkout(&self) -> Option<Checkout> {
        self.job.checkout().map(|path| Checkout {
            owner: self.agent.as_str().to_owned(),
            path,
        })
    }

    /// `Run a shell command for job j-1` becomes `Helper helper-3 wants to
    /// run a shell command for job j-1`; a subject already in a helper's
    /// words, or in no shape this knows, is kept as it is.
    fn subject(&self, subject: &str) -> String {
        if subject.starts_with("Helper ") {
            return subject.to_owned();
        }
        let mut chars = subject.chars();
        let Some(first) = chars.next() else {
            return subject.to_owned();
        };
        format!(
            "Helper {} wants to {}{}",
            self.agent.as_str(),
            first.to_lowercase(),
            chars.as_str()
        )
    }
}

#[async_trait]
impl Operator for AsHelper {
    async fn ask(&self, subject: &str, arguments: &Value) -> bool {
        let checkout = self.checkout();
        self.inner
            .ask_at(&self.subject(subject), arguments, checkout.as_ref())
            .await
    }

    async fn answer(&self, subject: &str, arguments: &Value) -> Answer {
        let checkout = self.checkout();
        self.inner
            .answer_at(&self.subject(subject), arguments, checkout.as_ref())
            .await
    }

    async fn ask_because(
        &self,
        subject: &str,
        arguments: &Value,
        _checkout: Option<&Checkout>,
        why: &'static str,
    ) -> bool {
        let checkout = self.checkout();
        self.inner
            .ask_because(&self.subject(subject), arguments, checkout.as_ref(), why)
            .await
    }

    fn attended(&self) -> bool {
        self.inner.attended()
    }

    fn grants(&self) -> Option<SessionGrants> {
        self.inner.grants()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;
    #[async_trait]
    impl Operator for Echo {
        async fn ask(&self, subject: &str, _: &Value) -> bool {
            subject.starts_with("Helper helper-3 wants to run")
        }
    }

    #[tokio::test]
    async fn a_root_line_is_asked_in_the_helpers_words() {
        let operator = AsHelper::new(
            Arc::new(Echo),
            AgentId::parse("helper-3").unwrap(),
            JobSlot::default(),
        );
        assert!(
            operator
                .ask("Run a shell command for job j-1", &Value::Null)
                .await
        );
        assert_eq!(
            operator.subject("Run a shell command for job j-1"),
            "Helper helper-3 wants to run a shell command for job j-1"
        );
        assert_eq!(
            crate::chat::ops_work::background_subject(
                &operator.subject("Run a shell command for job j-1")
            ),
            Some((
                "helper-3".to_owned(),
                "helper-3: run a shell command".to_owned()
            )),
            "the session holds the card like any background helper's"
        );
        assert_eq!(
            operator.subject("Helper helper-9 wants to fetch a web page for job j-1"),
            "Helper helper-9 wants to fetch a web page for job j-1"
        );
    }
}
