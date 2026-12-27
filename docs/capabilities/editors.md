# Editors

`saya acp` lets an editor use Saya as its agent. The editor starts the command, speaks the
[Agent Client Protocol](https://agentclientprotocol.com) (version 1) to it over standard input and
output, and shows what Saya says and does. It is the same agent as the terminal one: the same run,
the same tools, the same approvals and the same read-only database layer.

```bash
saya acp
```

Point the editor's agent setting at that command. The process reads one JSON-RPC message per line
on stdin and writes only protocol messages to stdout; diagnostics go to stderr, and it exits when
stdin closes. It never asks anything on the terminal: an ambiguous provider key, for instance,
is an error the editor shows, and `saya config doctor` says what is configured.

## What it does

- **Sessions.** `session/new` opens a session over an absolute folder, with the same workspace
  rules as the terminal (a home directory or filesystem root gets no workspace). Sessions are
  recorded like terminal sessions, so `session/load` takes one back, replaying its turns, and
  `saya --resume <id>` can open it too. A loaded session continues in a new run seeded with the
  recorded conversation. Up to four sessions are open per process.
- **Listing and closing.** `session/list` returns the sessions recorded for the folder the editor
  names, or for every folder when it names none, newest first, in pages of at most 50 (`nextCursor`,
  sent back as `cursor`, gives the next), each with its id,
  folder, a title (its first question) and the time of its last activity. Without a folder, a
  session whose folder no longer exists is left out, because it could not be loaded. They are the
  records `saya --resume` lists; one pending deletion is not offered, and loading one claims it
  through the same lock every surface uses. `session/close` cancels any turn in flight, releases
  the session's lock and drops its state; the id then answers as not found, and a closed session
  can be loaded again.
  A chat that changes between two pages moves to the top and is not listed again in that walk.
- **Deleting.** `session/delete {sessionId}` removes the chat: its record, checkpoints and saved
  state, its helpers' records, and the jobs of its run and writing workers. A chat open here is
  closed first. Forks, other chats, what `remember` saved and the files in the folder stay, as do
  the audit log's rows and a job another chat also links. Deleting a chat that is not there
  answers `{}`. It is refused with `-32002`, a sentence and `data.reason`: `running` while a turn,
  job or worker is at work in it, or `unappliedChanges` while a writing worker holds changes
  nobody applied; `_meta.saya.force: true` deletes those with it.
- **Model and mode as options.** A session offers two options, `mode` and `model`, which an editor
  can show as pickers and change with `session/set_config_option`. The mode has the three modes
  below and the same rules. The model is chosen from the catalogue for the session's provider (the
  list a bare `/model` prints); a name outside it is refused, and the next request uses the new
  model. Any other option is refused by name.
- **Plan and usage.** When the model writes its task list, the editor receives it as a plan. After
  each answering request the editor receives the tokens it reported against the model's context
  window, when that window is known.
- **Prompts.** Text, links to files in the folder, the editor's own unsaved buffers (embedded text
  resources), documents and images. A linked file is read like an `@path` mention: bounded, and a private
  path (an `.env`, a key) is refused. An embedded buffer is carried as text under the same bounds.
  A [document](#documents) is read to text. Images are accepted when the model accepts images, at most four, 3 MiB each; one over the bound
  refuses the whole prompt. One request line may be up to 20 MiB, stated as
  `agentCapabilities._meta.saya.maxRequestBytes`; a longer one is refused. The bound of one image is
  `agentCapabilities._meta.saya.maxImageBytes`. Audio is refused. A slash line that names one of your
  [own commands](../reference/slash-commands.md) expands to that command's prompt; the commands are
  also listed to the editor.
- **Streaming and tool calls.** The answer streams as it arrives. Each tool call is reported with a
  kind (read, search, edit, delete, execute, fetch or other), a one-line title, the file it names,
  and for an edit the diff. Output is redacted and bounded, and a denied or failed call is reported
  as failed.
- **Approvals.** A call that needs approval is put to the editor as a permission request with *Allow
  once*, *Reject* and, when the call has a session grant, *Allow for this session*. A saved
  project rule is never offered. Anything that is not a clear yes (a cancel, an error, a closed
  connection) is a no. Your `--deny` rules and the read-only SQL layer decide before any question
  is asked, so a denied command never reaches the editor.
- **What an approval states.** The request's `toolCall` says exactly what is being approved, for a
  worker's call as for the session's own. `title` is one line, at most 200 characters: the first
  line of the command or statement, or `Write path`, `Edit path`, `Delete path`, `GET url`; it says
  when lines or characters are left out. `content` is the change as a `diff`, or else the whole
  call as text (`in: <folder>` and `$ <command>`, `on: <connection>` and the statement, an MCP
  tool and its arguments). `rawInput` holds the arguments (`command` and `cwd` for a command; a
  command too long for it is cut and marked `truncated`). `kind` is `execute`, `edit`, `delete`,
  `read`, `fetch` or `other`. A command that runs in the sandbox has `sandbox: true` in `rawInput`,
  and its text says `runs in the sandbox: can change files in this project, no network`; its *Allow
  for this session* covers the sandbox only. Secrets are redacted in all of them. A worker's request names it in
  `_meta.saya.worker` and has a `toolCallId` of its own.
- **Modes.** `ask`, `accept-edits`, `read-only` and `plan`. `bypass` ("Bypass permissions") is
  offered only when your own user config says `[permissions] allow_bypass_in_editors = true`; see
  [Bypass permissions](#bypass-permissions). A switch never widens a session that is already narrower.
- **Cancel.** `session/cancel` stops the turn in flight, ends any permission request it was
  waiting on, and the prompt answers `cancelled`. The turn is still remembered (see
  [Stopped and failed turns](#stopped-and-failed-turns)).

## Searching saved chats

`_saya/sessions/search {query, limit?}` looks for `query` (2 to 100 characters, case ignored) in
the saved chats of every folder: what you said, what the agent answered and the title.

```json
{ "hits": [ { "sessionId": "<id>", "cwd": "/work/shop", "title": "Fix the parser",
              "updatedAt": "2026-12-23T10:00:00Z", "snippet": "…the parser drops quoted commas…" } ],
  "truncated": false }
```

Hits are newest first, at most `limit` (50 by default and at most). A snippet is at most 160
characters and redacted, and words redaction hides are not found. As in `session/list`, a chat whose
folder is gone is left out. One search reads at most 2000 records, 64 MiB and 2 seconds, and
`truncated` says a bound or the limit left chats unread. It runs beside open chats; a newer search
stops an older one, which answers with what it had and `cancelled: true`.
`agentCapabilities._meta.saya.sessionSearch` states the bounds.

## What `remember` saved

The completed `tool_call_update` of a `remember` call carries
`_meta.saya.memory: {id, scope, text, added}`, so a host can offer to forget exactly that line with
`_saya/memory/forget`. `scope` is `everywhere` or `project`; `added` is `false` when the line was
already held.

## A rejected call

When you reject a permission request, the model is told that you rejected the call and must not make
the same change another way unless you ask. A call a policy or a rule refuses, a cancelled request
and a client that cannot answer keep the policy's own words. The terminal does the same when you
answer no.

The call's last `tool_call_update` is `failed` with `_meta.saya.rejected: true`, and so is the step that
`session/load` replays, so that a host can say that you said no. A refusal by a rule, or a question nobody
answered, does not carry it.

## Models that cannot chat

When the provider's model list says what a model writes and text is not among it (an image or audio
model), the `model` option and `_saya/setup/models` mark it `chat: false` (in `_meta.saya` on an
option), and Saya's own `/model` list leaves it out. Nothing is guessed from a model's name, and a
list that does not say marks nothing.

## The context window

`windowTokens` in the session details, and the `usage_update` size, come from
`[ai] context_window_tokens` when you set it, else from Saya's table of models, else from the
provider's model list the session already read for the model option, so no request is added. A
routing suffix (`:floor`, `:nitro`, `:online`, `:exacto`) is looked past; `:free`, `:extended` and
model tags are not, because they can have another window. A window nothing states stays `null` (and
no `usage_update` is sent).

## Stopped and failed turns

A turn that was cancelled, paused, stopped on a limit or failed (a refused key, an unreachable
provider) is kept, so "try again" or "carry on" works, in the same session and after `session/load`,
a fork or a resume. The saved turn holds your message, what the agent had written, and `ended`: how
it ended (`cancelled`, `paused`, `limit` or `failed`), a short reason, and the files it changed
where Saya knows them (at most 20, then a count). The model is told the request was not finished,
so it neither reports it as done nor starts it again unasked. That note is composed for the model
and is not part of the agent's words.

`session/load` replays such a turn as your message, the agent's partial text when there is any, and
one `session_info_update` whose `_meta.saya` holds the turn's `messageId` and `ended`:

```json
{ "sessionUpdate": "session_info_update",
  "_meta": { "saya": { "messageId": "msg-2",
    "ended": { "how": "cancelled", "reason": "", "files": ["cart.py"], "moreFiles": 0 } } } }
```

A host can show "Stopped" from it, and one that ignores it sees the message and the partial text.

An automatic review that is cancelled or fails after your request was answered leaves the request
recorded as answered; a cancel during it still makes the prompt answer `cancelled`.

## Steps of a reopened chat

The saved turn also holds what the turn did, as your editor was shown it, and `session/load`
replays it as `tool_call` updates between your message and the agent's answer:

```json
{ "sessionUpdate": "tool_call", "toolCallId": "call-3", "title": "Run cargo test",
  "kind": "execute", "status": "completed", "locations": [],
  "_meta": { "saya": { "messageId": "msg-2", "replayed": true, "command": "cargo test" } } }
```

A step keeps the call's id, kind, title, status (`completed` or `failed`; a call the turn never
finished is `failed`), the file it named, `linesAdded` and `linesRemoved` for a file change, and for a
shell step the `command` as the approval showed it, redacted and cut at 512 characters. It never
keeps arguments, output, file contents, SQL or diffs, so the title of a query, search or fetch is
shorter than the live one. A turn keeps its newest 100 steps and a record at most 256 KiB of them;
the oldest go first, and the first replayed step of a turn that lost some says how many in
`_meta.saya.stepsDropped`.

## When the provider fails

A failed prompt answers with an error whose `message` is one plain sentence with the next step, and
whose `data.reason` is a code a program can read. Neither carries anything the provider sent.

| `data.reason` | When |
| --- | --- |
| `key_rejected` | the provider rejected the API key (401) |
| `no_credit` | no credit left with the provider (402) |
| `access_denied` | the key may not use this (403) |
| `model_unavailable` | the model is not there (404) |
| `context_too_long` | the conversation is too long for the model (413, or a 400 that says so) |
| `rate_limited` | still rate limited after every retry (429) |
| `provider_error` | the provider kept failing (5xx) |
| `request_rejected` | any other refusal |
| `unreachable` | the provider could not be reached |

`data` is absent for a failure that is none of these.

Before every wait for another attempt, one `agent_thought_chunk` carries one whole line, at most
200 characters, ending in a newline:

```
<plain reason>; trying again in <N> s (<x> of <y>)
the provider is rate limiting; trying again in 8 s (2 of 8)
```

The reason is `the provider is rate limiting`, `the provider had an error`,
`the connection to the provider failed` or `the reply was interrupted`. `N` is whole seconds, at
least 1. When the reply was interrupted, the text already streamed for that attempt is said again.
The count starts over when a whole turn is retried after the transport's own retries. A
`session/cancel` ends the wait at once. The terminal shows the same line and sentences.

## What it leaves to Saya

File reads and writes are not delegated to the editor: Saya writes through its guarded file tools,
which keep the read witness, the rewind record and the commit journal. The editor shows the diff
and reloads the file. Terminal delegation is not used either.

Servers an editor lists in `session/new` (`mcpServers`) are ignored: they are commands supplied by
another program. Saya's own `[mcp_servers]` configuration applies as usual.

## Limits

Lines up to 1 MiB, prompts up to 256 KiB, 256 queued outgoing messages, 50 listed sessions.

While a chat compacts, clears, changes its model or writes its record, requests that only read it
(jobs, grants, session details, the team list, MCP servers) are answered as usual. A request that
would change it is answered with a "busy" error, and so are `_saya/team/control`, `review` and
`apply`: ask again when the operation has answered. Every request gets an answer; one that fails
inside the engine gets an internal error (`-32603`) and the other chats carry on.

## Slash commands

A line that starts with `/` and names one of your [own commands](../reference/slash-commands.md)
expands to that command's prompt. `/<skill> [words]` runs that [skill](skills.md) as an ordinary
turn. A line that starts with a path is an ordinary message. Otherwise it is a built-in, and the ones that need no terminal
run in the editor, answering as a message and ending the prompt without a request to the model:

| Command | What it does |
| --- | --- |
| `/help` | The command list, and which run here |
| `/model [name]` | List the catalogue, or switch to a model in it |
| `/compact` | Summarise older turns now (`--new-session` is refused: the session id stays) |
| `/clear` | Forget the conversation |
| `/mode [mode]` | Show the mode, or switch among `ask`, `accept-edits`, `read-only`, `plan` (and `bypass` when allowed) |
| `/usage` | The session's token and cost figures |
| `/tasks`, `/skills`, `/connections` | The task list, the loaded skills, the configured connections |
| `/init`, `/review` | Run as an ordinary turn (`/review` read-only) |

A built-in sent together with resource links, buffers or images still runs, and the answer begins by
saying the attachments were not used. A command of your own carries them into its turn.

They are listed to the editor with your own commands. The session's skills are listed after them in
`available_commands_update`, each marked `"_meta": { "saya": { "kind": "skill" } }`. Every other built-in, a command that does
not exist, and any built-in while a prompt is running is refused with a message that says so; none
is sent to the model as text. Switching the model or the mode here is the same operation as the
option, so the same rules apply.

## Saya extensions

Hosts that want more than the standard protocol (a notebook, a SQL editor, a results grid) can use
Saya's extensions. They follow the protocol's own conventions: methods start with `_saya/`, the
capability flags live in `_meta` of `initialize`, and Saya never calls an extension the client did
not advertise. A host that uses none of them sees no change, and its requests are byte-for-byte what
they were.

`initialize` answers the agent's side in `agentCapabilities._meta.saya`:

```json
{ "documents": { "types": ["application/pdf", "..."], "maxBytes": 10485760, "maxPages": 300,
    "maxDocuments": 4 },
  "contextAttach": { "maxItems": 8, "maxItemBytes": 16384, "maxTotalBytes": 65536 },
  "insertText": { "targets": ["cursor", "newCell"], "maxBytes": 65536 },
  "hostConnections": { "maxConnections": 16,
    "kinds": ["postgresql", "mysql", "sqlite", "snowflake", "clickhouse", "bigquery"] },
  "sqlEvents": { "maxRows": 50, "maxBytes": 262144 },
  "sessionDetails": { "maxInstructionFiles": 64, "maxSkills": 256, "maxDescriptionChars": 200,
    "maxMemoryItems": 50, "maxMemoryTextChars": 200 },
  "memory": { "add": true, "forget": true, "scopes": ["everywhere", "project"] },
  "instructions": { "maxBytes": 16384 },
  "skills": { "maxSkills": 50, "byFolder": true },
  "commands": { "byFolder": true },
  "askUser": { "maxQuestionChars": 1000, "maxOptions": 6 },
  "reminders": { "version": 1 },
  "forkSession": { "messageIds": "msg-<n>" },
  "rewind": { "scopes": ["conversation", "files", "both"], "beforeFirst": "msg-0" },
  "childSessions": { "maxChildren": 64 },
  "team": { "version": 2, "maxBackground": 3, "maxMessages": 32, "maxMessageBytes": 2048 },
  "jobs": { "maxOutputBytes": 65536, "maxJobs": 12, "maxCommandChars": 200 },
  "grants": { "maxGrants": 192 },
  "mcp": { "maxServers": 32, "maxErrorChars": 200,
           "config": { "version": 1, "maxConfigured": 8, "testSeconds": 60,
                       "cancelTest": true },
           "signIn": { "version": 1, "seconds": 300 } },
  "setup": { "maxModels": 24, "maxProblems": 8, "maxPlans": 4, "probeSeconds": 20 },
  "hooks": { "maxHooks": 50, "maxCommandChars": 200 } }
```

`hostConnections` and `sqlEvents` are database extensions: they exist only in the default build,
and a build made with `--no-default-features` neither advertises nor reads them.

### Session titles, turn usage and session details

Three things a host shows next to a conversation. None reaches the model.

The session's title is sent after its first answered prompt, as the standard
`session_info_update` (the same words `session/list` shows: the first question, one redacted line,
cut at a word with an ellipsis past 80 characters):

```json
{ "sessionUpdate": "session_info_update", "title": "tidy the parser" }
```

A host that states `clientCapabilities._meta.saya.generateTitles: true` also gets a written one.
After the first answered prompt Saya sends one small request, on the summary model (`[ai.roles]
side`, else `[ai] small_model`, else the chat's model), with the first message and answer, redacted
and cut. It asks for 3 to 7 words in the message's language, at most 60 characters. It runs beside
the chat, is tried once, ends with the session and never delays or fails a prompt; its tokens are
counted in `/usage`. The title is saved, a second `session_info_update` sends it, and `session/list`
shows it. A worker's session is named without a model call, by the first sentence of its task
without an opening such as "In the workspace checkout at <path>,". A host that does not ask sends
exactly the requests it sent before.

The `session/prompt` result carries what the provider reported for that prompt's answering calls,
summed. It is absent when the provider reported nothing, and `cost` (US dollars) only when it
reported one:

```json
{ "stopReason": "end_turn",
  "_meta": { "saya": { "turnUsage": { "inputTokens": 10, "outputTokens": 5,
    "cost": { "amount": 0.0021, "currency": "USD" } } } } }
```

`_saya/sessionDetails {sessionId}` answers what the open session loaded. An unknown id is `-32002`,
a missing one `-32602`:

```json
{ "instructionFiles": [{ "path": "AGENTS.md", "bytes": 10 }],
  "skills": [{ "name": "tidy", "description": "Tidies a parser" }],
  "context": { "windowTokens": 128000, "usedTokens": 10,
    "parts": [{ "kind": "instructions", "tokens": 3, "estimated": true }] },
  "memory": { "enabled": false, "mode": "off", "choices": true,
    "file": "/Users/me/Library/Application Support/saya/MEMORY.md",
    "items": [{ "id": "pp-1a2b...", "text": "Prefer tabs.", "scope": "project" }] } }
```

`memory.choices` says whether chats read and write [`MEMORY.md`](memory.md) (`[memory] choices`),
and `memory.file` is its absolute path. `memory.enabled` and `memory.mode` describe database
knowledge. `memory.items` lists the choices that apply to the session's folder, the `everywhere`
ones first and then the `project` ones, at most 50, each text cut at 200 characters.

`_saya/memory/add {sessionId, text, everywhere?}` adds one, for the folder's project unless
`everywhere` is true, and answers `{ "added": true, "item": {id, text, scope} }` (`added` is false
when it was already there). Refused text, a full section, or no project folder without
`everywhere` is `-32602`; a file that cannot be read or written is `-32603`.
`_saya/memory/forget {sessionId, id}` withdraws one of either scope and answers
`{ "forgotten": true }`, or `false` when there was none; an id that is not a memory id is `-32602`.

The model's `remember` tool, offered once the user has typed something lasting, shows as a tool
call whose content reads "Remembered: …".

`usedTokens` is the last input size the provider reported and is absent until one has; `context` is
`null` when the model's window is not known. `parts` are rough estimates (four bytes to a token) of
`instructions`, `skills` and `messages`, each labelled `estimated: true`; a part with nothing in it
is left out, and the system prompt, tools and memory are not itemised because the engine does not
measure them. Lists are cut at 64 files and 256 skills, and descriptions at 200 characters.

### Skills

`_saya/skills/list {sessionId}` lists the [skills](skills.md) the session loaded and what its loader
skipped. It reads only.

A host that shows a new chat before it has opened a session asks by folder instead, with `{cwd}` (an
absolute path to an existing folder): `_saya/skills/list {cwd}` answers the same shape, and
`_saya/commands/list {cwd}` answers `{ "availableCommands": [...] }`, the list
`available_commands_update` would carry for a session opened there. The folder is read under the same
trust rules as a session's, and no session is created and nothing is run or fetched.

```json
{ "skills": [{ "name": "tidy", "description": "Tidies a parser", "scope": "project",
    "path": "/work/repo/.saya/skills/tidy/SKILL.md" }],
  "skipped": [{ "path": "/work/repo/.saya/skills/old/SKILL.md", "reason": "..." }] }
```

`scope` is `user` or `project`. A skill from an installed package also carries `package`
(`name@commit`), and is `project` when the repository asked for it. A skipped entry that is not one
file (a directory that could not be read, the 50-skill limit) has no `path`.

### Standing instructions

Your personal instructions are `instructions.md` in your config folder; every session reads it each
turn. No project file (`AGENTS.md`, `CLAUDE.md`) is read or written here.

`_saya/instructions/get` answers:

```json
{ "file": "/home/me/.config/saya/instructions.md", "text": "Prefer tabs.\n",
  "digest": "<sha-256 of the file>", "maxBytes": 16384, "enabled": true }
```

`text` is empty when there is no file. `enabled` is `false` when `[instructions] personal = false`
keeps it out of requests.

`_saya/instructions/set {text, expectedDigest}` replaces the file and answers as `get` does;
`expectedDigest` is the `digest` you read. An empty `text` removes the file. It is written beside
itself, private to you, and renamed into place. It is refused with `-32602`, leaving the file as it
was, when the digest is stale, the text is over `maxBytes` or looks like it holds a secret, or the
file is a symbolic link or not a regular file.

### Workspace access

Chats of one `saya acp` process share a folder: each may write it, and closing one leaves the others
as they are. A folder another SAYA process holds, or one a job of another chat is working in, is read
only. The results of `session/new`, `session/load` and `_saya/forkSession` say which:

```json
{ "sessionId": "...", "_meta": { "saya": { "workspace": { "access": "writable" } } } }
```

`access` is `writable`, `read-only` or `none` (the folder cannot be a workspace, so no file or shell
tool is offered). `reason`, plain words with no path, is present unless the access is `writable`. When
a later change to the session moves the access, a `session_info_update` carries the same
`_meta.saya.workspace`. A `session/load` of a child session states none.

Two chats writing one folder do not silently overwrite each other: a whole-file `write` over a file that
changed since the chat read it is refused, and an `edit` is refused when the text it replaces changed
(otherwise it applies to the current file, keeping the other change, and says so). A rewind skips a
file it did not leave that way.

### Documents

A client sends a document as a standard embedded `resource` block with a `blob` (base64), of one of
the types `initialize` states in `agentCapabilities._meta.saya.documents`:

```json
{ "type": "resource", "resource": { "uri": "attachment:report.pdf",
  "mimeType": "application/pdf", "blob": "JVBERi0x..." } }
```

The name is what follows `attachment:`, or the last part of any other address; nothing is opened by
it. `maxBytes` and `maxPages` bound one document and `maxDocuments` one prompt; all of a prompt fits
one request line (`maxRequestBytes`). A type that is not listed is refused; for the
older Office types the refusal says what to do. What a document is is told by its bytes.

Saya reads the text in a process of its own before the turn starts. `session/cancel` stops the read,
and the prompt answers `cancelled`. A document that cannot be read refuses the whole prompt, names
the file and leaves the session free:

```json
{ "code": -32602, "message": "report.pdf: this document is password protected" }
```

The prompt's result says what was read, and which pages went to the model at once:

```json
{ "stopReason": "end_turn",
  "_meta": { "saya": { "documents": [ { "name": "report.pdf", "unit": "page", "pages": 40, "firstPage": 1,
    "lastPage": 9, "notes": ["page 4: 12 letters could not be read"] } ] } } }
```

`name` is the name as it was sent. `unit` says what `pages`, `firstPage` and `lastPage` count: `page`
in a PDF, `slide` in a presentation, `part` in a text or a workbook, which have no pages of their own.
A client that shows the numbers should use that word. `notes` holds at most 20 sentences to show a person, and is empty
when nothing is known to be missing. A document in the folder that a `resource_link` names is read the same way and listed
too, except that one that cannot be read is said in the answer and does not refuse the prompt.

While the session holds a document, the model has one more tool, `read_attachment`, last in the
list. Requests of a session without one are unchanged. The text is held in memory until the session
closes and is written nowhere; the recorded message keeps a line with the name and the number of
pages, so a loaded session has to be given the document again. A replayed `user_message_chunk` leaves
that line out and names the documents in its `_meta.saya.documents` (`name`, `unit`, `pages`). What is read, refused and told is
described in [Attaching a document](../using/attachments.md).

### Attach context to a prompt

Put an array in `_meta.saya.context` of `session/prompt`. Each item is
`{ "kind": "cell" | "selection" | "table" | "text", "label": "...", "text": "...",
"language"?: "...", "source"?: "..." }`.

- The model reads each item as a labelled block of **untrusted data** ahead of the question, after
  secret-shaped values are redacted. Instructions inside it are not the user's, and an `@path`
  inside it is not a file mention.
- At most 8 items. A ninth, an unknown `kind`, a missing `label` or `text`, or a context that is
  not an array refuses the prompt (`-32602`) and nothing is sent.
- `text` is cut at 16 KiB per item and the rendered items at 64 KiB together. A cut carries the
  block's own truncation marker; an item with no room left is replaced by a block that says it was
  not attached. Labels, sources and languages are shortened to one line.
- Context belongs to that prompt. It is not saved in the session record, so `session/load` does not
  replay it. A built-in slash line such as `/help` runs no model and carries none.

### Insert text into the editor

A client that can put text in its editor says so in `initialize`:
`clientCapabilities._meta.saya.insertText: true` (only a literal `true` counts). Sessions it opens
then give the model one more tool, `insert_into_editor` (`text`, `language`, `target`), listed after
every other tool. Without the flag the tool does not exist.

A call becomes a request to the client:

```json
{ "method": "_saya/insertText",
  "params": { "sessionId": "...", "text": "SELECT 1", "language": "sql", "target": "newCell" } }
```

`target` is `cursor` (the default) or `newCell`; `language` is left out when the model gave none.
The client answers `{ "applied": true }` or `{ "applied": false }`. The host decides: a `false`
tells the model the editor declined and nothing changed. An error answer, an answer that does not
say, no answer within 60 seconds, or a cancelled turn is reported to the model as a failed call.
The tool call the host shows settles with the real outcome: completed ("inserted into the editor") when applied, failed ("the editor declined to insert the text") when declined, failed with the reason on an error. Text is at most 64 KiB. Inserting runs nothing and writes no file, so it asks no approval and never
reaches the read-only SQL layer; `[tools] allow` can still leave the tool out.

### Ask the user

A client that can show a question says so: `clientCapabilities._meta.saya.askUser: true`. Sessions
it opens then give the model one more tool, `ask_user`, listed after every other tool (after
`insert_into_editor` when both are offered). A call becomes a request to the client:

```json
{ "method": "_saya/askUser",
  "params": { "sessionId": "...", "question": "Which color?",
    "options": [{ "label": "Blue", "description": "calm" }], "allowFreeText": true } }
```

The question is at most 1000 characters and there are at most six options; a call over either bound
fails before anything is sent. The client answers `{ "answer": "Blue" }` (a label or the person's own
words) or `{ "cancelled": true }`; the model reads the words, or that the user cancelled. An error
answer or a malformed one is a failed call, a question left unanswered for 15 minutes times out, and
cancelling the turn cancels the wait. Asking runs nothing and grants nothing.

### Reminders (`reminders` version 1)

`agentCapabilities._meta.saya.reminders` is `{ "version": 1 }`. An app that keeps reminders says so
with `clientCapabilities._meta.saya.reminders: true` (a literal `true`). Sessions it opens then give
the model one more tool, `reminder`, listed after every other tool. Without the flag the tool does
not exist and requests are unchanged; an app whose user turned reminders off leaves the flag out.
Helpers and team workers, the terminal interface and headless runs never have it.

```json
{ "method": "_saya/reminder",
  "params": { "sessionId": "...", "action": "set", "text": "Stand up",
    "at": "2026-12-25T09:30", "repeat": "weekdays" } }
{ "result": { "now": "2026-12-25T09:00",
    "reminder": { "id": "r1", "text": "Stand up", "kind": "reminder",
      "nextAt": "2026-12-25T09:30:00", "repeat": "weekdays" } } }
```

| `action` | parameters | answer |
| --- | --- | --- |
| `set` | `text`, and exactly one of `inSeconds` or `at`; `repeat` with `at` | `{ "reminder": R, "now": ... }` |
| `list` | none | `{ "reminders": [R], "now": ... }` |
| `cancel` | `id` | `{ "cancelled": true }` or `false` |

Any action can be answered `{ "refused": "<one plain sentence>" }`, which the model reads.

- `text` is 1 to 200 characters and may be left out of a timer. `inSeconds` is a whole number from 5
  to 86400. `at` is a local time, `YYYY-MM-DDTHH:MM`, with no offset. `repeat` is `daily`,
  `weekdays`, `weekly` or `monthly`. A call outside these bounds fails before anything is sent.
- `R` is `{ "id", "text", "kind": "timer"|"reminder", "nextAt", "repeat"? }`, with `id` at most 64
  characters and `nextAt` as `YYYY-MM-DDTHH:MM:SS`. A list holds at most 50.
- `now` is the app's local time and is how the model learns it, so it belongs in every `set` and
  `list` answer. Saya keeps no reminders and states no time of its own.
- The answer is checked on the way back: only the fields above reach the model, text is reduced to
  one plain line, and it is labelled as stored data rather than instructions. An answer out of shape
  or bound, an error, or no answer within 30 seconds is a failed call; cancelling the turn cancels
  the wait.

Setting a reminder changes no file and runs nothing, so it asks no approval in any mode, read-only
and plan included. A `[tools] allow` list governs it: a list that does not name `reminder` leaves
the tool out.

A `shell` call whose command ends with a non-zero exit, times out or is stopped settles as
`failed`, and its content ends with how (`exit code 2`, `timed out`). Exit 1 of a search or compare
command (`grep`, `rg`, `diff`, `test`, `[`) is an answer, so that call settles `completed` and still
says `exit code 1`. A command moved to the background is `completed` and says it is still running.

A turn that a progress or budget guard pauses ends `end_turn` with one plain sentence and
`_meta.saya.stopped.reason`: `noProgress`, `repeating`, `wallClock`, `cost` or `limit`. A pause on a
spending limit also has `stopped.spending`; see [Spending limits](#spending-limits-spending-version-1).

### Plan mode and plan approval

`plan` is a fourth mode, listed after `ask`, `accept-edits` and `read-only` (`session/set_mode`, the
`mode` option and `/mode plan` all take it). The run is read-only while it is on. When a turn ends
in plan mode, its answer is the plan, and the host receives it as a `session/request_permission`
whose tool call is titled "Approve plan" (kind `switch_mode`) with two options, `approve_plan`
("Approve plan") and `keep_planning` ("Keep planning"). Approving leaves plan mode for the mode the
session came from (a `current_mode_update` and a `config_option_update` follow); keeping it, a cancel,
an error or any other answer stays in plan mode.

An approved plan is carried out at once, inside the same `session/prompt`: after the mode updates
the answer goes on with a turn of its own, in the restored mode, so its calls ask what that mode
asks and `session/cancel` stops it. The chat records it as `[Plan approved]`, not as typed words; the
prompt's `messageId` is that turn's and its usage counts both. A mode changed by hand runs nothing.
`initialize` says so as `agentCapabilities._meta.saya.planApproval: {"version": 1, "continues":
true}`: a client that sees it sends nothing of its own to start the work.

On replay a `user_message_chunk` the person did not type carries `_meta.saya.kind`: `planApproved`,
or `review` for the prompt `/review` sends. The answer to a `/review` prompt carries the same
`_meta.saya.kind`. In `available_commands_update`, `_meta.saya.needs` says what a command cannot run
without: `git` (a Git folder: `review`, `commit`, `pr`) or `folder` (a project folder: `init`). Saya's plan mode has no separate "plan finished"
signal, so the handoff is the end of a turn.

### Model picker (`modelPicker` version 1)

`agentCapabilities._meta.saya.modelPicker` is `{ "version": 1 }`. The `model` option lists the current
model first, then the session provider's own live model list (at most 100 entries; the list is asked
for in the background when the session opens or its provider changes, kept ten minutes, and a
`config_option_update` follows when it arrives). When the provider has no listing, or it cannot be
read, the catalogue is the list. A row may carry `_meta.saya` with `contextWindow`, `reasoning`,
`priceIn` and `priceOut` (USD per million tokens), only for the facts the listing or the catalogue
states. `session/set_config_option` accepts any model the option offers.

A `profile` option (category `model`) appears when at least one `[[ai.endpoints]]` profile is usable.
Its current value is the profile serving the active phase (`default` when none); choosing one is the
same per-chat override as `_saya/session/setPhaseModel` for the active phase, announced with
`phaseModel` reason `override`, and `default` goes back to the configured role.

### Bypass permissions

Off by default. `[permissions] allow_bypass_in_editors = true` in your **user** `config.toml` (the
key is separate from the terminal's `allow_bypass`) makes the `modes` of a session list a fifth
mode, `{ "id": "bypass", "name": "Bypass permissions", "_meta": { "saya": { "dangerous": true } } }`,
and makes `session/set_mode`, the `mode` option and `/mode bypass` accept it. Without the key
`bypass` is never listed and is refused with `-32602`. A project's `.saya/config.toml`, the
environment, a command-line flag and a peer cannot turn the key on (even with
`--trust-project-config`); `saya config doctor` reports it on an `editor bypass:` line.
`agentCapabilities._meta.saya.bypass` is `{ "allowed": true | false }`.

Bypass is the terminal's bypass posture: edits and commands run without a permission request. It
does not lift your deny rules, the file privacy rules, the read-only SQL layer or any request
budget, and applying a worker's changes is still put to you. Team workers started in a bypass chat
follow the chat's mode, as the terminal's helpers do. Every switch into bypass is announced with a
`current_mode_update`. The mode belongs to the chat: a new chat, and a resumed one, starts in `ask`.

`_saya/setup/settings` answers `allowBypassInEditors { value, layer, editable }` beside `values`
(the layer is `default` or `user`; it is always editable), and `_saya/setup/plan` accepts
`settings.allowBypassInEditors: true | false`, planned, reviewed and applied like any other user
setting (the change row's path is `permissions.allow_bypass_in_editors`).
`memoryChoices` and `settings.memoryChoices` do the same for `[memory] choices`
(path `memory.choices`).

### Reasoning effort

For a model the catalogue says exposes a reasoning-effort control (the OpenAI reasoning models
today), or whose provider listing says it supports reasoning (OpenRouter's `supported_parameters`), a
session offers a config option, `effort` (category `thought_level`), with the values
`adaptive`, `low`, `medium` and `high`, starting at the configured `[ai] reasoning_effort`.
`session/set_config_option` changes it for that session and the next request carries it (on OpenRouter
as `reasoning: {effort}`). The option is offered or withdrawn when the model changes. For any
other model the option is absent and setting it is `-32602`.

### Message ids, fork and rewind

A turn (a question and its answer) is named `msg-<n>`, `n` counting the session's recorded turns
from one, stopped and failed turns included. A `session/prompt` that answers with a result states
the id of the turn it recorded in `_meta.saya.messageId`, and the messages a `session/load` replays
carry theirs in each update's `_meta.saya.messageId`. A prompt that answers with an error states the
id of the turn it recorded in `error.data.messageId`.

`_saya/forkSession {sessionId, messageId?}` answers `{ "sessionId": "<new>", "configOptions": [...] }`:
a new session in the same folder holding the conversation up to and including that message (all of
it without one), opened like a loaded session. The original is untouched. An id naming no turn is
`-32602`, a running prompt is `-32001`, and the open-session limit applies.

`_saya/rewind {sessionId, messageId, scope, dryRun}` puts the session back to the end of a message.
`messageId` may also be `msg-0`, the state before the first message (advertised as
`rewind.beforeFirst`). `scope` is `conversation` (the later turns are dropped and the run reopens on
what is left, the same session id), `files` (the files the agent edited go back to what they held at
the end of that message) or `both` (files first; the conversation is cut only if that was not
refused). It answers:

```json
{ "dryRun": true, "turnsRemoved": 1, "files": ["out.txt"], "skipped": [], "commandsRan": false }
```

A dry run changes nothing, and `files` are the files the real run puts back: those whose content
differs from what stood at that message. `skipped` names files that differ and are left alone, because
something else changed them since or their earlier content was not kept. `commandsRan` is true when a
shell command ran after that message: what a command changed is not undone, so a host can warn.

Messages that edited nothing are handled like any other, and the rewind reaches back across
`session/load`, an earlier rewind and a rolled-over run. If a checkpoint could not be taken (a file
too large or unreadable), a files rewind to a message whose state is unknown is refused, dry run
included, and `both` leaves the conversation as it is. The files scope is also refused in words when the
session's checkpoints do not cover the message, for instance a message from a fork's parent or one
checkpointed by the terminal or an earlier version, which record no message. A running prompt is
`-32001`.

### Permission rules

`_saya/grants/list {sessionId}` answers what the session may already do without asking, as
`/permissions` shows it: the "allow for this session" answers given in this session, and the
folder's saved "always allow" rules.

```json
{ "grants": [
  { "id": "session:shell:mkdir", "scope": "session", "rule": "shell:mkdir", "calls": 2 },
  { "id": "folder:cargo test", "scope": "folder", "rule": "cargo test",
    "savedAt": "2026-12-04T10:00:00Z", "savedInSession": "..." } ] }
```

At most 128 session grants and 64 folder rules, each rule one line cut at 200 characters. A
`diagnostics` array appears only when a saved rule was refused on load. `_saya/grants/remove
{sessionId, id}` takes an id exactly as listed and answers `{ "removed": true, "effective": "now" }`
for a session grant (the next call under it asks again) or `{ "removed": true, "effective": "next
sessions" }` for a folder rule (a session already running keeps the rules it loaded, as in the CLI).
`removed` is `false` when there was none. This is the only change a host can make: a grant is never
created or widened here, and an id that is not `session:` or `folder:` with an offerable prefix is
`-32602`.

### Child sessions

When the model starts a helper (the `helpers` tool), the helper is a session of its own under the one
that started it, for a host to nest beneath it. The parent announces each one with a notification:

```json
{ "method": "_saya/childSession",
  "params": { "sessionId": "<parent>", "parentSessionId": "<parent>",
              "childSessionId": "<child>", "title": "look around",
              "status": "running" } }
```

`status` is `running`, then `done`, `failed` or `cancelled`, the last three with a `summary` (what the
helper reported, one line cut at 1000 characters). `title` is the helper's description, at most 80
characters. A turn that ends while a helper is still open ends it: `cancelled` when the host
cancelled the turn, `failed` otherwise; cancelling the parent's turn stops the helper itself. A helper
that a spending limit stopped is `failed` with `stopped`, the object a paused prompt answers
([Spending limits](#spending-limits-spending-version-1)). At most
64 children are made per session; past that helpers still run and are not announced.

Every announcement also carries, for each new child: `background` (it outlives the call that started
it), `label` (the same text as `title`), `profile`, `provider` and `model` (what it runs on), `agentType`,
`skills` (names) and `allowWrite`. A helper on the job's own route names the profile `orchestrator`.
A host that does not know these keys ignores them.

A child's transcript is one turn, the assignment the model gave and the helper's report, saved when
the helper starts (so it can be read while it works) and again when it ends. A helper's own tool
calls are not part of it. `session/load` of a child id replays that turn and answers a result with
`_meta.saya: { "readOnly": true, "parentSessionId": "<parent>" }`; the session has no run, so
`session/prompt`, `session/set_mode` and the other requests that act on a session are `-32602` and
say so, naming the parent, and `session/close` forgets it. `session/list` marks a child row with
`_meta.saya.parentSessionId`; every other row has no `_meta`. The row, and the answer of `session/load`,
also carry what the record keeps of the helper: `description`, `status` (`done`, `failed`, `cancelled`,
or `running` while this engine runs it; one whose engine ended first reads `failed`) and `stopped` as
above. A record written by an older version has none of the three.
The parent's own `helpers` call is `failed`, not `completed`, when a helper it waited for did not
finish. The record is kept like any session's
(`saya --resume` lists it, read-only).

### Teams

`agentCapabilities._meta.saya.team = { "version": 2, "maxBackground": <n>, "maxMessages": 32,
"maxMessageBytes": 2048 }` says the session runs background workers and the team surface below;
without it, hide any team surface. `maxBackground` is the cap on workers running at once: the
resolved `[agents] max_background`, counted with `[agents] max_children`, as the process's own
configuration reads it (a launch past it is refused in a sentence to the model).

- **Background workers.** The `helpers` tool offers `background: true` in these sessions. A worker
  outlives the turn that started it and is announced by `_saya/childSession` like any helper, then
  again as `done`, `failed` or `cancelled` with its `summary` when it ends, even between turns. Its
  result is carried into the model's next prompt. `session/cancel` ends the turn only: workers keep
  running. `session/close` and the engine's exit stop them.
- **Writers.** A worker that edits runs in a checkout of its own and its changes stay there until the
  user reviews and applies them (`/job review`, `/job apply`). Outside a Git folder a writing worker is
  refused with one sentence the model reads; read-only workers run anywhere.
- **Profiles.** With two or more usable model profiles the `helpers` tool gains an optional `profile`
  (the usable profile names) and its description lists each as `name: provider/model — description`
  (description cut at 60 characters). A worker with a `profile` runs on that endpoint, inside the job's
  permission ceiling; without one it runs on the build role's profile, else the session's own. A name
  that is not usable is refused with a sentence naming the usable ones.
- **Skills.** When skills exist the tool also takes `skills` (at most 4 names); their instructions are
  added to the worker's own context, labelled as user context that grants nothing.

#### The team surface (version 2)

A worker is named by its child session id, the one `_saya/childSession` announced; `lead` and `user`
stand for themselves. Only workers that have a child session are listed (past `childSessions.maxChildren`
a worker still runs but has no id here).

```json
{ "id": "<childSessionId>", "label": "look around", "profile": "wone", "provider": "openai",
  "model": "gpt-x", "agentType": "explore", "skills": [], "allowWrite": false, "background": true,
  "status": "running", "step": "read src/lib.rs", "files": [], "elapsedMs": 4200,
  "tokens": null, "hasChanges": false, "seq": 7 }
```

`status` is `running`, `waiting_approval` (a call of its own waits on `session/request_permission`),
`paused`, `done`, `failed` or `cancelled`. `step` is its current call in one redacted line of at most 120
characters; `files` are the files it wrote, edited or deleted (at most 20; a finished writer's are what its
checkout holds). `tokens` is `{ "input", "output" }`, the usage the worker's provider reported summed over its requests, and
`null` while it has reported none. `seq` is a per-session counter that rises on every change to a worker: it is
on every `{ "worker" }` update and in `_saya/team/list`, and a client ignores a worker update whose `seq` is
lower than the last one it applied for that worker. A `failed` worker that a spending limit stopped also has
`stopped`, as in its `_saya/childSession`. A launch past the background cap is refused, never queued
(a client may still tolerate a `queued` status string). A message is
`{ "id", "from", "to", "text", "at" }` (`text` at most 2048 bytes, `at` RFC 3339).

- `_saya/team/list {sessionId}` answers `{ workers: [..] }`, the finished ones included.
- `_saya/team/messages {sessionId, limit?}` answers `{ messages: [..] }`, the newest `limit` (1 to 50, default
  50), oldest first. The engine keeps the newest 200.
- `_saya/team/send {sessionId, workerId, text}` sends a message from the person (the worker reads it as "From
  the user" at its next step) and answers `{ "queued": true }`. A finished worker, a worker already sent 32
  messages, or one whose inbox is full is `-32002` with a sentence; text over 2048 bytes is `-32602`.
- `_saya/team/control {sessionId, workerId, action}` with `pause`, `resume` or `cancel` answers `{ "status" }`, the
  worker's status now. A pause is asked for and held at the worker's next boundary, so it answers `running`;
  `paused` is announced by a `{ "worker" }` update only once the worker actually holds (a resume before that
  announces nothing). A cancel is announced by one update. A finished worker, an unknown one, or a resume with
  no pause asked for or held is `-32002`.
- `_saya/team/review {sessionId, workerId}` answers `{ files: [{path, added, removed}], diff, truncated }` for a
  finished writing worker (`diff` at most 256 KiB). A worker that is running, or has no checkout or no changes,
  is `-32002`.
- `_saya/team/apply {sessionId, workerId}` first sends `session/request_permission` (title "Apply N files from
  <label>: <paths>", the diff as its content, `_meta.saya.worker`), and on a clear yes brings the files into the
  folder through the job's own staleness check: `{ "applied": true, "files": [..] }`. A refusal, a stale
  review or a worker still running is `-32002`; nothing is applied then.
- Live: `session/update` with `sessionUpdate: "session_info_update"` and `_meta.saya.team` = `{ "worker": {..} }`
  on every change to a worker (start, step, files, pause, waiting, end) and `{ "message": {..} }` on every message.
- A `session/request_permission` raised by a worker carries `_meta.saya.worker = { "id", "label" }`. Approvals
  are always the person's: a worker approves nothing, and neither does the lead.

The model reaches the same team through three tools that exist only while at least one worker lives:
`team_status`, `team_send` and `team_control` for the lead, `team_status` (its peers) and `team_send` (to
`lead` or a peer) for each worker. A message to the lead is read with the lead's next turn input and never
starts a turn. A worker sends at most 32 messages and is sent at most 32 in a run. A finished worker's result
ends with a short tail: the files it changed, the tests it ran and what it leaves open.

### Jobs

A job is a command the model started in the background (`shell` with `run_in_background`, or a
foreground command that outlived its timeout). A host lists them, reads their output and stops them;
none of it takes anything from the model's own `shell_output`.

`_saya/jobs/list {sessionId}` answers the running jobs and the last eight that ended, newest first
(at most 12; a session that started none answers `[]`):

```json
{ "jobs": [ { "id": "<sessionId>:2", "command": "npm run dev", "status": "running",
              "startedAt": "2026-12-13T09:41:02Z" },
            { "id": "<sessionId>:1", "command": "make test", "status": "exited", "exitCode": 2,
              "startedAt": "2026-12-13T09:40:11Z" } ] }
```

`status` is `running`, `exited` (with `exitCode` unless a signal ended it), `killed` (stopped by a
host or by the model) or `cancelled` (the session ended it). `command` is the first line, redacted,
at most 200 characters. A job id names its session, so the two requests below carry no session.

`_saya/jobs/output {jobId, offset?, limit?}` reads what the job wrote, stdout and stderr together in
the order lines arrived:

```json
{ "text": "...", "offset": 0, "nextOffset": 812, "totalBytes": 812, "droppedBytes": 0,
  "status": "exited", "exitCode": 2 }
```

Offsets count bytes of the output the job wrote and stay valid: read again from `nextOffset` for what
is new (an empty `text` with the same `nextOffset` means nothing yet). `limit` is 1 to 65536 (the
default). The engine keeps the last 256 KiB of a job's output; an `offset` before the kept part
starts at the kept part and `droppedBytes` says how many requested bytes were gone. A window ends on
a line when one fits, and the text is redacted before it leaves; the unfinished last line of a
running job is shown once its newline arrives or the job ends. `_saya/jobs/stop {jobId}` kills the
job as the model's `shell_kill` would and answers `{ "status": "killed" }` (or the status it had
already reached). A job id that is malformed or names no job is `-32602`; one naming a session that
is not open is `-32002`. Every job ends with its session.

### MCP servers

`_saya/sessionDetails` also answers `mcpServers`, the servers configured in `[mcp_servers]`, in
configuration order (at most 32):

```json
"mcpServers": [
  { "name": "docs", "status": "connected", "tools": 3 },
  { "name": "old", "status": "failed", "tools": 0, "error": "could not start ..." } ]
```

`status` is `connected`, `starting`, `failed` (with `error`, one redacted line cut at 200 characters)
or `disabled`; `tools` is how many the server offers this session. A status never carries a server's
command, arguments, URL or any value it was handed. `[]` means none is configured. A server is
connected once, when the session opens, and is not retried.
`starting` is a server that needs longer than the first message waits, a first start that downloads
something for one. Nothing announces its end: ask again while one is `starting`. Once it reads
`connected`, its tools are in the next prompt. `"timedOut": true` marks a `failed` server that did
not answer in time; it may only be slow to start, and `_saya/mcp/test` waits longer.
For a server that ran and ended or spoke out of turn, `error` ends with `the server said:` and the
last line it wrote to stderr: the server's words, not Saya's, scrubbed and cut at 120 characters.

`_saya/mcp/setEnabled {sessionId, name, enabled}` answers `{ "enabled": <state> }` and changes that
one session only: a disabled server's tools are left out of the next request and are refused if the
model names one anyway. It writes no configuration file and touches no other session, and enabling a
server that failed does not reconnect it. A name that is not a configured server is `-32602`.
A disabled server is also left out of `mcp_search` results.

A call to an MCP tool is put to the editor as `session/request_permission`, like any other call
that needs approval: the title is the tool and its arguments, and the options are allow once,
allow for this session (per tool) and reject. A saved "allow for this session" answer is listed
by `_saya/grants/list` as `mcp:<tool>`.
The request's `_meta.saya.mcp` says where the call goes: `{ "server", "host"?, "tool", "title"? }`. `server`
is the configured name, `host` the host of a remote server's address and nothing else of it (absent for
a program on this computer), `tool` the server's name for the tool and `title` the server's own title for
it: its words, cleaned and cut at 80 characters. The request's content says the same as text.

#### Configuring MCP servers

`mcp.config` in the capability block (`version` 1) says these are there. They work on the user's
`[mcp_servers]` table; key values never cross the protocol, only the names of where they are kept.

`_saya/mcp/list {"cwd"?}` starts and contacts nothing. It answers
`{ "servers": [...], "truncated": false }`, one statement per server:

```json
{ "name": "github", "kind": "program", "command": "npx", "args": ["-y", "server-github"],
  "folder": "/Users/me", "found": true, "foundAt": "/usr/local/bin/npx", "alsoPassed": ["PATH", "HOME"],
  "usualSettings": ["PATH", "HOME"],
  "env": [{ "name": "GITHUB_TOKEN", "from": "keyring", "key": "mcp.github.github_token",
            "ownKey": true, "resolves": true }],
  "warnings": [], "digest": "…", "layer": "user", "editable": true, "used": true }
{ "name": "team", "kind": "web", "url": "https://mcp.example.com/mcp", "reach": "internet",
  "encrypted": true, "signIn": false,
  "headers": [{ "name": "Authorization", "from": "env", "key": "TEAM_TOKEN",
                "ownKey": false, "resolves": true }],
  "warnings": [], "digest": "…", "layer": "user", "editable": true, "used": true }
```

- A program is started directly, with no shell, in `folder`, with the listed variables, the ones
  `alsoPassed` names (see [what a server is given](mcp.md#what-a-server-is-given)) and nothing else
  from the environment. A changed value of one of those does not change the digest.
  `usualSettings` says which of them are the usual system settings; a host can sum those up, and
  names any other.
- `found` says whether the program is there, and `foundAt` names the file that will run; on Windows
  that includes the extension (`.com`, `.exe`, `.bat`, `.cmd`, in `PATHEXT` order). A batch file's
  arguments that cannot be passed safely make the start fail.
- `pathAdds`, when present, is the folder put first on the server's `PATH`: the folder of a program
  named by its full path, so that the programs beside it are found (`npx` and `node`). Nothing is
  added when the folder is already on `PATH`, when the command is relative, or, on Unix, when anyone
  on the machine may write to the folder. Windows access lists are not checked.
- `reach` is `this-computer`, `local-network` or `internet`, read from the address as written: a
  name is not looked up, so it may still lead anywhere.
- `ownKey` is true only for a stored key named `mcp.<server>.<anything>`. Anything else, an
  environment variable included, is a key that may be used elsewhere, a provider key for one.
- A character that cannot be shown is `\uFFFD` in the statement. `warnings` names the field, with
  `hidden-characters`, `non-ascii-letters` (look-alike letters) or `hidden-secret` (a word or
  query value that reads as a key is not repeated).
- With `cwd`, the servers that folder's `.saya/config.toml` names follow, with
  `"layer": "project"`, `"used": false` and `"sameNameAsUsed"`. They are not started and cannot be
  changed here, and no key is looked up for them (their rows carry no `resolves`).
  `projectProblem` says that file could not be read.
- `signInState`, on a server in use, is `signed-in`, `needed`, `not-used` (it states no
  `auth = "oauth"`) or `unknown` (the key store could not be read). It is what is stored, not
  whether the server would still take it.

`_saya/setup/plan` accepts `"mcp"`, a list of up to 8 entries, applied by `_saya/setup/apply` as
everything else is:

```json
{ "mcp": [
  { "name": "github", "command": "npx", "args": ["-y", "server-github"],
    "env": { "GITHUB_TOKEN": { "keyring": "mcp.github.github_token" } } },
  { "name": "team", "url": "https://mcp.example.com/mcp",
    "headers": { "Authorization": { "env": "TEAM_TOKEN", "chosen": true } } },
  { "name": "old", "remove": true } ] }
```

An entry states how the server is reached, whole: what is left out is removed. Timeouts stay. On a
web server `"signIn": true` or `false` says whether the person signs in to it; left out, that stays
too. A server that signs in cannot also be sent an `Authorization` header. A configured OAuth client secret is dropped when the address changes. A key that is
not the server's own is refused unless the entry says `"chosen": true`. A line break or unshowable
character, a word that reads as a key, a `file` reference, and an address with a user, a query or
plain `http` off this computer are refused, as is a server a stronger layer than the user's file
states. The answer adds `mcp` (the statement of each server the plan sets) and
`keysNoLongerUsed` (stored `mcp.<server>.*` keys that nothing names after it; they are not
deleted). Applying a plan that removes a server, moves it to another address or stops signing in to
it also forgets its sign-in: `signInsForgotten` names those servers, and `signInsLeft` any whose
sign-in the key store would not remove. Comments and everything else in the file stay; a file whose `mcp_servers` is written as
one inline table is refused.

`_saya/mcp/test {"planId", "name"}` tests a server that plan sets; `{"name", "digest"}` tests a saved
one, and is refused when the server is no longer what that digest stated. It starts or contacts
the server once, lists its tools and stops it with everything it started:
`{ "ok": true, "tools": [{ "name", "description" }], "dropped": [] }` or
`{ "ok": false, "error", "needs"?, "timedOut"? }`. A test waits up to `testSeconds` for the server to
start, or the `startup_timeout_ms` its entry states; a first start may download something, so a host
should say that this can take a while. `"timedOut": true` says that the time ran out. `needs` is `sign-in` when the server wants the person to sign
in: it is set to and there is no sign-in, or it answered HTTP 401 and says itself, in its OAuth
metadata, that people sign in to it. It is `key` for any other 401, a refused key included. Only that
server is asked, and nothing is registered or opened. One test runs at a time (`-32001`), for at most `testSeconds`, and
ends when the connection does. `_saya/mcp/cancelTest {"name"}`, there when `config.cancelTest` is true, stops the test of that server
and answers `{ "cancelled": true }`, or `false` when none was running. The next test can start at once,
and the stopped one answers `{ "ok": false, "error", "cancelled": true }`. A request already on its way
to a web server is left to its own timeout. A program that moves a child into a session of its own escapes the stop, as it would in a
chat.

##### Signing in to a server

`mcp.signIn` in the capability block (`version` 1) says these are there. They run the sign-in of
`saya mcp login` (see [Signing in](mcp.md#signing-in)) on a server saved in the user's own
configuration, never one a folder's `.saya/config.toml` states.

- `_saya/mcp/lookUpSignIn {"name", "digest"}` asks the server, and the authorization server it names,
  where people sign in. Nothing is opened, registered or stored. It answers `{ "ok": true,
  "lookUpId", "name", "digest", "signInHost", "answerHost", "oneHost", "says" }`: the host of the
  sign-in page, the host the finished sign-in is handed to, whether both are the server's own, and
  the lines to put before the person when asking, made to be shown as they are. Where it cannot be
  signed in to, it answers as `signIn` does.
- `_saya/mcp/signIn {"name", "digest", "lookUpId"}` opens the browser and answers when the sign-in has ended:
  `{ "ok": true }`, or `{ "ok": false, "reason", "error" }` with `reason` `cancelled`, `timed-out` or
  `failed`. `"needs": "client-id"` is added when the authorization server registers no apps by
  itself, so that `oauth_client_id` has to be [configured](mcp.md#signing-in) first. It goes where that
  look-up said and looks nothing up again. A `lookUpId` serves one sign-in, and a newer look-up of the
  server replaces it (`-32002`). `digest` is the one `_saya/mcp/list` stated; a server that has changed
  since is refused, and one that is removed or changed before the sign-in ends gets no tokens.
  Other requests are answered meanwhile. A server has one look-up or sign-in at a time (`-32001`), for at most
  `seconds`, and it ends when the connection does. One that did not end in `ok` stored nothing, even
  if the browser answers later.
- `_saya/mcp/cancelSignIn {"name"}` ends a look-up or sign-in. It answers `{ "cancelled": true }`, or `false` when none was under
  way or it had already finished.
- `_saya/mcp/signInAddress {"name"}` answers `{ "url" }`, to be opened by hand where no browser came
  up. It belongs to that one sign-in: show it to the person who asks, and do not log it. No other
  answer carries it, nor any token, code or secret.
- `_saya/mcp/signOut {"name"}` answers `{ "signedOut" }`: whether there was a sign-in to forget.

In `_saya/sessionDetails`, `"needsSignIn": true` marks a server the chat is without, or has lost,
until the person signs in. A server that did not start is not retried, so a chat opened before the
sign-in uses it once it is closed and loaded again. A server that had started takes up a new sign-in
when the access it holds ends. After a sign-out an open chat keeps the access it has until that ends, and does
not renew it.

A chat reads the configuration when it is opened. Adding, changing or removing a server changes
nothing in an open chat: it keeps the servers it started, a removed one included, until it is
closed. Chats opened or loaded afterwards use the new table. `_saya/mcp/setEnabled` turns a
server off in an open chat.

### Host-provided connections

A host that manages its own connections (a data IDE with a connection manager) passes them for a
session in `_meta.saya.connections` of `session/new` and `session/load`:

```json
{ "cwd": "/work", "mcpServers": [],
  "_meta": { "saya": { "connections": [
    { "name": "studio", "kind": "sqlite", "path": "/work/data.sqlite3" },
    { "name": "warehouse", "kind": "postgresql", "host": "db.internal", "port": 5432,
      "database": "sales", "user": "analyst", "sslmode": "require",
      "password": { "keyring": "studio/warehouse" } } ] } } }
```

- Each item is `{name, kind, ...}` with the fields a `connections.toml` profile of that kind has:
  `postgresql` (`postgres` also reads), `mysql`, `sqlite`, `snowflake`, `clickhouse`, `bigquery`.
  `name` is 1 to 64 letters, digits, `_`, `-` or `.`, and unique. A `sqlite` `path` is absolute.
- **The host's set is the session's set.** The first connection is the one the session opens on and
  the rest are included; the user's own `connections.toml` profiles (and `default_profile`) are not
  reachable from that session, so a host-driven model never sees connections the host did not
  hand it. An empty list is a session with no database. Without the key nothing changes.
- **Secrets.** A secret field (`password`, `ssl_ca`, `private_key`, `passphrase`,
  `service_account_key`) is either a reference in the engine's own syntax, `{ "env": "NAME" }`,
  `{ "file": "/path" }` or `{ "keyring": "name" }`, resolved by Saya on the same machine, or an
  inline string up to 64 KiB. An inline value is kept in memory for that session only. It is never
  logged, echoed back, saved with the session, written to the audit trail or history, put in a
  request, or shown to the model, and the model's database section names a connection and its
  engine only. `session/load` takes the connections again from the host: a record never holds
  them.
- **Read-only, always.** Every query on a host connection passes the same read-only SQL safety layer
  as any other. A host cannot ask for a write mode: a `sqlite` `read_only: false` is refused, and so
  is Snowflake `auth_type: externalbrowser` (it needs a person at a browser).
- **Refusals.** An unknown `kind` or field, a wrong type, a missing required field, a duplicate
  name or more than 16 connections answers `-32602` with a message that names the field
  (`_meta.saya.connections[0].port: ...`) and never the value. DuckDB is not offered.
- **How each opened.** The `session/new` and `session/load` result carries
  `_meta.saya.connections: [{ "name", "status": "ready" | "failed", "error"? }]`, one entry per
  connection in the order the host sent them. A connection that cannot connect is skipped (the
  session still opens) and reported `failed` with `error` as one redacted line; an inline secret
  the host passed is scrubbed from it and never appears. When the first (primary) connection fails
  the engine opens none of the others, and they are reported `failed` as not opened. A session
  without `_meta.saya.connections` gets a result with none.

### Structured SQL events

A client that wants typed query results (a results grid) says so in `initialize`:
`clientCapabilities._meta.saya.sqlEvents: true` (only a literal `true`). Then each
`bounded_sql_query` the model runs puts `_meta.saya.sql` on its tool call:

```json
{ "sessionUpdate": "tool_call_update", "toolCallId": "call-1",
  "_meta": { "saya": { "sql": {
    "queryId": "q1", "connection": "studio", "sql": "SELECT id, name FROM users",
    "status": "ok",
    "columns": [{ "name": "id", "type": "integer" }, { "name": "name", "type": "string" }],
    "rows": [[1, "ada"], [2, "grace"]], "rowCount": 2, "truncated": false, "elapsedMs": 4 } } } }
```

- Two events per query on the same `queryId`: `running` (carried by an `in_progress` update; empty
  `columns` and `rows`), then one of `ok`, `error`, `refused` (the read-only safety layer, or the
  data-sharing gate, said no) or `cancelled`. `error` carries a one-line redacted reason on the
  last three. Every field is always present.
- `sql` is the statement, redacted of secret-shaped text and cut at 16 KiB. `connection` is the
  connection that ran it.
- `rows` are JSON as the connector decoded them: numbers, strings, `null`, booleans. Decimals,
  dates, timestamps and bytes arrive as strings. An integer beyond +-2^53 (which a JavaScript host
  cannot hold exactly) is sent as a string for every value of that column, and the column's `type`
  is `bigint`. A column's `type` is the kind of its values: `integer`, `bigint`, `number`,
  `boolean`, `string`, `json`, `mixed` (kinds disagree) or `unknown` (all null). Declared SQL types
  are not carried by the engine's results yet.
- **Bounds.** At most `maxRows` (50, the cap the model's own copy is cut at) rows and `maxBytes`
  (256 KiB) of serialized rows. `rowCount` is the rows sent, and `truncated` is `true` whenever
  rows were cut, here or by the connector. A cut is never silent. For a larger result, run the
  query in the host's own editor.
- **What the model sees is unchanged.** Its result is shaped and redacted exactly as before, and
  the call is approved exactly as before. The host's event is the user's own query result shown in
  the user's own application, so its rows arrive even when the model's copy was cut or had
  secret-shaped values replaced; the rows are sent as the database returned them, while the
  statement and any error text stay redacted. The data-sharing gate is not bypassed: with data
  sharing off the model is offered no query tool, and a call that reaches the gate is refused
  before any database is touched, so the host gets a `refused` event with no rows.
- Covered: `bounded_sql_query`. The fan-out tool and the shape probes send no event, and a call
  the user declines in `session/request_permission` or that a permission rule denies is settled
  by that answer or the failed update, with no SQL event. Without the flag no frame changes.

Recorded transcripts of these, which a host can replay against `saya acp`, are in
`crates/saya-cli/tests/fixtures/acp/` (`e2_context_attach`, `e4_insert_text`,
`e1_host_connections`, `e3_sql_events`), beside the core protocol's (`c1` to `c8`: initialize and
new, streaming, approvals, cancel, config options, list/close/load, plan). The README there gives
the format and how to replay them.

### First-run setup

`_saya/setup/*` let a host set Saya up before any session exists (they answer straight after
`initialize`). They are the same operations as `saya setup`, `saya config doctor --task ai` and
`saya config key`, so the terminal and a host cannot disagree. **No key text ever crosses this
protocol**: nothing here accepts a key, and no answer contains one. A host stores the key itself by
running `saya config key set <name>` with the key on stdin, then plans with that entry's `keyName`.

`_saya/setup/status {}` answers what the configuration says now. A configuration that does not load
is a problem to show, not an error:

```json
{ "configured": true, "provider": "anthropic", "model": "claude-x",
  "endpointHost": "api.anthropic.com", "keySource": "keyring", "keyName": "mine",
  "problems": [] }
```

`configured` is true when a layer states the provider and every readiness check passes.
`provider`, `model` and `endpointHost` are left out until a provider is stated; `endpointHost` is a
host name only (no scheme, port, path or userinfo). `baseUrl` is there when an address is saved: it
is shown as a profile's is, scheme, host, port and path, never userinfo, query or fragment, so a
changed port can be noticed. `keySource` is `env`, `keyring`, `file` or
`none`; `keyName` names the variable or entry (never for a `file`, whose path stays out).
`problems` are redacted one-line facts (at most 8): a missing keyring entry, an unset variable.

`_saya/setup/providers {}` answers `{ "providers": [...] }`, every provider `saya setup` offers, the
cloud routes included, at most 64. Each row has `id`, `name`, `needsBaseUrl`, `defaultModel`,
`models` (the catalogue's names, at most 24; left out for the generic OpenAI-compatible gateway),
`keyEnvVar` (the conventional variable, when the provider uses a key) and, from setup version 2:

- `group`: `popular` (openai, anthropic, gemini, openrouter, ollama), `hosted`, `local`, `custom`
  (the generic OpenAI-compatible endpoint) or `cloud`.
- `kind`: `key`, `local`, `compatible` or `cloud`; `keyOptional` is true for Ollama and the generic
  endpoint; `defaultBaseUrl` is the provider's fixed address, for display. The generic endpoint,
  Azure OpenAI, Amazon Bedrock and Google Vertex AI state none: theirs is the person's own or follows
  from a region.
- `connection`: `active` (the configured `[ai] provider`), `keyStored` (the key store has an entry
  under the provider's id) and `envKey` (the provider's variable is set and not empty). These say
  whether something exists; a key value is never read out.
- `cloud.fields` (Azure OpenAI, Amazon Bedrock, Google Vertex AI): the `[ai.cloud]` questions
  `saya setup` asks, as `{ key, label, required, placeholder? }`. The keys are `baseUrl` (Azure's
  endpoint, sent as the request's `baseUrl`), `region`, `profile`, `project`, `location`,
  `api_version`, `auth` (`key`, `entra`, `aws` or `adc`), `credentials_env`, `tenant_id`,
  `client_id` and `client_secret_env`. A credential is only ever the NAME of an environment variable.

The engine advertises `agentCapabilities._meta.saya.setup.version` as `3` (profiles and roles in the
plan, `_saya/setup/profiles`); an engine without the field has the version 1 shapes, and version 2
added everything above except those.

`_saya/setup/models {provider, baseUrl?, keyName?, refresh?}` answers
`{ models, live, fetchedAt?, message? }`. With a provider that lists its models, the list is asked
for (the same bounded request the model pickers use) with the key the engine resolves from the keyring
entry `keyName`, else the provider's variable; each row is `{ id, contextWindow?, maxOutput?, images?,
tools?, reasoning?, price? { input, output, cachedInput? } /* USD per million tokens */, source }`
with `source: "live"` and the catalogue's facts merged in by id. When the list cannot be had, or the
protocol has none, the rows are the catalogue's (`source: "catalogue"`), `live` is false and
`message` is one redacted line. At most 500 rows, 20 seconds; an answer is kept for ten minutes per
provider and address, and `refresh: true` asks again.

`_saya/setup/local {hosts?}` answers `{ runtimes: [{ id, name, baseUrl, models }], checkedAt }`: the
local runtimes (`ollama`, `lmstudio`, `llamacpp`, `vllm`) that answer on this machine's loopback
default ports, with at most 200 model names each. `hosts` (at most 4 `http` or `https` URLs) names
more addresses to try; an address that is not loopback is refused with `-32602`, so a probe never
leaves the machine. The bounds are the terminal discovery's: 300 ms to connect, 1.5 s in all, four
at a time.

`_saya/setup/check {provider, model, baseUrl?, keyName?, cloud?}` sends the same minimal request as
`probe` for a candidate built in memory; nothing is written. `cloud` is an object of the provider's
`cloud.fields` keys. The key is resolved in the engine from `keyName` (the host stores it first), else
the provider's variable; a provider that needs a key and has none answers `auth` without a request.
It answers `{ ok, code, message }` with `code` one of `ok`, `auth` (401, 403 or no key), `model`
(404), `endpoint` (404 on an address typed for the generic endpoint), `rate_limit` (429), `network`
(could not connect, lost, timed out) or `other`, and a redacted one-line `message`. It gives up after
20 seconds and shares the one probe slot with `probe`.

`_saya/setup/plan {provider?, model?, baseUrl?, keyName?, cloud?, settings?}` plans the change to the **user** config
(`config.toml` in the user config directory; a project's `.saya/` is never touched) and writes
nothing. `provider` is an `id` from `providers`. `baseUrl` is required when `needsBaseUrl`, and is
an `http` or `https` URL without credentials; Ollama's default is filled in. `keyName` (a keyring
entry name, `[A-Za-z0-9_.-]`, at most 64) names where the key is kept; the plan writes
`api_key = { keyring = "<keyName>" }`. Without `keyName`, a provider that uses a key (and whose key
is only in the environment) gets `api_key = { env = "<keyEnvVar>" }`, the variable `providers` names
as `keyEnvVar`; a local runtime, a compatible endpoint and a cloud route get no `api_key` line. A value that looks like a key (a provider's key prefix, or a
long mix of letters and digits) is refused as `-32602` without being echoed. The answer is the exact
key-level change:

```json
{ "planId": "plan-1", "file": "/home/me/.config/saya/config.toml", "created": false,
  "changes": [
    { "path": "ai.provider", "before": "openai", "after": "anthropic" },
    { "path": "ai.model", "before": "gpt-4o", "after": "claude-x" },
    { "path": "ai.base_url", "before": "http://gw.example/v1", "after": null },
    { "path": "ai.api_key", "after": "{ keyring = \"mine\" }" } ] }
```

Only the `[ai]` keys `provider`, `model`, `base_url` and `api_key` are ever changed; every other
line of the file stays byte for byte, and a `null` `after` removes the key (an old `base_url` does
not follow a new provider). A file whose `[ai]` table the edit cannot change with certainty (for
example one written inline) is refused. `changes` is empty when the file already says this.
At most 4 plans wait; the oldest is forgotten.

Plan v2 adds three things, all optional:

- `provider` and `model` may be left out when only `settings` change. `model`, `keyName`, `baseUrl`
  and `cloud` need a `provider`; a request that changes nothing is `-32602`.
- `cloud: { <field key>: string }` for `azure`, `bedrock` and `vertex` (the `cloud.fields` of the
  provider row) writes the `[ai.cloud]` table; `provider`, `model` and `cloud` are required for a
  route. A credential is only ever the name of an environment variable (`credentials_env`,
  `client_secret_env`). The object is the whole answer: a field of the route left out is removed from
  the table. Azure's endpoint is stored as `ai.base_url`: send it as `baseUrl`, or as `cloud.baseUrl`,
  which is accepted as an alias (the two must agree). A field the route does not ask is `-32602`; a
  required field missing is `-32002` with the reason.
- `settings: { "<path>": value | null }` changes advanced `[ai]` settings, the paths of
  `_saya/setup/settings` only (anything else is `-32602`). A value has the setting's type (text,
  number, whole number, true or false; a wrong type is `-32602`), a text that looks like a key is
  refused, and `null` removes the key so the default returns. The value is checked with the
  configuration's own bounds: a value the configuration refuses, or one a stronger layer (the
  environment, a project file) would override, is `-32002` with the reason. Change rows show values
  as text (`"0.2"`, `"true"`, `"2048"`), with paths like `ai.temperature` and `ai.cloud.region`.

`_saya/setup/settings {}` answers
`{ "values": [{ "path": "ai.temperature", "value": 0.2, "layer": "user", "editable": true }] }` for
the 17 paths `ai.small_model`, `temperature`, `max_output_tokens`, `context_window_tokens`,
`accepts_images`, `price_input_per_mtok`, `price_output_per_mtok`, `price_cached_input_per_mtok`,
`api`, `timeout_seconds`, `request_timeout_seconds`, `reasoning_effort`, `show_thinking`,
`compaction`, `compaction_trigger_percent`, `allow_data_sharing` and `app_attribution`, and no other.
`value` is the one in force (`null` when none is stated and there is no default); `layer` is
`default`, `user`, `project`, `env` or `cli`; `editable` is true only when the winner is `default` or
`user`. It reads the engine's own configuration, so a project file shows only for a folder the engine
runs in.

`_saya/setup/apply {planId}` writes exactly that plan through the engine `saya setup` commits with
(private backup, atomic publish, a reload check that rolls the file back if the new configuration
does not load) and answers `{ "written": ["<path>"] }`, or `[]` when nothing changed. A plan is used
once. It is refused with `-32003` when a file it writes is no longer what the plan saw (plan again),
and with `-32002` when the id is unknown, spent or forgotten. Running sessions keep the
configuration they started with (spending limits and prices excepted): restart the engine to use the
new one.

`_saya/setup/probe {}` sends one minimal request ("ping", no tools) to the configured provider and
answers `{ "ok": true, "code": "ok", "message": "provider answered" }`, or `ok: false` with a
`code` (as in `check`) and a redacted one-line reason. Calling it is the consent; it makes no request when no provider is stated, gives up after 20
seconds, and a second probe while one runs is `-32001`.

### Spending limits (`spending` version 1)

`agentCapabilities._meta.saya.spending` is `{ version, limits: ["chat", "day", "month"],
nearPercent: 80, maxPrices, currency: "USD" }`. Amounts are US dollars. What counts and what happens
at a limit is in [the limits reference](../reference/config-limits.md#spending-limits).

`_saya/spending/get {sessionId?}` reads, and changes nothing:

```json
{ "currency": "USD", "date": "2026-12-26",
  "today": { "amount": 4.2, "reported": 4.0, "estimated": 0.2, "calls": 31, "unknownCalls": 2 },
  "month": { "amount": 61.0, "reported": 60.8, "estimated": 0.2, "calls": 512, "unknownCalls": 2 },
  "chat": { "amount": 0.9, "reported": 0.9, "estimated": 0, "calls": 8, "unknownCalls": 0 },
  "limits": {
    "chat": { "amount": null, "layer": "default", "editable": true },
    "day": { "amount": 5, "spent": 4.2, "state": "near", "layer": "user", "editable": true },
    "month": { "amount": 100, "spent": 61.0, "state": "ok", "layer": "user", "editable": true } },
  "unpricedModels": [{ "provider": "openai_compatible", "model": "new-model", "calls": 2 }],
  "prices": [{ "model": "my-model", "input": 1.4, "output": 4.4, "cachedInput": null }] }
```

`chat` is there when `sessionId` was sent. `state` is `ok`, `near` or `reached`. `unknownCalls` are
calls whose cost is not known: no amount and no limit includes them, so show a limit as not working
for the models in `unpricedModels`. `problem: { code, message }` is there when something is wrong.
`settings`: `spending.toml` could not be read, or states a setting this version does not know; the
message says which limits hold meanwhile. With the record: `unsaved` (a call could not be saved, and
counts while the engine runs), `unread` or `newer` (what was spent before is not known, so limits
count only what this engine spends), and `remade` (it was deleted while the engine ran, and made
again with what this engine spent). Show the message for a code you do not know.

`_saya/setup/plan` accepts `"spending": { "limits"?: { "chat"?, "day"?, "month"? }, "prices"?: [...] }`:
a limit is an amount above 0, or `null` to remove it; a price is
`{ "model", "input", "output", "cachedInput"? }` in US dollars per million tokens, or
`{ "model", "remove": true }`. The changes are listed as `limits.session_cost_usd`,
`limits.day_cost_usd`, `limits.month_cost_usd` and `ai.prices.<model>`. The first is written to
`config.toml`; the others are written to `spending.toml` beside it, under the tables these names
state. The plan's `file` is `spending.toml` when it changes nothing in `config.toml`, and `written`
lists every file. Anything that is no amount is
`-32602`; a limit a stronger layer decides is `-32002`. `_saya/setup/apply` writes it, and open chats
follow it from their next request, without a restart. Send it only for the person's own act.

A client that states `clientCapabilities._meta.saya.spending: true` is sent
`_saya/spending/notice { sessionId, kind, message, ... }`, once for each occasion (`near`: once a day):

- `near`: 80 % of a limit is used, with `limit` (`chat`, `day`, `month`), `amount`, `spent` and
  `estimated` (whether part of it is an estimate);
- `noPrice`: a limit cannot count `model` of `provider`; offer to state a price;
- `noUsage`: the provider did not say what a whole answer of `model` used;
- `problem`: `problem: { code, message }` as above.

Other clients get none, and the engine's log has the line.

A prompt that meets a limit ends as a pause: `stopReason` is `end_turn`, with
`_meta.saya.stopped = { "reason": "cost", "spending": { "limit": "day", "amount": 5, "spent": 5.1 } }`
and one sentence in the chat. Nothing is lost: raise the limit, then send the next prompt. A chat
loaded again replays the pause with the same `stopped` (one saved by an earlier version has only the
`reason`). A prompt also pauses, with `{ "reason": "cost" }` alone and a sentence that says why, when
`spending.toml` could not be read since the engine started.

A helper or worker that meets a limit ends: its last `_saya/childSession`, and a worker's rows in
`_saya/team/list` and its live updates, are `failed` with the same `stopped`. A job's own cost ceiling gives
`{ "reason": "cost" }` alone. A stopped worker does not start again by itself when the limit is raised.
What a writing worker made can be reviewed and applied at once, and the model reads why the worker
stopped with the next prompt, where it can finish the work or start another.

### Switching the provider of a session

When a session has more than one provider to use, `session/new` and `session/load` also offer a
`provider` config option (category `model`, a select): the provider the session opened on, those with
a key in the key store or in the environment, and a cloud route the session is configured for. A
local runtime or a compatible endpoint is offered only when it is the configured provider.
`session/set_config_option {configId: "provider", value}` switches this session (the same switch as
`/provider`) and answers every option again, with `model` restated for the new provider (a model it
does not list gives way to its default; the catalogue's list, not the live one). It is `-32602` for a
provider not offered, `-32001` while a turn runs, and nothing is written to the configuration.

### Hooks in the session details

`_saya/sessionDetails` answers `hooks` when the user has configured any (`[[hooks.<event>]]` in
their own config; a repository's `.saya/config.toml` cannot state one): at most 50, in the table's
order, `event` as the config spells it (`pre_tool_use`, `post_tool_use`, `stop`, `session_start`,
`session_end`, `permission_request`), `matcher` when the hook watches one tool, `command` as one
redacted line cut at 200 characters (an argv hook is shown quoted as the shell receives it), and
`source`, always `user`. The key is left out when there are none.

```json
"hooks": [{ "event": "pre_tool_use", "matcher": "shell", "command": "./check.sh", "source": "user" }]
```

## Model profiles and models per phase

A *model profile* is a `[[ai.endpoints]]` entry of the user config; `[ai.roles]` says which profile
serves the `plan`, `build` and `side` phases (see the
[configuration reference](../reference/config-providers.md)). Advertised as
`agentCapabilities._meta.saya.phaseModels` `{ "version": 2 }` (version 1 had no review, fallback or
escalation), and setup version 3.

`_saya/setup/profiles {}` answers `{ profiles, roles }` (at most 32 profiles, never key text):

```json
{ "profiles": [{ "name": "planner", "provider": "anthropic", "model": "claude-opus-5",
    "endpointHost": "gw.example.com", "baseUrl": "https://gw.example.com/v1",
    "keyName": "anthropic", "description": "deep planning",
    "layer": "user", "editable": true, "usable": true }],
  "roles": { "plan": { "profile": "planner", "layer": "user", "editable": true } } }
```

`endpointHost` is a host (and port) only, never userinfo; `baseUrl` is the address a profile was
given, as scheme, host, port and path only (no userinfo, query or fragment), and is left out when the
profile states none; a v3 upsert that sends it back unchanged keeps the stored address; `keyName` or `keyEnvVar` names the
reference, never the value; `usable` is false with a one-line `problem` when the profile's key does
not resolve. `layer` is the strongest layer that states the profile (`user`, `project`, `env`,
`cli`); only `user` is `editable`. A role is left out when no layer sets it.

`_saya/setup/plan` v3 adds, to the plan of the user file, `profiles: { upsert?, remove? }` and
`roles: { plan?, build?, side? }`:

- `upsert` rows are `{ name, provider, model, baseUrl?, keyName?, description? }`: a new row is
  appended as a `[[ai.endpoints]]` entry, an existing name is replaced in place. `name` is a short
  lowercase name (not `orchestrator`); `provider` is a provider id other than the three cloud
  routes; `keyName` names a keyring entry, and without it a key provider reads its conventional
  variable as `{ env = "VAR" }` (a local runtime gets no key). At most 16 rows in all.
- `roles` values name a profile, or `null` to remove the role.
- Changes are listed as `ai.endpoints.<name>` and `ai.roles.<role>` rows. The same review, apply,
  backup and stale rules hold. A role naming a profile that does not exist, or removing a profile a
  role still names (clear the role in the same plan), is `-32002` with the reason; a malformed row
  or an unknown role is `-32602`.

A session opens on its `build` profile. Entering plan mode (`session/set_mode` or the `mode` option)
moves it to the `plan` profile and leaving plan (approving the plan, or any other mode) back to
`build`; each switch is said with a `session_info_update` whose `_meta.saya.phaseModel` is
`{ "phase": "plan" | "build", "profile": string | null, "provider", "model" }` (plus `problem`, one
redacted line, when the profile cannot serve and the session stayed on its model), followed by the
`model` and `provider` options for the new endpoint. A switch asked for during a turn is applied
when the next prompt starts.

`_saya/session/phaseModels {sessionId}` answers
`{ active, plan, build, side? }`, each `{ profile, provider, model, overridden }`.
`_saya/session/setPhaseModel {sessionId, phase: "plan" | "build" | "side", profile: string | null}`
chooses a profile for one phase for this session only (never written; `null` returns to the
configured role) and answers the same shape. It is `-32001` while a turn runs, `-32002` for a profile
that is not declared or cannot serve (with the reason), and `-32602` for another phase. Side
requests (a compaction summary) use the side profile on its own endpoint.

#### Web search

`setup.webSearch` in the capability block (`{ "providers": ["searxng", "brave"], "test": true }`)
says these are there. `_saya/setup/status` adds, when a search service is configured:

```json
"webSearch": { "provider": "brave", "endpoint": "https://api.search.brave.com/res/v1/web/search",
  "host": "api.search.brave.com", "reach": "internet",
  "key": { "kind": "keyring", "name": "web_search.brave", "ownKey": true, "resolves": true },
  "layer": "user", "editable": true }
```

`endpoint` is shown without any user, query or fragment. `reach` is read from the address as for
MCP servers. `key` is absent for SearXNG, and never carries a value; `ownKey` is true only for a
stored key named `web_search.<anything>`.

`_saya/setup/plan` accepts `"webSearch": { "provider", "endpoint"?, "keyName"?, "chosen"?,
"endpointChosen"? }` or `{ "remove": true }`: `searxng` needs an `https` address and takes no key,
`brave` needs a key name (the host stores the key first) and has its own address unless given one.
An address with a user, query or fragment is refused. The key and address are judged as they would
end up, saved values included:

- a key that is not `web_search.*` is refused unless `"chosen": true`;
- an address for `brave` other than its own is refused unless `"endpointChosen": true`.

Set either only after the person chose it. A plan that changes only the key keeps the saved
address. The answer carries `webSearch`, the same row as the status without `layer` and
`editable`, or `{ "remove": true }`. A table a stronger layer decides is refused.
`_saya/setup/apply` writes it; chats opened afterwards use it.

`_saya/websearch/test {planId?}` sends one fixed query to the service the plan stated, or else the
configured one, and
answers `{ "ok": true, "results": 3 }` or `{ "ok": false, "error": "..." }`. Send it only when the
person asks for a test.

### Review, fallback and escalation (phaseModels version 2)

- `_saya/setup/profiles` roles also list `review` and `escalate` (`{ profile, layer, editable }`) and
  `fallback` (`{ profiles: [name], layer, editable }`); the result gains top-level `review`
  (`{ auto, layer, editable }`) and `escalation` (`{ when, layer, editable }`).
- `_saya/setup/plan` `roles` also accepts `review`, `escalate` (a name or `null`) and `fallback` (a
  list of at most 4 names, or `null`), plus `review: { auto: "off" | "after_changes" }` and
  `escalation: { when: "off" | "ask" | "auto" }`. Changes are listed as `ai.roles.*`,
  `ai.review.auto` and `ai.escalation.when`.
- `_saya/session/phaseModels` also answers `review` (the review role's placement) and `escalated`
  (while the active phase is on the escalate profile).
- Every model change says `session_info_update` `_meta.saya.phaseModel` with a `reason`: `phase`,
  `override`, `fallback`, `escalate` or `review` (a review starting on its own endpoint is said with
  phase `review`).
- `_saya/session/review {sessionId}` runs the read-only review turn `/review` runs, on the review
  role, and answers when it ends (`-32002` with the engine sentence when the folder is not a git
  checkout; `-32001` while a turn runs). `_saya/session/escalate {sessionId}` moves the current phase
  to the escalate profile now, and answers like `phaseModels` (`-32002` when no escalate role is
  set or it cannot serve).
- When a stuck run asks to escalate (`when = "ask"`), the host receives `session/request_permission`
  with `allow_once` and `reject_once` options and `_meta.saya.escalation = { profile, model, reason }`.
