//! The host's end of structured SQL events: each one becomes a
//! `tool_call_update` on the SQL call it belongs to, carrying `_meta.saya.sql`.
//! A host that ignores `_meta` sees at most a redundant `in_progress`.
//!
//! The update names the oldest open call of the SQL tool: the tool is serial,
//! so that is the call that is running. A query gets one id, `q<n>` per
//! session, the same on its `running` event and its last.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use futures_util::future::BoxFuture;
use serde_json::json;

use super::sql_wire;
use crate::agent::tools::{SqlEvent, SqlStatus};
use crate::chat::db::SqlEvents;
use crate::front::acp::front::Sink;
use crate::front::acp::tool_report::Calls;

impl Calls {
    /// The oldest open call of `tool`: the one a serial tool is running.
    fn open_call(&self, tool: &str) -> Option<String> {
        self.open
            .iter()
            .find(|call| call.tool == tool)
            .map(|call| call.id.clone())
    }
}

/// The ids handed to this session's queries.
#[derive(Default)]
struct Queries {
    next: u64,
    open: HashMap<String, String>,
}

impl Queries {
    /// The id of the query `call` is running; an ended query's is forgotten.
    fn of(&mut self, call: &str, status: SqlStatus) -> String {
        if !self.open.contains_key(call) {
            self.next += 1;
            self.open.insert(call.to_owned(), format!("q{}", self.next));
        }
        if status == SqlStatus::Running {
            return self.open[call].clone();
        }
        self.open.remove(call).unwrap_or_default()
    }
}

/// The hook a session whose host asked for SQL events installs on its tools.
pub(in crate::front::acp) fn sql_events(sink: &Arc<Sink>) -> Option<SqlEvents> {
    let sink = Arc::clone(sink);
    let queries = Arc::new(Mutex::new(Queries::default()));
    Some(Arc::new(move |event: SqlEvent| -> BoxFuture<'static, ()> {
        let (sink, queries) = (Arc::clone(&sink), Arc::clone(&queries));
        Box::pin(async move { send(&sink, &queries, event).await })
    }))
}

async fn send(sink: &Sink, queries: &Mutex<Queries>, event: SqlEvent) {
    let call = sink.calls().open_call(event.tool);
    let Some(call) = call else { return };
    let query = queries
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .of(&call, event.status);
    let mut update = json!({
        "sessionUpdate": "tool_call_update",
        "toolCallId": call,
        "_meta": { "saya": { "sql": sql_wire::event(&query, &event) } },
    });
    if event.status == SqlStatus::Running {
        update["status"] = json!("in_progress");
    }
    sink.chunks().send(update).await;
}
