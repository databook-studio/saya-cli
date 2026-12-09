# Configuration: interface, state and instruction files

The `[ui]` table, `[run]`, where state lives, instruction files, and the settings removed in 0.5.0.

## Query policy: `[run]`

The `[run]` table sets the query policy and result caps:

```toml
[run]
read_only = true            # SAYA_READ_ONLY overrides this
max_rows = 1000
query_timeout_seconds = 60
```

`read_only` (overridable by `SAYA_READ_ONLY`) is the global SQL/query policy and
also drives session-level read-only on connectors that support it. This is
distinct from a profile's own `SAYA_DB_READ_ONLY`, which sets SQLite's file
access mode.

## Interface: `[ui]`

The `[ui]` table sets the interactive TUI's colour palette and its notifications:

```toml
[ui]
theme = "auto"            # auto | dark | light | ansi | dark-colorblind | light-colorblind
notifications = true      # default: on
notify_after_seconds = 30 # default: 30
update_check = true       # default: on
status_cost = true        # default: on
```

`theme` selects the palette the full-screen TUI paints with:

- `auto` (the default) asks the terminal for its background colour (OSC 11),
  waiting at most 100 ms, and picks `light` when the background is light and
  `dark` otherwise. When the terminal does not answer — or stdout is not a
  terminal, or colour is off (`NO_COLOR`, `--no-color`) — it honours the
  `COLORFGBG` environment variable (a background of 7–15 selects `light`), and
  falls back to `dark` when that is absent or unparseable. The query is never
  sent in headless (`-p`) or piped runs.
- `dark` and `light` force a palette whatever the terminal reports. Added and
  removed diff lines paint a tinted ground behind the whole line, and chrome
  (status line, borders, captions) uses neutral greys; the violet accent stays
  on focus and titles.
- `ansi` uses only the terminal's own 16 named colours, so your terminal theme
  decides every hue. It paints no RGB colour and no ground of its own.
- `dark-colorblind` and `light-colorblind` tell added from removed, and ok from
  failed, by blue against orange instead of green against red; the `+`/`−`
  signs and the status glyphs carry the meaning as well.

The `--theme <auto|dark|light|ansi|dark-colorblind|light-colorblind>` global
flag overrides this for a single invocation, and the usual CLI-over-config
precedence holds exactly: with no `--theme` flag the configured `theme` applies;
an explicit `--theme auto` (or any other value) wins over it; with neither, the
default `auto` applies. `saya config show --explain` shows the value in force
and which layer set it. An unknown value is refused and the refusal lists the
accepted ones.

`notifications` is the switch for the terminal bell and the OSC 9 desktop
notification the TUI writes when an approval starts waiting and when a turn
longer than `notify_after_seconds` finishes. Both are written between frames,
never inside a paint; a terminal that does not know OSC 9 ignores that one
sequence. A long turn's end notifies only while the terminal window is
unfocused, when the terminal reports focus changes at all — otherwise it is
always news. Set `notifications = false` to turn the bell and the desktop
notification off entirely.

`status_cost` shows one short segment on the status line once a request has
settled: the session's tokens, the share of the model's context window the last
request used, and the cost, for example `41k tok · 23% ctx · ~$0.12`. They are
the same figures `/usage` states. A `~` marks a cost estimated from list or
configured prices; a cost the provider reported has none. A part that is not
known (an unknown window or price) is left out, never shown as zero. On a narrow
terminal the token count goes first, then the window share, then the whole
segment; the mode, model and database never move. Set `status_cost = false` to
hide it.

`update_check` lets the full-screen session look for a newer release at most
once every 24 hours, in the background, and print one quiet line when it finds
one. Set `update_check = false` to turn it off; the `SAYA_NO_UPDATE_CHECK=1`
environment variable does the same for one environment. Scripted and headless
runs never check. See [Installation](../installation.md#update).

## State and connections

`config doctor` reports paths and selection. `config show` emits the resolved
configuration as display-safe references and settings only. It never resolves
or prints secret values — that is not optional and there is no flag to change
it.

The REPL session directory uses `SAYA_SESSION_DIR` first, then
`$XDG_DATA_HOME/saya/sessions`, `%APPDATA%/saya/sessions`, or
`~/.local/share/saya/sessions`. In non-interactive mode, an omitted
`--approval-mode` resolves to `never` (schema-only); interactive mode defaults
to `ask`.

Local state uses `SAYA_STATE_DB` when set; otherwise it is stored at
`saya/state.sqlite3` beneath the platform data directory. The SQLite database
contains complete schema snapshots under opaque profile IDs and a bounded,
typed audit log. It never stores credentials, secret references, connection
URLs, SQL, prompts, result rows, provider payloads, headers, driver errors, or
source file paths. Session JSON behavior and `SAYA_SESSION_DIR` are unchanged.

Saya connects to PostgreSQL, MySQL, SQLite, Snowflake, ClickHouse,
and BigQuery. Environment and file secret
references are resolved at runtime without serializing or logging their values;
keyring references read the OS key store, and report a typed error when no
store is available. Provider settings may
use either the established `SAYA_AI_PROVIDER`, `SAYA_AI_MODEL`, and
`SAYA_AI_BASE_URL` names or the shorter `SAYA_PROVIDER`, `SAYA_MODEL`, and
`SAYA_PROVIDER_BASE_URL` names. `SAYA_API_KEY` becomes a runtime
`{ env = "SAYA_API_KEY" }` reference and is never serialized. Ollama, OpenAI,
OpenAI-compatible, Anthropic, and Gemini providers are supported. Fully offline
agent use is unavailable: the agent still needs a configured provider endpoint.

Schema discovery is automatically allowed. A bounded SQL tool call is allowed
under `read-only`, denied under `never`, and asks for explicit `y/yes` on a TTY
under `ask`; it is denied when a TTY is unavailable. Model responses are streamed
for Ollama, OpenAI, OpenAI-compatible, and Anthropic providers, while Gemini
replies are returned buffered. Session files persist redacted
user/assistant turn text and safe tool name/status metadata, but omit tool
payloads, credentials, headers, and raw tool-result rows. A database-derived
assistant turn may still contain values in its natural-language answer and is
persisted locally after redaction; it is omitted from cloud provider history
when sharing is disabled. OpenAI, OpenAI-compatible, Anthropic, and Gemini
providers are treated
as cloud: with sharing disabled, schema metadata may be sent but the SQL tool
is hidden and dispatcher-blocked, so rows cannot reach those providers. Ollama
is treated as local in this MVP. Interactive `/privacy`, `/model`, `/provider`,
and `/connect` overrides apply to the next prompt; `/include` (and
`--include-profile`) connect additional read-only databases for multi-database
agent navigation.
Interactive prompts and resumed sessions reconstruct only bounded, redacted
user/assistant provider history. `/clear` clears visible, persisted, and
provider context. Raw tool arguments, tool responses, and raw tool-result rows
are never restored into provider history. Local Ollama history may include
database-derived turns; v1 sessions without settings use the current runtime
defaults.

## Instruction files

Project and personal instruction files are read as context data; they grant
nothing and never change permissions or policy. The loader reads, in order:

1. the personal `instructions.md` in the user config directory, when
   `[instructions] personal` is on;
2. the workspace-root `AGENTS.md`;
3. the `AGENTS.md` in each directory between the
   workspace root and the current working directory, top-down and including
   that directory. Nothing else is walked: files elsewhere in the tree are
   never discovered.

Each directory contributes at most one file, and at most 64 nested directories
are read. The project files share one 32 KiB allowance, admitted root first;
the personal file keeps its own 16 KiB allowance, and the combined total is
48 KiB. When a file does not fit, its admitted body is a prefix and the cut is
stated in `/context` and in the context report — truncation is never silent.
The limits are lowerable, never raisable, in `[instructions]`:

```toml
[instructions]
project = true          # workspace-root and nested AGENTS.md
personal = true         # user-config instructions.md
project_max_bytes = 32768   # root plus nested files, shared
personal_max_bytes = 16384
total_max_bytes = 49152
```

Reads are contained in the workspace and never follow a symlink: a symlinked
file or directory component is refused and reported as skipped, so a link
cannot pull an outside file into context. Missing files are silent; a file
that is a directory, invalid UTF-8, unreadable, or too large is reported as
skipped with its reason. `/context` lists every loaded file by path, size,
truncation and redaction counts, and every skipped or budget-omitted source,
without printing its text.

## Removed in 0.5.0

Twenty-nine settings were retired or moved. Each one now fails to parse, and
the diagnostic quotes the message that names the fix:

| Retired setting | What to do |
| --- | --- |
| `[coding] enabled` | Delete the line. Coding is always available. |
| `[coding] check_profiles` | Delete the section. Checks no longer run; the model runs tests itself with `shell`. |
| `[coding] max_concurrent_commands` | Delete the key. Owner commands no longer run. |
| `[coding] max_children` | Move the key to `[agents] max_children`. |
| `[coding] max_concurrent_model_requests` | Move the key to `[agents] max_concurrent_model_requests`. |
| `[coding.agents]` | Move the section to the top-level `[agents]` table. |
| `[coding] budget_mode` | Write `limits.job.budget_mode`. |
| `[coding] max_logical_model_requests` | Write `limits.job.logical_requests`. |
| `[coding] max_physical_transport_attempts` | Write `limits.job.transport_attempts`. |
| `[coding] max_tool_calls` | Write `limits.job.tool_calls`. |
| `[coding] max_known_tokens` | Write `limits.job.known_tokens`. |
| `[coding] max_job_tokens` | Write `limits.job.job_tokens`. |
| `[coding] max_elapsed_seconds` | Write `limits.job.elapsed_seconds`. |
| `[coding] shell` | Delete the key. Remove `shell` from `[tools] allow` instead — that list is the one switch for what a surface advertises. |
| `[coding] program_dir` | Write `job.program_dir` in the `[job]` table. |
| `[coding.extensions]` | Write `[job.extensions]`. |
| `[coding] automatic_lsp_profile` | Write `job.automatic_lsp_profile`. |
| `[ai] investigation_max_logical_answering_requests` | Write `limits.database.requests` (and `limits.ask.requests` for the one-shot surface). |
| `[ai] investigation_max_requested_tool_calls` | Write `limits.database.tool_calls` (and `limits.ask.tool_calls`). |
| `[ai] investigation_max_elapsed_seconds` | Write `limits.database.elapsed_seconds` (and `limits.ask.elapsed_seconds`). |
| `[ai] investigation_max_known_reported_tokens` | Write `limits.database.known_tokens` (and `limits.ask.known_tokens`). |
| `[jobs] wall_clock_seconds` | Ignored since 0.5.6: `limits.run.wall_clock_seconds` is no longer read. Set the matching `[limits.job]` ceiling. |
| `[jobs] tokens_per_endpoint` | Ignored since 0.5.6: `limits.run.tokens_per_endpoint` is no longer read. Set the matching `[limits.job]` ceiling. |
| `[jobs] turns` | Ignored since 0.5.6: `limits.run.turns` is no longer read. Set the matching `[limits.job]` ceiling. |
| `[jobs] tool_calls` | Ignored since 0.5.6: `limits.run.tool_calls` is no longer read. Set the matching `[limits.job]` ceiling. |
| `[jobs.runner]` | Move `program_dir` to `[job] program_dir` and delete the section. `allow` and `timeout_seconds` have no replacement. |
| `[jobs.interpreter]` | Delete the section. |
| `[run] max_iterations` | Delete the key. `SAYA_MAX_ITERATIONS` is no longer read; a job's turn bound is `limits.job.logical_requests`. |
| `[coding]` (whole table) | Rename it to `[job]`; its ceilings live in `[limits.job]`. |

The messages, exactly as the parse error renders them:

```
`[coding] enabled` was removed; coding is always available. Delete the line.
[coding] check_profiles was removed; checks no longer run. Delete the section.
[coding] max_concurrent_commands was removed; owner commands no longer run. Delete the key.
[coding] max_children was moved: helper agent types and the bounds they run under live in the top-level [agents] table. Write agents.max_children there instead.
[coding] max_concurrent_model_requests was moved: helper agent types and the bounds they run under live in the top-level [agents] table. Write agents.max_concurrent_model_requests there instead.
[coding.agents] was moved: helper agent types live in the top-level [agents] table. Move the section to [agents].
[coding] budget_mode was moved: write limits.job.budget_mode instead.
[coding] max_logical_model_requests was moved: write limits.job.logical_requests instead.
[coding] max_physical_transport_attempts was moved: write limits.job.transport_attempts instead.
[coding] max_tool_calls was moved: write limits.job.tool_calls instead.
[coding] max_known_tokens was moved: write limits.job.known_tokens instead.
[coding] max_job_tokens was moved: write limits.job.job_tokens instead.
[coding] max_elapsed_seconds was moved: write limits.job.elapsed_seconds instead.
[coding] shell was removed: the [tools] allow list is the one switch for what a surface advertises. Remove `shell` from [tools] allow instead.
[coding] program_dir was moved: the job host's own settings live in the [job] table. Write job.program_dir there instead.
[coding.extensions] was moved: write [job.extensions] instead.
[coding] automatic_lsp_profile was moved: write job.automatic_lsp_profile instead.
[ai] investigation_max_logical_answering_requests was moved: write limits.session.requests instead.
[ai] investigation_max_requested_tool_calls was moved: write limits.session.tool_calls instead.
[ai] investigation_max_elapsed_seconds was moved: write limits.session.elapsed_seconds instead.
[ai] investigation_max_known_reported_tokens was moved: write limits.session.known_tokens instead.
[jobs] wall_clock_seconds was moved: write limits.run.wall_clock_seconds instead.
[jobs] tokens_per_endpoint was moved: write limits.run.tokens_per_endpoint instead.
[jobs] turns was moved: write limits.run.turns instead.
[jobs] tool_calls was moved: write limits.run.tool_calls instead.
[jobs.runner] was removed; run_program no longer exists. Move program_dir to [job] program_dir and delete the section.
[jobs.interpreter] was removed; run_program no longer exists. Delete the section.
[run] max_iterations was removed; `limits.run.turns` is the run's turn ceiling. Delete the key.
[coding] was renamed: the job host's own settings live in the [job] table, and its ceilings in [limits.job]. Move the section.
```

The four `[jobs]` messages and the `[run] max_iterations` message still name
`limits.run`; that table is ignored since 0.5.6, so set the `[limits.job]`
ceiling instead.

The four `[ai] investigation_*` messages still name `limits.session`; that
table maps onto `[limits.database]` this release (see
[Limits at a glance](config-limits.md#limits-at-a-glance)), so the key to write is the one the
row above names.

The tools and flags that went with them — `run_program`, the `--program` flag
on `saya start`, checks and check profiles, and every `coding_*` model tool —
are listed in the [changelog](../../CHANGELOG.md).
