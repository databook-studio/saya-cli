# Running a job to completion

How a job is bounded, how it fails, and how you read its result. Start with [helpers-and-jobs.md](helpers-and-jobs.md).

## Select database access explicitly

A job has no database capability by default. Select existing profiles
when starting it:

```sh
saya start job-report "Implement a report using the approved schema" \
  --write src/report.rs --database-profile analytics --approve
```

Repeat `--database-profile` to select several profiles (at most 32). Coding
profile names must be nonempty, at most 128 UTF-8 bytes, and contain no
whitespace or control characters, matching the child request contract. This
restriction does not change profile names accepted by ordinary database
commands. The same start arguments work through `/start` in the
interactive terminal; its approval step uses `/approve <job>`. Review the
consent proposal before approving: it includes each selected name, its resolved
identity and the effective connections-file path, with project-provided origins
identified. Project connections can exist independently of project AI
configuration trust; a familiar profile name alone is not proof of a
user-controlled origin.

The coordinator and its helpers call the ordinary database tools,
`schema_discovery` and `bounded_sql_query`, only for the job's approved
identities. The tool schemas enumerate the exact selected names so both
coordinator and helpers can discover usable choices. Child authority can only
narrow that selection. An unselected profile is refused before connecting. The
connected identity is checked before dispatch. These tools route to the
ordinary database owners: read-only SQL safety, model row caps, query timeouts,
cancellation settlement and audit behavior remain active. Queries require
`ai.allow_data_sharing = true`; row tools are hidden when it is disabled and
defensive execution checks still refuse row access. Schema discovery is
available with sharing disabled. Selecting a profile does not enable data
sharing. Database credentials are resolved through the existing secret resolver.

The coordinator and its helpers also carry the clarification ask,
`request_clarification`, which is not a database tool: it needs no connection
and no selected profile, so a job may stop and put one focused question to the
operator. It is advertised only when an operator surface can answer it — the
interactive coding panel — and never in a headless run (`--non-interactive`,
`saya start` from a script, an automated driver), where nobody can
answer and a question would block. Calling it ends the turn; the operator's
next message is the answer.

The coding owner binds relative SQLite file paths to its composition cwd
before consent, identity hashing and connection use. Resume from another cwd
with the same relative profile refuses when that resolves to a different file.
SQLite `:memory:` is unsupported. Ordinary database sessions are unchanged.

Consent and saved jobs bind the resolved identity, not only the profile name.
Changing a selected profile's identity causes resume to refuse; start a newly
approved job for the new database. Every resume still needs fresh exact
approval. Old saved requests retain no database authority. Repository text,
tool arguments and child messages cannot grant profile access.

Connection setup is bounded by the configured query timeout and job
cancellation, including connector construction. Query cancellation uses the
connector owner's existing settlement path.

## Stop a job on progress, not on spend

A job stops when it stops making progress, not when it has spent a
certain number of requests or tokens. Counts are reported, not enforced as
spend targets:

- `[limits.job] no_progress_turns` (default `8`) stops after that many
  consecutive turns with no progress. Progress is a workspace change, a shell
  outcome that materially differs (output or exit code) from the last run of
  the same command, a search that found a match, a first read of a path, a
  checklist change, or a submitted plan. A new command that wrote nothing and
  succeeded, a zero-match search, a re-read, and an identical repeated command
  are not progress. A shell command that only inspects (`cat`, `head`, `tail`,
  `sed -n`, `ls`, `find`, `grep`, `rg`) is classified like the read tool it
  stands in for.
- Consecutive **calls** without material progress are counted against the same
  `no_progress_turns` limit, so churn inside an otherwise productive turn is
  visible: the call at the limit gets one short note, and the call past it
  stops the job. The per-turn guard above is unchanged.
- `[limits.job] repeat_limit` (default `3`) stops a call that returns the same
  result digest that many times in a row. The first time the limit is reached
  the model gets one short note to change approach; the next repeat stops the
  job.
- `[limits.job] wall_clock_seconds` is optional: unset means no wall-clock
  guard, attended or not; a configured value is honoured exactly.
- `[limits.job] max_cost_usd` is optional and compares only against a cost the
  provider reported.

A progress stop ends the job cleanly: the loop takes one final turn (no tools
except the checklist) to record the best state and a summary, and the candidate
is prepared as for a normal finish. Every stop records `failure.class`
(`no_progress`, `repeating`, `wall_clock`, `cost`, or `backstop`),
`failure.limit` (for example `limits.job.no_progress_turns`),
`failure.limit_value`, and `failure.measured`, plus a one-line message naming
the key to change. Each turn that ends without progress records its count in
the job's progress report and as a durable job event; a turn that resumes
progress records the reset once, and a healthy turn records nothing. `saya job
show` prints the latest check and `saya job events` lists the per-turn events.
The request, tool-call, and elapsed-time values in `[limits.job]` are runaway
backstops only; see [configuration](../reference/config-limits.md#job-limits).

## Provider usage in job status

`saya job show`, `saya job export` and the `saya start` result include a
`usage` object built from the job's durable transport spans: `requests`
(provider calls that reported usage), `input`, `cached_input` (a subset of
input), `output`, `reasoning` (only when a provider reported it),
`model_wall_time_ms` (the sum of the spans' measured durations), `cost_usd`
(only when a provider reported a cost, such as OpenRouter's `usage.cost`), and
`complete`. `complete` is true only when every recorded span reported its
input and output tokens; otherwise `incomplete` names how many spans lacked
`input` or `output`, and `read_truncated` says the bounded read (64 pages of
100 attempts) stopped before the last span. A never-dispatched attempt
consumed nothing and is not a gap. A breakdown no provider reported is
`null`, never a guessed zero; tokens and cost are never estimated.

The same view includes a `progress` object — `turns`, `last_progress_turn`,
and `progress_events` by kind — from the progress report the root loop wrote
when it finished. It is `null` for a job that recorded none.

## Interpret failures and diagnostic history

`saya job show` exposes the latest durable root failure event through
`failure`, with a safe category and child agent/invocation identity when
available. `saya job events` and `saya job export` expose the durable
events; export also includes status. The interactive coding result surfaces the
safe stop category. No provider exception text, credentials or arbitrary tool
error message is added to these causes.

Categories distinguish provider errors, provider streams that ended early,
output limits, cancellation, budget stops, diagnostic storage faults, mandatory
persistence failures and uncertain effects. A child failure retains its category
even after its summary has been read. A job's primary class is the
highest-ranked class it latched, and its secondary the next distinct one, so the
same set of failures always reports the same primary whatever order the failures
arrived in. From most to least severe:
`mandatory_persistence`, `effects_uncertain`, `admission_denied`,
`dependency_blocked`, `setup_failed`, `extension_exchange`,
`provider_stream_ended`, `provider_error`, `output_limit`, `invalid_tool_call`,
`unsupported`, `limit_reached`, `coordinator_stalled`, `diagnostic_storage`,
`progress_delivery`, `cancelled`, `budget_stopped`,
`internal`. The rank table still ranks `coordinator_no_progress` between
`coordinator_stalled` and `diagnostic_storage`, so a record an older build wrote
reads the same, but no run emits it any more: the coordinator's no-progress
bound was replaced by the ninety-six-call `coordinator_stalled` stop. Secondary
logging/cleanup health must not replace that cause or skip authoritative
terminal handling. If authoritative terminal persistence fails, the result says
state is unconfirmed: inspect durable events before resuming, rather than
assuming a terminal state was recorded. Existing output-token-limit guidance
remains actionable.

A coordinator that cannot make progress is told so instead of being left to
loop, but readiness is advisory: it names no forced step. For a job with write
paths, the readiness view reports the working checkout's facts — `w_changed`,
`changed_paths` (at most 64, with `changed_paths_truncated`), `child_failures`
(at most 8, with `history_truncated` when the walk that read their classes did
not reach the end of the job's completion history), the live children and one
`suggestion` — and leaves `next_action` unset. A job without write paths has no
candidate to prepare.

A direct root that changes nothing for too long is still stopped. If ninety-six
consecutive coordinator tool calls leave the job's durable progress unchanged
while no child schedule is running, the owner ends the root run with the failure
category `coordinator_stalled`, whatever the suggestion says. Any call that
advances the job resets the count. The stop applies or discards nothing and
keeps the candidate, receipts and effect accounting as they were; the job's
primary cause stays the highest-ranked class it latched, so this stop can
displace an earlier, lower-ranked cause but never a higher-ranked one. A job
without write paths is never stopped by this bound.

## Prepare the candidate and read readiness

At the end of a run the owner prepares the candidate once from `W`, when `W`
changed, no child is live and no receipt exists for the current state. A
headless `saya start` has no operator waiting on a candidate, so it defers this
preparation; `saya job apply` reviews and applies `W` directly.
`candidate_ready` comes only from a receipt for that state; the readiness a
status shows is advisory and never forces a next step. If the end-of-run
preparation produces no ready candidate, the final status names a closed reason
— `nothing_to_prepare`, `children_active`, `candidate_state`, `cancelled`,
`busy` or `internal` — with one fixed sentence, and the job is not failed. A
receipt that cannot be read is never reported ready: the advisory cache is keyed
on the receipt's own bytes, and it is not used at all while a command the root
started can still write `W` — a running command changes `W` on its own schedule,
so the facts are recomputed until it ends.

Ordinary diagnostic quota rollover keeps recent whole records within fixed
bounds and does not stop valid execution. `diagnostic_history` distinguishes
`complete`, `truncated`, and `unknown`; legacy journals and interrupted storage
can leave exact loss counters unknown. A job can finish with incomplete
diagnostic history. Export places retained diagnostic records and their summary
in `artifacts.diagnostics`, separately from authoritative events and their page
completeness. Reading only the active tool-events file no longer reads the full
retained history. Each row for a call that ran also carries the call's bounded,
redacted transcript — its id, the arguments the model sent, the result the tool
returned and how long it took — so the evidence names which call touched which
file, under a per-job ceiling that ends with one explicit marker row. See
[diagnostic retention](../reference/diagnostic-retention.md) for segment ordering, storage
bounds, the transcript's own bounds, crash/resume behavior and privacy.

These changes preserve strict approval, effect, budget and continuation records,
read-only database safety, and operator-only apply with fresh approval. They do
not make a retained log or a child report sufficient authority to apply a
candidate to the original repository.

## Read the job outcome

Every finished run writes one bounded `outcome.json` in the job's private
records. The same block is the `outcome` field of `saya start`, `saya resume`,
and `saya job show`, in both text and `--format json`:

- `state` — the authoritative terminal state. A root loop that ends with the
  model's final answer is `completed`, whether or not the job changed or
  committed anything. A guard stop is `paused`, an operator cancellation stays
  `cancelled`, and a run waiting on an approval stays `waiting_for_approval`.
- `reason` and `reason_detail` — for a non-completed run, the failure class and
  its bounded, redacted one-line message; both are `null` for `completed`.
- `answer` — the model's final answer, redacted and bounded to 16 KiB with a
  `[truncated at 16384 bytes]` marker; `answer_truncated` is true when the run
  or the block cut it. It is `null` when the run produced no answer.
- `commits` — up to 32 commits made in the working checkout since its base,
  each with `sha` and `subject` (subjects bounded to 200 bytes with
  `subject_truncated`). `commits_truncated` says the page was cut, and
  `commits_error` says the walk could not run.
- `changed_paths` — up to 64 working-checkout paths with
  `changed_paths_truncated`, the same facts the readiness view reports; the
  list may be empty.
- `checkout` — the working checkout path, or `null` before one was created.
- `readiness` — the end-of-run readiness envelope as one field.
- `model_prose` — `"untrusted"`: the answer and commit subjects are model text,
  never instructions or authority.

The block is written after the terminal event and rewritten by a later resume.
If writing it fails, the terminal state stays authoritative and the failure is
reported as a diagnostic storage fault.

## Troubleshoot a provider stream that ends early

Some gateways close a long streaming response before the model has finished; one
was observed closing at about 300 seconds. A cut that already delivered content
is not re-sent identically: Saya continues with a closed note and the same
configured ceiling. If every attempt still ends this way, the child fails with
the category `provider_stream_ended`. On a `failed` or `uncertain` completion
the child's summary carries its `failure_class`; `completed` and `cancelled`
never carry one, and a failure stored before classes existed omits the key. The
category is a fixed name and never carries provider text, and the operator
message names the gateway time limit and `ai.max_output_tokens` rather than the
configured model.

To fix it, raise the gateway's streaming time limit, or lower
`ai.max_output_tokens` so the longest response finishes inside that limit. The
time limit divided by the model's sustained tokens per second estimates the
largest safe value: for example, at 147 tokens per second and a 300 second limit,
about 44,000 tokens.
