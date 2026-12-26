//! Saya extensions to the pinned protocol (continued from [`super::protocol`]).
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
//! - `forkSession {messageIds}` and `rewind {scopes, beforeFirst}`: `_saya/forkSession
//!   {sessionId, messageId?}` answers `{sessionId}` of a new session holding
//!   the conversation up to and including that message (`fork.rs`);
//!   `_saya/rewind {sessionId, messageId, scope, dryRun}` answers `{dryRun,
//!   turnsRemoved, files, skipped, commandsRan}` (`rewind.rs`). A message id
//!   is `msg-<n>`, `n` counting the session's recorded turns from one (`msg-0`
//!   is before the first, for a rewind): the answered prompt's `_meta.saya.messageId` and the replayed messages' `_meta`
//!   state it (`messages.rs`).
//! - `agentCapabilities._meta.saya.sessionSearch {minQueryChars, maxQueryChars,
//!   maxHits}` and `_saya/sessions/search {query, limit?}` answering `{hits
//!   [{sessionId, cwd, title?, updatedAt, snippet}], truncated, cancelled?}`:
//!   saved chats of every folder by their words (`search.rs`).
//! - `agentCapabilities._meta.saya.{skills, commands}.byFolder`, with
//!   `_saya/skills/list {cwd}` and `_saya/commands/list {cwd}`: what a session
//!   opened on that folder would list, with none opened (`skills.rs`).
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
//! - `mcp.signIn {version, seconds}` and `_saya/mcp/{signIn, cancelSignIn,
//!   signInAddress, signOut}`: signing in to a saved server
//!   (`mcp_sign_in.rs`).
//! - `sessionDetails.memory {file, choices, items [{id, text, scope}]}`,
//!   `_saya/memory/add {sessionId, text, everywhere?}` answering
//!   `{added, item}` and `_saya/memory/forget {sessionId, id}` answering
//!   `{forgotten}`: the choices in `MEMORY.md` (`memory.rs`).
//! - `clientCapabilities._meta.saya.insertText: true` lets the agent send
//!   `_saya/insertText {sessionId, text, language?, target?}` and read
//!   `{applied}`; the model's tool `insert_into_editor` exists only then
//!   (`editor.rs`).
//! - `_meta.saya.workspace {access, reason?}` on the results of `session/new`,
//!   `session/load` and `_saya/forkSession`, and on a `session_info_update`
//!   when it changes: `access` is `writable`, `read-only` or `none`; `reason`
//!   is plain words with no path, present unless writable (`session_run.rs`).
//! - `agentCapabilities._meta.saya.spending`, `_saya/spending/get {sessionId?}`
//!   and, to a client that states `clientCapabilities._meta.saya.spending:
//!   true`, `_saya/spending/notice`: what model calls cost and the person's
//!   limits on it, which `_saya/setup/plan` changes. A prompt a limit paused
//!   names it in `_meta.saya.stopped.spending` (`spending.rs`).
