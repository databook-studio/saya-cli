# Approvals and permission modes

How Saya asks before it acts, the four permission modes, and the saved rules you build up. The configuration keys are in [config-tools.md](../reference/config-tools.md).

## Switching the session's consent mode: `/mode`, Shift+Tab, `--mode`

A session runs under one of six **modes**, and they are one axis. Each one is a
projection of the two postures the engine carries — the consent posture
(`ApprovalPolicy`) and the task posture (`AgentMode`) — so a switch is never a
second policy path: every decision still resolves through the session's one
policy.

| mode | what it does |
| --- | --- |
| `ask` | every call is put to you (the default) |
| `accept-edits` | the workspace file family (`write`, `edit`) runs unasked; everything else still asks |
| `plan` | write-shaped tools are hidden and refuse; `submit_plan` puts a plan to your approval |
| `bypass` | every call runs without asking; every structural guard still applies |
| `read-only` | read-shaped calls run; every call that would need approval is denied instead |
| `never` | nothing is put to you: every call that would need approval is denied |

`/mode` with no argument reports the mode in force; `/mode ask`,
`/mode accept-edits`, `/mode plan`, `/mode bypass`, `/mode read-only` and
`/mode never` switch it. `build` is kept as an alias for `ask`. `/approvals
<value>` is a **deprecated alias** of `/mode`, accepted for one release and
removed in the next: it parses the same six values, runs the same switch, and
says on the line that it is an alias. Shift+TAB cycles the four interactive
modes only, so a session under `read-only` or `never` enters the cycle at
`ask`.

**Shift+Tab** walks the same switch: `ask → accept-edits → plan → bypass →
ask`, skipping `bypass` where the configuration withholds it. Where a prompt,
plan approval, trust modal, run panel, search or picker owns the keyboard the
press changes nothing and says so in the transcript rather than being
swallowed. `?` lists the binding.

**`--mode <mode>`** starts the session in one of the six, and overrides
whatever a resumed record carried. **`--permission-mode <mode>`** is its
deprecated session-surface alias for one release (and still refuses to run on
`saya ask`, `saya run`, `saya start`, `saya follow-up` and `saya job` rather
than being silently ignored); **`--approval-mode <mode>`** is the deprecated
posture alias. Each says on stderr that it is an alias. Stating two of the
three is refused — they are spellings of the same consent, and which one won
would depend on the order the checks ran in. `--mode bypass` is refused unless
`[permissions] allow_bypass` is true in your user configuration (see
[configuration.md](../reference/config-tools.md#permissions)).

`bypass` is the one mode a project's `.saya/config.toml` can never enable: the
`[permissions]` table is protected, so the attempt is reverted and reported,
and `/mode bypass`, the Shift+Tab cycle and `--mode bypass` all refuse
without the key. A **resumed** session whose record says `bypass`
degrades to `ask` when this process's configuration no longer allows it — a
record cannot grant a consent the configuration refuses.

One operation backs all three spellings, so they cannot disagree. A switch
sets the shared policy cells, which means a turn already in flight sees the
new posture at its next approval; the model's *tool list* is read at turn
start, so under `plan` the write tools a turn was already shown keep refusing
until the next turn, and the `plan` switch message says so. Nothing here touches the
SQL safety layer, the sandbox, the fetch destination list or the deny list:
every mode answers those the same way.

## The fourth approval mode: `bypass`

`--mode bypass` (or `/mode bypass`) runs every tool call
without asking: one typed, global, informed consent, given once at the flag
instead of once per call, in the session's own vocabulary — never a euphemism
and never a softened word. Headless, it is also how a job or session
reaches a host `shell`: a driver with no terminal (`--non-interactive`, or no
TTY) defaults to `never`, which advertises no `shell` at all, and under `ask` a
host call it cannot ask about runs in the network-less sandbox instead. A
`saya run` is not one of those: it refuses `bypass` at start. It is a **consent
transformation, not a containment transformation**: every structural guard
still applies, unchanged, under every mode. The SQL safety layer still refuses
any write statement (a
refusal from the safety layer, never an approval question); a `sandbox: true`
shell call still runs confined; path-shaped
names, symlinks, and scripts still refuse; fetches stay HTTPS-only and
private-range-refused; write-shaped tools still only appear where a workspace
root binds; and the all-bounds discipline is untouched. Bypass changes only
who answers the per-call question — and the answer is always yes.

What bypass opens honestly: the write-shaped session tools (`write`,
`edit`, `http_fetch`, `http_download`) are advertised
whether or not a prompt surface exists — a piped REPL runs under bypass too —
and the session's `shell` runs every host call without asking. On every
surface, run and session alike, replacing an existing file requires an
observed `expected_digest` — the sha256 digest from a fresh read or the
previous write/edit result — and a stale overwrite refuses instead of
clobbering. For `http_download` the default without the digest is
create-only: an existing destination — file, directory, or symlink — is
refused before any request is made. What bypass does **not** open,
said plainly: the sandbox lane's bounds (a `sandbox: true` call still writes
only in the workspace, with no network), the fetch destination list, and
write SQL.

When bypass takes effect — at launch, at `/mode bypass`, and again on a
resume — the session prints its activation line: `bypass on: every tool call
runs without asking; every structural guard still applies.` Nothing stages
interpreters any more — `[jobs.interpreter]` was retired with the interpreter
capability — so the line's second sentence is always `no interpreters are
staged, so interpreter calls still refuse.` Where the
host-command lane composed, the line also states
`host commands run unsandboxed: as your user, your network, your filesystem.`
Where the session's deny list is non-empty, the line lists the denied names
(`denied for this session: <names>`); an empty list adds no line. What still
refuses under bypass: the lane when not composed, no workspace bound,
path-shaped and traversal names, names not on the passed PATH, timeout 0 or
over the ceiling, and programs on the session deny list. The status bar
and the headless status line render `approval:bypass` in red on every
surface. `/mode ask` (`/approvals ask` for one more release) leaves bypass mid-session, effective for turns
started after the change; grants made before the toggle ride it and are
consulted again under `ask` — bypass consults no grant and records none.

A run never takes bypass: `saya run --mode bypass` refuses at start
(`2`), and `saya run resume <id> --mode bypass` refuses the same way
at the resume — a run's approval is its `--allow` scopes, and bypass is a
session mode. A `/run` from a bypass session therefore forwards no mode to
the child:
the child states its own scopes or takes the run default (read-only).

Budgets come from `[limits.run]` in the config, layered with `--budget KEY=VALUE`
(`wall-clock=<seconds>`, `turns=<n>`, `tool-calls=<n>`,
`tokens.orchestrator=<n>`); a zero ceiling is refused as a typo, and the
environment is never read for budgets — a run is reproducible from its spec
and config.

Enforcement differs by dimension, and the difference is worth knowing.
`wall-clock` and `tokens` are checked as the run streams and **pause** it
(`BudgetExhausted` / `WallClockExceeded`, exit `6`, resumable) — and so does
the download budget a fetch scope implies: a download claim refused by the
run's wallet (1 GiB by default) trips a latch the engine checks each event,
pausing with the same `BudgetExhausted`, the partial left resumable. The
wallet's spend is journaled as a running level while the run claims it —
the durable record a resume carries, as usage is for the token ceiling.
`turns` and
`tool-calls` bound each episode through the agent's own limits, and a step
that exhausts its ceiling pauses the run (`BudgetExhausted`, resumable) with
that step incomplete. Because every episode calls
the single `orchestrator` endpoint today, `tokens.orchestrator` is the only
token ceiling a run accepts: a `tokens.<role>` key naming any other role —
from `--budget` or a leftover `[limits.run] tokens_per_endpoint` entry — is refused
at start, because the engine binds the tightest declared ceiling to the
endpoint every episode calls, and a ceiling for a role that never runs would
silently cap the whole run. When per-step roles bind, attribution follows
the call.

Usage is journaled per provider call as the run spends it, and `saya run show`
renders the per-endpoint totals the journal recorded. A figure no call
reported renders `unknown`, never `0` — a provider that said nothing about its
cache is shown as `cache reads unknown`, while a provider that reported a
cache hit of zero shows `cache reads 0`. The usage shown for a run paused on
its token budget is the same arithmetic the ceiling compared (input plus
output), so the display and the budget that stopped the run agree.

**All three streaming budgets bind the run, not each invocation.** The token
ceiling carries from journaled usage, and the download wallet carries from
journaled claims. The per-step `turns` and `tool-calls` ceilings bind the run
too: their counts are journaled with the usage events, and a resumed or
retried episode starts from what the journal recorded. The wall-clock ceiling
also carries: Saya journals the UTC
origin after approval and raises a durable high-water observation while the
run emits events. Outside forced boundaries, high-water marks persist at a
one-second cadence. Writes are forced when a run arms or resumes, before
provider turns and tool requests, and at lifecycle transitions. Resume uses
the repaired journal to calculate the remaining interval, so pause and
offline time count and another invocation cannot recharge the ceiling. A
configured resume refuses with a bounded clock
explanation when a legacy or torn journal has no valid origin; start a newly
approved run to obtain a new clock. With no wall-clock ceiling configured,
this clock remains inactive. A forward system-clock jump can expire a run
early. A backward jump detected at a persisted observation pauses
conservatively; a clock change between observations may not be detectable.
The clock measures first-party elapsed wall time, not CPU time, and no
independent timer settles a stalled operation yet. Per-tool-call approval
defaults to `read-only` (read-shaped tools run,
side-effecting tools are denied). `--mode ask` or `never` denies
rather than prompts — a run has no per-call question, so every tool that
declares it needs approval, the SQL tools included, is refused, while tools
that declare no approval need (schema discovery, the workspace reads) still
run. The episodes call the `orchestrator` endpoint from `[[ai.endpoints]]`.

Management subcommands:

- `saya run list` — every run, most recent first, with status.
- `saya run show <id>` — one run's status, goal, scopes, pause reason, the
  deliverables its steps recorded (sizes and digests), and the per-endpoint
  usage its journal recorded.
- `saya run log <id>` — the run's journal, one event per line; text mode
  renders what happened, `--format ndjson`/`json` emit the journal's own
  bytes.
- `saya run resume <id>` — continue a paused or crashed run at its first
  incomplete step. A run with a live holder refuses. A run whose first
  incomplete step declares `turns` or `tool-calls` budgets needs the count
  evidence its journal recorded; a journal without it is refused unless
  `--retry-incomplete` retries that step, reconciling the half-written
  counts. Retry is not exactly-once: effects the step already produced may
  repeat, so reconcile them before opting in.
- `saya run cancel <id>` — record a run cancelled. A run with a live holder
  refuses; cancel the owning process with Ctrl-C instead.

Exit codes follow the global scheme, plus `6` for a paused run: a run that
stopped incomplete-but-not-failed exits `6` and says how to resume. A run
completing with failures exits by cause — safety/query `4`, provider/agent
`5`, connection/config `3` — never silently `0`. Ctrl-C cancels and exits
`130`; every refusal before or at the approval gate — unstated scopes, a
scope or budget the grammar refuses, a plan `--allow` did not grant, a
refused plan — exits `2`.
