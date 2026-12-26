//! The editor as a peer the server can ask: requests the server makes of the
//! client, and the answers that come back on stdin.
//!
//! Only the read loop reads stdin, so an answer reaches a waiting call by id
//! through this table. A call never waits past the peer: when input ends every
//! waiting call is released with an error, and a call whose wait is dropped
//! (a cancelled turn) leaves no entry behind.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use saya_agent::CancellationToken;
use serde_json::Value;
use tokio::sync::oneshot;

use super::server::Out;
use super::wire::{self, INTERNAL_ERROR, RpcError};

type Waiting = HashMap<String, oneshot::Sender<Result<Value, RpcError>>>;

pub(super) struct Peer {
    out: Out,
    waiting: Mutex<Waiting>,
    next: AtomicU64,
    gone: CancellationToken,
}

/// Removes the waiting entry when its call stops waiting, however it stops.
struct Entry<'a> {
    peer: &'a Peer,
    id: String,
}

impl Drop for Entry<'_> {
    fn drop(&mut self) {
        self.peer.table().remove(&self.id);
    }
}

impl Peer {
    pub(super) fn new(out: Out) -> Self {
        Self {
            out,
            waiting: Mutex::default(),
            next: AtomicU64::new(0),
            gone: CancellationToken::new(),
        }
    }

    fn table(&self) -> std::sync::MutexGuard<'_, Waiting> {
        self.waiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Asks the client and waits for its answer. A peer that is gone, or goes
    /// while this waits, is an error.
    pub(super) async fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        let gone = || RpcError {
            code: INTERNAL_ERROR,
            message: "the client is gone".to_owned(),
        };
        let id = format!("srv-{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        let (reply, answer) = oneshot::channel();
        {
            let mut table = self.table();
            // Checked under the table's lock: `close` takes it too, so a call
            // is either refused here or released by the close.
            if self.gone.is_cancelled() {
                return Err(gone());
            }
            table.insert(id.clone(), reply);
        }
        let _entry = Entry {
            peer: self,
            id: id.clone(),
        };
        self.out
            .send(wire::request(&Value::String(id), method, params))
            .await;
        answer.await.unwrap_or_else(|_| Err(gone()))
    }

    /// An answer arrived: hands it to the call waiting for it, if any.
    pub(super) fn resolve(&self, id: &Value, outcome: Result<Value, RpcError>) {
        let Some(id) = id.as_str() else { return };
        if let Some(waiting) = self.table().remove(id) {
            let _ = waiting.send(outcome);
        }
    }

    /// Fires when the input ended.
    pub(super) fn gone(&self) -> CancellationToken {
        self.gone.clone()
    }

    /// Input ended: no answer will come, so every waiting call is released.
    pub(super) fn close(&self) {
        let mut table = self.table();
        self.gone.cancel();
        table.clear();
    }
}
