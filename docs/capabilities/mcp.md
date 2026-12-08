# MCP

Saya can load tools from MCP servers, and it can serve its own tools as an MCP server.

## Loading MCP servers: `[mcp_servers]`

`[mcp_servers.<name>]` names a program whose tools join the agent's surface:

```toml
[mcp_servers.files]
command = "mcp-files"
args = ["--root", "."]
env = { FILES_TOKEN = { env = "FILES_TOKEN" } }
startup_timeout_ms = 5000
call_timeout_ms = 30000
```

The server speaks MCP over stdio, and each tool it advertises reaches the model
as `mcp__files__<tool>`. Off until configured. `env` values are secret
*references* (`{ env = "NAME" }` or `{ file = "path" }`), never literals — a
literal is refused with the reference form named. Remote (HTTP) servers are not
supported in this release: a table that states a `url` is refused with a message
naming `command`. Bounds: 8 servers, 64 tools per server, 1024 characters per
description (truncated, not refused), 16 KiB per input schema, 30 s for the
whole startup pass, and `startup_timeout_ms` per server (default 5000, ceiling
30000; `call_timeout_ms` defaults to 60000 with a ceiling of 600000).

A server's definitions are untrusted input: a tool whose name a provider's
function field cannot carry, whose schema is over the byte cap, or whose exposed
name collides with another of the same server is dropped rather than renamed,
and every drop is reported at session start. Every call follows the host
`shell`'s own consent rule — `bypass` runs it, `ask` puts each call to the
operator, `read-only` and `never` advertise no `mcp__` name at all — and the
answer is bounded and has the server's own `env` credentials scrubbed out.

`[mcp_servers]` is protected: a project-layer config cannot add a server,
replace one, or retarget one at a different program.

## Tools from MCP servers

A trusted `[mcp_servers.<name>]` table names a program to run over stdio —
`command`, `args`, and an optional `env` of secret *references* (never
literals). When one is configured, the servers start once for the session or
the job and each tool they advertise joins the surface as
`mcp__<server>__<tool>`. Nothing starts without the table: the default is off.

The table is protected, so a repository's `.saya/config.toml` cannot add a
server, replace one, or retarget one at a different program. Remote (HTTP)
servers are not supported in this release; a table that states a `url` is
refused with a message naming `command`.

**A server's tool definitions are untrusted input.** What the model reads is
the server's own words, prefixed with `[MCP server "<name>"] ` so the origin is
legible at the point of use, and bounded: 64 tools per server, 1024 characters
per description (truncated, with `…` where the rest was), 16 KiB per input
schema, 4 MiB per frame. A tool whose name a provider's function field cannot
carry, whose schema is over the byte cap, or whose exposed name collides with
another tool of the same server is **dropped**, not renamed or truncated, and
the drop is reported at session start.

**Every call is consented like a host `shell` call.** A server is a program
whose effects saya cannot bound, so the modes are the shell's: `bypass` runs a
call, `ask` puts each call to the operator, and `read-only` and `never` reach
no server at all — no lane is composed under them, so no `mcp__` tool is
advertised. A driver with no operator (a headless `saya start`, a script)
refuses under `ask` with a message naming `--approval-mode bypass`. A call's
answer is bounded to 64 KiB with both ends kept, and the credential values the
server was handed in its `env` are scrubbed out before the model reads a byte.

**`[tools] allow` governs MCP tools too.** An `mcp__` name is a capability the
list may take away, in either spelling: `mcp__<server>` keeps every tool of
that server — including tools the server had not advertised when the list was
written — and `mcp__<server>__<tool>` keeps exactly that one. A list that names
neither takes the whole family away, from the advertisement and from the
dispatch door alike. A malformed `mcp__` word is refused at launch by shape,
not silently ignored.

**Lifecycle.** Servers start lazily, once per session or job, bounded to 30
seconds for the whole pass and `startup_timeout_ms` per server; each is killed
and reaped when its lane drops. A server that fails to start, hangs, or exits
is reported at start and its tools are simply absent — never silently mistaken
for a server with nothing to offer.

Which surfaces advertise MCP tools: the interactive session, the coding root
and its helpers, a `saya run` step, and `saya ask`. Each narrows the family
through its own `[tools] allow` list and applies the consent rule above. A
helper puts a call to the job's operator, exactly as the root does. A run step
and a headless `ask` have no operator, so under `ask` they refuse with the same
typed reason naming `--approval-mode bypass`; a helper of a job with no
operator does the same. A helper's servers are its own connection, started when
the helper is composed and closed when it ends; a run's lane is built once for
the run and a one-shot `ask`'s once for its turn.

**Many tools: `mcp_search`.** Every advertised tool definition is sent again on
every request, so a long tool list slows each turn. When the servers offer more
tools than `[tools] mcp_search_threshold` allows, a job or session advertises
one short `mcp_search` tool (last in the list) instead of the `mcp__` family:

```toml
[tools]
mcp_search_threshold = 10   # default; 0 always searches, 512 is the ceiling
```

The model calls `mcp_search` with a few words. The search is local — it reads
the tool lists already fetched at start, reaches no server, and needs no
approval — and matches those words case-insensitively against each tool's name
and description. It returns up to 5 tools (name and a one-line description,
best match first, ties in listing order). Each match is then advertised in full
from the *next* request on, so the model calls it as usual; at most 20 found
tools are kept, and the oldest is dropped past that. A call to an `mcp__` tool
that has not been found is refused with a line naming `mcp_search`. The count
against the threshold is of the tools `[tools] allow` leaves, the search covers
only those, and every call to a found tool is consented exactly as before.
At or below the threshold nothing changes: every definition is advertised as
it always was. Helper agents and `saya run` steps fix their tool list when
they start, so they keep advertising the whole family.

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
