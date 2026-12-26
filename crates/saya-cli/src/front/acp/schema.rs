//! The typed edges of the protocol: what `initialize` answers and what the
//! requests this server handles carry. One file, so the hand-written wire could
//! be swapped for the upstream schema crate without touching the logic above
//! it (see [`super::protocol`] for the pinned version).

use serde_json::{Value, json};

/// The one protocol version this server speaks.
pub(crate) const PROTOCOL_VERSION: u64 = 1;

/// The version offered by `initialize`, or why the params are not valid.
pub(crate) fn offered_version(params: &Value) -> Result<u64, &'static str> {
    match params.get("protocolVersion").and_then(Value::as_u64) {
        Some(version) if version <= u64::from(u16::MAX) => Ok(version),
        _ => Err("protocolVersion must be an integer"),
    }
}

/// The `initialize` result. The agent answers its own latest version whatever
/// the client offered: the client disconnects if it cannot speak it.
///
/// Prompt content: text and resource links (the baseline), embedded text
/// resources, documents (an embedded resource with a blob) and images. Audio is not taken. The server delegates nothing to the client (no `fs/*`, no `terminal/*`) and takes no
/// client MCP servers, so it advertises exactly that.
pub(crate) fn initialize_result(max_background: usize, allow_bypass: bool) -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "agentCapabilities": {
            "loadSession": true,
            "promptCapabilities": {
                "image": true,
                "audio": false,
                "embeddedContext": true,
            },
            "mcpCapabilities": { "http": false, "sse": false },
            "sessionCapabilities": { "list": {}, "close": {}, "delete": {} },
            "_meta": { "saya": saya_capabilities(max_background, allow_bypass) },
        },
        "authMethods": [],
        "agentInfo": {
            "name": "saya",
            "title": "Saya",
            "version": env!("CARGO_PKG_VERSION"),
        },
    })
}

/// The Saya extensions the agent offers, in `agentCapabilities._meta.saya`: a
/// host that does not know them ignores the key. `contextAttach` is used by
/// sending `_meta.saya.context` on a prompt; `insertText` is only used when
/// the client states `clientCapabilities._meta.saya.insertText: true`.
fn saya_capabilities(max_background: usize, allow_bypass: bool) -> Value {
    let mut saya = json!({
        "maxRequestBytes": super::wire::MAX_LINE,
        "maxImageBytes": crate::agent::tools::workspace::MAX_IMAGE_BYTES,
        "documents": super::documents::capability(),
        "contextAttach": {
            "maxItems": super::context::MAX_ITEMS,
            "maxItemBytes": super::context::MAX_ITEM_BYTES,
            "maxTotalBytes": super::context::MAX_TOTAL_BYTES,
        },
        "sessionDetails": {
            "maxInstructionFiles": super::details::MAX_INSTRUCTION_FILES,
            "maxSkills": super::details::MAX_SKILLS,
            "maxDescriptionChars": super::details::MAX_DESCRIPTION_CHARS,
            "maxMemoryItems": super::details::MAX_MEMORY_ITEMS,
            "maxMemoryTextChars": super::details::MAX_MEMORY_TEXT_CHARS,
        },
        "memory": {
            "add": true,
            "forget": true,
            "scopes": ["everywhere", "project"],
        },
        "instructions": {"maxBytes": super::instructions::MAX_BYTES},
        "skills": {"maxSkills": crate::plugins::skills::MAX_SKILLS, "byFolder": true},
        "commands": {"byFolder": true},
        "askUser": {
            "maxQuestionChars": crate::chat::ask::MAX_QUESTION_CHARS,
            "maxOptions": crate::chat::ask::MAX_OPTIONS,
        },
        "reminders": {"version": super::reminders::VERSION},
        // A client that sees this does not send its own "carry it out".
        "planApproval": {"version": 1, "continues": true},
        "childSessions": {"maxChildren": super::children::MAX_CHILDREN},
        "team": {
            "version": 2,
            "maxBackground": max_background,
            "maxMessages": super::children::team_wire::MAX_MESSAGES,
            "maxMessageBytes": crate::commands::coding::team::MAX_TEXT_BYTES,
        },
        "jobs": {
            "maxOutputBytes": super::jobs::MAX_OUTPUT_BYTES,
            "maxJobs": super::jobs::MAX_JOBS,
            "maxCommandChars": super::jobs::MAX_COMMAND,
        },
        "grants": {"maxGrants": super::grants::MAX_GRANTS},
        "mcp": {
            "maxServers": super::mcp::MAX_SERVERS,
            "maxErrorChars": super::mcp::MAX_ERROR_CHARS,
            "config": super::mcp_config::capability(),
            "signIn": super::mcp_sign_in::capability(),
        },
        "setup": {
            "version": 3,
            "webSearch": super::setup_web_search::capability(),
            "maxModels": super::setup_status::MAX_MODELS,
            "maxProblems": super::setup_status::MAX_PROBLEMS,
            "maxPlans": super::setup::MAX_PLANS,
            "probeSeconds": super::setup::PROBE_SECONDS,
        },
        "spending": super::spending::capability(),
        "hooks": {
            "maxHooks": super::hooks::MAX_HOOKS,
            "maxCommandChars": super::hooks::MAX_COMMAND_CHARS,
        },
        "sessionSearch": {
            "minQueryChars": super::search::MIN_QUERY_CHARS,
            "maxQueryChars": super::search::MAX_QUERY_CHARS,
            "maxHits": super::search::MAX_HITS,
        },
        "forkSession": {"messageIds": "msg-<n>"},
        "phaseModels": {"version": 2},
        "modelPicker": {"version": 1},
        "bypass": {"allowed": allow_bypass},
        "rewind": {"scopes": ["conversation", "files", "both"], "beforeFirst": "msg-0"},
        "insertText": {
            "targets": crate::plugins::editor::TARGETS,
            "maxBytes": crate::plugins::editor::MAX_TEXT_BYTES,
        },
    });
    if let Some(map) = saya.as_object_mut() {
        super::db::capabilities(map);
    }
    saya
}

/// The extensions the client opted in to at `initialize`: each a literal
/// `true` at `clientCapabilities._meta.saya.<name>`, nothing looser.
#[derive(Clone, Copy, Default)]
pub(super) struct Offers {
    /// The client can put text in its editor (`insertText`).
    pub(super) inserts: bool,
    /// The client can put a question to the person (`askUser`).
    pub(super) asks: bool,
    /// The client keeps reminders (`reminders`).
    pub(super) reminders: bool,
    /// The client wants model-written titles (`generateTitles`).
    pub(super) titles: bool,
    /// The client takes structured SQL events (`sqlEvents`); never set in a
    /// build without database support.
    pub(super) sql_events: bool,
    /// The client shows spending notices (`spending`).
    pub(super) spending: bool,
}

impl Offers {
    pub(super) fn of(params: &Value) -> Self {
        Self {
            inserts: params.pointer("/clientCapabilities/_meta/saya/insertText")
                == Some(&Value::Bool(true)),
            asks: params.pointer("/clientCapabilities/_meta/saya/askUser")
                == Some(&Value::Bool(true)),
            reminders: params.pointer("/clientCapabilities/_meta/saya/reminders")
                == Some(&Value::Bool(true)),
            titles: params.pointer("/clientCapabilities/_meta/saya/generateTitles")
                == Some(&Value::Bool(true)),
            sql_events: super::db::client_sql_events(params),
            spending: params.pointer("/clientCapabilities/_meta/saya/spending")
                == Some(&Value::Bool(true)),
        }
    }
}

/// The folder a `session/new` asks for: absolute, and a folder that exists.
pub(crate) fn session_folder(params: &Value) -> Result<std::path::PathBuf, String> {
    let Some(cwd) = params.get("cwd").and_then(Value::as_str) else {
        return Err("cwd is required".to_owned());
    };
    let path = std::path::Path::new(cwd);
    if !path.is_absolute() {
        return Err("cwd must be an absolute path".to_owned());
    }
    match std::fs::canonicalize(path) {
        Ok(real) if real.is_dir() => Ok(real),
        _ => Err("cwd is not an existing folder".to_owned()),
    }
}
