# Configuration: limits

Every bound Saya enforces on a session, a database call, a run and a job.

## Run and fetch budgets

The `[limits.run]` table sets the default budgets a `saya run` is declared with
when its specification and each of its steps declare none. Each key is optional
and independent; the run pauses when a declared budget trips rather than
silently stopping.

```toml
[limits.run]
turns = 40                # per-episode turn ceiling
tool_calls = 25           # per-episode tool-call ceiling
wall_clock_seconds = 1800 # run wall-clock ceiling
no_progress_turns = 8     # stop a step after this many idle turns (0 disables)
repeat_limit = 3          # stop after this many identical results (0 disables)

[limits.run.tokens_per_endpoint]
"local-ollama" = 200_000  # token ceiling per named endpoint
```

`no_progress_turns` and `repeat_limit` are progress guards, not budgets: they
stop a step whose loop is not getting anywhere and pause the run, after the
model has taken one final turn to write its best state. A step that hits one
pauses the run rather than being recorded complete.

Each dimension is a positive integer or the exact string `"unlimited"`.
`turns` has no default: unset means no ceiling, like `wall_clock_seconds`
and `tool_calls` — a ceiling left unset is unlimited at the contract level,
and the run pauses when a declared budget trips rather than overrunning.
`wall_clock_seconds` measures first-party elapsed wall time from approved
execution, including pauses and time between resume invocations. Its origin
and observed high-water mark live in the run journal. A configured resume
refuses when a legacy journal has no valid origin; start a newly approved
run to obtain a new clock. Outside forced boundaries, raised observations
persist at a one-second cadence; writes are forced at approval, resume,
provider turns, tool requests, and lifecycle transitions. Forward clock jumps
may expire early, and
backward changes are refused when an observation detects them. Changes
between observations may not be detectable. Each step also runs its own
episode under that ceiling: the step's elapsed budget bounds the episode's
control, so a provider that never answers cannot spend its whole retry
schedule inside every attempt. This is not CPU time; a separate
timer for stalled operations is planned independently. `tokens_per_endpoint` is
keyed by run-scoped endpoint name (the same shape `[[ai.endpoints]]` uses);
more than eight keys, or a key outside the name shape, is a rejected config.
With several ceilings declared, the tightest binds today.

A zero on any budget is refused as a typo rather than clamped — zero turns or
zero tool calls would pause a run before its first turn — with a typed error
naming the field. There is no upper bound; the unlimited case is "leave it
unset".

`[jobs.fetch]` sets the download budgets the `http_download` tool spends
from. Every key is optional and resolves to a conservative default, so a run
is download-bounded even when nothing is declared:

```toml
[jobs.fetch]
max_file_bytes = 268435456   # per file; default 256 MiB
max_run_bytes = 1073741824   # whole run; default 1 GiB
timeout_seconds = 60         # per request; default 60
```

A zero there is refused the same way. No `[limits.run]` or `[jobs.fetch]` key
has an environment override, deliberately: a run must be reproducible from its
specification and config alone. Per-invocation overrides belong on the command
line instead — `saya run --budget turns=40 --budget
tokens.orchestrator=100000` — whose known keys are `wall-clock=<seconds>`,
`turns=<n>`, `tool-calls=<n>`, and `tokens.orchestrator=<n>`: today every
episode calls the orchestrator endpoint, so a `tokens.<role>` ceiling naming
any other endpoint is refused at start (the map's shape is still validated
here, at config resolve time). Unset keys fall back to `[limits.run]`, and a
zero is refused as a typo there too.

## Limits at a glance

Every agent surface is bounded, and each bound is stated in config rather than
hidden in the binary. `saya config doctor` prints the resolved value of every
key below.

| Surface | Table | Defaults |
| --- | --- | --- |
| A turn's database work | `[limits.database]` | 24 requests, 64 tool calls, 300 s, 250,000 known tokens |
| A chat session's reported spend | `[limits] session_cost_usd` | unset (no ceiling) |
| `saya ask` | `[limits.ask]` | every unset key falls back to `[limits.database]` |
| Job | `[limits.job]` | bounded: 2,000 logical requests, 6,000 transport attempts, 10,000 tool calls, a 604,800 s deadline, unlimited per-loop tokens; no job-wide token ceiling |
| `saya run` | `[limits.run]` | `turns`, `tool_calls` and `wall_clock_seconds` unset (no ceiling); `tokens_per_endpoint` unset |

`[limits.database]` is the budget the database plugin spends: the database
work one turn may do, counted from its first database call. Its four keys are
`requests`, `tool_calls`, `elapsed_seconds` and `known_tokens` — each a
positive integer or the exact string `"unlimited"`. `[limits.ask]` is the
one-shot `ask` surface's override of the same budget: every key it leaves
unset keeps the database value.

`[limits] session_cost_usd` is a chat session's cost ceiling, in US dollars.
Unset means no ceiling. It is compared with the spend the provider reports:
when the next request would start with reported spend at or above the ceiling,
the turn stops with one sentence instead of running. `/usage --limit <usd>`
sets or raises it for the session, and `/usage` states the ceiling in force.
A provider that reports no cost leaves the spend unknown, and an unknown spend
never trips the ceiling — `/usage` says so. The key is protected: a project
layer cannot raise a ceiling the user set.

```toml
[limits]
session_cost_usd = 2.50
```

`[limits.session]` is retired: it now maps onto `[limits.database]` for one
release, and a config that states it is read with a diagnostic naming the
rename. When both tables are stated, `[limits.database]` wins and
`[limits.session]` is reported as ignored. Next release the old table is
gone, so write `[limits.database]`.

`[limits.job]` is a job's own table — `budget_mode`, `logical_requests`,
`transport_attempts`, `tool_calls`, `known_tokens`, `job_tokens`,
`elapsed_seconds`, `no_progress_turns`, `repeat_limit`, `wall_clock_seconds`
and `max_cost_usd` — documented under [Job limits](#job-limits).

A run pauses when a declared budget trips rather than silently stopping. A zero
is refused as a typo, not clamped. `[limits.job] budget_mode = "uncapped"`
removes the job's aggregate ceilings; concurrency, child, command, per-response
output, context-size, timeout, authority, cancellation and SQL safety bounds
still apply.

`[job] program_dir` names the trusted, operator-owned directory the job host
and its extensions launch programs from:

```toml
[job]
program_dir = "/opt/saya-programs"   # unset by default
```

The path must be absolute — a relative one is a typed resolve error, because
the canonical form must not depend on the working directory the config was
loaded from. Existence is deliberately not checked at resolve time, so a
dangling path cannot break `saya ask` or `saya query`; a job that cannot
provision it fails closed instead. The whole `[job]` table is on the protected
list, so a project-layer config cannot set `program_dir`, or any other `[job]`
key — set it in your user config, or pass `--trust-project-config`. The table
holds `program_dir` and the extension programs (`extensions`,
`automatic_lsp_profile`); a job's ceilings are `[limits.job]` below, and
the helper lane is the top-level `[agents]` table.

`[job] root_mode` selects where a job works:

```toml
[job]
root_mode = "in_place"   # the default; "managed" creates a checkout
```

`in_place` edits the stated folder itself, including a Git working tree, and
records tool edits as before-images; `managed` creates a managed checkout from
a Git repository. `saya start --managed` overrides the configured default for
one job, and `--in-place` overrides it the other way. `saya follow-up` follows
the job's own record and ignores both flags.

The `[coding]` table was renamed to `[job]`, and its ceilings moved to
`[limits.job]`. A config that still sets `[coding]` fails to parse with a
message naming the section to move. The `[jobs.runner]` and `[jobs.interpreter]`
sections are gone, along with the `run_program` tool they configured;
`[job] program_dir` is where their `program_dir` moved. See
[Removed in 0.5.0](config-interface-and-state.md#removed-in-050).

The `runner:` and `interpreter:` scopes and grants are gone: a fresh plan,
spec, or session that names one is refused with a pointer to the `shell` tool.
A persisted plan or spec that names one still loads — the words are kept on
the wire — but is refused as needs-approval at approval rather than read as an
unknown scope.

The project layer may set `[limits.run]` and `[jobs.fetch]` without
`--trust-project-config`: they are cost controls, not security-critical
settings. Layering is per key: a layer that declares a key replaces that key's
whole value from the lower layers, so the `tokens_per_endpoint` map and the
`[jobs.fetch]` sub-table are replaced wholesale rather than merged field-wise.

`[host_commands]` is retired. It shaped a second command lane that is no
longer offered: commands run through the `shell` tool. The section still
parses, so an existing config keeps working, but nothing reads it — `config
doctor` and the session's startup notice say so once. Remove it. A
project-layer `[host_commands]` is still a typed resolve error. To narrow
commands use `--deny` or `[session_commands] deny`; to allow a program use
`--allow command:<program>` or `/allow`, which `shell` honours for that
program. Under bypass, a hostile workspace file is effectively arbitrary code
execution as the user.

`[session_commands] deny` states the session's deny list of bare program
names. User-layer only — a project-layer `[session_commands]` is a typed
resolve error — and refusal-only: it composes nothing, and gates every
session door that execs a program by name (the `shell` host
route), before every grant, every approval prompt, and bypass, in
every mode. The deny list bounds the direct ask only — a denied `curl` does
not stop an allowed `make` from invoking curl, nor a renamed copy (`mycurl`,
a symlink or copy of curl) asked under its own spelling: deny matches the
exact program name named in the ask, never content or resolved identity:

```toml
[session_commands]
deny = ["curl", "ssh"]
```

## Job limits

A job's ceilings live in `[limits.job]`, which is protected whole.
`limits.job.budget_mode = "bounded"` is the default. The explicit trusted-user
setting `budget_mode = "uncapped"` removes configured aggregate request,
physical transport, tool-call, provider-reported-token, and elapsed-time
ceilings for jobs:

```toml
[limits.job]
budget_mode = "uncapped"
```

A healthy job is stopped by its progress guards, not by spending counts:
after `no_progress_turns = 8` consecutive model turns with no progress, or
after `repeat_limit = 3` identical results in a row from the same call (the
third repetition gets one note; the next stops the job). Progress is a
successful workspace write, edit, delete, or rewind; a changed test/build
outcome; the first successful read, grep, or glob of a path or pattern; a
checklist status change; or a plan submission. Re-reads, identical commands
with identical results, and text-only turns are not progress. A stop still
gives the model one final turn to write its best state and summary, and the
candidate is prepared as for a normal finish. Set a guard to `0` to disable it.

The request, transport, tool-call, and elapsed dimensions are runaway
backstops, not spend targets: 2,000 logical requests, 6,000 transport attempts,
10,000 tool calls, and a seven-day durable deadline (604,800 s). Tokens are
unlimited by default. Each dimension is a positive integer; `"unlimited"` is
refused on a single dimension because a job's durable budget policy is either
every dimension finite or none of them, and `budget_mode = "uncapped"` is the
one spelling that removes every ceiling at once. A config that still states an
old 0.4.2 default keeps exactly the ceiling it asked for.

`wall_clock_seconds` is an optional progress guard: unset means no wall-clock
guard, attended or not, and the no-progress guard is what ends a stuck job. A
configured value is honoured exactly. `max_cost_usd` is optional and stops the job when the provider-reported cost
(OpenRouter's `usage.cost`) passes it; when a provider reports no cost, the
guard cannot fire. `budget_mode = "uncapped"` removes the backstops only — the
progress guards still apply unless their counts are `0`.

The coding root and its helpers advertise `shell` whenever the mode admits one.
`[tools] allow` is the one switch that removes it — naming no `shell` there
takes it from the root and from every helper at once — and under
`--approval-mode never` no surface advertises it at all. A call runs on the host
by default and asks the operator under `ask`, or runs in the sandbox when the
call sets `sandbox: true`; see `docs/commands.md` for the lanes, the conditions,
and the sandbox's rules. A helper that cannot write has a sandbox-only shell
with nothing writable.

Do not set numeric aggregate caps alongside this mode; resolution rejects that
conflict instead of silently ignoring either setting. The mode does not remove
concurrency, child, command, per-response output, context-size, process-timeout,
authority, cancellation, or SQL safety bounds. A project config cannot enable
it unless the operator explicitly trusts project configuration. The ledger
still enforces its 10,000-reservation and 1,024-live-permit limits, the 2-command
slot cap, and the 65,536-event resume scan. This mode has no configured
aggregate budget ceilings, but it is not unlimited storage or work. The
progress guards still apply unless `no_progress_turns` and `repeat_limit` are
both `0`.

Start and resume approval requests show the selected budget mode. The job's
durable policy keeps that selection fixed: a bounded job cannot resume as
uncapped, and an uncapped job cannot resume as bounded. Existing V1 policy
records continue to mean bounded mode. Any independent verified token-budget
policy remains in force in either mode.

In bounded mode, `limits.job.known_tokens` is a per-loop limit on
provider-reported tokens: each model loop stops once its own reported tokens
reach the limit, so one in-flight request can overshoot it.

In bounded mode, the job-wide total is not limited by default.
`limits.job.job_tokens` is the optional job-wide limit across every model loop
of a job, parent and children included; leaving it unset means no
job-wide ceiling. When set, it is checked before each new model request from
provider-reported usage. Concurrent requests already admitted may settle after
the reported total reaches the ceiling and push it further above the limit.
Usage the provider does not report is not counted. A value of `0` is refused as
a typo, and values above `100_000_000` are refused as out of range.

```toml
[limits.job]
no_progress_turns = 8        # 0 disables the guard
repeat_limit = 3             # 0 disables the guard
# wall_clock_seconds = 7200  # unset: no wall-clock guard
# max_cost_usd = 5.0         # optional provider-reported cost ceiling

logical_requests = 2000      # runaway backstops, not spend targets
transport_attempts = 6000
tool_calls = 10000
# known_tokens = 400000      # optional per-loop ceiling; unset means unlimited
# job_tokens = 5000000       # optional job-wide ceiling; unset means unlimited
elapsed_seconds = 604800
```
