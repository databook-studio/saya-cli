# Helpers and jobs

A job is a unit of work Saya runs and tracks: you start it, follow it, and resume it. Helpers are bounded child agents a job may open.

## Jobs: `saya start`, `saya follow-up`, `saya job`

The retired `saya coding` spelling was replaced by three commands. On-disk job
state, ids, and paths are unchanged, so a job started by an earlier binary
still lists, resumes, reviews, and applies.

- `saya start [<id>] <task> [--write <path>]... [--database-profile <name>]...
  [--fetch <scheme>+<host>]... [--plan] [--in-place | --managed] [--approve]
  [--repository <path>] [--program-dir <path>]` starts a job. One positional is the task and the job
  gets a fresh id; two positionals are an exact durable `<id> <task>`. `--write` is repeatable and states the
  repository-relative paths the job may edit (pass `.` to cover the whole
  repository); `--database-profile` selects existing bounded, non-whitespace
  profile names for read-only queries; `--fetch` limits the job's `web_fetch`
  to the stated hosts (see below); `--plan` starts plan-first, needs an
  interactive operator to answer, and needs at least one `--write` path to
  open. By default a Git repository is edited
  **in place**: tool edits land in the working tree and are captured as
  before-images, and no managed checkout is created. `--managed` creates the
  managed checkout instead, and `--in-place` forces the folder even when
  `[job] root_mode = "managed"`. `--approve` preauthorizes the exact task and
  stated scope.
- `saya follow-up <id> <agent> --expected-completion-sequence <n> <instruction>
  [--in-place | --managed] [--approve]` runs a bounded new invocation of a
  completed child in the job's own root. The instruction is at most 4096 bytes
  and grants nothing; the job's record decides whether that root is in place or
  a managed checkout, so the two mode flags parse for compatibility but are
  ignored; `--approve` renews the job's exact current scope.
- `saya job <verb>` runs the durable-job lifecycle: `export`, `events`,
  `review`, `review-existing`, `apply`, `remove-checkout`,
  `reconcile-checkout`, `retain-checkout`, `resume`, `notes`, `accept`,
  `promote`, `list`, `show`, `cancel`, `doctor`, `setup`, `reconcile`,
  `worktrees`, and `rewind`. An agent-shaped verb is refused by name: those
  controls have their own spellings below. `saya job rewind <id> [--to <turn>]
  [--baseline] [--force]` lists checkpoints when no turn is named; `--force`
  lets a rewind touch a path the job's journal does not account for, which is
  otherwise reported and left as it stands.

In the session, `/rewind <id>` restores one of the run's checkpoints and leaves
what it must not touch: a file another run changed since that checkpoint is
named and left where it stands (`changed since by another run: <paths>`), never
overwritten.

`saya start` and `saya resume` end with an `outcome` block — final state, the
model's bounded and redacted final answer, the commits made in the working
checkout since its base, the changed paths, the checkout path, and readiness as
one field. `saya job show` reports the same block. A run that ends with the
model's final answer is `completed` even when it changed nothing; a guard stop
is `paused` and names its reason. Model text is marked untrusted.

Jobs run on macOS, Linux, and Windows. Windows has no OS sandbox: every command
a job runs there is a host command, the header reports `host:unsandboxed`,
`saya job doctor` states that host-command confinement is not available on
this platform, and a command runs only through the same approval policy as any
other host command; [what that means](files-and-shell.md#what-saya-contains-on-windows)
is stated in full under files and shell. The managed Node runtime is supported only on arm64 macOS
and arm64 Linux; everywhere else, Windows and x86-64 hosts included, `saya
runtime install-node`, `install-deps`, and `check-node` refuse with one error
that names the host's CPU and operating system and creates no state.

### Windows session capabilities

What a session does on Windows, and what is checked there. The session journey
test drives one scripted session through the real binary (edit, command,
helper, rewind) on every platform the CI matrix covers.

| Capability | Windows | Note |
| --- | --- | --- |
| Read, write, edit files | works | Edits are byte-exact. A multi-line anchor written with plain newlines also matches a CRLF file and keeps its CRLF endings; a binary or non-UTF-8 file is refused. |
| Search (`grep`, `glob`, list) | works | Paths are shown with `/` separators. |
| Run commands | works with note | Commands run through the Windows command shell as unsandboxed host commands and go through the host-command approval policy. Write them in that shell's spelling. |
| Rewind | works with note | `saya job rewind` restores file content the file tools wrote. A command's effects, downloads and database effects are never rewound, on any platform. |
| Helpers | works | A helper edits the session's own folder under the root's lease. |
| Approvals | works | The same prompts and `--approval-mode` as elsewhere. |
| `/diff` and `job review` | works with note | Need Git 2.34 or newer on `PATH`. |
| Start a job | works | Runs in the session's own folder, or in a separate checkout with `--checkout`; both are exercised through the real binary. |
| List, show, events, export, notes, accept | works | Read the durable job record; nothing here depends on the platform. |
| Cancel | works | A request is recorded durably and the live job stops itself, joining its helpers. |
| One job per folder | works | A second job over a folder a live job holds is refused: another job is already running in this folder. The lease is released when the job ends. |
| Job beside a session (`/start`) | works | The job runs in the session's folder under the session's lease. |
| Follow-up on a helper | works with note | Needs the separate checkout a job makes with `--checkout`. A job that ran in place is refused with one message that points to a message in the session; `saya follow-up`, the session's `/follow-up` and the panel share it. |
| OS sandbox for commands | not supported | Windows has no OS sandbox; see above. |

Inside a session the same grammar is spelled `/start`, `/follow-up`, and
`/job <verb>`. Ordinary work is just a message. `/start [--id <id>] <task>`
is the opt-in for long or background work: the task is the whole remaining
text, recognised flags are removed wherever they appear, and the id is
generated unless `--id` states one (the session names the id it chose). With
no `--write`, a session start may edit the whole workspace (`.`), exactly like
`saya -p`; an explicit `--write` narrows it. A job shares the session's own
folder by default: it runs there, alongside the session, and no checkout is
made. `--checkout` (also spelled `--worktree`, or the older `--managed`) asks for a separate
checkout of the repository instead — it needs a Git working tree — and what the
job changes there reaches this folder only when you apply it: `/job review
<id>` prints the candidate, and `/job apply <id> <candidate>` writes it, the
same grammar `saya job apply` takes. `--in-place` forces the shared folder even
where `[job] root_mode = "managed"` makes a checkout the default. The old
positional `/start <id> "<task>"` form is gone — an unquoted first word is
ambiguous with a task, so it is read as task text, never as an id. Put `--`
before task text that itself begins with `--`. The session-only controls have
one bare spelling each:
`/approve <id>`, `/deny <id>`, `/message <id> <agent> <text>`,
`/pause <id> <agent>`, `/continue <id> <agent>`, and
`/cancel-child <id> <agent>`. A top-level `saya coding …` still parses, but
every path exits `2` with the spelling that works; `/coding` is refused the
same way. `saya job doctor --probe` is the job-side readiness probe.
`saya job setup` checks readiness step by step and prints the one action that
clears each blocked step; it installs and enables nothing.

## Delegation with `helpers`

`helpers` is the whole delegation surface, advertised only when what you typed
asks for it: it names a helper, subagent or sub-agent, parallel or fan-out work,
or delegation, or it asks for workers, agents, teammates or a team ("use two
workers", "split this between three agents"; "fix the worker process" does not).
In a chat any message can ask, and the tool stays for the rest of the run.
Attached files, editor buffers and `!` command output are not read for this. A
`[tools] allow` entry naming `helpers` also advertises it. One call is one helper, and several
`helpers` calls in one turn run at the same time, bounded by
`[agents] max_children`. The call waits for its helpers and returns a redacted,
capped summary per helper — its outcome, its failure class and its answer —
carrying no authority. A helper's own failure is reported in that summary and
does not fail the job.

Every helper works in the root's own working checkout `W`. There is no
per-helper checkout, no merge step, no path lease and no `records/merges.jsonl`:
a helper's own writes are already in the checkout the operator reviews. The
job-level write-path ceiling is gone, so the root and a helper may change any
file in the checkout; operator review and apply is the check. A helper cannot
delegate further.

`subagent_type` picks the helper's shape. `explore` reads only: it can read and
search, and it never edits. `general` implements one piece. An `explore`
helper's `shell` is sandbox-only with nothing writable, whatever the job's mode;
a `general` helper's follows the job's Ask/Bypass rule. Under the mode `never`,
or with `shell` removed from `[tools] allow`, a helper gets no shell at all.

The types are a registry, so a trusted `[agents]` table adds one — the same
table states how many helpers one job may run at once:

```toml
[agents]
max_children = 3             # helper children running at once

[agents.reviewer]            # a new type starts read-only
role = "analyst"

[agents.builder]
role = "implementer"         # ...and this one writes, inside the job's ceiling
```

`role` is `analyst` (read-only) or `implementer` (may write); `allow_write`
narrows an implementer to read-only, and `model` gives that type's helpers a
model of their own — they ask the job's own endpoint for it, and without it they
send exactly the model the job itself sends, so the request is the one they
always sent. `model = "small"` (or `model: small` in a type file) means the
`[ai] small_model` of your config; with none set it is the job's own model. A
declared entry may only narrow a type
that already exists — `[agents.general] allow_write = false` makes `general`
read-only — and a widening entry is a typed resolve error rather than a silent
no-op. A type the job does not advertise is refused by name, with the types it
does. `[agents]` is protected, so a project-layer config can neither add a type,
retarget a built-in, nor raise either bound. The shape is never a
grant: every child's authority is still narrowed from the job's own scope, so a
configured `implementer` writes only where the job already could.

### Background helpers

In an interactive session, `helpers` accepts one more argument, `background`.
`background: true` launches a helper and returns at once with `{"agent":
"helper-1", "status": "started", "background": true}`; the model carries on and
the helper's result arrives later. A launch while `[agents] max_background`
(default 3, counted with `max_children`) helpers already run is refused.
Nothing is created when a call is refused.

A reading helper (`explore`, or any type that cannot write) works as it always
does. A **writing** helper (`general`, or any type that may write) is admitted
only when the session's folder is a Git working tree. It runs as a job of its
own in a managed checkout of the repository, the same checkout `/start
--checkout` makes, so its edits stay there and your folder `W` is byte-identical
until you apply them. Nothing merges automatically. In a folder Git does not
root, or where managed checkouts are unavailable, the call is refused with "a
writing background helper needs a Git folder; run it in the foreground or use
explore". The helper's own approvals follow the session's approval mode as it
stands when the helper starts and are held for the composer like any background
helper's. The checkout is cut from the repository's committed state, so
uncommitted edits in your folder are not in it, and the helper runs under the
job's own model and prompt: a type's `model` and instruction block apply to
helpers inside the session only.

When a writing helper ends, its result also says how many files changed in its
checkout, names up to twenty of them, and states how to bring them in; the row
reads *done · changes ready (N files)*. Review and apply use the job operations:
`/job review <job> <candidate> --approve` shows the diff and the digest to
apply, and `/job apply <job> <candidate> --source-sha256 <digest> --approve`
lands it in your folder with fresh approval. A change that conflicts with what
your folder holds now is refused, exactly as for any job's apply. `x` stops a
running writer and discards nothing; ending the session (quit, `/clear`,
`/resume`) keeps every checkout that holds changes and lists each once ("helper-3's
changes are kept at <path> …"), so reviewable work is never deleted silently.
`/undo` and `/rewind` in your folder stay available, because a writer never
touches it.

The argument is offered only where a result can come back: not in `saya -p`,
`--non-interactive`, `--turn-file` or a job run, and not when no read-only type
exists. Everywhere else the tool is exactly what it was.

When a background helper ends, the transcript says so ("helper-2 finished
(explore, 1m12s) — result queued") and its redacted, capped summary joins the
conversation at the next safe point of the running turn — the same point a
steer joins — as untrusted input headed `[background helper helper-2 · explore ·
done · read at turn N]`. Up to eight results wait; a ninth replaces the oldest
with a one-line note that names it. A result is reported delivered only once a
request carrying it was accepted, and is never sent twice. If no turn is running
nothing starts: the notice says the result will be sent with your next message.

Esc ends the turn and leaves background helpers running. Quitting, `/clear`
and `/resume` stop them, wait for them, and drop any undelivered result with
one note; a stopped helper reports nothing and is not resumed.

#### The running-work panel and the slash commands

`Ctrl+J` (and `/job`, and `/work`) opens the **Running work** drawer in the
full-screen terminal. It lists your jobs and the background helpers together,
running first, then those waiting on you, then the finished ones, which stay
for five minutes or until twenty newer ones push them out. A helper row names
its id, its type, its state and its task:

```
helper-2 · explore · running 1m12s · "map the auth module"
```

The states are *running*, *waiting for your approval*, *done · result queued*
(or *result sent* once the model has it), *stopped* and *failed: <class>*; each
is written out, the mark in front only repeats it. `↑`/`↓` choose a row. On a
finished helper `Enter` prints its stored summary in the transcript; on a
running one it says the result is not in yet. `x` then `y` stops the helper (`n`
or Esc withdraws the question). While a background helper works the status row
shows `bg N`, and shows nothing when none does.

Three commands work on both surfaces, through the same operation:

- `/work` — the drawer in the full-screen terminal; the line surface prints
  the same rows.
- `/bg <task>` — starts a read-only `explore` helper in the background. It is
  the model's `helpers` call with `background: true`, so it has the same
  validation and the same cap, and it is refused where a result could not come
  back (`saya -p`, `--non-interactive`, `--turn-file`). The result joins your
  next message; a helper started this way never wakes the model on its own.
- `/stop <id|all>` — stops one background helper by the id `/work` lists, or all
  of them. A stopped helper queues no result and says "stopped by user" once.

A background helper's call for approval never opens a card while you are typing
or while another card is open. The card is titled with the helper
(`helper-2: run a shell command`); it waits, the terminal rings once, and the
status row says "1 approval waiting (Ctrl+J)". The card appears the next time the
composer is empty and no card is open, or at once when you press `a` on the
helper's row in the drawer. The `read-only` and `never` modes deny such calls
exactly as they do for any helper.

`/undo` and `/rewind` stay available while helpers run. A reading helper's result that
is read after a rewind says "files were rewound since this ran", because what
the helper saw is no longer on disk. When Esc stops a turn the transcript adds
"turn stopped — N background helpers still running (Ctrl+J)" (the line surface
says `/work`); quitting stops the helpers and waits for them before the folder is
released.

On the line surface the notices print as they happen, including "sent N
background helper results to the model" when results reach the model.

### Custom helper types from a file

A team can share reviewers and explorers as Markdown files instead of config:
`agents/<name>.md` in the config home (yours) or `.saya/agents/<name>.md` in the
workspace (the repository's).

```markdown
---
description: Reviews a diff for races
role: analyst
---
Read the changed files and report data races and lock-order problems only.
```

The file name is the type name (the same rules as `[agents]`), `description` is
a short label the model sees beside the type, an optional `model:` line names
the model that type's helpers ask for (`small` is your `[ai] small_model`), and
the body is extra instructions that type's helpers receive. A file is a shape, never a grant: it may add a
read-only type or narrow one that exists, and a project file can never widen a
type, choose a model, or redefine a type your config or your own files declare.
If `[agents]` declares the same name, the config wins and Saya says so once. A
malformed, oversized or symlinked file is skipped with a note and never stops the
run, and with no `agents/` directory the request is unchanged. See
[Helper agents](../reference/config-tools.md#helper-agents) for every key.

Each assignment is capped at 32 KiB, so a coordinator references requirement
files by path instead of restating or paraphrasing them. A longer assignment is
refused before any child, checkout, history or budget record exists, with a
message telling the coordinator to shorten it; the job continues. The root
prompt and the tool schema state the same limit.

## Run a job plan-first

`--plan` on `saya start` (or `/start`) starts a job with its write
surface closed. The first request advertises only the read-shaped part of the
job's tools — `read`, `glob`, `grep` — plus the job-local `checklist`
and one new tool, `submit_plan`. The write family, `list`, `delete`, `shell`,
`web_fetch`, `web_search` and `helpers` are not advertised at all, so a call to
one is refused as an unknown
tool rather than offered and then denied. Plan mode needs a write scope: state
`--write`, or the start is refused.

`submit_plan` takes one `plan` string, at most 2048 characters, and is the whole
of the question: it puts the plan to the operator and ends that turn. Approval
opens the rest of the job's tools for the rest of the run; a refusal leaves them
closed, and the model may revise the plan and submit again. The gate is an
approval, not an authority — it grants exactly the ceiling the job already had,
and read-only SQL and the write scope are untouched.

Plan mode is opt-in, and it needs someone to answer. A job without `--plan` is
unchanged in every respect: the same advertised tools, the same prompt bytes,
the same `request.json`. A headless run — `--non-interactive`, a scripted
`saya start`, an automated driver — has no operator, so `--plan` there
is refused at start with a message naming the interactive panel, exactly as
`request_clarification` is withheld where nobody can answer. `[tools] allow`
still governs, and a `[tools] allow` list that leaves `submit_plan` out is
refused at start for the same reason: the posture would have no way to end.

The session's `plan` permission mode (`/mode plan`, or the Shift+Tab cycle) is
the same gate on the same tool: it advertises the read-shaped surface plus
`submit_plan` and hides the write family, the `shell` and the MCP servers, and
the approval is put to the session's own surface — the TUI's approval modal or
the REPL's terminal prompt. The one difference is that the session's approval
belongs to one plan: leaving `plan` closes the gate again, so re-entering it
asks afresh.

## Start a job from a goal: `saya run`

`saya run "<goal>" --allow <scopes>` is `saya start` for a goal and a stated
scope: the goal is the job's task, and the scopes are its approval, in a
terminal and headless alike, because a command-line job has no operator to
answer a plan. The job is an ordinary job: it appears in `saya job list`,
`saya job show` and the session panel, and no run directory is created. The
command prints one line on stderr, `saya run now starts a job; see saya job
list`.

| `--allow` scope | The job |
| --- | --- |
| `none` | is read-only: no write path (must stand alone) |
| `workspace-write` | may write in the folder, as `--write .` |
| `fetch:<scheme>+<host>` | fetches those hosts without a prompt, as `--fetch` |
| `sql:<connection>` | may query that database profile, as `--database-profile` |

A run states its scopes or does not start, refuses `bypass`, and refuses the
scopes that name unconfined host execution (`command:`, `shell:`, `runner:`,
`interpreter:`) or per-step endpoints (`endpoint:`). `--budget KEY=VALUE` maps
onto the job's own limits: `wall-clock=<seconds>` is
`--coding-max-elapsed-seconds`, `turns=<n>` is
`--coding-max-logical-model-requests`, and `tokens.orchestrator=<n>` is
`--coding-max-job-tokens`. `tool-calls` has no flag and is refused with the
`[limits.job]` key to set; a zero is refused as a typo.

Runs from before this change stay readable: `saya run list`, `show` and `log`
read them, with a one-line note, and `resume` and `cancel` refuse in one line
that says to start the goal as a job. `[limits.run]` is still accepted in
config so existing files load, and nothing reads it.

## Limit a job's web fetch

`--fetch <scheme>+<host>` (repeatable) on `saya start`, or a `fetch:` scope on
`saya run`, limits the job's `web_fetch` to those hosts. Stating a host is the
approval for it: the job fetches it without asking, even with no operator
present, and every other host is refused before anything connects, redirects
included. The job's root, read-only or not, and its helpers share the one
list. Stating none leaves `web_fetch` as the approval mode gives it. The list
is part of the start proposal and is persisted, so a resume fetches exactly
what was approved.

## Narrow the job's tools

`--tools name,name,...` on `saya start` (or `/start`), and `[tools]
allow` in trusted configuration, narrow a job's tool surface like every
other agent surface. The list only removes: the job composes its tools exactly
as it would without it and then keeps only the names listed, so `shell` stays
hidden under mode `never`, or with `shell` left out of the list, however the
list is spelled. `shell_output` and `shell_kill` are parts of `shell`, not separate
names: a list that keeps `shell` keeps all three, and a list without it keeps
none of them. `web_fetch` and `web_search` are names of their own: a list that
omits one takes that tool away, and no list can hand either to a mode that
reaches no host, or `web_search` to a run with no `[web_search]` configured.

On the CLI the flag is the top layer, resolved before the job starts. Inside a
session `/start --tools …` can only narrow: a name the session does not
advertise is an error that lists them, and no flag hands the job the session's
own list.

The job persists the set it started with, so a resume and a follow-up run
exactly what the operator approved at start, and a narrowed set is stated in
the start proposal. A helper runs the job's set minus `helpers` — a helper can
never delegate. Database tools are not governed by the list: they follow the
`--database-profile` selection.

## What each child receives

Every child starts from a fresh request that holds, in this order:

- **The operator request**, exactly as given when the job started, labelled as
  the requirements source. It is required context: it is never truncated, so
  optional context (project instructions, preferences) shrinks before it does. A
  follow-up invocation of a completed child receives it too.
- **The coordinator's assignment**, labelled untrusted. It may scope and
  coordinate the work but cannot change the operator request's requirements. A
  closing instruction tells the child to read the repository files the request
  references. The operator request is authoritative over the assignment's
  directives: a directive that cannot be traced to the request is not followed,
  and the child marks it in its final report as a line
  `assignment-added: <the extra directive>`. The root sees those marks on the
  helper's summary.

Neither text widens authority: each child's write scope and database profiles
stay within the approved job scope.

The coordinator's own prompt, and the `helpers` description it reads, carry the
same rule from the other side: the user's request is the only authority for
requirements, the coordinator must not invent requirements, formats or
conventions where the request leaves room, it prefers the most conventional
reading, and when an assignment adds an interpretation of the request it marks
it explicitly as `my reading` and quotes the request sentence it interprets.
This is prompt guidance, not a gate: no check compares behaviour to the request,
and a run that ignores the rule is not refused.
