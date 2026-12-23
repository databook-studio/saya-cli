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
//!   `cwd` (absolute, optional; absent or null lists every folder, leaving out
//!   sessions whose folder is gone, which `session/load` could not take) and
//!   `cursor` (never issued, so any cursor is `-32602`); result `sessions`
//!   `[{sessionId, cwd, title, updatedAt}]` (`updatedAt` ISO 8601 UTC,
//!   `title` the first question, one redacted line), newest first, at most
//!   50, no `nextCursor`. The records are the ones `saya --resume` lists,
//!   through the saved-session operations (a session pending deletion is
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
