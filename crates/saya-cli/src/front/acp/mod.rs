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
    //!   `ask`, `accept-edits`, `read-only`; never `bypass`.
    //! - Errors: `-32700` parse, `-32600` invalid request, `-32601` method not
    //!   found, `-32602` invalid params, `-32603` internal. `-32000` is the
    //!   schema's "authentication required", so a prompt refused because one is
    //!   already running answers the server-defined `-32001`.
    //!
    //! Not implemented in v1 (each is optional on the client side or the
    //! agent side): `fs/*` and `terminal/*` delegation (edits go through
    //! Saya's guarded writes), `session/load`, `session/list`, `session/close`,
    //! `session/set_config_option`, plans, usage updates.
}

mod content;
mod front;
mod launch;
mod modes;
mod opening;
mod peer;
mod permission;
mod record;
mod requests;
mod schema;
mod server;
mod session;
mod tool_kind;
mod tool_report;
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
#[path = "permission_tests.rs"]
mod permission_tests;

#[cfg(test)]
#[path = "record_tests.rs"]
mod record_tests;

#[cfg(test)]
#[path = "server_tests.rs"]
mod server_tests;
