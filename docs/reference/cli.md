# Command-line reference

Every `saya` subcommand, its flags and exit codes. Slash commands are in [slash-commands.md](slash-commands.md), keys in [keys.md](keys.md), configuration in [configuration.md](configuration.md).

Running `saya` without a subcommand starts the scrollback-preserving terminal
session. It accepts the slash commands `/help` lists — grouped under
connections; provider, model and privacy; query and data; session; memory;
and runs — from `/connect`, `/sql`, and `/export` through the session commands
`/sessions`, `/preferences`, `/notes`, `/compact`, `/reload`, and `/setup`, to
`/exit`. [The table below](slash-commands.md) is generated from the surface's
catalogue, so it names every one of them with its arguments and aliases.

`/context` shows which project and personal instruction files are loaded
into requests: names, sizes, truncation and redaction counts, never their
text, plus why any source was skipped (symlink, not a regular file, too
large, not UTF-8, unreadable) or omitted for budget, and the effective
settings. These files carry project guidance, never permissions. The [copy-ready instruction examples](../../crates/saya-cli/tests/fixtures/instruction-examples/README.md) are verified against the binary.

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
[Charting a query](slash-commands.md#charting-a-query-chart)).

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

## Editor protocol: `saya acp`

`saya acp` serves the Agent Client Protocol on stdin and stdout so an editor can use Saya as its
agent (see [Editors](../capabilities/editors.md)). It takes no arguments of its own, refuses
`--workspace`, `--turn-file` and `--permission-mode` like the other protocol servers, never prompts
on the terminal, writes only protocol messages to stdout, and exits 0 when stdin closes.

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
  refuse it. See [Scripted turns](cli-headless.md#scripted-turns---turn-file).
- `--mode <mode>` states the session's consent: `ask`, `accept-edits`, `plan`,
  `bypass`, `read-only`, or `never` — the same six values `/mode` and Shift+Tab
  switch between — and overrides whatever the launch or a resumed record
  carried. It is one axis: `read-only` and `never` are modes here, not a second
  flag's vocabulary. `bypass` is refused for a session unless
  `[permissions] allow_bypass` is true in your user configuration; `saya -p`
  accepts it ungated. See [Switching the session's permission
  mode](../using/approvals-and-modes.md#switching-the-sessions-consent-mode-mode-shifttab---mode).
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
  mode](../using/approvals-and-modes.md#the-fourth-approval-mode-bypass).
- `--tools <name,...>` narrows the model tools a surface advertises; see
  [Choosing model tools](cli-headless.md#choosing-model-tools---tools-and-tools-allow).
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
creates no checkout; `--worktree` (the same as `--managed`) runs the job in a
managed checkout instead, and the two cannot be stated together. `saya job reconcile` lists or records what blocks an
interrupted job from resuming; it never refunds a charge or re-runs anything,
and it is only for a job that is not running anywhere — a live in-flight
effect looks the same as a crashed one.
