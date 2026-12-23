//! `_saya/sessions/search {query, limit?}`: saved chats found by their words,
//! in every folder. The scan runs on a blocking thread, within bounds, and a
//! newer search stops an older one.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use saya_store::{FsSessionStore, SearchBounds, SearchHit, SearchOutcome};
use serde_json::{Value, json};

use super::server::Server;
use super::titles;
use super::updates::one_line;
use super::uri::{Platform, host_path};
use super::wire::{self, INTERNAL_ERROR, INVALID_PARAMS};

pub(super) const MIN_QUERY_CHARS: usize = 2;
pub(super) const MAX_QUERY_CHARS: usize = 100;
pub(super) const MAX_HITS: usize = 50;
const MAX_FILES: usize = 2000;
const MAX_BYTES: u64 = 64 << 20;
const MAX_TIME: Duration = Duration::from_secs(2);

fn hit(found: SearchHit) -> Value {
    let mut hit = json!({
        "sessionId": found.id,
        "cwd": host_path(&found.workspace_root.unwrap_or_default(), Platform::HOST),
        "snippet": found.snippet,
    });
    let title = found.title.or_else(|| titles::derived(&found.first_user?));
    if let Some(title) = title {
        hit["title"] = json!(title);
    }
    if let Some(updated) = super::ending::stamp(found.modified_unix_ms) {
        hit["updatedAt"] = json!(updated);
    }
    hit
}

impl Server {
    pub(super) fn search_sessions(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let invalid = |message: &str| Some(wire::error(id, INVALID_PARAMS, message));
        let query = params.get("query").and_then(Value::as_str).map(str::trim);
        let Some(query) = query
            .filter(|query| (MIN_QUERY_CHARS..=MAX_QUERY_CHARS).contains(&query.chars().count()))
        else {
            return invalid("query must be 2 to 100 characters");
        };
        let limit = match params.get("limit") {
            None | Some(Value::Null) => MAX_HITS,
            Some(limit) => match limit.as_u64().filter(|limit| *limit > 0) {
                Some(limit) => usize::try_from(limit).map_or(MAX_HITS, |l| l.min(MAX_HITS)),
                None => return invalid("limit must be a positive integer"),
            },
        };
        let generation = Arc::clone(&self.searches);
        let mine = generation.fetch_add(1, Ordering::AcqRel) + 1;
        let store = FsSessionStore::new(&self.settings.session_dir);
        let query = query.to_owned();
        let id = id.clone();
        self.answering(id.clone(), None, async move |reply| {
            let scan = tokio::task::spawn_blocking(move || {
                let stale = || generation.load(Ordering::Acquire) != mine;
                let bounds = SearchBounds {
                    max_files: MAX_FILES,
                    max_bytes: MAX_BYTES,
                    deadline: Instant::now() + MAX_TIME,
                };
                // `session/load` needs the folder, so a chat without it is not offered.
                let keep = |folder: Option<&str>| folder.is_some_and(|f| Path::new(f).is_dir());
                store
                    .search(&query, limit, bounds, &keep, &stale)
                    .map(|outcome| (outcome, stale()))
            });
            let frame = match scan.await {
                Ok(Ok((SearchOutcome { hits, truncated }, stale))) => {
                    let hits: Vec<Value> = hits.into_iter().map(hit).collect();
                    let mut result = json!({"hits": hits, "truncated": truncated});
                    if stale {
                        result["cancelled"] = json!(true);
                    }
                    wire::response(&id, result)
                }
                Ok(Err(error)) => wire::error(&id, INTERNAL_ERROR, &one_line(&error.to_string())),
                Err(_) => wire::error(&id, INTERNAL_ERROR, "the search did not finish"),
            };
            reply.send(frame).await;
        });
        None
    }
}
