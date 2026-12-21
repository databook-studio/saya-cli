//! Database extensions, built-in slash commands and what is not implemented
//! (continued from [`super::protocol`]).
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
