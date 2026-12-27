//! Finding an MCP tool by search instead of declaring every one up front.
//!
//! Each configured server's tools are advertised as `mcp__<server>__<tool>`
//! definitions, and every definition is resent on every request. Past a
//! threshold (`[tools] mcp_search_threshold`) a surface advertises one short
//! `mcp_search` tool instead; the model asks it for a tool by words, the
//! matches are *loaded*, and a loaded tool's full definition is advertised from
//! the next request on, so the model calls it exactly as it would have.
//!
//! The search is local and total: a case-insensitive token match over the
//! already-fetched name and description, in a deterministic order, with the
//! query, the result count, every result line and the loaded set all bounded.
//! It reaches no server, runs no program and writes nothing, so it needs no
//! consent; the call to a loaded tool passes the lane's own consent unchanged.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use async_trait::async_trait;
use saya_agent::{
    LocalStateEffect, ToolConcurrency, ToolDefinition, ToolEffect, ToolError, ToolExecutor,
};
use serde_json::{Value, json};

/// The one tool a searching surface advertises in place of the family.
pub(crate) const SEARCH_TOOL: &str = "mcp_search";

/// Most matches one search returns, and therefore loads.
pub(crate) const MAX_RESULTS: usize = 5;
/// Most tools loaded at once; the oldest is dropped past it.
pub(crate) const MAX_LOADED: usize = 20;
/// Longest query read, in characters; a longer one is cut, not refused.
pub(crate) const MAX_QUERY_CHARS: usize = 200;
/// Most distinct query words used.
const MAX_QUERY_WORDS: usize = 8;
/// Longest description line returned for one match, in characters.
const MAX_LINE_CHARS: usize = 160;

/// One searchable tool: its exposed name, the server's description, and the
/// lowercased text a query is matched against.
struct Entry {
    name: String,
    description: String,
    haystack: String,
}

/// The searchable catalogue and the set of tools the model has loaded.
pub(crate) struct McpSearch {
    entries: Mutex<Vec<Entry>>,
    loaded: Mutex<VecDeque<String>>,
    /// The lane whose per-session switch hides a server's tools: a tool of a
    /// switched-off server is neither found nor loaded.
    lane: Option<std::sync::Arc<super::McpTools>>,
}

impl McpSearch {
    /// A catalogue over `(exposed name, description)` pairs, in the order the
    /// family would have been advertised.
    pub(crate) fn new(entries: impl IntoIterator<Item = (String, String)>) -> Self {
        let search = Self {
            entries: Mutex::default(),
            loaded: Mutex::new(VecDeque::new()),
            lane: None,
        };
        search.add(entries);
        search
    }

    /// Adds the tools of servers that joined later, behind the others.
    pub(crate) fn add(&self, entries: impl IntoIterator<Item = (String, String)>) {
        let added = entries.into_iter().map(|(name, description)| Entry {
            haystack: format!("{name} {description}").to_lowercase(),
            name,
            description,
        });
        self.entries().extend(added);
    }

    fn entries(&self) -> std::sync::MutexGuard<'_, Vec<Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The same catalogue, hiding the tools of any server `lane` has switched
    /// off, read at each search so a later switch is honoured.
    pub(crate) fn gated_by(mut self, lane: std::sync::Arc<super::McpTools>) -> Self {
        self.lane = Some(lane);
        self
    }

    /// Whether the session still offers `name`.
    fn offered(&self, name: &str) -> bool {
        self.lane
            .as_ref()
            .is_none_or(|lane| !lane.is_switched_off(name))
    }

    /// The definition of `mcp_search`, built in one place. Local and
    /// read-only: it reads a list already in memory, so it asks nobody.
    pub(crate) fn definition() -> ToolDefinition {
        ToolDefinition {
            name: SEARCH_TOOL.into(),
            description: "Find a tool of the connected MCP servers by words from its name or \
                          purpose. Their definitions are not listed up front: each match is \
                          callable from your next step. Returns up to 5."
                .into(),
            read_only: true,
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "minLength": 1,
                        "maxLength": MAX_QUERY_CHARS,
                        "description": "Words to look for, e.g. \"create issue\"."
                    }
                },
                "required": ["query"],
                "additionalProperties": false
            }),
            effect: ToolEffect {
                database_data: false,
                external_side_effect: false,
                requires_approval: false,
                local_state: LocalStateEffect::None,
            },
            concurrency: ToolConcurrency::Serial,
            completion: Some("MCP tools searched".into()),
        }
    }

    fn loaded_guard(&self) -> std::sync::MutexGuard<'_, VecDeque<String>> {
        self.loaded.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether `name` is a catalogue tool the model has loaded.
    pub(crate) fn is_loaded(&self, name: &str) -> bool {
        self.loaded_guard().iter().any(|loaded| loaded == name)
    }

    /// Whether `name` is in the catalogue at all, loaded or not.
    pub(crate) fn knows(&self, name: &str) -> bool {
        self.entries().iter().any(|entry| entry.name == name)
    }

    /// The loaded names, oldest first.
    pub(crate) fn loaded(&self) -> Vec<String> {
        self.loaded_guard().iter().cloned().collect()
    }

    /// Runs one search and loads its matches.
    ///
    /// Matching is case-insensitive substring match of each query word against
    /// the tool's name and description. A tool scores one per word it holds;
    /// a score of zero is no match, and ties keep catalogue order, so the same
    /// query over the same catalogue always answers the same.
    pub(crate) fn search(&self, arguments: &Value) -> Result<Value, ToolError> {
        let query = arguments
            .as_object()
            .ok_or(ToolError::ArgumentsNotObject)?
            .get("query")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::Runner("mcp_search needs a string `query`".to_owned()))?;
        let words = query_words(query);
        if words.is_empty() {
            return Err(ToolError::Runner(
                "mcp_search needs a query with at least one word".to_owned(),
            ));
        }
        let entries = self.entries();
        let mut scored: Vec<(usize, usize)> = entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                if !self.offered(&entry.name) {
                    return None;
                }
                let score = words
                    .iter()
                    .filter(|word| entry.haystack.contains(word.as_str()))
                    .count();
                (score > 0).then_some((score, index))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        scored.truncate(MAX_RESULTS);
        let hits: Vec<&Entry> = scored.iter().map(|(_, index)| &entries[*index]).collect();
        self.load(hits.iter().map(|entry| entry.name.as_str()));
        let note = if hits.is_empty() {
            "no tool matched; try other words"
        } else {
            "these tools can be called by name from your next step"
        };
        Ok(json!({
            "matches": hits
                .iter()
                .map(|entry| json!({
                    "name": entry.name,
                    "description": one_line(&entry.description),
                }))
                .collect::<Vec<_>>(),
            "note": note,
        }))
    }

    /// Marks `names` loaded, newest last; a name already loaded becomes the
    /// newest, and the oldest are dropped past [`MAX_LOADED`].
    fn load<'a>(&self, names: impl Iterator<Item = &'a str>) {
        let mut loaded = self.loaded_guard();
        for name in names {
            loaded.retain(|existing| existing != name);
            loaded.push_back(name.to_owned());
        }
        while loaded.len() > MAX_LOADED {
            loaded.pop_front();
        }
    }
}

/// The distinct lowercase words of a query, at most [`MAX_QUERY_WORDS`], read
/// from at most [`MAX_QUERY_CHARS`] characters. `_` and `-` stay inside a
/// word so a tool's own spelling can be searched for as written.
fn query_words(query: &str) -> Vec<String> {
    let bounded: String = query.chars().take(MAX_QUERY_CHARS).collect();
    let mut words: Vec<String> = Vec::new();
    for word in bounded
        .to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'))
        .filter(|word| !word.is_empty())
    {
        if words.len() == MAX_QUERY_WORDS {
            break;
        }
        if !words.iter().any(|existing| existing == word) {
            words.push(word.to_owned());
        }
    }
    words
}

/// A description's first line, control characters made spaces, cut to
/// [`MAX_LINE_CHARS`] with `…` where the rest was.
fn one_line(description: &str) -> String {
    let first = description.lines().next().unwrap_or_default();
    let mut line: String = first
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_LINE_CHARS + 1)
        .collect();
    if line.chars().count() > MAX_LINE_CHARS {
        line = line.chars().take(MAX_LINE_CHARS).collect();
        line.push('…');
    } else if description.lines().nth(1).is_some() {
        line.push('…');
    }
    line
}

#[async_trait]
impl ToolExecutor for McpSearch {
    async fn execute(&self, name: &str, arguments: Value) -> Result<Value, ToolError> {
        if name != SEARCH_TOOL {
            return Err(ToolError::UnsupportedTool);
        }
        self.search(&arguments)
    }
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
