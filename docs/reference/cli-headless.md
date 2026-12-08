# Headless and scripted use

One-shot `saya -p`, scripted turns, `saya run`, and the `--tools` flag.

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
