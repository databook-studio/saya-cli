//! `saya acp`: Saya as an agent for editors that speak the Agent Client
//! Protocol, over stdio.
//!
//! See [`protocol`] for the pinned schema. The wire is JSON-RPC 2.0, one JSON
//! object per line; stdout carries protocol frames and nothing else.

pub(crate) mod protocol {
    //! Pinned protocol (A1, 2026-12-09).
    //!
    //! Source: the Agent Client Protocol repository, release tag
    //! `schema-v1.36.1` (tag object `cb068cf50be4832de6bba3e0a0dd8d92946524d1`,
    //! tree `791a6153d3299e40d4e86e3a92e2e336c0ea7e77`), file
    //! `schema/v1/schema.json`; `schema/v1/meta.json` states `"version": 1`.
    //! This server speaks protocol version **1** only. A newer major
    //! (`schema/v2`) exists upstream and is not implemented; a client offering
    //! any version is answered `1`, and it disconnects if it cannot speak it.
    //!
    //! Field names used, all taken from that schema:
    //!
    //! - `initialize` params `protocolVersion` (uint16, required),
    //!   `clientCapabilities`, `clientInfo`. Result `protocolVersion`,
    //!   `agentCapabilities {loadSession, promptCapabilities {image, audio,
    //!   embeddedContext}, mcpCapabilities {http, sse}, sessionCapabilities}`,
    //!   `authMethods`, `agentInfo {name, title, version}`.
    //! - `session/new` params `cwd` (absolute) and `mcpServers` (both required
    //!   by the schema; a missing `mcpServers` is tolerated), result
    //!   `sessionId`. Client-supplied `mcpServers` are ignored: executable
    //!   configuration from a peer is never run.
    //! - `session/prompt` params `sessionId`, `prompt` (content blocks, `text`
    //!   handled), result `stopReason` in `end_turn`, `max_tokens`,
    //!   `max_turn_requests`, `refusal`, `cancelled`.
    //! - `session/update` notification params `sessionId`, `update` with the
    //!   discriminator `sessionUpdate`: `agent_message_chunk`,
    //!   `agent_thought_chunk` (content `{type: "text", text}`), `tool_call`
    //!   (`toolCallId`, `title`, `kind`, `status`, `content`, `locations`,
    //!   `rawInput`), `tool_call_update` (same keys, all but the id optional).
    //!   Tool kinds: `read edit delete move search execute think fetch
    //!   switch_mode other`; statuses: `pending in_progress completed failed`;
    //!   tool content `{type: "content", content}` or `{type: "diff", path,
    //!   oldText, newText}`.
    //! - `session/request_permission` (agent to client) params `sessionId`,
    //!   `toolCall` (a tool-call update: `toolCallId`, `title`, `kind`,
    //!   `status`, `content`), `options` (`optionId`, `name`, `kind` in
    //!   `allow_once allow_always reject_once reject_always`); result
    //!   `outcome` `{outcome: "selected", optionId}` or `{outcome: "cancelled"}`.
    //!   This server offers `allow_once`, `reject_once` and, only for a call
    //!   with a session grant, `allow_always` (read as "for this session").
    //! - `session/cancel` (notification) params `sessionId`: stops the prompt in
    //!   flight, which answers `stopReason: "cancelled"`; a question waiting on
    //!   the client is answered no. Content blocks: `text`; `resource_link`
    //!   (`uri`, `name`) for a file inside the session folder; `resource`
    //!   (`resource {uri, text}`, text only); `image` (`data`, `mimeType`);
    //!   `audio` is refused. `available_commands_update` carries
    //!   `availableCommands [{name, description}]`.
    //! - `session/set_mode` params `sessionId`, `modeId`; `session/new` result
    //!   `modes {currentModeId, availableModes [{id, name}]}`; the
    //!   `current_mode_update` update carries `currentModeId`. Modes offered:
    //!   `ask`, `accept-edits`, `read-only`, `plan`; `bypass` only with the user's `allow_bypass_in_editors`.
    //! - Errors: `-32700` parse, `-32600` invalid request, `-32601` method not
    //!   found, `-32602` invalid params, `-32603` internal, `-32002` resource not found (a session that is not
    //!   open). `-32000` is the
    //!   schema's "authentication required", so a prompt refused because one is
    //!   already running answers the server-defined `-32001`.
    //!
    //! Added in 0.5.8, all from the same pinned schema:
    //!
    //! - `session/list` (capability `sessionCapabilities.list: {}`): params
    //!   `cwd` (absolute, optional; the process's own folder when absent) and
    //!   `cursor` (never issued, so any cursor is `-32602`); result `sessions`
    //!   `[{sessionId, cwd, title, updatedAt}]` (`updatedAt` ISO 8601 UTC,
    //!   `title` the first question, one redacted line), newest first, at most
    //!   50, no `nextCursor`. The records are the ones `saya --resume` lists,
    //!   through the same listing operation (a session pending deletion is
    //!   not offered); `session/load` claims one through the tombstone and
    //!   lock gate.
    //! - `session/close` (capability `sessionCapabilities.close: {}`): cancels
    //!   any turn in flight, releases the run and the record's lock, drops the
    //!   session. Later requests to the id answer `-32002` (the schema's
    //!   "resource not found"), as does any request naming a session that is
    //!   not open.
    //! - `session/set_config_option` (params `sessionId`, `configId`, `value`;
    //!   result `configOptions`) and `configOptions` in the `session/new` and
    //!   `session/load` results, `select` options only: `mode` (category
    //!   `mode`, the three modes of `session/set_mode` and its rules) and
    //!   `model` (category `model`, the catalogue for the session's provider;
    //!   a model outside it is `-32602`). Any other `configId`, and a boolean
    //!   value, is `-32602` naming the option. A change is announced with
    //!   `config_option_update` (and `current_mode_update` for the mode).
    //! - `plan` updates (`entries [{content, priority, status}]`, priority
    //!   always `medium`, status `pending`, `in_progress` or `completed`),
    //!   sent each time the model writes its checklist.
    //! - `usage_update` (`used`, `size`): the provider-reported input tokens of
    //!   each answering request against the model's context window, sent only
    //!   when the window is known. No `cost`.
    //!
    //! Saya extensions (underscore-prefixed names and `_meta`, per the
    //! protocol's extensibility rules; see `docs/capabilities/editors.md`):
    //!
    //! - `agentCapabilities._meta.saya`: `contextAttach {maxItems,
    //!   maxItemBytes, maxTotalBytes}`, `insertText {targets, maxBytes}` and
    //!   `sessionDetails {maxInstructionFiles, maxSkills, maxDescriptionChars}`.
    //! - `session_info_update {title}`, once, after a session's first answered
    //!   prompt; the `session/prompt` result's `_meta.saya.turnUsage
    //!   {inputTokens, outputTokens, cost?}`, absent when nothing was reported
    //!   (`turn_usage.rs`); and `_saya/sessionDetails {sessionId}` answering
    //!   `{instructionFiles, skills, context, memory}` (`details.rs`).
    //! - `session/prompt` `_meta.saya.context`: `[{kind, label, text,
    //!   language?, source?}]`, bounded, rendered as untrusted blocks, never
    //!   recorded (`context.rs`).
    //! - `agentCapabilities._meta.saya.askUser {maxQuestionChars, maxOptions}`;
    //!   `clientCapabilities._meta.saya.askUser: true` lets the agent send
    //!   `_saya/askUser {sessionId, question, options [{label, description}],
    //!   allowFreeText}` and read `{answer}` or `{cancelled: true}`; the model's
    //!   tool `ask_user` exists only then (`asker.rs`).
    //! - `forkSession {messageIds}` and `rewind {scopes}`: `_saya/forkSession
    //!   {sessionId, messageId?}` answers `{sessionId}` of a new session holding
    //!   the conversation up to and including that message (`fork.rs`);
    //!   `_saya/rewind {sessionId, messageId, scope, dryRun}` answers `{dryRun,
    //!   turnsRemoved, files, skipped}` (`rewind.rs`). A message id is `msg-<n>`,
    //!   `n` counting the session's recorded turns from one: the answered
    //!   prompt's `_meta.saya.messageId` and the replayed messages' `_meta`
    //!   state it (`messages.rs`).
    //! - `_saya/grants/list {sessionId}` and `_saya/grants/remove {sessionId, id}`:
    //!   the session's and the folder's "always allow" rules; a grant is only
    //!   ever narrowed from here (`grants.rs`).
    //! - `_saya/childSession` notifications (`sessionId`, `parentSessionId`,
    //!   `childSessionId`, `title`, `status`, `summary?`): a helper as a
    //!   read-only child session, loadable with `session/load` and marked in
    //!   `session/list` by `_meta.saya.parentSessionId` (`children.rs`,
    //!   `child_load.rs`).
    //! - `_saya/jobs/list {sessionId}`, `_saya/jobs/output {jobId, offset?, limit?}`
    //!   and `_saya/jobs/stop {jobId}`: the root shell's background commands
    //!   (`jobs.rs`).
    //! - `sessionDetails.mcpServers [{name, status, tools, error?}]` and
    //!   `_saya/mcp/setEnabled {sessionId, name, enabled}`: the configured MCP
    //!   servers and a per-session switch (`mcp.rs`).
    //! - `sessionDetails.memory.items [{id, text}]` and `_saya/memory/forget
    //!   {sessionId, id}` answering `{forgotten}`: the folder's project
    //!   preferences (`details.rs`).
    //! - `clientCapabilities._meta.saya.insertText: true` lets the agent send
    //!   `_saya/insertText {sessionId, text, language?, target?}` and read
    //!   `{applied}`; the model's tool `insert_into_editor` exists only then
    //!   (`editor.rs`).
    //!
    //! Database extensions (the default build only; one module, `db/`, or
    //! `db_none.rs` without the `databases` feature):
    //!
    //! - `agentCapabilities._meta.saya`: `hostConnections {maxConnections,
    //!   kinds}` and `sqlEvents {maxRows, maxBytes}`.
    //! - `session/new` and `session/load` `_meta.saya.connections`: `[{name,
    //!   kind, ...profile fields}]`, at most 16; the host's set replaces the
    //!   user's profiles for that session; a secret is `{env|file|keyring}` or
    //!   an inline string held in memory only; refusals are `-32602` naming
    //!   the field (`db/connections.rs`). The result of those two requests then
    //!   carries `_meta.saya.connections: [{name, status: ready|failed,
    //!   error?}]` in the host's order.
    //! - `clientCapabilities._meta.saya.sqlEvents: true` adds
    //!   `_meta.saya.sql` `{queryId, connection, sql, status, columns, rows,
    //!   rowCount, truncated, elapsedMs, error?}` to the `tool_call_update` of
    //!   each `bounded_sql_query`: `running`, then `ok`, `error`, `refused` or
    //!   `cancelled` (`db/sql_events.rs`, `db/sql_wire.rs`).
    //!
    //! Built-in slash commands: a line that names none of the user's commands
    //! is parsed by the one slash parser. `/help /model /compact /clear /mode
    //! /usage /tasks /skills /connections` answer in an `agent_message_chunk`
    //! and end the prompt `end_turn`; `/init` and `/review` state an ordinary
    //! turn (`/review` held read-only). They are announced in
    //! `available_commands_update`. Every other command, an unknown one, and
    //! `/compact --new-session` are refused in words, never sent to the model.
    //! A built-in is refused with `-32001` while a prompt runs.
    //!
    //! Not implemented: `fs/*` and `terminal/*` delegation (edits go through
    //! Saya's guarded writes), `session/resume`, `session/delete`, additional
    //! directories, a system prompt override, boolean config options, `cost`
    //! in usage updates, `plan_update` and markdown plans.
}

mod asker;
mod builtin;
mod child_load;
mod children;
mod content;
mod context;
#[cfg_attr(feature = "databases", path = "db/mod.rs")]
#[cfg_attr(not(feature = "databases"), path = "db_none.rs")]
mod db;
mod details;
mod editor;
mod ending;
mod escalation;
mod fork;
mod front;
mod grants;
mod hooks;
mod jobs;
mod launch;
mod mcp;
mod messages;
mod modes;
mod opening;
mod options;
mod peer;
mod permission;
mod plan;
mod plan_approval;
mod record;
mod requests;
mod rewind;
mod schema;
mod server;
mod session;
mod session_open;
mod session_ops;
mod setup;
mod setup_catalog;
mod setup_check;
mod setup_cloud;
mod setup_local;
mod setup_models;
mod setup_plan_v2;
mod setup_settings;
mod setup_status;
mod sink;
mod tool_kind;
mod tool_report;
mod turn_usage;
mod updates;
mod wire;

pub(crate) use launch::serve_process;
#[allow(unused_imports)]
pub(crate) use server::Settings;

#[cfg(test)]
mod test_client;

#[cfg(test)]
#[path = "cancel_tests.rs"]
mod cancel_tests;

#[cfg(test)]
#[path = "content_tests.rs"]
mod content_tests;

#[cfg(test)]
mod fixture;

#[cfg(test)]
#[path = "session_content_tests.rs"]
mod session_content_tests;

#[cfg(test)]
#[path = "session_tests.rs"]
mod session_tests;

#[cfg(test)]
#[path = "details_tests.rs"]
mod details_tests;

#[cfg(test)]
#[path = "setup_tests.rs"]
mod setup_tests;

#[cfg(test)]
#[path = "setup_plan_tests.rs"]
mod setup_plan_tests;

#[cfg(test)]
#[path = "setup_probe_tests.rs"]
mod setup_probe_tests;

#[cfg(test)]
#[path = "setup_wire_tests.rs"]
mod setup_wire_tests;

#[cfg(test)]
#[path = "hooks_tests.rs"]
mod hooks_tests;

#[cfg(test)]
#[path = "session_title_tests.rs"]
mod session_title_tests;

#[cfg(test)]
#[path = "session_tool_tests.rs"]
mod session_tool_tests;

#[cfg(test)]
#[path = "tool_tests.rs"]
mod tool_tests;

#[cfg(test)]
#[path = "updates_tests.rs"]
mod updates_tests;

#[cfg(test)]
#[path = "wire_tests.rs"]
mod wire_tests;

#[cfg(test)]
#[path = "bypass_tests.rs"]
mod bypass_tests;

#[cfg(test)]
#[path = "setup_bypass_tests.rs"]
mod setup_bypass_tests;

#[cfg(test)]
#[path = "bypass_policy_tests.rs"]
mod bypass_policy_tests;
#[cfg(test)]
#[path = "permission_tests.rs"]
mod permission_tests;

#[cfg(test)]
#[path = "record_tests.rs"]
mod record_tests;

#[cfg(test)]
#[path = "server_tests.rs"]
mod server_tests;

#[cfg(test)]
#[path = "builtin_tests.rs"]
mod builtin_tests;

#[cfg(test)]
#[path = "config_option_tests.rs"]
mod config_option_tests;

#[cfg(test)]
#[path = "ask_user_tests.rs"]
mod ask_user_tests;

#[cfg(test)]
#[path = "fork_tests.rs"]
mod fork_tests;

#[cfg(test)]
#[path = "rewind_tests.rs"]
mod rewind_tests;

#[cfg(test)]
#[path = "plan_approval_tests.rs"]
mod plan_approval_tests;

#[cfg(test)]
#[path = "d1_transcript_tests.rs"]
mod d1_transcript_tests;

#[cfg(test)]
#[path = "children_tests.rs"]
mod children_tests;

#[cfg(test)]
#[path = "jobs_tests.rs"]
mod jobs_tests;

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod mcp_tests;

#[cfg(test)]
#[path = "grants_tests.rs"]
mod grants_tests;

#[cfg(test)]
#[path = "d2_transcript_tests.rs"]
mod d2_transcript_tests;
#[cfg(test)]
#[path = "f1_transcript_tests.rs"]
mod f1_transcript_tests;

#[cfg(test)]
#[path = "memory_tests.rs"]
mod memory_tests;

#[cfg(test)]
#[path = "effort_tests.rs"]
mod effort_tests;

#[cfg(test)]
#[path = "plan_usage_tests.rs"]
mod plan_usage_tests;

#[cfg(test)]
#[path = "session_close_tests.rs"]
mod session_close_tests;

#[cfg(test)]
#[path = "session_list_tests.rs"]
mod session_list_tests;

#[cfg(test)]
#[path = "context_tests.rs"]
mod context_tests;

#[cfg(test)]
#[path = "insert_tests.rs"]
mod insert_tests;

#[cfg(test)]
#[path = "decline_tests.rs"]
mod decline_tests;

#[cfg(test)]
#[path = "core_transcript_tests.rs"]
mod core_transcript_tests;
#[cfg(test)]
#[path = "transcript_tests.rs"]
mod transcript_tests;
