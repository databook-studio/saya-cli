# Headless and scripted use

One-shot `saya -p`, scripted turns, `saya run` (now a job), and the `--tools` flag.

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
- `--json-schema <FILE_OR_JSON>` — finish with a final answer that is a single
  JSON value matching a schema; see [Structured final answer](#structured-final-answer).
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

The sandbox column holds where a sandbox is proven: macOS and Linux. On Linux
the sandbox cannot be write-denied, so the read-only rows have no shell there;
Windows has no sandbox, so no row has one without `bypass`. See [files and
shell](../capabilities/files-and-shell.md#the-sandbox-on-linux) and
[scheduling](../using/scheduling.md).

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
| 7 | the final answer did not match `--json-schema` after one repair turn |
| 130 | cancelled |

### Structured final answer

`--json-schema` takes a file path, or inline JSON when the value starts with
`{`. The schema is read and checked before anything starts, bounded to 64 KiB;
a schema that is not a JSON object, is not valid JSON, or uses a keyword
outside the subset below is refused with exit `2`.

The turn's message gains a short instruction to finish with a single JSON value
matching the schema (the system prompt and tool list are unchanged, and a run
without the flag sends exactly what it sent before). After the run the answer
is read as JSON: the whole answer, or its one fenced `json` block. If it does
not match, the model gets one repair turn that quotes the validation errors
(bounded to 1500 characters), run as a second job of its own over the same
conversation. If the answer still does not match, the run ends with subtype
`error_structured_output` and exit `7`; `structured` is `null` and
`structured_errors` lists up to 20 errors, each at most 200 characters.

On a match, `--format json` and `ndjson` add `structured` (the parsed value)
to the result object, and `--format text` prints that JSON value only. When a
repair turn ran, `usage`, `num_turns`, `duration_api_ms` and `total_cost_usd`
sum both jobs, `job_id` names the final (repair) job, `jobs` lists both ids, and
`--resume <session_id>` continues the conversation with the repaired answer.

Supported subset: `type` (one name or a list: `null`, `boolean`, `object`,
`array`, `number`, `integer`, `string`), `properties`, `required`, `items`
(one schema), `enum`, `additionalProperties` (`false`, `true`, or a schema),
`minimum`, `maximum`, `minLength`, `maxLength`. Annotation keywords such as
`title` and `description` are ignored. Combinators and other validators
(`$ref`, `oneOf`, `anyOf`, `allOf`, `not`, `pattern`, `format`, `const`, …) are
refused rather than silently ignored.

```bash
saya --format json -p "list the crates" --json-schema schema.json
saya -p "how many files?" --json-schema '{"type":"object","required":["n"]}'
```

```bash
saya -p "fix the failing test"
saya --format json --mode accept-edits -p "create hello.txt"
```

`saya start` and the TUI `/start` panel share this rule: under `accept-edits`
or `bypass`, an empty `--write` scope means `.` and the approve question is
answered by the stated mode. Under `ask` they still ask. `saya job resume`
returns the same result object and exit code.

## Scripted turns: `--turn-file`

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

## `saya run` (now a job)

`saya run "<goal>" --allow <scopes>` starts a job: it is `saya start` for a
goal, with the declared scopes as the job's approval. The plan is the one
decision, and a command-line job has no operator to answer one, so in a
terminal and headless alike the `--allow` declaration is the approval. The job
is listed by `saya job list` and shown by `saya job show` like any job, and no
run directory is created. The command prints one line on stderr: `saya run now
starts a job; see saya job list`.

Scopes must be declared up front: a run without `--allow` refuses to start
with exit `2` and starts nothing, and `--mode bypass` refuses too — a run's
approval is its `--allow` scopes; bypass is a session mode.

| `--allow` | The job |
| --- | --- |
| `none` | is read-only (the empty scope set; it must stand alone) |
| `workspace-write` | may write in the folder, as `saya start --write .` |
| `fetch:<scheme>+<host>` | fetches that host without a prompt and no other, as `--fetch` |
| `sql:<connection>` | may query that database profile, as `--database-profile` |

`command:`, `shell:`, `runner:` and `interpreter:` are refused with a usage
error: a job runs commands with the `shell` tool under its own mode. So is
`endpoint:<role>=<endpoint>`, because a job binds no per-step endpoint roles.

`--budget KEY=VALUE` maps onto the job's own limits: `wall-clock=<seconds>` is
`--coding-max-elapsed-seconds`, `turns=<n>` is
`--coding-max-logical-model-requests`, and `tokens.orchestrator=<n>` is
`--coding-max-job-tokens`. A key with no job flag is refused with one line
naming the config key to set — `tool-calls` is `tool_calls` under
`[limits.job]` — and a zero is refused as a typo. Every other detail of a job
— helpers, checkpoints, `--tools`, the approval mode — is the job's:
[helpers and jobs](../capabilities/helpers-and-jobs.md#start-a-job-from-a-goal-saya-run).

**Runs made before this change** stay readable. `saya run list`, `saya run show
<id>` and `saya run log <id>` read them, with a one-line note on stderr.
`saya run resume <id>` and `saya run cancel <id>` refuse with exit `2` in one
line: old runs can be read but not resumed or cancelled — read the goal with
`saya run show <id>` and start it as a job. The runs root still follows
`SAYA_RUNS_DIR`, then the platform data home, and nothing new is written
there. `[limits.run]` is still accepted in config so existing files load, and
nothing reads it.

## Session grants: `/allow`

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
