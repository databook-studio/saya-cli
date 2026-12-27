# MCP

Saya can load tools from MCP servers, and it can serve its own tools as an MCP server.

## Loading MCP servers: `[mcp_servers]`

`[mcp_servers.<name>]` names a program whose tools join the agent's surface:

```toml
[mcp_servers.files]
command = "mcp-files"
args = ["--root", "."]
env = { FILES_TOKEN = { env = "FILES_TOKEN" } }
startup_timeout_ms = 20000
call_timeout_ms = 30000
```

The server speaks MCP over stdio, and each tool it advertises reaches the model
as `mcp__files__<tool>`. Off until configured. `env` values are secret
*references* (`{ env = "NAME" }` or `{ file = "path" }`), never literals — a
literal is refused with the reference form named. A server can also be remote:
state a `url` instead of a `command` (see [Remote servers](#remote-servers)).
Bounds: 8 servers, 64 tools per server, 1024 characters per
description (truncated, not refused), 16 KiB per input schema, and
`startup_timeout_ms` per server (default and ceiling 30000; `call_timeout_ms`
defaults to 60000 with a ceiling of 600000).

### A server that is slow to start

Many servers are started with `npx` or `uvx`, which download the package the first time. The
servers of a chat start side by side, and the first message waits up to 5 seconds for them. One
that needs longer goes on starting, for up to 30 seconds, and its tools can be used from the next
message after it is ready: they are added behind the tools the chat already has, never in the
middle of an answer. The terminal says when a server is still starting, when it is ready, and why
one did not start.

If you state `startup_timeout_ms`, the first message waits that long for the server, so its tools
are there from the start. State it for a server that always needs more than 5 seconds and that you
use with `saya ask` or another command that runs a single turn, or with helpers: they cannot take a
server in later.

A server that runs out of time is reported as "did not answer within 30 s; its first start may take
longer". `saya mcp test <name>` waits up to 60 seconds, or the time you stated, and what it
downloads is usually kept for the next start. A server that is still starting when a chat ends is
stopped with everything it started.

A server's definitions are untrusted input: a tool whose name a provider's
function field cannot carry, whose schema is over the byte cap, or whose exposed
name collides with another of the same server is dropped rather than renamed,
and every drop is reported at session start. Every call follows the host
`shell`'s own consent rule — `bypass` runs it, `ask` puts each call to the
operator, `read-only` and `never` advertise no `mcp__` name at all — and the
answer is bounded and has the server's own `env` credentials scrubbed out. A
session that switches to `read-only` or `plan` after its servers started keeps
the names and refuses every call.

`[mcp_servers]` is protected: a project-layer config cannot add a server,
replace one, or retarget one at a different program.

The program is looked up on `PATH`. On Windows a name without an extension is also tried as `.com`,
`.exe`, `.bat` and `.cmd`, in `PATHEXT` order. A program named by its full path has its folder put
first on the server's `PATH`, so a launcher finds what sits beside it; a relative command gains
nothing, nor does a folder anyone on the machine may write to (a Unix check; Windows access lists
are not read). The statement shown before a server is saved or tested says which file will run and
what `PATH` gains.

### What a server is given

A server's environment is not Saya's. It gets its entry's own `env`, `PATH`, and only these, where
they are set:

- on macOS and Linux, `HOME`;
- on Windows, `SystemRoot`, `windir`, `SystemDrive`, `ComSpec`, `PATHEXT`, `TEMP`, `TMP`,
  `USERPROFILE`, `HOMEDRIVE`, `HOMEPATH`, `APPDATA`, `LOCALAPPDATA`, `ProgramData`,
  `ProgramFiles`, `ProgramFiles(x86)`, `ProgramW6432`, `NUMBER_OF_PROCESSORS`,
  `PROCESSOR_ARCHITECTURE` and `OS`. Programs there need them to start at all.

Chats, tests and the terminal commands start a server the same way. An entry that names one of
these in `env` replaces it; on Windows the names compare without case. No key, token, proxy or
agent socket is passed unless the entry names it. The statement's `alsoPassed` lists what is added
to `env`, by name; the values are not part of its digest.

When a server fails to start, the reason quotes one line of what it wrote to stderr: the first
that reads as an error, or else the last one, skipping stack frames.

### Adding, testing and removing from the terminal

```bash
saya mcp add files --env FILES_TOKEN=keyring:mcp.files.token -- mcp-files --root .
saya mcp add team --url https://mcp.example.com/mcp --header Authorization=env:TEAM_TOKEN --allow-key Authorization
saya mcp add notes --url https://notes.example.com/mcp --sign-in   # then: saya mcp login notes
saya mcp add files --replace --test -- mcp-files --root ./data
saya mcp test files
saya mcp remove files
```

These write your own `config.toml`, with the rules the desktop app's host uses.
`add` shows the whole command or address, the keys it would be handed and any
warning, then asks; `--yes` skips the question, and with no terminal and no
`--yes` it changes nothing. A key is named (`keyring:<key>` or
`env:<VARIABLE>`), never typed; store one with `saya config key set
mcp.<server>.<name>`. A key that is not the server's own also needs
`--allow-key <NAME>`. An existing name needs `--replace`, and what is left out
is removed. `--test` starts the server first and saves only if it lists its
tools. `--sign-in` sets a web server to [sign in](#signing-in) with the browser, and
`--no-sign-in` stops that; without either, `--replace` keeps what it had. `test`
says what it starts before starting it, waits up to 60 seconds (or the server's own
`startup_timeout_ms`; Ctrl-C stops it), and tells a server that wants a sign-in
from one that wants a key. `remove` names stored keys
nothing uses any more and does not delete them; a sign-in is forgotten with its
server. A server set in a stronger layer
is changed there.

## Remote servers

A server that runs elsewhere is reached over HTTP (MCP Streamable HTTP: one
JSON-RPC POST per message, answered with JSON or an event stream):

```toml
[mcp_servers.team]
url = "https://mcp.example.com/mcp"
auth = "oauth"                                   # optional; see "Signing in"
headers = { X-Team = { env = "SAYA_TEAM" } }     # optional; references only
call_timeout_ms = 30000
```

Its tools join the same `mcp__team__<tool>` family as a stdio server's, with the
same consent rule, the same `[tools] allow` governance, the same `mcp_search`
threshold and the same bounds on names, descriptions, schemas and results.

- **`url` or `command`, never both.** An entry with both, or with neither, is
  refused. `args` and `env` belong to a program, `headers` and `auth` to a
  remote server; mixing them is refused by name.
- **HTTPS only.** `http://` is accepted only for `localhost`, `127.0.0.0/8` and
  `::1`, where it cannot leave the machine. A URL with a user name, password or
  `#fragment` is refused, and Saya never prints a URL — it names the server.
- **`headers` are references.** Each value is `{ env = "NAME" }`,
  `{ file = "path" }` or `{ keyring = "name" }`, resolved when the server
  connects; a literal is refused with the reference form named. `Host`,
  `Content-Type`, `Accept`, `Mcp-Session-Id` and the other headers Saya owns
  cannot be set. The resolved values are scrubbed from what the server echoes
  back and never appear in a report or an error.
- **Protected.** `url`, `headers` and `auth` are part of the protected table: a
  project-layer config can neither add a remote server nor point yours at
  another host.
- **Bounds.** One request in flight per server; a request is at most 1 MiB; a
  response frame at most 4 MiB and a whole response at most 8 MiB;
  `startup_timeout_ms` and `call_timeout_ms` cover connect through the last byte.
  Redirects are followed only within the server's origin (at most 3) — one to
  any other origin is refused before a byte, or a credential, is sent. The
  server's `Mcp-Session-Id` is kept for the connection and the session is ended
  when the client drops.

| Key | Applies to | Meaning |
| --- | --- | --- |
| `command`, `args`, `env` | program | what to run, its words, its credential references |
| `url` | remote | the endpoint: `https`, or `http` on loopback (up to 2048 bytes) |
| `headers` | remote | up to 16 extra request headers, each a secret reference |
| `auth` | remote | `"oauth"` to sign in with `saya mcp login <name>` |
| `oauth_client_id` | remote, `auth = "oauth"` | a pre-registered client id, used instead of dynamic registration |
| `oauth_client_secret` | remote, with `oauth_client_id` | the client secret as a secret reference (`env`, `file`, `keyring`) — never a literal; absent means a public client |
| `startup_timeout_ms`, `call_timeout_ms` | both | per-server deadlines (defaults 30000 and 60000) |

### Signing in

With `auth = "oauth"`, Saya signs in with OAuth 2.1 authorization code and PKCE
(`S256`), against the authorization server the MCP server advertises
(protected-resource metadata, then authorization-server metadata, then dynamic
client registration). The server URL is sent on as the OAuth `resource`, so with
`auth = "oauth"` it must carry no query string; put secrets in `headers`:

```bash
saya mcp login team      # opens your browser; waits on a local port
saya mcp logout team     # forgets the sign-in
saya mcp list            # each server and whether it is signed in
```

`saya mcp list` shows `signed in`, `signed out`, `expired, refreshable` (the next
session renews it on its own) or `expired, sign in again` for every server with
`auth = "oauth"`, read from the key store. Each line then names the layer that
states the server and its program, or for a web server the scheme, host and port
only. It prints no token, and takes `--format json` or `ndjson` (`sign_in` is
`signed_in`, `signed_out`, `expired_refreshable`, `expired` or `unknown`;
`layer` and `target` carry the rest).

Saya looks up once where the server signs people in and goes there. Where the
sign-in page, or the address your sign-in is handed to, is on another host than
the MCP server, as with many servers, it says both before the browser opens and
waits for Enter (or goes on by itself where there is no terminal to press it on):

```text
You sign in at: login.example.com
Your sign-in is then handed to: login.example.com
Many servers use another host for signing in. Go on if you expect these names.
```

A name with letters outside a to z is shown in its `xn--` form, and a very long
one by its end.

The sign-in finishes on a loopback listener (`127.0.0.1`, a random port) that
checks the `state`, the `Host` and, where the answer names one, the issuer
(`iss`), and ends the login on a mismatch. If no
browser can be opened, the address is printed. Tokens go to the OS key store
only — never to config, a session, a log, or history — and are bound to the
server's URL, so changing the `url` asks you to sign in again. The access token
is refreshed before it ends and once after a rejection. A session that is open takes up a sign-in
made since, and does not renew one that was signed out of. When a session finds no
sign-in, or one it can no longer refresh, the report says to run
`saya mcp login <server>`. Several Saya processes can share the key store: each
changes a sign-in in one step, a sign-out or a newer sign-in stands against a
refresh that was under way, and a sign-in that could not be stored whole leaves
none. A server that was removed or changed while you were signing in gets no
tokens. The token is sent to the server's origin only. An
editor or app can sign in the same way (see
[Signing in to a server](editors.md#signing-in-to-a-server)). Every advertised endpoint must be
HTTPS, and no redirect is followed. Only a server on this computer may name an
address on this computer (`localhost`, `127.0.0.0/8`, `::1`), which may then be
plain `http`; addresses in your local network are taken over HTTPS.

By default the authorization server must offer client registration. For one that
does not, register Saya there yourself (a native app, with a loopback redirect)
and state the client in the table:

```toml
[mcp_servers.team]
url = "https://mcp.example.com/mcp"
auth = "oauth"
oauth_client_id = "saya-cli"
oauth_client_secret = { env = "TEAM_MCP_CLIENT_SECRET" }   # omit for a public client
```

No registration request is made then. The secret is resolved when you sign in
and when a token is refreshed, sent only to the token endpoint, and never
stored, printed or logged.

With a secret, Saya picks how to send it from the authorization server's
`token_endpoint_auth_methods_supported`: `client_secret_basic` (the
`Authorization` header) when it is listed or the metadata says nothing, and
`client_secret_post` (the request body) when only that is listed. If it lists
neither, sign-in stops before the browser opens. A public client sends no secret
at all. The same method is used for the code exchange and for every refresh; the
choice is remembered with the sign-in, never the secret.

If a server forgets a session (it answers `404` to a request carrying its
`Mcp-Session-Id`), Saya starts a new one with a fresh `initialize` request (a new
request id, no session id) and retries that request once; a second `404` is
reported as an error.

## Tools from MCP servers

A trusted `[mcp_servers.<name>]` table names a program to run over stdio —
`command`, `args`, and an optional `env` of secret *references* (never
literals). When one is configured, the servers start once for the session or
the job and each tool they advertise joins the surface as
`mcp__<server>__<tool>`. Nothing starts without the table: the default is off.

The table is protected, so a repository's `.saya/config.toml` cannot add a
server, replace one, or retarget one at a different program or host.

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

**Lifecycle.** Servers start side by side, once per session or job, each
bounded by `startup_timeout_ms`; each is killed and reaped, with what it
started, when its lane drops. One that is [slow to start](#a-server-that-is-slow-to-start)
joins at the next turn. A server that fails to start, hangs, or exits
is reported at start and its tools are simply absent — never silently mistaken
for a server with nothing to offer.

Which surfaces advertise MCP tools: the interactive session, the coding root
and its helpers, and `saya ask`. Each narrows the family
through its own `[tools] allow` list and applies the consent rule above. A
helper puts a call to the job's operator, exactly as the root does. A headless `ask`
has no operator, so under `ask` they refuse with the same
typed reason naming `--approval-mode bypass`; a helper of a job with no
operator does the same. A helper's servers are its own connection, started when
the helper is composed and closed when it ends; a one-shot `ask`'s lane is
built once for its turn.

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
it always was. Helper agents fix their tool list when they start, so they keep
advertising the whole family.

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
