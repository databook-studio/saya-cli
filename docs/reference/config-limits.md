# Configuration: limits

Every bound Saya enforces on a session, a database call and a job.

## Run budgets

`saya run` starts a job, so a run is bounded by the job's limits: the
`[limits.job]` table and the `--coding-max-*` flags. `saya run --budget`
folds onto them for one invocation — `wall-clock=<seconds>` is
`--coding-max-elapsed-seconds`, `turns=<n>` is
`--coding-max-logical-model-requests`, `tokens.orchestrator=<n>` is
`--coding-max-job-tokens` — and `tool-calls` is refused with the key to set,
`tool_calls` under `[limits.job]`. A zero is refused as a typo, never clamped.

The `[limits.run]` and `[jobs.fetch]` tables are still accepted, so a config
file written for the earlier `saya run` keeps loading, and `saya run` no
longer reads either. Move a ceiling you depended on to `[limits.job]`, and a
fetch scope to `saya start --fetch`. `saya config doctor` says, once per table
present, that it is ignored since 0.5.6.

## Limits at a glance

Every agent surface is bounded, and each bound is stated in config rather than
hidden in the binary. `saya config doctor` prints the resolved value of every
key below.

| Surface | Table | Defaults |
| --- | --- | --- |
| A turn's database work | `[limits.database]` | 24 requests, 64 tool calls, 300 s, 250,000 known tokens |
| What a chat, a day and a month may cost | `[limits] session_cost_usd`; `day_cost_usd` and `month_cost_usd` in `spending.toml` | unset (no limit) |
| `saya ask` | `[limits.ask]` | every unset key falls back to `[limits.database]` |
| Job | `[limits.job]` | bounded: 2,000 logical requests, 6,000 transport attempts, 10,000 tool calls, a 604,800 s deadline, unlimited per-loop tokens; no job-wide token ceiling |
| `saya run` | `[limits.job]` | a job's limits, as above |

`[limits.database]` is the budget the database plugin spends: the database
work one turn may do, counted from its first database call. Its four keys are
`requests`, `tool_calls`, `elapsed_seconds` and `known_tokens` — each a
positive integer or the exact string `"unlimited"`. `[limits.ask]` is the
one-shot `ask` surface's override of the same budget: every key it leaves
unset keeps the database value.

What model calls may cost is limited by `session_cost_usd`, `day_cost_usd` and
`month_cost_usd`; see [Spending limits](#spending-limits).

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

`[limits.run]` and `[jobs.fetch]` are ignored since 0.5.6 (see above); they
still parse in any layer and change nothing.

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

## Spending limits

The limit of a chat is in `config.toml`:

```toml
[limits]
session_cost_usd = 2.50   # one chat
```

The limits of a day and a month, and your own prices, are in `spending.toml`
beside it (`~/.config/saya/spending.toml`, or the folder `SAYA_CONFIG_HOME`
names):

```toml
[limits]
day_cost_usd = 10         # everything this user runs in one day
month_cost_usd = 100      # and in one month

[ai.prices."my-gateway-model"]   # US dollars per million tokens
input_per_mtok = 1.40
output_per_mtok = 4.40
cached_input_per_mtok = 0.26     # optional
```

They have a file of their own because a SAYA older than 0.5.13 refuses a
`config.toml` with a setting it does not know. A `config.toml` that states them is
refused with the name of the right file.

All three are unset until you state one, in US dollars above 0. Day and month
are those of the computer's own calendar. Every model call counts: the chat's
own, its helpers and workers, titles, memory, compaction, reviews, jobs,
`saya ask`, `saya -p`, `saya acp` and setup's test request. Several Saya
processes count into the same day.

- **What counts.** The cost the provider reports; without one, an estimate from
  your own price or the bundled list price, always called an estimate. An
  estimate can be lower or higher than what the provider bills. A model
  that runs on this computer through Ollama costs nothing. A model with no
  known price, or a whole answer without usage, is *not known*: it is never taken
  as zero, no limit can count it, and Saya says so and names the model.
- **An answer that is stopped or cut off** counts too, though most providers say
  what a call used only at its end. Saya then estimates it from the size of the
  request, at the full input price because it is not known what was cached, and
  from the text that had arrived, reasoning included. What a provider reported
  before the stop is used as reported, and only text that came after it is added.
  Reasoning a provider does not send, and a tool call that was still being
  written, are not in the estimate. A request that was stopped before it was sent
  counts nothing.
- **At 80 %** Saya says so, once a day for each limit.
- **At 100 %** no further request starts. A request that was already sent
  finishes, because it is paid for, so the total can end somewhat above the
  limit. The turn pauses and names the limit; helpers, workers and jobs stop the
  same way, and what they made stays.
- **To go on**, raise the limit: `/usage --limit <usd>` for this chat while Saya
  runs, `/usage --day <usd|off>` or `/usage --month <usd|off>`, which write
  `spending.toml`, or edit the file. A running session reads the change before its next
  request; then send a message or `/continue`. A helper or worker that was
  stopped does not start again by itself: the chat goes on with what it reported
  and made, and can start another.

A job that belongs to no chat counts into the day and the month. Its own ceiling
is `[limits.job] max_cost_usd`.

A project's `.saya/config.toml` can neither set, raise nor remove a limit, and it
cannot state a price; a session follows your files whatever becomes of the
project's. `[ai] price_*_per_mtok` in `config.toml` is the price of the model stated
beside it; use `[ai.prices."<model>"]` in `spending.toml` for any other.

If `spending.toml` cannot be read, Saya says so. What it stated before stays in
force while Saya runs. If it could not be read since Saya started, no limit is
known, and Saya does not take that for none: requests that cost money wait until
the file is repaired or removed. A setting this version does not know is named and
limits nothing; the others hold. `saya config doctor` lists the file, the limits in
force and what is wrong.

The record is `spending.sqlite3` beside the state database: for each day, the
chat's id, the kind of call, provider and model names, token counts and amounts.
It holds no prompt, answer, path or key. The newest 400 days with a call are
kept, and at most 200,000 rows; the current month always stays. Deleting a chat
takes its id out of the record, and what it cost stays in its day and month. If
a call cannot be saved, Saya says so, still counts it while it runs, and tries
again. If the record is a newer Saya's, or cannot be read, Saya says so and the
limits count only what this Saya spends. If the record is deleted while Saya runs,
it is made again with what this Saya spent, and Saya says so; what others spent
before is gone. The id of a chat that an older version deleted is taken out of the
record when Saya next spends, once the chat has cost nothing for two days, or when
you delete that chat again.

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
