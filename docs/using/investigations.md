# Saved investigations

A saved investigation is a named, parameterised question you can re-run and export. It is part of [analysis work](analysis.md).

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
