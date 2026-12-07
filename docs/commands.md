# Commands

Running `saya` without a subcommand starts the scrollback-preserving terminal
session. It accepts the slash commands `/help` lists — grouped under
connections; provider, model and privacy; query and data; session; memory;
and runs — from `/connect`, `/sql`, and `/export` through the session commands
`/sessions`, `/preferences`, `/notes`, `/compact`, `/reload`, and `/setup`, to
`/exit`. [The table below](#slash-commands) is generated from the surface's
catalogue, so it names every one of them with its arguments and aliases.

`/context` shows which project and personal instruction files are loaded
into requests: names, sizes, truncation and redaction counts, never their
text, plus why any source was skipped (symlink, not a regular file, too
large, not UTF-8, unreadable) or omitted for budget, and the effective
settings. These files carry project guidance, never permissions. The [copy-ready instruction examples](../crates/saya-cli/tests/fixtures/instruction-examples/README.md) are verified against the binary.

Examples:

```bash
saya config init
saya demo
saya --profile analytics
saya --profile prod --include-profile staging ask "compare row counts"
saya --continue
saya --resume 1720000000000
saya --format ndjson --non-interactive --mode read-only ask "top customers"
saya config doctor
saya config show
saya connection list --connections examples/connections.toml
saya query --profile analytics --sql "select 1"
```

Global flags include `--config`, `--connections`, `--env-file`, `--profile`,
`--include-profile <profile>` (repeatable flag to connect additional read-only databases), `--mode ask|accept-edits|plan|bypass|read-only|never`, `--format
text|json|ndjson`, `--non-interactive`, `--allow-data-sharing`, `--no-color`,
`--allow <scopes>`, `--deny <program>` (repeatable), and
`--verbose`. `--workspace <dir>` (the interactive session only) binds the
session's workspace root explicitly; without it the root is the git worktree
top above the launch directory, and outside any worktree nothing binds.
`--verbose` appends a fixed `saya local metrics` diagnostics section to
stderr after the settled turn: 14 phase lines (provider establishment, read
await, first event, local attempt, retry backoff, database connect, wait,
and execute, schema discovery, approval wait, compaction, first paint,
question first-useful, cancellation settlement), five counts, per-attempt
coverage, and a first-useful stamp. Placement: after the answer for `ask`
and scripted sessions; after the interactive loop ends, once the terminal is
restored, for a TUI session. The section is fixed-vocabulary diagnostics
only: stdout stays byte-identical, the exit code never changes, nothing is
persisted, and no section prints without the flag.
The host route composes in the interactive session wherever a
workspace root binds (the `shell` tool's host route runs programs
unsandboxed — as your user, with your whole filesystem and network; no root,
no lane); `--deny` states the session's deny list
of bare program names, evaluated before every grant, every approval prompt,
and bypass. Under bypass, a hostile workspace file is effectively arbitrary
code execution as the user.

Automation never prompts. PostgreSQL, MySQL, SQLite, Snowflake,
ClickHouse, and BigQuery `connection
test`, `connection schema`, and `query` commands are live; Snowflake
`externalbrowser` is rejected in automation because it requires an interactive
TTY. Query execution allows one parsed read-only statement and
returns code `4` for SQL safety/query failures. `ask` calls the configured chat
provider (Ollama, OpenAI, an OpenAI-compatible endpoint, Anthropic, or Gemini),
can inspect schema, and can run bounded SQL according to the approval policy.
The `render_chart` model tool was retired on 2026-11-02: no surface advertises
it, and a call naming it is refused as an unknown tool. Charts are rendered by
the operator's `/chart` slash command instead (see
[Charting a query](#charting-a-query-chart)).

When additional databases are connected via
`--include-profile` or interactive `/include`, the AI agent is informed of the name and SQL
dialect of every connected database in its context and can navigate between them by passing an
optional `connection` argument to its schema-inspection and query tools (with the primary database as default). If a secondary database fails to connect, it is skipped while the primary run continues. Connection and schema failures return code
`3`; provider/agent failures return `5`. JSON writes result envelopes to
stdout and diagnostics to stderr; NDJSON uses one stable envelope per line.
`ask` streams provider text deltas. Text output writes deltas immediately, while JSON and NDJSON
write one valid stable JSON event envelope per delta. A run of tool calls
collapses on the text surface into one summary line (`▸ N tool calls · ok —
…`; a single call still prints its `Using tool:` / completion lines as
before), so piped-text consumers that grepped `Using tool:` one line per
call must match the `▸` summary or switch to NDJSON, the supported machine
surface — NDJSON is unchanged, one `tool_requested` / `tool_completed`
envelope per call. When a provider caps a response mid-answer, the loop
re-asks under an admitted continuation instead of settling: a
`provider_continuation` event with phase `continuing` precedes each re-ask
(one-based `index`, the run's `limit`), and phase `exhausted` is emitted
once when the allowance ran out — the truncation error settles the run; the
event is progress only. The allowance is 3 by default, tunable with
`SAYA_AGENT_MAX_CONTINUATIONS`.
When the question's material definition is ambiguous and the confirmed
context does not resolve it, the agent may ask one focused question instead
of assuming: the turn ends with a `clarification_needed` event (the TUI
renders it as a Question block), and `saya ask` exits `6` — the paused
class, "needs input", not an error — so a script can tell the two apart.
A settled `ask` classifies on the question token's first stop reason: a user
Ctrl-C exits `130`; a budget stop exits `6` with the
truthful wording "the run stopped on its `<dimension>` budget; any answer it
produced is partial or absent" (`logical-requests`, `requested-tool-calls`,
`elapsed-time`, `reported-tokens`, `download-bytes`); an owner failure — the
run's sink could not record answering observations — and a provider/agent
error both exit `5`. A budget or owner-failure stop that latched first keeps
its class and wording even through a later Ctrl-C. The plain REPL prints the
same truthful wording as a terminal diagnostic for a settled budget stop,
and nothing when no budget stop latched.
Two live limits worth knowing: only the newest collapsed TUI group can be
expanded (the transcript has no per-block cursor, so older groups cannot be
reached), and groups are sparse in practice (assistant text between calls
is a boundary, so most calls stay one-member groups — a real session
collapsed exactly one group). When the provider reports token
usage for a call, `ask` also emits a `usage` event carrying those counts — one per
provider call, labelled `call: "answer"` for the answering rounds and
`call: "extraction"` for the post-turn learning call, so a script can sum the answer's
tokens separately from the learning call's and compute a cache hit rate over the answer
alone. A provider that reports no usage emits no `usage` event at all: absence means
"unknown", not zero, and an unreported cache figure serialises as `null` where a
reported zero serialises as `0`. `/history` lists saved session IDs
in recent-first order. The slash commands `/connect <profile>`, `/include <profile>`, and `/exclude <profile>` manage live database connections in interactive sessions: `/connect` sets the primary profile, `/include` adds secondary live read-only database connections (skipped if connection fails), and `/exclude` removes them. `/connect`, `/privacy`, `/model`, and
`/provider` are per-session overrides that apply to the open conversation at
once; supported
providers are `ollama`, `openai`, `openai_compatible`, `anthropic`, and `gemini`,
and the named providers listed in the configuration reference (for example
`/provider groq`, which sets that provider's endpoint, default model, and key
variable for the session).

Typed bare, `/model` and `/provider` list what can be chosen. In the full-screen
terminal each opens a picker: type to filter, `↑`/`↓` to move, `Enter` to apply,
`Esc` to close; `Enter` applies exactly what `/model <name>` or `/provider
<name>` would. The model picker shows the bundled catalogue's models for the
current provider first, with the context window and list price (or "unknown"),
then the models the provider itself lists. That listing is requested only when
the picker opens: an OpenAI-compatible `GET /models` or Ollama `/api/tags`, at
most 200 entries, a 2 MiB response cap, and a 5-second limit. If it fails, the
catalogue list is shown with a one-line reason; Anthropic and Gemini show the
catalogue only. A name the list does not hold can still be typed and applied.
The plain terminal front prints the same lists as numbered text (the catalogue
rows only, up to 50).
When attached to a terminal, each interactive prompt shows a one-line status
header (active profile, any included databases, provider/model, approval mode,
workspace root, host lane, and privacy/cloud data-sharing state) followed by the
`saya> ` input marker,
with command history recall (Up/Down) and standard line editing. Piped input
uses a plain line reader so scripts and CI behave predictably. `--plain` (or
`SAYA_PLAIN=1`) runs that same line REPL on a terminal instead of the
full-screen TUI, over the same chat session, and `--turn-file` is unchanged by
it. Interactive prompts carry bounded prior user/assistant
turns, and `--continue`/`--resume` reconstruct redacted history with saved
provider settings; a successful resume also retires the old session's SQL
capture, last query, and agent-capture gap, so a re-run entry binds to the
resumed session (refusals and failed loads change nothing).
`/clear` removes the canonical turns as well as visible context, and re-arms
the automatic-compaction trigger after a failure latch (a successful
compaction re-arms it too). Tool arguments, responses, credentials, headers,
and rows are never restored into provider history.

In the full-screen TUI, `/setup` hands the terminal to the guided setup: the
interface gives the terminal to the same wizard `saya setup` runs in the
normal screen and takes it back when the wizard finishes, is cancelled
(Ctrl-D), or fails — typed-ahead input is dropped and the transcript reports
where control stands. It takes no argument, and only the full-screen TUI
offers it: the piped REPL and `--turn-file` refuse with the pointer to run
`saya setup` from your shell. The wizard writes your user configuration
(`config.toml`/`connections.toml`), and the closed wizard's result is
applied immediately: the TUI runs the same reload `/reload` runs and shows
one block — `Guided setup closed.` plus the reload report. When the wizard
was cancelled (or wrote nothing) the report reads `Configuration is
unchanged.`; when it added a profile, the running session adopts it — the
first screen's database line and `/connections` follow without a restart.
A reload that fails (a file the wizard wrote does not load) says so and
keeps the configuration the session already had; a wizard that exits
non-zero or fails reports that and never reloads.

When the compaction mode is `auto` — the default (`manual` compacts only on
an explicit `/compact`, and `off` also silences the context-window warning) —
a finished turn at or above 95% of a known context window, measured by the
last answering call's reported input tokens, runs the same compaction
`/compact` runs, one at a time (the trigger fires past 100% too). Absence is
not zero: with no provider report or an unknown window there is no decision,
never a trigger. A pending clarification is not authority for the trigger,
and a cancelled, stopped, continued (an admitted provider continuation), or
truncated (a budget salvage) turn never compacts. When an automatic
compaction fails, its line says "It will not retry on its own; run /compact
to try again", and the trigger stays silent until `/clear` or a successful
compaction re-arms it.

A saved session summary also carries your notes, the files and checks
recorded earlier; each request shows them as untrusted context, with file
status re-checked against disk (up to 16 files) and checks labelled
historical.

The status header's `ws:` segment names the
session's bound workspace root — the git worktree top above the launch
directory, or a `--workspace <dir>` statement, pinned into the session record
and re-opened on a resume from anywhere — or `ws:unbound`, the outside-a-worktree
shape where the write-shaped tools are absent and the workspace reads refuse.
A session's workspace is what the file tools are contained to, and the root a
sandboxed `shell` call is confined to; the session's lock lives outside it, at
`~/.local/share/saya/sessions/<id>/`, where no file tool and no child can
reach it. The status header's `host:` segment names the host-command lane:
`host:unsandboxed` where the lane composed, `host:off` where it did not, plus
`deny:<names>` where the session's deny list is non-empty. The host lane is
the unsandboxed route of the `shell` tool: it runs programs
unsandboxed — as your user, with your whole filesystem and network. Its
guarantees are not the sandbox's: the contained lane's sandbox bounds do
not apply here. Under bypass, a hostile workspace file is effectively
arbitrary code execution as the user. The deny list bounds the direct ask
only — a denied `curl` does not stop an allowed `make` from invoking curl,
nor a renamed copy (`mycurl`, a symlink or copy of curl) asked under its own
spelling: deny matches the program the ask runs, reading through
`command`/`builtin`/`exec`, `env` with options, a path's basename, a shell's
`-c` script, `eval`'s script, the launchers that run a later program
(`timeout`, `nice`, `nohup`, `stdbuf`, `time`, `xargs`, `find`'s `-exec`), and
an interpreter's inline code it cannot read, never the content or the resolved
identity of what runs.

`connection schema PROFILE` and interactive `/schema` authenticate and fetch
live metadata before updating the local schema cache. If a later live attempt
fails, the command may return cached metadata only with an explicit stale
diagnostic. `--refresh` and `/schema refresh` invalidate first and therefore
never fall back. Agent schema tools use the same post-live-connection fallback;
cached metadata never enables query execution without a live connector.

`config init` creates `config.toml` and `connections.toml` in your user config
directory; `--project` writes the `.saya/` pair in the current directory
instead. It is credential-free, refuses to overwrite either file,
and makes a best-effort rollback after an ordinary creation error; it is not
crash-atomic. Use `--format text|json|ndjson` for a stable result envelope;
errors and diagnostics remain on stderr.

## Slash commands

The table below is generated from the surface's one catalogue
(`crates/saya-cli/src/slash/catalog.rs`), the same rows `/help` prints, the
completion popup completes and the `Ctrl+K` palette lists: a command's name,
the arguments its usage line states, its one-line description and the other
spellings that resolve to it. Add a row there and the table follows; a page
that stops matching it fails the documentation suite, so the two cannot drift.
A command hidden from every surface this release — `/run`, `/runs` and
`/recovery` — still parses and runs when typed, and is offered nowhere, so it
is not in this table.

<!-- generated: slash commands -->

| Command | Arguments | What it does | Aliases |
| --- | --- | --- | --- |
| `/start` | `[--id <id>] <task> [--write path] [--database-profile name] [--tools name,...] [--plan] [--in-place] [--checkout] [--approve]` | Start a job for long or background work; ordinary work is just a message | — |
| `/job` | `<export\|events\|review\|apply\|resume\|list\|show\|cancel\|doctor\|setup\|reconcile\|worktrees\|rewind\|approve\|deny\|message\|pause\|continue\|cancel-child\|follow-up> …` | Operate a durable job's lifecycle (review, apply, resume, list, show, cancel, and the rest) and its child controls | `/follow-up`, `/approve`, `/deny`, `/message`, `/pause`, `/cancel-child` |
| `/continue` | `[<id> <agent>]` | Continue the turn that paused: it sends the message Continue. The <id> <agent> spelling is the job control /job continue for this release | — |
| `/connect` | `<profile>` | Replace the active database profile | — |
| `/connections` | — | List configured database connections | — |
| `/include` | `<profile>` | Add a secondary database profile to query scope | — |
| `/exclude` | `<profile>` | Remove a database profile from query scope | — |
| `/provider` | `[name]` | Set or view the AI provider | — |
| `/model` | `[name]` | Set or view the AI model | — |
| `/privacy` | `[on\|off]` | Enable or disable data sharing privacy | — |
| `/mode` | `[ask\|accept-edits\|plan\|bypass\|read-only\|never]` | Set the session's consent mode: ask, accept-edits, plan, bypass, read-only, or never | `/approvals` |
| `/schema` | `[refresh]` | Inspect or refresh database schema | — |
| `/sql` | `<query>` | Run a raw SQL query against the active profile | — |
| `/export` | `[--snapshot\|--refresh] [--overwrite] [--rows N] [--format csv\|json\|md] <path>` | Export the last query's fresh result, or the captured /sql result with --snapshot; a .md path writes today's Markdown report | `/report` |
| `/investigation` | `save\|list\|show\|run\|export\|import\|delete` | Save, list, show, run, export, import, or delete a saved investigation | `/investigations` |
| `/chart` | `[type] [path]` | Re-run the last query and render the fresh result as an HTML chart | — |
| `/explain` | `[sql]` | Explain the given or last SQL statement | — |
| `/clear` | — | Clear current session context | — |
| `/undo` | — | Undo the last turn's file edits: restore the run's checkpoint taken before that turn | — |
| `/rewind` | `[<id>]` | List the run's checkpoints, newest first, or restore the one you name | — |
| `/compact` | `[--new-session]` | Summarise older turns to shrink working memory; --new-session continues in a smaller successor | `/rotate` |
| `/notes` | `[set <text>\|clear]` | Your notes on this session's saved summary: show, set, clear; separate from /preferences and /remember | — |
| `/sessions` | `[list\|delete <id>\|export [path]]` | Browse saved sessions: list, delete or export one; bare opens the picker, and choosing a row resumes it | `/history` |
| `/preferences` | `[list\|add <text>\|edit <id> <text>\|forget <id>\|forget-all]` | Explicit per-worktree guidance you confirmed: list, add, edit, forget; never permissions; separate from /remember | — |
| `/resume` | `[<id>]` | Resume a saved session by id, in a running session too; bare opens the picker (the recent ids on the line REPL) | — |
| `/setup` | — | Run the guided setup (full-screen terminal only) | — |
| `/reload` | — | Re-read the configuration between turns: applies what is safe now, says what needs a new session. Data sharing and host commands never change in a running session. | — |
| `/columns` | `[name,name,… \| all]` | Choose which columns wide result tables show | — |
| `/contracts` | `<list\|show\|queue\|confirm\|reject\|confirm-all\|export\|import>` | The knowledge store: list every contract, show one object's contract, review and decide the queue, and export or import the context | `/contract`, `/queue`, `/confirm`, `/reject`, `/approve-all` |
| `/remember` | `<table> <kind> <value…>` | Store a confirmed contract claim | — |
| `/forget` | `<id>` | Tombstone a contract claim so recall excludes it | — |
| `/allow` | `<scopes…>` | Seed pre-authorised scopes into this session's grant store | — |
| `/permissions` | — | One read-only view: the mode, the grant store, the deny list, the host lane and data sharing; `saved` lists and `forget <prefix>` removes always-allow rules | `/grants` |
| `/doctor` | — | Diagnose config: secrets, provider endpoint | — |
| `/status` | — | One panel: the session, the model, the workspace, the instruction sources and the limits in force. It only reads; /doctor is the command that checks | `/workspace`, `/context` |
| `/usage` | `[--limit <usd>]` | This session's requests, prompt, cached and completion tokens, reported cost and context share; --limit <usd> sets a cost ceiling | — |
| `/thinking` | `[on\|off]` | Toggle display of the model's chain-of-thought | — |
| `/tasks` | `[clear]` | Show the session's task list, or clear it with /tasks clear | — |
| `/diff` | `[session\|turn]` | What this session changed, net per file; /diff turn is the last turn's pane | — |
| `/init` | `[guidance]` | Draft this workspace's AGENTS.md: the model reads the project and writes it through the normal edit approvals | — |
| `/review` | `[guidance]` | Review the working diff read-only: findings ranked by severity with file:line | — |
| `/help` | `[command]` | Show help for slash commands | — |
| `/exit` | — | Exit the REPL | `/quit` |

<!-- end: slash commands -->

## Keys in the full-screen session

The keymap is one table read by the surface (`crates/saya-cli/src/front/tui/keys.rs`),
and the `?` key sheet draws the presses valid in the state you are in — the
approval answers only while a card asks, the mode cycle only while the line is
yours. `--plain` (or `SAYA_PLAIN=1`) runs the line REPL on a terminal instead,
where editing is the reader's `Up`/`Down` recall and no key below applies. The line REPL has no `@` list: `@path` there is typed by hand, and a mentioned file is attached on send the same way.

**Images.** A message that names a `png`, `jpg`/`jpeg`, `gif` or `webp` file
sends the image itself, not its bytes as text: an `@path` mention, or a path the
terminal inserts when you drop or paste a file (quoted, with backslash-escaped
spaces, or as a `file://` URL; absolute or relative to the workspace). Each
attached image shows as `image attached: name (W×H, size)`. The bounds are the
`read` tool's: at most 4 images per message and 3 MiB each, refused whole when
larger; a private path is refused with the `read` tool's sentence; a relative
path stays inside the workspace. An absolute path outside the workspace is read
only because it is in the text you typed or dropped — a path inside a file, a `!`
command's output or a tool result is never an image. A refused or extra image
stays in the message as text, with one line saying why; a name that does not
exist is plain text. The image rides that message only. A message with no image
sends exactly the request it always did. Where the model is known not to take
images (`[ai] accepts_images`), the message is refused in one line and nothing
is sent; where it is unknown, the provider answers. The line REPL (`--plain`)
reads the same paths typed in the line.

| Key | What it does |
| --- | --- |
| `Enter` | Send the line; with a turn running, queue it behind that turn |
| `Alt+Enter` | Break the line inside the message |
| `Ctrl+T` | While a turn runs, steer it: send the composed text into the running turn. It is delivered at the loop's next safe point — after the current tool results, before the next model request — as a message the model reads, and the transcript marks it `↳ steered`. At most four steers may wait; a command line (`/…`, `!…`) is not steered, and a text over 2048 bytes is refused. If the turn ends before the text is delivered it is sent as the next turn, once, ahead of any queued line. `Enter` still queues the line for the turn after, and `Esc` still stops the turn. The line REPL (`--plain`) has no live steering: a line typed during a turn is queued as before |
| `!` first on the line (spaces before it are fine) | Run the rest as a command yourself — `!git status` — and show its output in the transcript; see [Running a command yourself](#running-a-command-yourself-command). `!` alone says how it works; `\!` sends a message that starts with `!` |
| `Backspace` | Delete the last character |
| `↑`, `↓` | Recall the previous or next line from the input history; `↓` past the newest brings the draft back |
| `Ctrl+R` | Search the input history: type to narrow, `Ctrl+R` again steps one match older, `Enter` takes it, `Esc` closes the search |
| `Ctrl+K`, or `/` on an empty line | Open the command palette over the catalogue below: `↑`/`↓` choose, `Enter` runs or fills the selected command, `Esc` closes. A non-empty line keeps its `/` |
| `Ctrl+O` | Show every step of every turn in full — its whole command and the outcome it reported — or fold the transcript back to one line per step. A turn's steps are visible either way: a settled turn no longer hides what it ran |
| `Ctrl+D` | Show the diff of every file the last turn that wrote changed: `↑`/`↓` walk the files, `PgUp`/`PgDn` a screen at a time, `Tab` switches to the whole session (what every recorded edit changed, net per file, as `/diff` prints it) and back, `Esc` closes it. With nothing changed the key does nothing |
| `Tab` | Move the keyboard between the composer and the open approval panel: the panel answers only while it holds it |
| `@` in the composer | Open a list of the connected database's tables (labelled `table`) and the workspace's files (labelled `file`), narrowed as you type: a substring of the relative path, with matches at the start of a path segment first. The list shows at most 200 rows and is walked on first use with the file tools' own search, so ignored files and private ones (`.env*`, keys, private dot-directories) are never listed. When a bound (5000 entries visited, 500 paths held, 200 ms) stops the walk it says `more files; keep typing` and walks again for what you type. The listing is kept for the session and walked again after a turn that changed files. With no workspace the list is the tables alone |
| `Tab`/`Enter`, `↑`/`↓`, `Esc` in the `@` list | Insert `@name` for the row the list points at, choose among the rows, or close the list without taking one. A mentioned file is attached to the message when it is sent, bounded as before; a missing or refused path attaches nothing |
| `?` on an empty line | Open the key sheet; `Esc` closes it |
| `Shift+Tab` | Walk the mode cycle: `ask → accept-edits → plan → bypass`, skipping `bypass` when it is withheld. `read-only` and `never` are reachable only by naming them. Refused with a note while an approval card is open |
| `Esc` while a turn runs | Stop that turn: the run stays open, and a helper the turn launched is stopped with it |
| `Esc` twice on an empty line, with no turn running | Put the last message back in the composer, to edit and send again. Sending it replaces that turn: the previous turn's file changes are rewound first (a file another run changed since is skipped and named), and the confirmation line says what was undone |
| `Esc` on an approval card | Deny the call it asks about |
| `y` or `a` | Allow the call the card asks about once |
| `s` | Allow calls like it for this session (only when the card offers a session grant) |
| `n` or `d` | Deny the call |
| `v` | Show the card's whole body, or fold it back |
| `↑`, `↓` on a card, `PgUp`, `PgDn` | Scroll the body the card withholds, a line or a screen at a time |
| `Ctrl+G` | Drop the line held behind the running turn |
| `Ctrl+J` | Open the background jobs drawer: `↑`/`↓` choose, `Enter` opens the selected job, `a` opens the card for the call it waits on, `x` asks before cancelling (`y`/`n` answers), `Esc` closes |
| `Alt+↑`, `Alt+↓` | Move the block cursor to the older or newer transcript entry |
| `Enter` or `→` in cursor mode | Expand the block the cursor holds (`←` folds it) |
| `c` in cursor mode | Copy the focused block's source text |
| `i` in cursor mode | Show the focused block's provenance line, or take it away |
| `Esc` in cursor mode | Leave cursor mode |

`/mode` with no argument opens a picker over the same six values: `↑`/`↓`
choose, `Enter` states the mode, `Esc` cancels without stating anything.
`plan` is the read-only member of the cycle: it advertises the read-shaped
tools plus `submit_plan`, hides the write family, `shell` and the MCP servers,
and puts the plan to the session's own approval. Leaving `plan` closes that
again, so re-entering it asks afresh.

## Global flags

The flags below shape a launch. `--help` states each in one line; the details
live here.

- `--continue` continues the most recent session. It is not global: its only
  consumer is the interactive session it sits beside, and a run is not a
  session — `saya run --continue` is a usage error, never a silently ignored
  intent. The pre-subcommand spelling (`saya --continue run`) is refused by
  the dispatch guard.
- `--resume <id>` resumes a saved session by id.
- `--workspace <dir>` binds the session's workspace root explicitly,
  canonicalised and pinned into the session. Without it the root is the git
  worktree top above the launch directory, and outside any worktree nothing
  binds: the write-shaped tools stay hidden and the workspace reads refuse.
  Session only.
- `--allow <scopes>` seeds session grants at launch in the `--allow` grammar.
  Session-only: a subcommand is not a session — `saya ask` and `saya run`
  refuse it rather than silently ignoring a stated intent.
- `--deny <program>` (repeatable) states the session's deny list of bare
  program names: a user-stated refusal evaluated before every grant, every
  approval prompt, and bypass, at every session door that execs a program by
  name — the `shell` tool, whose copy of the list
  is a deny rule in the `[permissions]` set it decides first. The rule reads
  the program a command really runs, so a `command`/`builtin`/`exec` prefix,
  an `env` with options, a path (`./curl`, `/usr/bin/curl`), a launcher that
  runs a later program (`timeout`, `nice`, `nohup`, `stdbuf`, `time`, `xargs`,
  `find`'s `-exec`), and a shell's or `eval`'s script do not name it
  differently; a script past the recursion bound, one that cannot be read, and
  an interpreter's inline code it cannot read (`python3 -c`, `perl -e`,
  `awk '…'`) are refused rather than allowed. Refusal-only: it composes
  nothing. Session only; `saya ask` and `saya run` refuse it.
- `--allow-command <prefix>` (repeatable) allows a command prefix on the host
  without asking: matched word by word, so `cargo test` covers
  `cargo test -p x` and never `cargo testx`. Every segment of a compound
  command must match, and a command containing a substitution or heredoc is
  never allowed. Adds to `[permissions] allow`; it never widens `read-only`
  or `never`.
- `--deny-command <prefix>` (repeatable) refuses a command prefix in every
  mode, `bypass` included, with the same word-by-word match as
  `--allow-command`. Adds to `[permissions] deny`; a deny rule wins over any
  allow rule.
- `--turn-file <path>` reads one turn from the file instead of stdin, runs
  exactly that turn, then exits. The bytes reach the turn unaltered — blank
  lines, trailing whitespace, code fences — where piped stdin reads line by
  line and folds layout. Session-surface only; `saya ask` and `saya run`
  refuse it. See [Scripted turns](#scripted-turns---turn-file).
- `--mode <mode>` states the session's consent: `ask`, `accept-edits`, `plan`,
  `bypass`, `read-only`, or `never` — the same six values `/mode` and Shift+Tab
  switch between — and overrides whatever the launch or a resumed record
  carried. It is one axis: `read-only` and `never` are modes here, not a second
  flag's vocabulary. `bypass` is refused for a session unless
  `[permissions] allow_bypass` is true in your user configuration; `saya -p`
  accepts it ungated. See [Switching the session's permission
  mode](#switching-the-sessions-consent-mode-mode-shifttab---mode).
  `plan` is the one value a subcommand cannot run: `saya run --mode plan` and
  `saya job` refuse it, because nobody is there to answer the plan.
- `--approval-mode <mode>` and `--permission-mode <mode>` are **deprecated
  aliases** of `--mode`, accepted for one release and removed in the next; each
  says so on stderr. `--approval-mode` spells the four consent values (`ask`,
  `read-only`, `never`, `bypass`); `--permission-mode` is session-surface only
  and spells the same mode `--mode` does. Stating two of the three is refused —
  they are spellings of the same consent, and which one won would depend on the
  order the checks ran in. Under a headless surface (`--non-interactive`, or no
  terminal) the default is `never`, which advertises no `shell`: `--mode
  bypass` is how a headless job gets a host shell. `saya -p` also reads it as
  the one-shot consent. See [The fourth approval
  mode](#the-fourth-approval-mode-bypass).
- `--tools <name,...>` narrows the model tools a surface advertises; see
  [Choosing model tools](#choosing-model-tools---tools-and-tools-allow).
- `--profile <name>`, `--model <name>`, and `--provider <name>` override the
  configured connection profile, model, and provider for this invocation.
- `--include-profile <name>` (repeatable) connects additional read-only
  databases alongside the active profile.
- `--agents-max-children <n>` and
  `--agents-max-concurrent-model-requests <n>` bound a job's helper children
  and its in-flight model requests.
- `--coding-max-logical-model-requests <n>`,
  `--coding-max-physical-transport-attempts <n>`,
  `--coding-max-elapsed-seconds <n>`, and `--coding-max-job-tokens <n>` bound
  a job's requests and wall clock. The token threshold counts
  provider-reported usage only: missing usage is unknown, and
  already-admitted concurrent requests may overshoot it.
- `--max-rows <n>` overrides the configured row cap for query results.
- `--candidates <n>` answers with the best of N independent attempts
  (default 1). Each attempt is a full agent run, so N attempts cost roughly N
  times as much.
- `--format text|json|ndjson` sets the output format (default `text`).
- `--non-interactive` runs without any terminal interaction (CI-safe;
  approvals deny).
- `--config <path>`, `--connections <path>`, and `--env-file <path>` name the
  config, connections, and SAYA_* env files explicitly (never an implicit
  `.env`).
- `--allow-data-sharing` and `--no-data-sharing` force cloud data sharing on
  or off for this invocation, overriding any config layer.
- `--trust-project-config` accepts security-critical settings
  (`ai.base_url`, `ai.api_key`, `ai.allow_data_sharing`, `run.read_only`)
  from the project layer's `.saya/config.toml`. Off by default: a cloned
  repository is untrusted.
- `--no-color` disables coloured output.
- `--theme <auto|dark|light|ansi|dark-colorblind|light-colorblind>` sets the
  TUI theme. It defaults to the `[ui] theme` config setting, then `auto` (ask
  the terminal for its background, then honour `COLORFGBG`, falling back to
  dark). Absence of the flag never overrides config; an explicit `--theme auto`
  does.
- `--show-thinking` shows the model's chain-of-thought in the transcript as
  it streams. Off by default: thinking is verbose and restates database
  contents in prose. Display only — reasoning is never persisted to a session
  file.
- `--verbose` prints extraction-trace diagnostics: why a learned fact was or
  was not recorded after a turn (the "memory didn't record" gate), and local
  phase timing diagnostics for agent turns.

The `--plan` flag of `saya start` needs an interactive operator to answer and
at least one `--write` path to open; its approval opens the write surface for
the rest of the job. `--in-place` captures tool edits as before-images and
creates no checkout. `saya job reconcile` lists or records what blocks an
interrupted job from resuming; it never refunds a charge or re-runs anything,
and it is only for a job that is not running anywhere — a live in-flight
effect looks the same as a crashed one.

## Shell completions: `saya completions`

`saya completions --shell <shell>` prints a completion script for subcommands
and flags to stdout; `<shell>` is `bash`, `zsh`, `fish` or `powershell`. Install
it once and restart the shell:

```sh
# bash
saya completions --shell bash > ~/.local/share/bash-completion/completions/saya

# zsh (the directory must be on $fpath, before compinit runs)
mkdir -p ~/.zfunc && saya completions --shell zsh > ~/.zfunc/_saya

# fish
saya completions --shell fish > ~/.config/fish/completions/saya.fish
```

```powershell
# PowerShell: load it from your profile
saya completions --shell powershell | Out-String | Invoke-Expression
```

To make PowerShell load it in every session, add that line to the file named by
`$PROFILE`. Regenerate the script after upgrading saya so new subcommands
complete.

## Try it: `saya demo`

`saya demo` builds a deterministic synthetic SQLite database — 240
customers, 560 orders, and 123 customer_contacts rows — and opens it
read-only in an interactive session. No AI provider is needed for schema
browsing and `/sql`; asking questions in plain language needs a configured
provider.

The fixture is designed to exercise tricky SQL: nulls in emails and amounts,
a `customer_contacts` table that multiplies rows when joined, order dates
straddling the year boundary (2025-12-31 against 2026-01-01), and statuses
(`active`, `inactive`, `churned`) that disagree with recent-order activity
for some customers — so "active customer" has two defensible meanings:
`customers.status = 'active'`, or ordered in the last 90 days of the data.

```bash
saya demo            # build (or reuse) the fixture, then open the TUI
saya demo --reset    # rebuild the fixture even when one exists on disk
```

The database lives under the platform data directory at `saya/demo/`
(`demo.sqlite3` plus a generated `connections.toml` with a `demo` profile);
set `SAYA_DEMO_DIR` to place it elsewhere. Without a terminal (or with
`--non-interactive`) the command launches nothing: it prints the database
and connections paths, the launch command (`saya --connections … --profile
demo`), and example SQL to try.

## Guided setup: `saya setup`

`saya setup` is an interactive flow: choose an AI provider and a database
profile, review the exact file changes, probe, then confirm. Nothing is
written until you confirm, and no prompt ever asks for a secret value — the
API key is requested only as an environment-variable **name**, and its
presence (never its value) is reported.

- **AI provider** — five choices: ollama (local, default base URL,
  no key), openai, openai_compatible (asks for its base URL), anthropic, and
  gemini; plus skip.
- **Database** — all six engines: sqlite, postgresql, mysql,
  snowflake, clickhouse, and bigquery; plus skip. Snowflake offers its three auth paths — keypair (a private
  key file path plus an optional passphrase env name, recommended), browser
  SSO (no secret), or a password taken only as an environment-variable name
  — and the browser-SSO probe opens the browser **only after explicit
  consent** ("This opens your browser to sign in to Snowflake. Continue?");
  declining skips that probe entirely. Warehouse fields not needed by the
  chosen auth (warehouse, database, schema, role) are asked with blank
  skipping each.
- **Review** — the exact TOML that will be written, before anything is
  written. An existing `connections.toml` is appended to: the existing bytes
  are kept as an exact prefix and a new profile block is added (a profile
  name that already exists is refused). An existing `config.toml` is never
  modified — setup prints the `[ai]` snippet for you to apply yourself.
- **Probes** — one at a time, 15 seconds each. The database probe checks the
  connection; the provider probe runs only with explicit consent, states
  that a request will be sent, and sends only the word "ping" — no schema,
  no rows. A failed probe does not block writing; it says so and leaves the
  choice with you.
- **Commit** — files are backed up privately (`.setup-backup/`) before
  replacing, writes go through private temp files and atomic renames, and a
  reload check verifies the result loads. A failed reload restores the
  originals. An interruption mid-commit leaves a recovery marker that later
  startups warn about (stderr); the next `saya setup` offers to restore or
  finish the interrupted write. A restore step that fails says which file it
  could not restore, keeps the recovery marker, and exits `2` — setup never
  reports success it did not achieve.

`saya setup` needs a terminal. With `--non-interactive` or no TTY it prompts
for nothing, writes nothing, and exits `2` with guidance to
`saya config init` (starter templates) or `saya demo` (sample database).
A cancelled flow changes nothing and exits `0`.

The first screen names the ways to start: coding in the project, guided
setup of AI and a database through the in-session `/setup`, the sample
database with `saya demo`, and `/provider`/`/model` for the AI commands;
once a schema is cached, the empty state shows up to three starter questions
derived from it.

## Saved investigations: `saya investigation`

A saved investigation is one portable JSON document: an exact, bounded,
read-only SQL statement plus its name, description, dialect, connection
alias, and referenced tables — no credentials, rows, results, prompts, or
machine-specific identity. Saving validates the SQL
with the same read-only gate execution uses but never executes it, never
connects, and never involves an AI provider. **Literals are stored verbatim:
review the SQL before sharing**, and the command says so where you save.

Documents live at one file per id under the platform data directory
`investigations/` (set `SAYA_INVESTIGATIONS_DIR` to place them elsewhere),
mode `0600` in a `0700` directory, capped at 500 documents. Ids are derived
from the name plus a hash suffix, so they are always safe filename stems —
`investigation list` prints them. Per-machine state (the review binding) is
kept separately under `investigations/local/<id>.json` and is never
exported. Every write to the collection — save, import, delete, binding
updates — is exclusive across processes: mutations run under a repository
lock and a create never replaces an existing document, so a conflicting
concurrent writer is refused (`the saved investigation changed underneath
this command; retry`) instead of silently overwriting.

Subcommands:

- `saya investigation save --name <NAME> [--description <TEXT>] [--sql <SQL> | --file <PATH>] [--connection <PROFILE>] [--param-spec <SPEC>]…`
  — store the exact SQL as a new document (revision 1); with neither `--sql`
  nor `--file`, and stdin piped in, the statement is read from stdin. The
  SQL is checked by the read-only safety gate for the target dialect;
  multi-statement or write SQL is refused (exit `4`). Credential-shaped
  content is refused (exit `2`), not redacted — the document keeps SQL
  semantics exactly. The saving profile is recorded locally as the review
  binding. It prints a short confirmation (id, name, connection, the SQL on
  one line, where documents live, the review note); `show` prints the whole
  document.
- `saya investigation list [--limit <N>] [--offset <N>]`
  — one line per saved investigation (id, revision, dialect, connection,
  name), at most 50 per page; unreadable documents appear as warnings, not
  failures.
- `saya investigation show <ID>` — print the exact definition as JSON plus
  this machine's local review binding (the opaque profile identity is never
  printed).
- `saya investigation edit <ID> [--name <TEXT>] [--description <TEXT>] [--sql <SQL> | --file <PATH>] [--param-spec <SPEC>]…`
  — change the stored fields you pass (everything else is kept; the id,
  dialect, and connection alias never change) and store the result as a
  **new revision**. The replacement SQL crosses the same read-only gate and
  credential-shape refusal, and the edit leaves the local review binding on
  the old revision, so the next run needs `--revalidate` — exactly like any
  other edit. At least one field is required.
- `saya investigation delete <ID> [--revision <N>]` — delete the document
  and its local binding; the current revision is checked first, so a
  document changed underneath the command is refused rather than deleted
  unseen.
- `saya investigation export <ID> <PATH> [--overwrite]` — write the portable
  definition to a file for sharing. Only the definition travels; the write
  is atomic and an existing destination needs `--overwrite` (directories and
  symlinks are refused).
- `saya investigation import <PATH>` — read a definition file, validate the
  whole document (including re-gating the SQL), print a preview (SQL,
  dialect, connection requirement), and store it **without a binding**.
  Nothing is executed and no connection is made. Identical id and content is
  an idempotent no-op; the same id with different content is a conflict
  (exit `2`). The first run afterwards needs `--connection`.
- `saya investigation run <ID> [--connection <PROFILE>] [--revalidate] [--report <PATH> [--rows <N>] [--overwrite]] [--param <NAME=VALUE>]…`
  — replay the saved SQL against an explicit local connection: the same
  bounded, read-only query path as `saya query`, with no AI provider
  involved. The target comes only from `--connection` or the stored local
  binding — never the active or default profile. A dialect mismatch is
  refused (exit `2`).

### Parameters for saved investigations

A saved investigation's SQL may bind values by name with `:name`
placeholders — `WHERE region = :region`. Declare them at `save` with
`--param-spec name:type[:required]` (repeatable), where type is `string`,
`integer`, `boolean`, `decimal`, `date`, or `timestamp` and the third part
marks the parameter required (the default is optional):

```bash
saya investigation save --name "orders since" \
  --sql "SELECT count(*) FROM orders WHERE status = :status AND order_date >= :min_date" \
  --param-spec status:string:required \
  --param-spec min_date:date
saya investigation run orders-since-3f9a1c2b \
  --param status=active --param min_date=2026-01-01
```

Only the `:name` placeholder form is accepted (positional `$1`, `?`, and the
rest are refused), and every declaration must appear in the SQL and every
placeholder must be declared. Bind values with `run --param name=value`
(repeatable); the literal `null` binds a typed null, and an omitted optional
parameter binds a typed null too. Values are parsed strictly as their
declared types and bound natively by the engine at execute time — never
spliced into the SQL text — and are **never stored anywhere**: the evidence
record carries the parameter names and a SHA-256 digest of the value set,
never a value. Binding errors — an unknown name, a bad value, a missing
required parameter (the error lists every required name with its type) —
exit `2` before any profile or connection work: no connection is ever made
with a bad binding. Engines that bind
natively: PostgreSQL, MySQL, SQLite, and BigQuery; Snowflake with
keypair auth only (other auth paths refuse parameterised SQL before any
network activity); ClickHouse refuses parameterised SQL — fixed
(parameter-free) SQL works unchanged. `investigation edit --param-spec`
replaces the whole declaration list (a new revision, so the next run needs
`--revalidate`), and `/investigation run <id> --param name=value` works in
the TUI.

The review is bound to the definition's revision, the target profile's
identity, and the schema fingerprint of the referenced tables. When any of
the three changes, the run is refused — `review is stale (…)` — until
`--revalidate` is passed; a revalidated run rewrites the binding. This is
deliberate friction: a saved query that silently runs against a changed
table is worse than one that stops. The referenced tables are derived from
the SQL itself at run time — the document's `objects` list is
informational, and `investigation import` refuses a document whose
`objects` do not match its SQL. A table that cannot be resolved against the
live schema, an ambiguous name, or an incomplete dependency analysis makes
the review **unverifiable**: the run is refused (`schema review
unavailable: …`) unless `--revalidate` is passed, and such a run is never
recorded as reviewed — a revalidated unverifiable run rewrites the binding
without a schema fingerprint, and the next unverifiable run is refused the
same way. Quoted names containing dots (`"orders.v1"`) are kept as one
object, never re-split.

`run` writes a Markdown report with `--report <PATH>`: the same report the
TUI's `/report` writes — exact SQL and provenance by default, result rows
only with `--rows <N>` (at most 100). The report is written only after a
successful replay, and an existing destination needs `--overwrite`.

Exit codes follow the global scheme: `0` ok; `2` usage and domain errors
(unknown id, id conflict, stale review, credential-shaped SQL, an unusable
document, a parameter binding error); `3` store unavailable or
connection/config failure; `4` a safety/query refusal. Exit `5` (agent)
never occurs here — replay builds no provider.

## Session commands: `/investigation`, `/export`, `/report`

`/investigation save|list|show|edit|delete|export|import|run` is the same
operation module the `saya investigation` commands run, so the two surfaces
cannot disagree. Bare `/investigations` opens the TUI's searchable picker;
`/investigations --list` prints the text listing instead.
Three TUI-only details:

- `/investigation save <name>` takes the name **positionally** — unlike the
  CLI, which spells it `--name <NAME>`. With neither `--sql` nor `--file` it
  saves the
  **latest successful, concrete query** — a `/sql` result or a direct agent
  SQL query — on the connection that actually ran it. Failed or denied agent
  queries never become selectable, and fan-out (`bounded_sql_query_all`)
  never counts; pass `--sql <SQL>` (or `--file <PATH>`) to save different
  SQL, `--param-spec <SPEC>` to declare parameters, and
  `--connection <PROFILE>` to save against another profile.
- `/investigation run <id>` runs in the background: the status bar shows a
  spinner naming the investigation while the replay runs on a worker, and
  the transcript stays usable. Esc or Ctrl+C detaches it — the late result
  is discarded (it never replaces the capture, never writes a report) and
  the query is **not cancelled: it may still be running on the server**.
  Detaching changes only what the UI waits for; the replay's audit row and
  review binding are written exactly as a foreground run's.
- `/investigation run` takes no `--report` flags in the TUI — write reports
  with `/report`.

### The `/investigations` picker

Bare `/investigations` opens a searchable picker over the saved
investigations instead of printing the text listing (which
`/investigations --list` keeps). The picker loads the collection (up to 500
summaries, in list order, each labelled with its age, name, dialect, and
connection) on a worker, filters as you type over id and display name, and
captures navigation and filter typing until you choose: **Enter** shows the
selected investigation through the same adapter `/investigation show <id>`
uses, **`r`** starts the same background replay `/investigation run <id>`
dispatches (the same worker-permit cap and busy refusal — a replay that
still needs `--connection` fails in the worker with the command's refusal),
and **Esc** closes. While the picker is open a bare `r` is the run key, not
filter text — the trade every single-key action on this surface makes. The
picker never writes to the store.

`/investigation edit <id>` edits as a new revision, exactly like the CLI
command: the fields you pass replace the stored ones and the next run needs
`--revalidate`.

### Scripted turns: `--turn-file`

Every scripted (`--turn-file`) run ends with exactly one machine-readable
result, the last stdout line under `--format json|ndjson`:

```json
{"event":"turn_result","status":"completed","exit_code":0,"tools_completed":2,"tools_unfinished":[]}
```

`status` is `completed`, `failed`, `cancelled`, or `budget_stopped`; the
`exit_code` field equals the process exit code in every case: `0` only for a
completed turn (an explicit `/exit` included), `5` otherwise. Unlike `saya
ask`/`saya run`, a cancelled or budget-stopped turn-file run also exits `5`
here, not `130`/`6`. A run that fails before or after its turn (an
unreadable turn file, a store error) still ends with a `turn_result` with
`status: failed` and `exit_code: 2` — the code the process itself exits
with. A configuration that fails to load exits `2` before any turn starts and
prints no result. Under json/ndjson the result goes to stdout; diagnostics and
errors go to stderr. Under `--mode ask`, a launch `--allow` token
can make a tool family usable in a headless run like this one — see
[Headless grants under ask](#headless-grants-under-ask).

The result also carries an honest tool tally: `tools_completed` counts the
tool calls that ran to completion, and `tools_unfinished` names (up to
eight, each capped at 120 characters, overflow as `… and N more`) the calls
the stream requested but never settled — when a run is cancelled, a
cancelled `edit`/`write` may already have written the
file (writes land atomically before cancellation is checked). In `--format
text` mode nothing extra prints for the result itself, except one stderr
line when calls are unfinished:

```
Unfinished tool calls (their effects are unknown — check these files): edit src/lib.rs
```

Send SIGINT (Ctrl-C) to cancel cleanly: the run stops, keeps any partial
assistant text already streamed, starts no new tool call, and ends with the
one `turn_result` (status `cancelled`). SIGTERM is unhandled: the process
terminates immediately, without a result line.

## Charting a query: `/chart`

`/chart [type] [path]` re-runs the last query on the connection that ran it and
renders the **fresh** result as a self-contained interactive HTML chart, then
opens it in your browser. It charts the re-run, never the table already on
screen. With no query yet it says `Nothing to chart yet — run a query first.`,
and a stored query whose connection no longer resolves to the same source is
refused before anything runs — the same guard `/export --refresh` and bare
`/explain` use.

`type` is `bar`, `line`, `area`, `pie`, `doughnut`, or `scatter`, matched
case-insensitively; omit it and the columns choose — two numeric columns chart
as a scatter, a categorical column against a numeric one as a bar. `path` is
the file to write: a path you name is yours, and the session never deletes it.

Without a path the chart goes to a fresh `saya-chart-<hex>.html` in your temp
directory, created new (owner-only on Unix) and never over an existing file or
symlink. Automatic files are removed when the session ends; a path you named
is left alone.

`/chart` runs in the interactive TUI. The headless surfaces (`saya ask`, the
piped REPL, `--turn-file`) answer `chart is only available in the interactive
TUI`.

## Readiness: `saya config doctor`

`saya config doctor` prints the flat diagnosis and exits 0 when a database
profile is selected and its secrets resolve, else 3. Nothing changes without
`--task`.

With `--task <query|ai|coding>` it reports **one** task's readiness as
structured checks, computed from the resolved configuration only — no network
calls, no database connection, no provider call, and no secret value is ever
printed. Exit 0 when the task is ready, 3 when it is not, so a script can
tell:

- `query` — can this config run a database query? Checks `profile` (a profile
  is selected) and `secrets` (every secret reference of the selected profile
  resolves). Ready iff both pass — the same decision the flagless doctor's
  exit code makes.
- `ai` — can this config answer? Checks `provider` (a provider and model are
  configured), `credentials` (a cloud provider's `api_key` reference resolves;
  local providers need none), and `endpoint` (the configured endpoint
  `host:port`, a warning when none can be stated). Ready when no check fails.
- `coding` — can this directory support jobs? The `ai` checks plus
  `workspace` (the launch directory sits inside a git worktree). The database
  is NOT consulted: a ready AI provider with zero profiles is job-ready.

The check names are stable. Text output is one summary line per task plus one
line per check (`✓` pass, `!` warning, `✗` failure); a failing or warning
check that knows what to edit adds a `fix:` line naming the setting or file —
never a secret value:

```
task ai: NOT ready
✓ provider: openai, model gpt-4o
✗ credentials: no api_key reference configured — requests to openai will be unauthenticated
   fix: Set [ai] api_key = { env = "NAME" } in /home/me/.config/saya/config.toml (or export SAYA_AI_API_KEY).
```

For `--task ai`, one extra `quirk` line appears for each provider-specific
request behaviour that applies to the configured provider, endpoint and model
(for example, how OpenRouter takes reasoning effort), each with its reason. At
most eight are shown, and nothing is printed when none apply. The behaviours
come from one table in `saya-agent` that the request builders also read.

With `--format json` or `--format ndjson` the readiness is one `doctor_task`
event on stdout:

```json
{"event":"doctor_task","task":"coding","ready":true,"checks":[{"name":"workspace","status":"ok","detail":"/home/me/project"},{"name":"credentials","status":"ok","detail":"no credentials required for ollama"}]}
```

A check with an edit hint carries it as a string `hint` field; checks that
pass carry no `hint` key at all.

## Which layer supplied a setting: `saya config show --explain`

`saya config show --explain` prints the same effective settings as
`saya config show`, each annotated with the layer that supplied it. Values
stay redacted exactly as without the flag — a secret is still its
`env:NAME`-style reference label, and an environment-sourced setting names
the variable, never the value:

```
ai.model                              gpt-4o  ← user config file (/home/me/.config/saya/config.toml)
run.max_rows                          1000  ← built-in default
ai.api_key                            env:SAYA_AI_API_KEY  ← environment (SAYA_AI_API_KEY)
```

The source vocabulary: `built-in default`, `user config file`,
`project config file`, `env file (VAR)`, `environment (VAR)`, and
`command line (--flag)`; the file layers also name the file path the layer
was read from. Two shapes are worth knowing. `--no-color` resolves through
the ordinary configuration: with the flag, the `output.color` row reads
`output.color never ← command line (--no-color)`. And each `[job]`,
`[limits.job]` and `[agents]` setting appears under its own dotted key —
`job.program_dir`, `limits.job.logical_requests`, `agents.max_children` among
them — annotated with the origin of the layer that supplied it. When the project layer tried to set security-critical
settings, they are listed after a blank line with the reason each was
ignored:

```
Ignored from the project file:
  the project file cannot set ai.base_url: it is security-critical; set it in your user config file or pass --trust-project-config
```

With `--format json` or `--format ndjson` the explanation is one JSON object
with `settings` and `ignored_project_overrides`. Without `--explain`,
`config show` prints exactly what it always printed.

## Saved sessions: `saya sessions`

`saya sessions list` prints one line per stored session, newest first: the
id, its size in KiB, a status (`ok`, or `near-limit` at the store's warning
band), and its age. Sessions whose deletion is pending — a previous `delete`
could not remove every path — are listed separately as
`pending deletion: <id>` instead of reappearing as rows, and the last line
names the storage root. A pending deletion shown by `saya sessions list`
is finished by running `saya sessions delete <id>` again.

`saya sessions delete <id>` deletes exactly one saved session — its record,
its state directory (the recovery checkpoints included), and its staged
temps and quarantined copies — through
the same lifecycle owner the interactive session holds its lock with. It
never prompts, so scripted runs behave identically. A session another
process holds live is refused with the holder's pid and nothing is deleted;
deleting the id of the session you are running is refused the same way.
When some paths could not be removed, the command says so (`N paths could
not be removed; run the same command again to retry`) and a repeat run
converges. What the command deliberately does not delete: **"Project
preferences and typed database knowledge are stored separately and were not
deleted."** Deleting an id that has no saved session says so and creates
nothing.

`saya sessions export <id> [--output <path>] [--overwrite]` writes one saved
session as a Markdown transcript, to keep or hand over. The header names the
session id, its folder (shown as `~/…`), when it started and was last updated,
the provider and model names, and the connection names — never a connection
string, host, user name or key. Each settled turn then shows your message, the
assistant's answer, and each tool step as one line (the step's own words, the
tool name, and its outcome). Database result rows are never part of a saved
session, so they are never in the file, and tool arguments are not saved
either. Direct commands you ran yourself are counted, not replayed
(`3 direct commands not replayed.`). Every string passes through the same
redaction saved sessions use, plus key-shaped tokens, bearer values and your
home directory. The file is `./saya-session-<id>.md` unless `--output` names
another path, is created readable by you alone on Unix, and is never written
over an existing file unless you pass `--overwrite`. An export holds at most
500 turns and 2 MiB; past either limit it ends with a `Transcript cut at turn
N of M` footer saying where and why.

Exit codes follow the global scheme: `0` on success; `2` for every refusal
or failure — unknown or invalid id, live session, the current session, an
incomplete cleanup, an export that would overwrite an existing file, or a
store error.

In an interactive session the same operations are slash commands with the
same behaviour: `/sessions list` prints the same listing (rows, pending
deletions, storage root) and `/sessions delete <id>` performs the same
delete — it never prompts, refuses the current session and any live session
with the same words, and reports pending cleanup the same way. `/sessions
export [<path>] [--overwrite]` writes the session you are in through the same
export, to the same file `saya sessions export` would write. Bare
`/sessions` keeps its per-surface meaning: the text history list in the
headless REPL, and the session picker in the TUI.

## The knowledge store: `/contracts <verb>`

In an interactive session the knowledge store is **one command, eight verbs**.
Each verb runs exactly the operation the headless `saya contracts` subcommand
of the same name runs — same store call, same output.

| Verb | What it does |
| --- | --- |
| `list` | Print every recalled contract for the active profile (bare `/contracts` is `list`) |
| `show <catalog.schema.object>` | Print one object's contract |
| `queue [limit]` | List the candidate claims awaiting review |
| `confirm <claim-id-prefix>` | Confirm one candidate, by the short `ki-…` prefix `/contracts` shows |
| `reject <claim-id-prefix>` | Reject one candidate |
| `confirm-all [--yes] [limit]` | Approve the whole review queue. Without `--yes` the queue is printed and nothing is approved; each candidate still gets the per-item validation `confirm` applies, so some may be refused and every decision is reported by id. **Knowledge claims only — never job approvals**, which are `/approve <id>` |
| `export <path>` | Write the context for another machine |
| `import <path>` | Read a context written elsewhere |

`/contracts <catalog.schema.object>` — a lone token that is not a verb — is
still a `show`, so the old one-token form keeps working.

Five older spellings keep working for one release as aliases of the same
operations, and each prints a one-line deprecation note naming its
replacement:

| Old spelling | New spelling |
| --- | --- |
| `/contract` | `/contracts` |
| `/queue` | `/contracts queue` |
| `/confirm` | `/contracts confirm` |
| `/reject` | `/contracts reject` |
| `/approve-all` | `/contracts confirm-all` (`/approve-all` was never about job approvals) |

`/remember <table> <kind> <value…>` and `/forget <claim-id>` are unchanged:
they are the store's own short verbs, not deprecated spellings. See
[memory.md](memory.md) for what a claim is and how recall uses it.

## Project preferences: `saya preferences`

`saya preferences` manages explicit, per-worktree guidance you confirmed
yourself: short text notes scoped to the current git worktree, stored in
saya's state database separately from typed database knowledge
(`saya contracts`) and from saved sessions. **"Project preferences are
explicit guidance you confirmed for this worktree. They never grant
permissions and are stored separately from database knowledge
(`saya contracts`)."** Nothing is created automatically — never by the
model — and a preference carries no execution authority.

```bash
saya preferences list                   # what this worktree holds
saya preferences add "prefer tabs"      # confirm one preference
saya preferences edit <id> "new text"   # replace one preference's text
saya preferences forget <id>            # remove one
saya preferences forget-all             # remove every preference in this worktree
```

Ids are `pp-…`, printed by `list`. The text must be 1–1024 bytes of plain
text with no control characters, and secret-shaped text (keys, tokens,
passwords, credentials in URLs) is refused, never stored. A worktree holds
at most 64 preferences with a 16 KiB aggregate. The identity is the
canonical worktree root, so a run from a subdirectory of the same worktree
sees the same preferences, and a sibling worktree sees none of them.
`forget` of an id this worktree does not hold is a refusal that changes
nothing. The command never prompts and never reads stdin. Preferences are
sent with each request in this worktree as untrusted guidance, up to 16 KiB;
`/context` is unchanged.

Exit codes follow the global scheme: `0` on success; `2` for every refusal
— no project worktree, refused text, an unknown or malformed id, either
bound, or a store error.

In an interactive session the same operations are slash commands with the
same behaviour and the same words: `/preferences` and `/preferences list`
print the same listing, `/preferences add <text>` confirms one, `/preferences
edit <id> <text>` replaces one, `/preferences forget <id>` removes one, and
`/preferences forget-all` removes every preference in this worktree. The
worktree is the session's bound workspace root — never the launch directory —
and a session with no bound root refuses every form with the same worktree
remedy. The preference text keeps its interior spacing exactly as typed. The
forms never prompt and are never a model-callable tool; nothing here grants
a permission.

## Session notes: `/notes`

`/notes` manages your own notes attached to **this session's** saved
summary (its continuation record): short guidance you write yourself,
kept apart from the generated summary and from everything the model
produces. **"Session notes (yours; guidance only — they grant
nothing)."** Nothing is created by the model, and a note never grants a
permission, an approval, or a capability.

- `/notes` — show the current notes, or say there are none.
- `/notes set <text>` — store the notes; the text is kept verbatim
  (outer ends trimmed, interior spacing kept).
- `/notes clear` — remove the notes.

Notes attach to the saved summary a compaction creates, so `set` and
`clear` refuse until you run `/compact` (or auto-compaction has run):
"Notes attach to the session's saved summary, which /compact creates;
run /compact first." The text is at most 8192 bytes of plain text —
newlines and tabs allowed, no other control characters — and
secret-shaped text (keys, tokens, passwords) is refused, never stored.
Notes ride later compactions of the same session unchanged and are
saved with the session: they come back on `/resume <id>` and are carried by
`/rotate`, and they disappear only through `/notes clear` or deleting the
session (`/sessions delete <id>`). They are separate from project
preferences (`/preferences`, per worktree) and from typed database knowledge
(`/remember`), and are never a model-callable tool.

## Drafting the project instructions: `/init`

`/init` asks the model to write the workspace's first `AGENTS.md` — the
project instructions file saya already reads into every request. It starts an
ordinary model turn with a short built-in prompt: the model looks at the
folder's layout, its manifests and CI files, and the conventions in a few
sources and tests, with the same read tools it always has, then writes a
concise `AGENTS.md` at the workspace root.

- `/init <words>` adds your words to the prompt as extra guidance, for example
  `/init focus on how to run the tests`.
- If `AGENTS.md` already exists the prompt says so: the model proposes
  improvements and edits the file in place instead of replacing it wholesale.
- The write is an ordinary file edit, so it asks for approval exactly as any
  edit does in your current permission mode (`/mode`). `/init` bypasses
  nothing.
- The prompt is sent only when you type `/init`; no other request carries it,
  and it adds no tool.
- A session with no bound workspace refuses in one line, because there is no
  root to write to. The full-screen terminal and the piped session behave the
  same way.

## Reviewing your changes: `/review`

`/review` asks the model to review the working changes in the current git
workspace without touching them. It starts an ordinary model turn with a short
built-in prompt: the model runs `git diff` and `git diff --staged` and lists the
untracked files with its normal tools, reads the changed files where the diff
is not enough, and reports findings ranked by severity, each with `file:line`,
covering correctness, security, tests and the repository's own conventions
(`AGENTS.md`, when present).

- `/review <words>` adds your words to the prompt as extra guidance, for example
  `/review focus on error handling`.
- The turn is read-only, the posture `plan` states: nothing is edited or
  written. When it ends — answered, failed or stopped — your mode is exactly what
  it was; a mode you switch to during the review is kept.
- The prompt is sent only when you type `/review`; no other request carries it,
  and it adds no tool.
- A session with no bound workspace, or one whose folder is not a git checkout,
  refuses in one line. A run whose approval is fixed for its lifetime cannot be
  narrowed for the turn and refuses too. The full-screen terminal and the piped
  session behave the same way.
- A `review.md` in a `commands/` directory (below) replaces the built-in, as
  `commit.md` and `pr.md` do: your file's body is sent instead, `/help review`
  says which one is in force, and the replacement is noted at startup.

## Your own slash commands: `commands/*.md`

A markdown file in a `commands/` directory becomes a slash command. The file
name is the command name — `review.md` is `/review` — and the file body is
the prompt sent to the agent as your message. Two directories are read:

- `<config home>/commands/` — yours (`$SAYA_CONFIG_HOME/saya`,
  `$XDG_CONFIG_HOME/saya`, `$APPDATA/saya`, or `~/.config/saya`: the
  [configuration](configuration.md) directory, plus `commands/`).
- `<workspace root>/.saya/commands/` — the repository's, where a workspace
  root binds.

```markdown
---
description: Review a diff for real problems
---
Review $ARGUMENTS and report only real problems. Cite file and line.
```

`$ARGUMENTS` is replaced by whatever you type after the command: `/review
src/lib.rs` sends `Review src/lib.rs and report only real problems. …`. A body
with no `$ARGUMENTS` gets the typed text appended on a new line, so `/name
foo` never silently drops `foo`. Front matter is optional and only
`description` is read — `/help` lists the command with it, and `/help <name>`
says whether it came from your directory or the project's. Any other key is
ignored with a diagnostic at startup, never applied.

**A project command is untrusted input.** It comes from the repository, so it
can only ever expand to a user message: it cannot change configuration, the
approval mode, the tool set, or a permission, and nothing in it is executed.
A body that looks like a slash command (`/mode bypass`) is sent to the agent
as text, never run. Precedence is yours, then the repository's, then the
built-in: your command keeps its name if a project file tries to define the
same one, and a project or user file that takes a built-in user command's name
(`commit.md`, `pr.md`) replaces that built-in and says so. A file named after a
slash command that is not a user command (`help.md`) is refused with a
diagnostic naming the built-in.

Bounds: at most 64 command files, 8 KiB per file, 32 KiB for the expanded
prompt, and a name of lowercase letters, digits, and `-` up to 64 characters.
A file over a bound is refused whole — never truncated — and typing its name
says why. Nothing is created automatically, and a command carries no
execution authority: it is a prompt you wrote, sent the same way as one you
type.

### Built-in commands: `/commit` and `/pr`

Two commands ship with saya, in the same `commands/*.md` shape: `/commit` and
`/pr`. They are ordinary commands in every other way — the same `$ARGUMENTS`
expansion, the same route to the agent as a message, no new tool — so a file
of yours or your repository's with the same name replaces one, and `/help`
names the built-in and says that it was replaced.

- **`/commit [message hint]`** — read `git status` and the staged and unstaged
  diff, stage only the files the task changed, write a conventional-commit
  message (using the hint when one is given), and commit. It never stages with
  `git add -A` or `git add .`, never passes `--no-verify`, never amends a
  pushed commit, never commits secrets or credential files, and adds no
  co-author trailer.
- **`/pr [title hint]`** — inspect the branch's status, log, and diff against
  the default branch, then push the current branch only if the session's
  permission mode approves that `shell` call. It never force-pushes and never
  pushes to or targets the default branch. Where `gh` is installed it opens
  the pull request with `gh pr create`; otherwise it prints the repository's
  compare URL for the branch.

The hint is the typed text after the command, substituted for `$ARGUMENTS`.
Neither template grants anything: staging, committing, pushing, and opening a
pull request each go through the same `shell` approval every other call does,
and under a mode that refuses a call the command reports the refusal rather
than working around it.

## Rotating a long session: `/rotate`

A session record is capped at **4 MiB**; the store warns at **3 MiB**.
Compaction (`/compact`) keeps the model's working memory small, but the
saved record still grows with the verbatim tail it keeps. When a session
has grown large — a long conversation, many turns — `/rotate` continues
your work in a **new, smaller session** instead of growing the old record
further.

- `/rotate` takes no argument. Run `/compact` first: a session with no
  saved summary has nothing to carry over, and the command refuses with
  that remedy.
- What carries over: the saved summary (the compaction narrative), your
  session notes (`/notes`), the file and check facts recorded with it,
  and the not-yet-summarised tail of the conversation, verbatim.
- What does **not**: grants (`/allow`), approvals, denials, and the
  recovery setting. The successor starts empty on all of them — nothing
  is inherited.
- The old session stays on disk, complete and resumable any time with
  `/resume <old id>`. Nothing is pruned or deleted.

The rotation saves the current session, publishes the successor linked
to it (the link is lineage only — it records where the session came from
and grants nothing), and continues in the successor. If the successor
would still exceed the 4 MiB cap, the rotation refuses and asks you to
compact further. If the successor cannot be opened — for example its
session lock is held by another process — the rotation stops with the
successor saved and resumable and your current session untouched.

### When the record nears the cap

The session tells you before the cap: after a save whose stored record
has reached **3 MiB** of the **4 MiB** limit, it says this once:

> This session's saved record is 3.4 MiB of its 4 MiB limit. Run
> /compact, then /rotate to continue in a smaller successor session.

At the cap itself a save is refused — the latest turn is not saved, the
last good record stays on disk untouched, and the session says:

> This session's record has reached its 4 MiB limit, so the latest turn
> could not be saved. Run /compact, then /rotate to continue in a smaller
> successor session; /resume &lt;id&gt; restores the last saved state.

Nothing is ever truncated or pruned to fit. Run `/compact`, then
`/rotate`; `/resume <id>` re-opens the last saved state at any time.

## Reloading configuration: `/reload`

Settings that `saya` loads at launch normally stay fixed for the session.
`/reload` re-reads the configuration **between turns** — with the same
launch options, from the same files — applies what is safe to apply now,
and says exactly what it did. It never prompts (pipe-safe), and an
invalid configuration changes nothing: the report says the previous
configuration is still in use, and the session keeps running on it.

The report has three sections:

- **Applied from the next turn** — settings the agent re-reads per turn:
  row caps, timeouts, budgets, iteration limits, and the connection
  profiles (new or removed profiles are picked up; the completion and
  `@`-references follow).
- **Updated for this session** — the session copies re-seeded now:
  provider, model, default profile, and endpoint. If you overrode one of
  these with `/provider`, `/model`, or `/connect`, your override stays
  yours: the setting is named as *not applied* instead of being silently
  replaced.
- **Not applied in this session** — what a running session never
  changes, with the reason. Data sharing (`/privacy` is the way to change
  it in-session), host commands and session denies, theme and thinking
  display, and the output colour all take effect in a new session. Coding
  settings are read when a job is created or resumed, so `/reload`
  applies them to the next job in this session.

The reload is classified against your session: settings you overrode are
never silently replaced, and authority-sensitive settings never move for
a running session. Grants and the approval mode are untouched. To see
which file supplied a value in the first place, run
`saya config show --explain`.

## Undoing agent file edits: `/recovery`

`/recovery` covers the agent's **direct file edits** inside the bound
workspace: it is **opt-in per session, off by default**, and the flag
dies with the session (a resumed session starts off again). While it is
on, `write` and `edit` keep the file's previous
contents — the exact bytes — before each edit, so a later restore can put
them back.

- **What is stored and where.** Owner-only files under the saya sessions
  directory, outside your project: each edit's before-image, its
  post-edit digest and the path. Nothing else — never the conversation,
  never database results. The recorded edits are deleted with the session:
  `/sessions delete <id>` removes the session's directory, checkpoints
  included, and they are gone when the session is gone.
- **Limits.** At most 128 edits and 64 MiB per session, 8 MiB per file.
  At the quota, an edit that would need recovery is refused before
  anything is mutated; you can delete the recorded edits
  (`/sessions delete`) or turn recovery off for later edits.
- **What it does NOT cover.** Restoring never undoes commands, downloads, or database effects, and files that look like credentials
  or secrets are edited without a copy.

- `/recovery` — the flag, how many edits are recorded, and the quota use.
- `/recovery on` — turn recording on (it explains the terms). Recording
  starts with the NEXT file edit; edits made before were not recorded.
- `/recovery off` — stop recording; what was recorded stays available.
- `/recovery list` — the recorded edits, one line each, with their
  `ck-…` ids and whether each is restorable now.
- `/recovery diff <id>` — preview what restoring that edit would change.
- `/diff` — what the session changed in total: one net diff per file, from the
  first recorded version to the file as it is now, listing at most 20 files and
  saying how many it left out. A file whose bytes are not text is named with its
  sizes, and a file that is no longer what Saya last wrote is marked as changed
  on disk. `/diff turn` is the last turn's pane (`Ctrl+D`), which needs no recovery. Only
  edits recorded while recovery was on are in the whole-session form
  (`/diff session`); with recovery off and nothing recorded, `/diff` in the
  full-screen terminal opens the last turn's pane when that turn changed a file,
  and otherwise says which form needs `/recovery on`.
- `/recovery restore <id>` — undo that edit. `<id>` is the full `ck-…`
  id from `/recovery list` or a unique prefix of at least 6 characters
  after `ck-`.

A restore runs only when the file **still is, digest for digest, the
recorded edit's result** — a restore never overwrites newer work: restore
the newer edits first, or edit the file yourself. After a successful
restore the copy is consumed. The forms never prompt and are never a
model-callable tool.

```text
saya> /recovery on
Recovery is on. From the next file edit, write and edit
keep the file's previous contents so you can undo an edit. ...
saya> /recovery list
Recorded edits this session (1 of 128 · 1 KiB of 64 MiB):
ck-1a2b… notes.txt write committed absent -> 24 B (sha 9f2c…) ·
just now · restorable now: the file still matches the recorded edit
saya> /recovery restore ck-1a2b
Restored notes.txt to its state before the edit (checkpoint ck-1a2b… removed).
Restoring a file does not undo commands, downloads or database effects.
```

## MCP: `saya mcp serve`

`saya mcp serve` exposes saya's read-only capabilities to MCP hosts over
stdio: newline-delimited JSON-RPC on stdin/stdout (protocol frames only —
diagnostics go to stderr), exit `0` on stdin EOF. The same read-only safety
gate every other client crosses sits behind every tool, and the surface has
no approval or grant machinery at all: a missing secret refuses, it never
prompts, so MCP profiles need complete, resolvable credentials.

```bash
saya mcp serve --profile analytics --profile staging
saya mcp serve --allow-data-sharing   # rows may leave the machine
```

- **Tools.** `list_profiles` (allowlist names + SQL dialects only), `schema`
  (live discovery with the state-store cache fallback), and `contracts`
  (Active claims only; a schema-stale contract is dropped and counted in
  `excluded_by_schema`) are always available. `query` (one bounded read-only
  statement → `columns`/`rows`/`truncated` plus evidence) and
  `investigation_run` (replay a saved investigation → result, evidence,
  connection; `params` binds its declared parameters as `{"name": "value"}`
  strings) return rows, so they exist **only when data sharing is allowed** —
  absent from `tools/list` entirely when it is off, and refused at dispatch
  too. The data-sharing gate is the config's `[ai] allow_data_sharing`
  folded with the global `--allow-data-sharing` / `--no-data-sharing` flags.
- **The profile allowlist is decided at startup and never widened.** The
  `serve` subcommand's `--profile` values (repeatable) fix it; with none
  given, the configured default profile is it (and with none configured the
  server starts empty). Every tool that takes a profile is held inside it:
  `schema`, `query`, and `contracts` resolve their profile argument through
  it — a client naming a configured-but-unlisted profile gets `profile not
  available: …` — and `investigation_run` is checked too, before anything
  runs: its effective target (the `profile` argument, else the saved
  binding's profile) must be allowlisted, and a binding saved against an
  unlisted profile refuses with a bare `profile not available`, never
  naming the profile. `list_profiles` reports the allowlist, never a
  configured-but-unlisted profile.
- **Bounds.** Requests ≤ 1 MiB (an oversized line is answered with a
  JSON-RPC error and discarded unread), ≤ 4 tool calls in flight (beyond it,
  a tool-level `busy` error invites a retry), 30 s for other tool calls and a
  30 s cancellation-request deadline for database `query` and `schema`, responses
  ≤ 16 MiB (a `query` payload first narrows by halving rows, refusing only
  when even the rowless payload exceeds the bound).
- **Every failure is a sanitized `isError` result**: credential-shaped
  content is redacted, control characters are stripped, and saya's own
  errors carry no paths — a database engine's own error text may name the
  database file it failed on (for example a missing SQLite file). Write
  SQL (`DELETE`, `DROP`, …) is refused by the read-only gate,
  and a stale review on `investigation_run` is an error naming
  `--revalidate` — words the client reads, a flag it cannot pass; a replay
  never revalidates from the wire.
- **Database cancellation requests settlement.** A `notifications/cancelled`
  requests cancellation of an active `query` or active SQL in a saved
  `investigation_run` through its connector and keeps the server in-flight
  slot until the typed operation settles; the cancelled request's reply is
  suppressed by RMCP.
  Replay also keeps its serialized capture slot until settlement and capture
  cleanup. Cancellation outcomes are not proof that the database stopped.
  Active `schema` discovery, including schema discovery during replay, cannot
  be interrupted, so cancellation or the 30 s deadline keeps its slot while
  discovery is awaited and its result discarded before a later query. Replay
  waiting for its capture slot is cancellation-aware and does not cancel the
  current holder. Connector setup and connect are also awaited if they outlast
  the deadline. The deadline requests cancellation at 30 s; the database
  response can therefore arrive later. Other tools keep their existing call
  timeout behavior.
- **Stdin EOF does not join pending handlers.** RMCP's current service
  shutdown exits `0` when stdin closes without cancelling or joining requests
  still in flight. A one-shot pipeline that writes its JSON-RPC frames and
  then closes stdin — for example
  `printf '%s\n' "$INIT" "$INITIALIZED" "$LIST" | saya mcp serve --profile
  demo` (the `initialize`, `initialized`, and `tools/list` frames) — may exit
  before replies to handlers still in flight. Holding stdin open keeps the
  session active; EOF shutdown settlement remains a service lifecycle limit.

### Connecting a client

Add saya to the host's MCP configuration, with `--profile` values to fix the
allowlist (and `--allow-data-sharing` only when rows may leave the machine):

**Generic host setup** — add a local MCP server in your host’s configuration.
Use the executable and arguments below, adapting their field names to the host:

```text
command: saya
arguments: mcp serve --profile analytics
transport: stdio
```

For host-specific setup, consult that host's MCP configuration reference.

The `--profile` values fix the server’s startup allowlist. Add
`--allow-data-sharing` only when row-returning tools are permitted.

`/export [--snapshot|--refresh] [--overwrite] <path>` writes rows to a
`.csv` or `.json` file (chosen by extension):

- The default form — and `--refresh` — re-runs the last query on its
  original connection and exports that **fresh read**; the file reflects the
  fresh result, not the displayed table (column filters, scroll, and folds
  do not apply). The legacy spelling stays a refresh and its success line
  says so. A re-run first resolves the stored connection alias again: when
  the alias now resolves to a different source than the one the last query
  ran on, the re-run is refused before any task spawns (`/chart` and bare
  `/explain` refuse the same way) — run `/sql` again to capture fresh from
  the current source. `--snapshot` and reports read the capture only and
  never consult this guard.
- `--snapshot` writes the result you already inspected: the latest capture,
  held for this session only, with **no query at all**. The success line
  names the execution id and capture time (UTC) it came from. Captures
  cover three paths: a direct `/sql` result (full, up to the row cap), an
  agent `bounded_sql_query` result (model-limited: exactly the at most 50
  rows the agent saw — the success line says `model-limited: the full
  result may be larger — use --refresh for a full read`), and a saved
  replay run in the TUI (full).
- An existing destination needs `--overwrite`; a refused or failed export
  leaves the destination unchanged. Writes are atomic (private temp +
  rename), symlink and directory destinations are refused, and encoded
  output is capped at 32 MiB.
- A refused or absent capture never falls back to an older result: the
  snapshot says the rows were not captured and offers `/export --refresh`.
  Fan-out agent queries (`bounded_sql_query_all`) are never captured.

`/report [--rows N] [--overwrite] <path>` writes a shareable Markdown report
of the captured result — the latest capture, from a direct `/sql` query, an
agent query, or a saved replay — never querying a database and never opening
a browser or uploading anything. By default it carries the exact SQL and
provenance only (connection label, submitted-SQL hash, execution id, times
in UTC, row counts, truncation, scope) with the rows section labelled as
omitted; `--rows N` (at most 100) adds a table of the first N captured
rows, and a model-limited capture says so in the provenance (the agent saw
only the first N rows). Cell values are neutralised — links, images, HTML,
table-breaking characters, and control characters cannot be carried into
the file — and a bare `https://…`
text value may still be auto-linked by a Markdown renderer, so review the
report before sharing. The report is capped at 2 MiB, written atomically,
and an existing destination needs `--overwrite`. Use `/export` for data
files (`.csv`/`.json`).

## One-shot headless: `saya -p`

`saya -p "<task>"` runs one job headless in the current directory and
exits. It is the same job `saya start` runs — one durable id, one event
journal, the same `outcome` block and usage — driven as a session of one turn:
the id is a session id, the run leaves a session record, and a later `-p` or
an interactive launch continues it with `--resume <id>`.

Flags:

- `-p, --print <TASK>` — the task. `-p -` reads it from stdin, bounded to
  16 KiB.
- `--job-id <ID>` — a stated durable id (also the session's name); otherwise
  `p<unix-millis>-<pid>`. An id a session already holds is refused.
- `--resume <ID>` — continue a saved session with this task: the earlier turns
  reach the model, the linked job continues at its next epoch when it can (a
  job of its own otherwise), and the record gains the turn. It cannot be
  stated with `--job-id`. An unknown id is a usage error, exit `2`. A record
  from an edit-capable run resumes asking: the consent is not carried over.
- `--write <PATH>` — the write scope (repeatable); needs an edit-capable
  consent. With none stated, the job may edit the whole workspace (`.`).
- `--max-turns <N>` — a backstop on logical model requests. Reaching it ends
  the job `failed` with subtype `error_max_turns` and exit `5`; it is not a
  pause.
- `--max-budget-usd <USD>` — the job's cost ceiling; reaching it ends
  `error_max_budget_usd`.
- `--format text|json|ndjson` — text prints the answer and puts `job <id>` and
  any failure on stderr; json prints the one result object; ndjson streams
  progress and ends with that object. `--output-format` is an alias, and
  `--format stream-json` is ndjson.

Consent comes from `--mode` (or one of its two one-release aliases), and only
one of the three may be stated. On `-p`, `bypass` is ungated.

| Stated | Approval policy | Write scope | Shell with no operator |
| --- | --- | --- | --- |
| nothing, `ask`, `default`, `read-only` | read-only | none | sandbox, root write-denied |
| `never` | never | none | no shell |
| `accept-edits` / `acceptEdits` | accept-edits | `.` unless `--write` | sandbox with a notice |
| `bypass` / `bypassPermissions` | bypass | `.` unless `--write` | host |
| `plan` | refused, exit 2 | — | — |

`--write` under a non-edit consent is refused with exit 2.

In a folder no in-place job can root (the home directory, a filesystem root),
`-p` runs with no workspace, as a session does there: the model is offered no
file-changing or shell tool, and the task is answered from what it was given.

The result object is the last ndjson line and the only stdout under `json`:

```json
{"event":"job_result","type":"result","subtype":"success","is_error":false,
 "session_id":"p1794353611759-12359","job_id":"p1794353611759-12359",
 "result":"<final answer>","num_turns":12,"duration_ms":81234,
 "duration_api_ms":60211,"total_cost_usd":0.0123,"usage":{},
 "outcome":{},"failure":null,"failure_class":null,"exit_code":0}
```

`subtype` is `success`, `error_max_turns`, `error_max_budget_usd`, or
`error_during_execution`. `total_cost_usd` is `null` when the provider
reported no cost. The first ndjson line is `job_started` with the id, the
working directory, the consent and the write scope.

Exit codes:

| Code | Meaning |
| --- | --- |
| 0 | completed |
| 2 | usage or consent refusal; nothing started |
| 5 | failed |
| 6 | paused (guard stop; resumable) |
| 130 | cancelled |

```bash
saya -p "fix the failing test"
saya --format json --mode accept-edits -p "create hello.txt"
```

`saya start` and the TUI `/start` panel share this rule: under `accept-edits`
or `bypass`, an empty `--write` scope means `.` and the approve question is
answered by the stated mode. Under `ask` they still ask. `saya job resume`
returns the same result object and exit code.

## Jobs: `saya start`, `saya follow-up`, `saya job`

The retired `saya coding` spelling was replaced by three commands. On-disk job
state, ids, and paths are unchanged, so a job started by an earlier binary
still lists, resumes, reviews, and applies.

- `saya start [<id>] <task> [--write <path>]... [--database-profile <name>]...
  [--plan] [--in-place | --managed] [--approve] [--repository <path>]
  [--program-dir <path>]` starts a job. One positional is the task and the job
  gets a fresh id; two positionals are an exact durable `<id> <task>`. `--write` is repeatable and states the
  repository-relative paths the job may edit (pass `.` to cover the whole
  repository); `--database-profile` selects existing bounded, non-whitespace
  profile names for read-only queries; `--plan` starts plan-first, needs an
  interactive operator to answer, and needs at least one `--write` path to
  open. By default a Git repository is edited
  **in place**: tool edits land in the working tree and are captured as
  before-images, and no managed checkout is created. `--managed` creates the
  managed checkout instead, and `--in-place` forces the folder even when
  `[job] root_mode = "managed"`. `--approve` preauthorizes the exact task and
  stated scope.
- `saya follow-up <id> <agent> --expected-completion-sequence <n> <instruction>
  [--in-place | --managed] [--approve]` runs a bounded new invocation of a
  completed child in the job's own root. The instruction is at most 4096 bytes
  and grants nothing; the job's record decides whether that root is in place or
  a managed checkout, so the two mode flags parse for compatibility but are
  ignored; `--approve` renews the job's exact current scope.
- `saya job <verb>` runs the durable-job lifecycle: `export`, `events`,
  `review`, `review-existing`, `apply`, `remove-checkout`,
  `reconcile-checkout`, `retain-checkout`, `resume`, `notes`, `accept`,
  `promote`, `list`, `show`, `cancel`, `doctor`, `setup`, `reconcile`,
  `worktrees`, and `rewind`. An agent-shaped verb is refused by name: those
  controls have their own spellings below. `saya job rewind <id> [--to <turn>]
  [--baseline] [--force]` lists checkpoints when no turn is named; `--force`
  lets a rewind touch a path the job's journal does not account for, which is
  otherwise reported and left as it stands.

In the session, `/rewind <id>` restores one of the run's checkpoints and leaves
what it must not touch: a file another run changed since that checkpoint is
named and left where it stands (`changed since by another run: <paths>`), never
overwritten.

`saya start` and `saya resume` end with an `outcome` block — final state, the
model's bounded and redacted final answer, the commits made in the working
checkout since its base, the changed paths, the checkout path, and readiness as
one field. `saya job show` reports the same block. A run that ends with the
model's final answer is `completed` even when it changed nothing; a guard stop
is `paused` and names its reason. Model text is marked untrusted.

Jobs run on macOS, Linux, and Windows. Windows has no OS sandbox: every command
a job runs there is a host command, the header reports `host:unsandboxed`,
`saya job doctor` states that host-command confinement is not available on
this platform, and a command runs only through the same approval policy as any
other host command. The managed Node runtime is supported only on arm64 macOS
and arm64 Linux; everywhere else, Windows and x86-64 hosts included, `saya
runtime install-node`, `install-deps`, and `check-node` refuse with one error
that names the host's CPU and operating system and creates no state.

### Windows session capabilities

What a session does on Windows, and what is checked there. The session journey
test drives one scripted session through the real binary (edit, command,
helper, rewind) on every platform the CI matrix covers.

| Capability | Windows | Note |
| --- | --- | --- |
| Read, write, edit files | works | Edits are byte-exact. A multi-line anchor written with plain newlines also matches a CRLF file and keeps its CRLF endings; a binary or non-UTF-8 file is refused. |
| Search (`grep`, `glob`, list) | works | Paths are shown with `/` separators. |
| Run commands | works with note | Commands run through the Windows command shell as unsandboxed host commands and go through the host-command approval policy. Write them in that shell's spelling. |
| Rewind | works with note | `saya job rewind` restores file content the file tools wrote. A command's effects, downloads and database effects are never rewound, on any platform. |
| Helpers | works | A helper edits the session's own folder under the root's lease. |
| Approvals | works | The same prompts and `--approval-mode` as elsewhere. |
| `/diff` and `job review` | works with note | Need Git 2.34 or newer on `PATH`. |
| Start a job | works | Runs in the session's own folder, or in a separate checkout with `--checkout`; both are exercised through the real binary. |
| List, show, events, export, notes, accept | works | Read the durable job record; nothing here depends on the platform. |
| Cancel | works | A request is recorded durably and the live job stops itself, joining its helpers. |
| One job per folder | works | A second job over a folder a live job holds is refused: another job is already running in this folder. The lease is released when the job ends. |
| Job beside a session (`/start`) | works | The job runs in the session's folder under the session's lease. |
| Follow-up on a helper | works with note | Needs the separate checkout a job makes with `--checkout`. A job that ran in place is refused with one message that points to a message in the session; `saya follow-up`, the session's `/follow-up` and the panel share it. |
| OS sandbox for commands | not supported | Windows has no OS sandbox; see above. |

Inside a session the same grammar is spelled `/start`, `/follow-up`, and
`/job <verb>`. Ordinary work is just a message. `/start [--id <id>] <task>`
is the opt-in for long or background work: the task is the whole remaining
text, recognised flags are removed wherever they appear, and the id is
generated unless `--id` states one (the session names the id it chose). With
no `--write`, a session start may edit the whole workspace (`.`), exactly like
`saya -p`; an explicit `--write` narrows it. A job shares the session's own
folder by default: it runs there, alongside the session, and no checkout is
made. `--checkout` (the older spelling is `--managed`) asks for a separate
checkout of the repository instead — it needs a Git working tree — and what the
job changes there reaches this folder only when you apply it: `/job review
<id>` prints the candidate, and `/job apply <id> <candidate>` writes it, the
same grammar `saya job apply` takes. `--in-place` forces the shared folder even
where `[job] root_mode = "managed"` makes a checkout the default. The old
positional `/start <id> "<task>"` form is gone — an unquoted first word is
ambiguous with a task, so it is read as task text, never as an id. Put `--`
before task text that itself begins with `--`. The session-only controls have
one bare spelling each:
`/approve <id>`, `/deny <id>`, `/message <id> <agent> <text>`,
`/pause <id> <agent>`, `/continue <id> <agent>`, and
`/cancel-child <id> <agent>`. A top-level `saya coding …` still parses, but
every path exits `2` with the spelling that works; `/coding` is refused the
same way. `saya job doctor --probe` is the job-side readiness probe.
`saya job setup` checks readiness step by step and prints the one action that
clears each blocked step; it installs and enables nothing.

## Runs: `saya run`

`saya run "<goal>"` starts a long-running, resumable job: the model proposes a
plan (ordered steps), and the engine executes each step against the configured
database, pausing — never silently stopping — when a declared budget trips, a
step keeps failing past its bounded retries, or the process holding the run
dies. A run directory `runs/<id>/` holds the run's spec (`spec.json`), its
bound plan (`plan.json`), the workspace the run's tools may write into, and
the event journal (`events.ndjson`); the state store mirrors statuses for
`saya run list`. The runs root follows `SAYA_RUNS_DIR`, then the platform data
home.

`saya run` never prompts per tool call, whatever the approval mode: a run has
no per-call question. Scopes must be declared up front with `--allow <scopes>`;
a run without `--allow` refuses to start with exit `2` and creates nothing,
and `--mode bypass` refuses at start too — a run's approval is its
`--allow` scopes; bypass is a session mode.
`--allow none` states the empty scope set — a deliberately read-only run: no
capability is approved, and the episode's per-tool-call approval stays at its
read-only default (read-shaped tools run, side-effecting tools are denied).

The plan is the one decision point. The model proposes the ordered steps; the
bound plan is persisted before you are asked, so a refusal or a crash leaves
a resumable record either way. When the command is attached to a terminal,
`saya run` asks exactly once: the prompt shows the goal, the scopes `--allow`
granted, each step with the scopes it asks for, the declared budgets, and the
workspace artifacts' digests as they stand. Only an explicit `y`/`yes`
approves; a refusal exits `2`, and that run is not resumable — nothing was
approved, so start a new run. Approve, and the episodes run without further
prompts: the wall clock arms only at approval, read-shaped tools run, every
step carries the `shell` tool, the
approved scopes' own plan-gated tools run in the steps that asked for them
(fetch's `http_fetch` and `http_download`), and
anything needing an interactive decision or an
external side effect is denied rather than asked about. One approval instead of one per tool call is what
makes a long run usable and also what makes the approval matter, so the
residual is stated here rather than buried: if users rubber-stamp plans, the
security story leans on the sandbox, the bounds, and the sentinel tests.
Headless — piped input, CI, or `--non-interactive` — there is no ask at all:
the `--allow` declaration is the approval, and a plan asking for scopes
outside it is refused with exit `2`, naming the missing scopes.

**Today two scopes bind: `workspace-write` and `fetch`.**
`fetch:<scheme>+<host>`
gives the steps that asked for it two tools, gated by that scope's declared
destinations and HTTPS-only, loopback/private/refused — `http_fetch` delivers
one bounded GET's body into the model's context as a labelled, escaped,
untrusted block (never raw bytes, never the system prompt), and
`http_download` streams one file into the run workspace under the run's
shared download budget: a tripped bound pauses the run fail-safe (`exit 6`),
leaving a resumable partial.

Replacing an existing destination takes an optional `expected_digest`: the
64 lowercase hex sha256 of the destination's current content, as a fresh
`read` reports it. Without it the download is create-only — an
existing destination (file, directory, or symlink) is refused before any
request is made (best effort; the check is repeated at publication under the
commit gate). With a matching digest the destination is replaced; a
non-matching digest is refused with a message that does not reveal the real
digest ("does not match the expected_digest you supplied; read the file with
read …"), a digest for a missing destination is refused and
nothing is created, and a malformed digest is refused before any request or
budget use. A refused publication leaves the destination, the completed
partial, and its sidecar in place, so a retry with the right precondition
does not re-download — and the sidecar never grants permission to overwrite.
Downloads are not covered by `/recovery`, and the digest guard is a
stale-version check serialized among Saya's own writers, not an
operating-system compare-and-swap.

Note the destination list is the *only* network
egress a run has: hosts outside it are refused, and every hop of a redirect
is re-judged.

Every step also carries `shell`, the same tool the coding root advertises,
composed once per run over the run's workspace: it runs a command on the host
by default, in the sandbox when the call sets `sandbox: true`, and a host call
a headless run cannot ask about falls back to the sandbox or is refused with a
reason — the section below states the lanes in full. The `runner:<program>`
and `interpreter:<program>` scopes are gone: a fresh plan or `--allow` naming
either is a usage error (exit `2`) that points at `shell`, and a persisted
plan or spec that still names one loads — the scope words are kept on the wire
— but is refused as needs-approval at approval rather than read as an unknown
scope.

The grammar also parses `endpoint:<role>=<endpoint>`, and it is **refused
with a usage error** that names what is missing, because no tool in a run's
universe consumes it yet. It is refused rather than accepted-and-ignored on
purpose: approving a capability that gates nothing would tell you the model
may do something it cannot. It becomes available with the slice that wires
it — per-step roles are not bound yet, every episode calls the orchestrator
endpoint, and this document does not describe a capability a run cannot
reach.

The grammar also parses `sql:<connection>`, and it is wired on both surfaces
now that headless runs sit on the same approval engine as interactive
sessions. On a run, the stated token seeds the run's decider — the frozen
session policy built from `--allow` — so under `--mode ask` the
read-shaped SQL tools' calls that name that connection run without asking,
and every other ask the seeds do not cover denies with the engine's own
reason ("cannot prompt: a headless run's approval is its `--allow` scopes").
The token builds no plan capability — it is a per-call grant word — and the
run's journal carries it in the `PlanApproved` payload, so a resume
re-derives the grant from the journal, never from an editable file. The
scope is a session's word too — `/allow sql:<connection>` in an interactive
session pre-answers the same asks for the session's lifetime.

Interactive sessions grant these words without a run: `/allow <scopes>`
seeds the session's grant store through the same grammar judged for the
session surface (it accepts `sql:<connection>` and refuses
`endpoint:<role>=<endpoint>` — a session binds no per-step endpoint roles),
and `/grants` lists the store's tokens verbatim, one per line, sorted, under
a header stating the lifetime. A scope naming a denied program refuses at
`/allow` parse: a grant cannot override the deny list. The deny list bounds
the direct ask only — a denied `curl` does not stop an allowed `make` from
invoking curl, nor a renamed copy (`mycurl`) asked under its own spelling:
deny matches the exact program name named in the ask. Under `bypass`, `/grants` states the mode
first — "mode bypass: every call runs without asking; grants are not
consulted" — before the listing, because a token count alone would read as
"nothing runs" when the truth is that everything does. Grants die with the
session: they are never
persisted, and a resumed session starts empty. `/allow none` states the
empty approval and seeds nothing — it is not a revoke.

### Headless grants under ask

A session with no prompt surface — `--turn-file`, piped input, or
`--non-interactive` — cannot answer an approval question. Under
`--mode ask`, its launch `--allow` token now makes the matching
tool family usable instead of leaving the tools hidden:

- `workspace-write` — `write` + `edit`
- `fetch:<destination>` — `http_fetch` (+ `http_download` when a workspace
  is bound)
- `command:<program>` — that program through `shell` (only where the host route is composed)

Available is not authorised: every call is still judged on its own
arguments. A fetch grant for one host does not allow another host, a command
grant names one program, and a call no grant covers is refused without
prompting and without hanging. The cross-connection fan-out SQL tool has no
grant token and is never made available by a grant. `read-only`, `never` and Plan mode widen nothing. Grants last for the process that launched them: a
resumed session (`--resume`) does not restore them. Where a headless
session needs effects no scope covers, `--mode bypass` is still
the way.

## Choosing model tools: `--tools` and `[tools] allow`

One setting governs every agent surface. `--tools name,name,...` is a global
flag: `saya` (the interactive session), `saya ask`, `saya run`, and
`saya start` all read it, and it overrides `[tools] allow` in every
config layer. Every other subcommand refuses it with that list of surfaces —
it is not accepted and dropped.

```bash
saya --tools read,grep ask "which tables hold orders?"
saya start my-job "port the report" --write src/ --tools read,edit,shell --approve
```

Inside a session, `/start --tools …` is the narrower case: it may only
name tools the session itself advertises, and naming any other is an error that
lists them. With no flag the job gets the session's list unchanged.

The list only ever narrows. Each surface assembles its tools exactly as it
would without the flag and then keeps only the names in the list, so a name can
never grant a tool the surface would otherwise hide: `shell` stays hidden under
`--mode never`, however the list is spelled. A call to a tool that is not advertised is refused as an unknown tool.
With no setting, every surface advertises exactly what it does without one.
Duplicates collapse, `bash` names `shell`, and an empty list, an unknown word,
a database tool name, or `helpers` with nothing beside it is refused with the
valid names listed.

Database tools — `schema_discovery`, the bounded SQL family, the query fan-out,
and the contract tools — are not governed. They follow the selected connection
and the data-sharing setting (only `schema_discovery` needs no sharing), so
naming one is refused with that reason instead of being silently ignored. A
job persists the set it started with, so a resume runs exactly what was
approved at start, and its helpers get that set minus `helpers`.

## The `shell` tool

The `shell` tool runs commands in the working checkout. The coding root, its
helpers, every `saya run` step, and the interactive session all advertise it,
and each builds it from the same implementation, so what a call costs the
operator cannot differ between them. A surface advertises it unless the mode is
`never`, and `[tools] allow` is the one switch that takes it away — for the
coding root that takes it from the root and every helper at once. A helper's
shell follows the job's mode, except a helper's that cannot write (an `explore`
one, or any type `[agents]` declares read-only), which is sandbox-only with
nothing writable.

By default a call runs on this machine — the host lane — and the approval mode
decides who answers. Under `ask` every host call is put to the operator in the
coding panel, which shows the exact command and working directory, sanitised so
no control or invisible format character can rewrite the line being read; the
answer is `/approve <job-id>` or `/deny <job-id>`, and no answer
within 120 s is a denial. A command or working directory longer than the
panel's 2,048-character prompt is refused before the operator is asked — the
operator never answers for text it cannot read in full. A session puts the same
call to its own approval prompt, in the same sanitised words. A helper's prompt
goes to the same panel, naming the helper, and several helpers asking at once
queue: one prompt is pending at a time. No approval is remembered for a later
call. Under `bypass` a host call runs without asking.

A call that sets `sandbox: true` runs in the sandbox instead, without asking in
every mode but `never`: the confinement is the consent. Inside it the command
runs as `/bin/sh -c <command>`, with the working directory set to the root's
working checkout or a folder inside it. Writes are allowed only inside the
working checkout — `.git` included — and all network access is denied; the
environment is empty except `PATH=/usr/bin:/bin:/usr/sbin:/sbin`, `HOME` (the
working checkout), `LANG=C.UTF-8` and `TERM=dumb`, so no API keys or database
credentials are visible. Programs outside `/bin`, `/usr/bin`, `/sbin` and
`/usr/sbin` cannot run — for example `~/.cargo/bin/cargo`. The sandbox is proven
at startup, on macOS today; a host the probe refuses has no sandbox lane, so a
`sandbox: true` call is an ordinary host call there.

A host call inherits this process's environment minus saya's own secrets: every
environment-variable name the resolved config names as a secret (provider keys
and every database profile's credentials), `SAYA_API_KEY`, and every name
already in the environment that starts with `SAYA_`. A child that echoes one of
those values is scrubbed from the captured output.

With no operator to answer a host call — a headless run or session under `ask`
— the call runs in the sandbox when one is proven, and its result says so: a
`lane_notice` field states that no operator could approve a host call, that the
command ran in the sandbox with no network, and that a job or session
reaches the host with `--mode bypass`. The reroute is never silent, so
a command that fails for want of network is attributable to the lane it ran in.
With no operator and no proven sandbox the call is refused instead, with a
reason naming the same way out. Under `read-only` a host call is served from
the sandbox, whose root is write-denied, so the command can read and run but
change nothing; a host that proves no sandbox has no shell under `read-only`.
Under `never` the root has no `shell` tool.

A command is capped at 65536 bytes (64 KiB). The timeout defaults to 120 s and
never exceeds 600 s; stdout and stderr are each capped at 64 KiB and redacted; a
timeout or a cancel kills the command and every process it started.

### Running a command yourself: `!command`

A line that starts with `!` is a command you run, not a message to the model:
`!git status`, `!cargo test -p saya-cli`. It works in the full-screen session
and in the line REPL (`--plain`, or piped input), and it runs in the session's
working folder through the same `shell` the model uses, under the same policy:

- **Deny rules still win.** A program matched by a `[permissions]` `deny` rule (or
  `--deny-command`) is refused with the rule's own words, whoever typed it, and
  never spawns. Typing a command does not widen anything else either:
  `read-only` serves it from the sandbox, `never` runs no shell, and a session
  with no shell (no working folder, or a host that proves no sandbox where the
  session has no host lane) says so.
- **Under `ask`, typing it is your approval** for that one command: the host
  runs it without the prompt a model call would get. `accept-edits` and
  `bypass` run it the same way. Nothing is remembered for a later command.
- **`plan` refuses**, in the words of the `/run` refusal: this session is in
  Plan mode, switch to Build with `/mode build`.
- **No `!` inside a running turn.** A line typed while a turn runs is queued like
  any message and runs, as a command, when the turn ends.

The command is shown as a command block, the same step a model `shell` call
draws: the command, how it ended (`exit 0`, or `failed: exit 2`, `failed: timed
out`), and its output. The command runs under the shell's own limits (a 120 s
default timeout, 600 s at most; a longer command moves to the background); what
is shown and noted is redacted with the shared redactor and cut to 40 lines and
4 KiB, head and tail around a cut marker.

The command and that output are added to the conversation: the **next message you
send** carries them ahead of it as a labelled block marked as data, so the model
can read what you ran. No turn starts by itself, and a session that never uses
`!` sends exactly what it sent before. At most 8 commands wait for a message
(the oldest is dropped), each note is at most 5 KiB, and `/clear` forgets them.
A resumed session does not replay them.

`!` alone prints a one-line hint. To send a message that begins with `!`, escape
it: `\!important: read this` sends `!important: read this`. In `saya -p` and
`--turn-file` `!` is not special: the line goes to the model as typed.

## Switching the session's consent mode: `/mode`, Shift+Tab, `--mode`

A session runs under one of six **modes**, and they are one axis. Each one is a
projection of the two postures the engine carries — the consent posture
(`ApprovalPolicy`) and the task posture (`AgentMode`) — so a switch is never a
second policy path: every decision still resolves through the session's one
policy.

| mode | what it does |
| --- | --- |
| `ask` | every call is put to you (the default) |
| `accept-edits` | the workspace file family (`write`, `edit`) runs unasked; everything else still asks |
| `plan` | write-shaped tools are hidden and refuse; `submit_plan` puts a plan to your approval |
| `bypass` | every call runs without asking; every structural guard still applies |
| `read-only` | read-shaped calls run; every call that would need approval is denied instead |
| `never` | nothing is put to you: every call that would need approval is denied |

`/mode` with no argument reports the mode in force; `/mode ask`,
`/mode accept-edits`, `/mode plan`, `/mode bypass`, `/mode read-only` and
`/mode never` switch it. `build` is kept as an alias for `ask`. `/approvals
<value>` is a **deprecated alias** of `/mode`, accepted for one release and
removed in the next: it parses the same six values, runs the same switch, and
says on the line that it is an alias. Shift+TAB cycles the four interactive
modes only, so a session under `read-only` or `never` enters the cycle at
`ask`.

**Shift+Tab** walks the same switch: `ask → accept-edits → plan → bypass →
ask`, skipping `bypass` where the configuration withholds it. Where a prompt,
plan approval, trust modal, run panel, search or picker owns the keyboard the
press changes nothing and says so in the transcript rather than being
swallowed. `?` lists the binding.

**`--mode <mode>`** starts the session in one of the six, and overrides
whatever a resumed record carried. **`--permission-mode <mode>`** is its
deprecated session-surface alias for one release (and still refuses to run on
`saya ask`, `saya run`, `saya start`, `saya follow-up` and `saya job` rather
than being silently ignored); **`--approval-mode <mode>`** is the deprecated
posture alias. Each says on stderr that it is an alias. Stating two of the
three is refused — they are spellings of the same consent, and which one won
would depend on the order the checks ran in. `--mode bypass` is refused unless
`[permissions] allow_bypass` is true in your user configuration (see
[configuration.md](configuration.md#permissions)).

`bypass` is the one mode a project's `.saya/config.toml` can never enable: the
`[permissions]` table is protected, so the attempt is reverted and reported,
and `/mode bypass`, the Shift+Tab cycle and `--mode bypass` all refuse
without the key. A **resumed** session whose record says `bypass`
degrades to `ask` when this process's configuration no longer allows it — a
record cannot grant a consent the configuration refuses.

One operation backs all three spellings, so they cannot disagree. A switch
sets the shared policy cells, which means a turn already in flight sees the
new posture at its next approval; the model's *tool list* is read at turn
start, so under `plan` the write tools a turn was already shown keep refusing
until the next turn, and the `plan` switch message says so. Nothing here touches the
SQL safety layer, the sandbox, the fetch destination list or the deny list:
every mode answers those the same way.

## The fourth approval mode: `bypass`

`--mode bypass` (or `/mode bypass`) runs every tool call
without asking: one typed, global, informed consent, given once at the flag
instead of once per call, in the session's own vocabulary — never a euphemism
and never a softened word. Headless, it is also how a job or session
reaches a host `shell`: a driver with no terminal (`--non-interactive`, or no
TTY) defaults to `never`, which advertises no `shell` at all, and under `ask` a
host call it cannot ask about runs in the network-less sandbox instead. A
`saya run` is not one of those: it refuses `bypass` at start. It is a **consent
transformation, not a containment transformation**: every structural guard
still applies, unchanged, under every mode. The SQL safety layer still refuses
any write statement (a
refusal from the safety layer, never an approval question); a `sandbox: true`
shell call still runs confined; path-shaped
names, symlinks, and scripts still refuse; fetches stay HTTPS-only and
private-range-refused; write-shaped tools still only appear where a workspace
root binds; and the all-bounds discipline is untouched. Bypass changes only
who answers the per-call question — and the answer is always yes.

What bypass opens honestly: the write-shaped session tools (`write`,
`edit`, `http_fetch`, `http_download`) are advertised
whether or not a prompt surface exists — a piped REPL runs under bypass too —
and the session's `shell` runs every host call without asking. On every
surface, run and session alike, replacing an existing file requires an
observed `expected_digest` — the sha256 digest from a fresh read or the
previous write/edit result — and a stale overwrite refuses instead of
clobbering. For `http_download` the default without the digest is
create-only: an existing destination — file, directory, or symlink — is
refused before any request is made. What bypass does **not** open,
said plainly: the sandbox lane's bounds (a `sandbox: true` call still writes
only in the workspace, with no network), the fetch destination list, and
write SQL.

When bypass takes effect — at launch, at `/mode bypass`, and again on a
resume — the session prints its activation line: `bypass on: every tool call
runs without asking; every structural guard still applies.` Nothing stages
interpreters any more — `[jobs.interpreter]` was retired with the interpreter
capability — so the line's second sentence is always `no interpreters are
staged, so interpreter calls still refuse.` Where the
host-command lane composed, the line also states
`host commands run unsandboxed: as your user, your network, your filesystem.`
Where the session's deny list is non-empty, the line lists the denied names
(`denied for this session: <names>`); an empty list adds no line. What still
refuses under bypass: the lane when not composed, no workspace bound,
path-shaped and traversal names, names not on the passed PATH, timeout 0 or
over the ceiling, and programs on the session deny list. The status bar
and the headless status line render `approval:bypass` in red on every
surface. `/mode ask` (`/approvals ask` for one more release) leaves bypass mid-session, effective for turns
started after the change; grants made before the toggle ride it and are
consulted again under `ask` — bypass consults no grant and records none.

A run never takes bypass: `saya run --mode bypass` refuses at start
(`2`), and `saya run resume <id> --mode bypass` refuses the same way
at the resume — a run's approval is its `--allow` scopes, and bypass is a
session mode. A `/run` from a bypass session therefore forwards no mode to
the child:
the child states its own scopes or takes the run default (read-only).

Budgets come from `[limits.run]` in the config, layered with `--budget KEY=VALUE`
(`wall-clock=<seconds>`, `turns=<n>`, `tool-calls=<n>`,
`tokens.orchestrator=<n>`); a zero ceiling is refused as a typo, and the
environment is never read for budgets — a run is reproducible from its spec
and config.

Enforcement differs by dimension, and the difference is worth knowing.
`wall-clock` and `tokens` are checked as the run streams and **pause** it
(`BudgetExhausted` / `WallClockExceeded`, exit `6`, resumable) — and so does
the download budget a fetch scope implies: a download claim refused by the
run's wallet (1 GiB by default) trips a latch the engine checks each event,
pausing with the same `BudgetExhausted`, the partial left resumable. The
wallet's spend is journaled as a running level while the run claims it —
the durable record a resume carries, as usage is for the token ceiling.
`turns` and
`tool-calls` bound each episode through the agent's own limits, and a step
that exhausts its ceiling pauses the run (`BudgetExhausted`, resumable) with
that step incomplete. Because every episode calls
the single `orchestrator` endpoint today, `tokens.orchestrator` is the only
token ceiling a run accepts: a `tokens.<role>` key naming any other role —
from `--budget` or a leftover `[limits.run] tokens_per_endpoint` entry — is refused
at start, because the engine binds the tightest declared ceiling to the
endpoint every episode calls, and a ceiling for a role that never runs would
silently cap the whole run. When per-step roles bind, attribution follows
the call.

Usage is journaled per provider call as the run spends it, and `saya run show`
renders the per-endpoint totals the journal recorded. A figure no call
reported renders `unknown`, never `0` — a provider that said nothing about its
cache is shown as `cache reads unknown`, while a provider that reported a
cache hit of zero shows `cache reads 0`. The usage shown for a run paused on
its token budget is the same arithmetic the ceiling compared (input plus
output), so the display and the budget that stopped the run agree.

**All three streaming budgets bind the run, not each invocation.** The token
ceiling carries from journaled usage, and the download wallet carries from
journaled claims. The per-step `turns` and `tool-calls` ceilings bind the run
too: their counts are journaled with the usage events, and a resumed or
retried episode starts from what the journal recorded. The wall-clock ceiling
also carries: Saya journals the UTC
origin after approval and raises a durable high-water observation while the
run emits events. Outside forced boundaries, high-water marks persist at a
one-second cadence. Writes are forced when a run arms or resumes, before
provider turns and tool requests, and at lifecycle transitions. Resume uses
the repaired journal to calculate the remaining interval, so pause and
offline time count and another invocation cannot recharge the ceiling. A
configured resume refuses with a bounded clock
explanation when a legacy or torn journal has no valid origin; start a newly
approved run to obtain a new clock. With no wall-clock ceiling configured,
this clock remains inactive. A forward system-clock jump can expire a run
early. A backward jump detected at a persisted observation pauses
conservatively; a clock change between observations may not be detectable.
The clock measures first-party elapsed wall time, not CPU time, and no
independent timer settles a stalled operation yet. Per-tool-call approval
defaults to `read-only` (read-shaped tools run,
side-effecting tools are denied). `--mode ask` or `never` denies
rather than prompts — a run has no per-call question, so every tool that
declares it needs approval, the SQL tools included, is refused, while tools
that declare no approval need (schema discovery, the workspace reads) still
run. The episodes call the `orchestrator` endpoint from `[[ai.endpoints]]`.

Management subcommands:

- `saya run list` — every run, most recent first, with status.
- `saya run show <id>` — one run's status, goal, scopes, pause reason, the
  deliverables its steps recorded (sizes and digests), and the per-endpoint
  usage its journal recorded.
- `saya run log <id>` — the run's journal, one event per line; text mode
  renders what happened, `--format ndjson`/`json` emit the journal's own
  bytes.
- `saya run resume <id>` — continue a paused or crashed run at its first
  incomplete step. A run with a live holder refuses. A run whose first
  incomplete step declares `turns` or `tool-calls` budgets needs the count
  evidence its journal recorded; a journal without it is refused unless
  `--retry-incomplete` retries that step, reconciling the half-written
  counts. Retry is not exactly-once: effects the step already produced may
  repeat, so reconcile them before opting in.
- `saya run cancel <id>` — record a run cancelled. A run with a live holder
  refuses; cancel the owning process with Ctrl-C instead.

Exit codes follow the global scheme, plus `6` for a paused run: a run that
stopped incomplete-but-not-failed exits `6` and says how to resume. A run
completing with failures exits by cause — safety/query `4`, provider/agent
`5`, connection/config `3` — never silently `0`. Ctrl-C cancels and exits
`130`; every refusal before or at the approval gate — unstated scopes, a
scope or budget the grammar refuses, a plan `--allow` did not grant, a
refused plan — exits `2`.
