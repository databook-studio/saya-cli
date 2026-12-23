//! A request answered from a task beside the read loop.

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::rc::Rc;

use futures_util::FutureExt;
use serde_json::Value;

use super::server::{Out, Server};
use super::session::Session;
use super::wire::{self, INTERNAL_ERROR};

/// The one way a task answers its request.
#[derive(Clone)]
pub(super) struct Reply {
    out: Out,
    sent: Rc<std::cell::Cell<bool>>,
}

impl Reply {
    pub(super) async fn send(&self, frame: String) {
        self.sent.set(true);
        self.out.send(frame).await;
    }
}

/// Runs `work`, which answers request `id` through its [`Reply`]. A panic in it
/// answers an internal error, unless the answer already went, and releases
/// `held`, the session the work holds busy. The panic's own words go to the
/// log (the panic hook's), never to the peer.
pub(super) async fn answered<W: Future<Output = ()>>(
    out: Out,
    id: Value,
    held: Option<Rc<Session>>,
    work: impl FnOnce(Reply) -> W,
) {
    let reply = Reply {
        out,
        sent: Rc::default(),
    };
    let ran = AssertUnwindSafe(work(reply.clone())).catch_unwind().await;
    if ran.is_ok() {
        return;
    }
    if let Some(session) = held {
        session.busy.set(false);
    }
    if !reply.sent.get() {
        let words = "the request failed inside the engine: ask again";
        reply.send(wire::error(&id, INTERNAL_ERROR, words)).await;
    }
}

impl Server {
    /// [`answered`], on a task of its own beside the read loop.
    pub(super) fn answering<W: Future<Output = ()> + 'static>(
        &self,
        id: Value,
        held: Option<Rc<Session>>,
        work: impl FnOnce(Reply) -> W + 'static,
    ) {
        let out = self.out.clone();
        self.tasks
            .borrow_mut()
            .spawn_local(async move { answered(out, id, held, work).await });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[tokio::test]
    async fn a_task_that_panics_answers_its_request_with_an_internal_error() {
        let (out, mut queued) = Out::channel(4);
        answered(out, json!(7), None, async |_reply| {
            panic!("a bug in the handler")
        })
        .await;
        let frame: Value = serde_json::from_str(&queued.try_recv().unwrap()).unwrap();
        assert_eq!(frame["id"], 7);
        assert_eq!(frame["error"]["code"], -32603, "{frame}");
        assert!(
            !frame.to_string().contains("a bug in the handler"),
            "{frame}"
        );
    }

    #[tokio::test]
    async fn a_panic_after_the_answer_adds_no_second_one() {
        let (out, mut queued) = Out::channel(4);
        answered(out, json!(8), None, async |reply| {
            reply.send("done".to_owned()).await;
            panic!("later")
        })
        .await;
        assert_eq!(queued.try_recv().unwrap(), "done");
        assert!(queued.try_recv().is_err());
    }
}
