# Slash commands

The slash commands a session accepts, generated from the command catalogue, and how to add your own.

The table below is generated from the surface's one catalogue
(`crates/saya-cli/src/slash/catalog.rs`), the same rows `/help` prints, the
completion popup completes and the `Ctrl+K` palette lists: a command's name,
the arguments its usage line states, its one-line description and the other
spellings that resolve to it. Add a row there and the table follows; a page
that stops matching it fails the documentation suite, so the two cannot drift.
A command hidden from every surface this release — `/run`, `/runs` and
`/recovery` — still parses and runs when typed, and is offered nowhere, so it
is not in this table.

<!-- generated: slash commands -->

| Command | Arguments | What it does | Aliases |
| --- | --- | --- | --- |
| `/start` | `[--id <id>] <task> [--write path] [--database-profile name] [--tools name,...] [--plan] [--in-place] [--checkout] [--approve]` | Start a job for long or background work; ordinary work is just a message | — |
| `/job` | `<export\|events\|review\|apply\|resume\|list\|show\|cancel\|doctor\|setup\|reconcile\|worktrees\|rewind\|approve\|deny\|message\|pause\|continue\|cancel-child\|follow-up> …` | Operate a durable job's lifecycle (review, apply, resume, list, show, cancel, and the rest) and its child controls | `/follow-up`, `/approve`, `/deny`, `/message`, `/pause`, `/cancel-child` |
| `/work` | — | List the running work: jobs and background helpers (Ctrl+J opens the same list) | — |
| `/bg` | `<task>` | Start a read-only explore helper in the background; its result joins your next message | — |
| `/stop` | `<id\|all>` | Stop one background helper by id, or all of them; Esc still stops only the turn | — |
| `/continue` | `[<id> <agent>]` | Continue the turn that paused: it sends the message Continue. The <id> <agent> spelling is the job control /job continue for this release | — |
| `/connect` | `<profile>` | Replace the active database profile | — |
| `/connections` | — | List configured database connections | — |
| `/include` | `<profile>` | Add a secondary database profile to query scope | — |
| `/exclude` | `<profile>` | Remove a database profile from query scope | — |
| `/provider` | `[name]` | Set or view the AI provider | — |
| `/model` | `[name]` | Set or view the AI model | — |
| `/privacy` | `[on\|off]` | Enable or disable data sharing privacy | — |
| `/mode` | `[ask\|accept-edits\|plan\|bypass\|read-only\|never]` | Set the session's consent mode: ask, accept-edits, plan, bypass, read-only, or never | `/approvals` |
| `/schema` | `[refresh]` | Inspect or refresh database schema | — |
| `/sql` | `<query>` | Run a raw SQL query against the active profile | — |
| `/export` | `[--snapshot\|--refresh] [--overwrite] [--rows N] [--format csv\|json\|md] <path>` | Export the last query's fresh result, or the captured /sql result with --snapshot; a .md path writes today's Markdown report | `/report` |
| `/investigation` | `save\|list\|show\|run\|export\|import\|delete` | Save, list, show, run, export, import, or delete a saved investigation | `/investigations` |
| `/chart` | `[type] [path]` | Re-run the last query and render the fresh result as an HTML chart | — |
| `/explain` | `[sql]` | Explain the given or last SQL statement | — |
| `/clear` | — | Clear current session context | — |
| `/undo` | — | Undo the last turn's file edits: restore the run's checkpoint taken before that turn | — |
| `/rewind` | `[<id>]` | List the run's checkpoints, newest first, or restore the one you name | — |
| `/compact` | `[--new-session]` | Summarise older turns to shrink working memory; --new-session continues in a smaller successor | `/rotate` |
| `/notes` | `[set <text>\|clear]` | Your notes on this session's saved summary: show, set, clear; separate from /preferences and /remember | — |
| `/sessions` | `[list\|delete <id>\|export [path]]` | Browse saved sessions: list, delete or export one; bare opens the picker, and choosing a row resumes it | `/history` |
| `/preferences` | `[list\|add <text>\|edit <id> <text>\|forget <id>\|forget-all]` | What Saya remembers for you (MEMORY.md): list, add, edit, forget; never permissions; separate from /remember | `/memory` |
| `/resume` | `[<id>]` | Resume a saved session by id, in a running session too; bare opens the picker (the recent ids on the line REPL) | — |
| `/setup` | — | Run the guided setup (full-screen terminal only) | — |
| `/reload` | — | Re-read the configuration between turns: applies what is safe now, says what needs a new session. Data sharing and host commands never change in a running session. | — |
| `/columns` | `[name,name,… \| all]` | Choose which columns wide result tables show | — |
| `/contracts` | `<list\|show\|queue\|confirm\|reject\|confirm-all\|export\|import>` | The knowledge store: list every contract, show one object's contract, review and decide the queue, and export or import the context | `/contract`, `/queue`, `/confirm`, `/reject`, `/approve-all` |
| `/remember` | `<table> <kind> <value…>` | Store a confirmed contract claim | — |
| `/forget` | `<id>` | Tombstone a contract claim so recall excludes it | — |
| `/allow` | `<scopes…>` | Seed pre-authorised scopes into this session's grant store | — |
| `/permissions` | — | One read-only view: the mode, the grant store, the deny list, the host lane and data sharing; `saved` lists and `forget <prefix>` removes always-allow rules | `/grants` |
| `/doctor` | — | Diagnose config: secrets, provider endpoint | — |
| `/status` | — | One panel: the session, the model, the workspace, the instruction sources and the limits in force. It only reads; /doctor is the command that checks | `/workspace`, `/context` |
| `/usage` | `[--limit <usd>\|--day <usd\|off>\|--month <usd\|off>]` | This session's requests, tokens, cost and context share, and what the chat, the day and the month cost; --limit, --day or --month <usd> sets that spending limit | — |
| `/thinking` | `[on\|off]` | Toggle display of the model's chain-of-thought | — |
| `/tasks` | `[clear]` | Show the session's task list, or clear it with /tasks clear | — |
| `/skills` | — | List the skills this session loaded: your own and the workspace's, and any it skipped | — |
| `/diff` | `[session\|turn]` | What this session changed, net per file; /diff turn is the last turn's pane | — |
| `/init` | `[guidance]` | Draft this workspace's AGENTS.md: the model reads the project and writes it through the normal edit approvals | — |
| `/review` | `[guidance]` | Review the working diff read-only: findings ranked by severity with file:line | — |
| `/escalate` | — | Move this phase to the escalate model now, for this session | — |
| `/help` | `[command]` | Show help for slash commands | — |
| `/exit` | — | Exit the REPL | `/quit` |

<!-- end: slash commands -->

A line is read as a command only when its first word is a plain `/word`. One
that starts with a path (`/usr/bin/env what does this do?`, or `/tmp ...` when
`/tmp` exists) is a message. An unknown `/word` is refused, with a "did you
mean" hint that names only commands this surface runs.

## Running a skill: `/<name>`

`/<name> [words]` runs the [skill](../capabilities/skills.md) of that name as an
ordinary turn. Built-in commands and your own command files keep their names
ahead of a skill. Skills are not in the table above, which lists built-ins only;
the `/` palette and `/skills` list the session's.

## Charting a query: `/chart`

`/chart [type] [path]` re-runs the last query on the connection that ran it and
renders the **fresh** result as a self-contained interactive HTML chart, then
opens it in your browser. It charts the re-run, never the table already on
screen. With no query yet it says `Nothing to chart yet — run a query first.`,
and a stored query whose connection no longer resolves to the same source is
refused before anything runs — the same guard `/export --refresh` and bare
`/explain` use.

`type` is `bar`, `line`, `area`, `pie`, `doughnut`, or `scatter`, matched
case-insensitively; omit it and the columns choose — two numeric columns chart
as a scatter, a categorical column against a numeric one as a bar. `path` is
the file to write: a path you name is yours, and the session never deletes it.

Without a path the chart goes to a fresh `saya-chart-<hex>.html` in your temp
directory, created new (owner-only on Unix) and never over an existing file or
symlink. Automatic files are removed when the session ends; a path you named
is left alone.

`/chart` runs in the interactive TUI. The headless surfaces (`saya ask`, the
piped REPL, `--turn-file`) answer `chart is only available in the interactive
TUI`.

## Drafting the project instructions: `/init`

`/init` asks the model to write the workspace's first `AGENTS.md` — the
project instructions file saya already reads into every request. It starts an
ordinary model turn with a short built-in prompt: the model looks at the
folder's layout, its manifests and CI files, and the conventions in a few
sources and tests, with the same read tools it always has, then writes a
concise `AGENTS.md` at the workspace root.

- `/init <words>` adds your words to the prompt as extra guidance, for example
  `/init focus on how to run the tests`.
- If `AGENTS.md` already exists the prompt says so: the model proposes
  improvements and edits the file in place instead of replacing it wholesale.
- The write is an ordinary file edit, so it asks for approval exactly as any
  edit does in your current permission mode (`/mode`). `/init` bypasses
  nothing.
- The prompt is sent only when you type `/init`; no other request carries it,
  and it adds no tool.
- A session with no bound workspace refuses in one line, because there is no
  root to write to. The full-screen terminal and the piped session behave the
  same way.

## Reviewing your changes: `/review`

`/review` asks the model to review the working changes in the current git
workspace without touching them. It starts an ordinary model turn with a short
built-in prompt: the model runs `git diff` and `git diff --staged` and lists the
untracked files with its normal tools, reads the changed files where the diff
is not enough, and reports findings ranked by severity, each with `file:line`,
covering correctness, security, tests and the repository's own conventions
(`AGENTS.md`, when present).

- `/review <words>` adds your words to the prompt as extra guidance, for example
  `/review focus on error handling`.
- The turn is read-only, the posture `plan` states: nothing is edited or
  written. When it ends — answered, failed or stopped — your mode is exactly what
  it was; a mode you switch to during the review is kept.
- The prompt is sent only when you type `/review`; no other request carries it,
  and it adds no tool.
- A session with no bound workspace, or one whose folder is not a git checkout,
  refuses in one line. A run whose approval is fixed for its lifetime cannot be
  narrowed for the turn and refuses too. The full-screen terminal and the piped
  session behave the same way.

## Switching to a stronger model: `/escalate`

`/escalate` moves the current phase of this session (plan or build) to the
model of the `escalate` role, `[ai.roles] escalate = "<profile>"`, straight
away. The switch lasts for the rest of the session or until you choose another
model; it is announced like any model change.

- It is the manual form of `[ai.escalation] when`: with `ask`, Saya offers the
  same switch when a run stops making progress or the same command fails three
  times in a row; with `auto` it switches without asking; with `off` it never
  does on its own.
- At most one escalation happens per turn.
- A session with no `escalate` role, or one whose profile cannot serve (for
  example, its key is missing), refuses in one line.
- The full-screen terminal, the piped session and editors behave the same way;
  editors reach it as `_saya/session/escalate`.
- A `review.md` in a `commands/` directory (below) replaces the built-in, as
  `commit.md` and `pr.md` do: your file's body is sent instead, `/help review`
  says which one is in force, and the replacement is noted at startup.

## Your own slash commands: `commands/*.md`

A markdown file in a `commands/` directory becomes a slash command. The file
name is the command name — `review.md` is `/review` — and the file body is
the prompt sent to the agent as your message. Two directories are read:

- `<config home>/commands/` — yours (`$SAYA_CONFIG_HOME/saya`,
  `$XDG_CONFIG_HOME/saya`, `$APPDATA/saya`, or `~/.config/saya`: the
  [configuration](configuration.md) directory, plus `commands/`).
- `<workspace root>/.saya/commands/` — the repository's, where a workspace
  root binds.

```markdown
---
description: Review a diff for real problems
---
Review $ARGUMENTS and report only real problems. Cite file and line.
```

`$ARGUMENTS` is replaced by whatever you type after the command: `/review
src/lib.rs` sends `Review src/lib.rs and report only real problems. …`. A body
with no `$ARGUMENTS` gets the typed text appended on a new line, so `/name
foo` never silently drops `foo`. Front matter is optional and only
`description` is read — `/help` lists the command with it, and `/help <name>`
says whether it came from your directory or the project's. Any other key is
ignored with a diagnostic at startup, never applied.

**A project command is untrusted input.** It comes from the repository, so it
can only ever expand to a user message: it cannot change configuration, the
approval mode, the tool set, or a permission, and nothing in it is executed.
A body that looks like a slash command (`/mode bypass`) is sent to the agent
as text, never run. Precedence is yours, then the repository's, then the
built-in: your command keeps its name if a project file tries to define the
same one, and a project or user file that takes a built-in user command's name
(`commit.md`, `pr.md`) replaces that built-in and says so. A file named after a
slash command that is not a user command (`help.md`) is refused with a
diagnostic naming the built-in.

Bounds: at most 64 command files, 8 KiB per file, 32 KiB for the expanded
prompt, and a name of lowercase letters, digits, and `-` up to 64 characters.
A file over a bound is refused whole — never truncated — and typing its name
says why. Nothing is created automatically, and a command carries no
execution authority: it is a prompt you wrote, sent the same way as one you
type.

### Built-in commands: `/commit` and `/pr`

Two commands ship with saya, in the same `commands/*.md` shape: `/commit` and
`/pr`. They are ordinary commands in every other way — the same `$ARGUMENTS`
expansion, the same route to the agent as a message, no new tool — so a file
of yours or your repository's with the same name replaces one, and `/help`
names the built-in and says that it was replaced.

- **`/commit [message hint]`** — read `git status` and the staged and unstaged
  diff, stage only the files the task changed, write a conventional-commit
  message (using the hint when one is given), and commit. It never stages with
  `git add -A` or `git add .`, never passes `--no-verify`, never amends a
  pushed commit, never commits secrets or credential files, and adds no
  co-author trailer.
- **`/pr [title hint]`** — inspect the branch's status, log, and diff against
  the default branch, then push the current branch only if the session's
  permission mode approves that `shell` call. It never force-pushes and never
  pushes to or targets the default branch. Where `gh` is installed it opens
  the pull request with `gh pr create`; otherwise it prints the repository's
  compare URL for the branch.

The hint is the typed text after the command, substituted for `$ARGUMENTS`.
Neither template grants anything: staging, committing, pushing, and opening a
pull request each go through the same `shell` approval every other call does,
and under a mode that refuses a call the command reports the refusal rather
than working around it.

A command is a message you send. For instructions the model should load itself, only
when a task needs them, write a [skill](../capabilities/skills.md) instead; `/skills`
lists the ones a session loaded.

## Reloading configuration: `/reload`

Settings that `saya` loads at launch normally stay fixed for the session.
`/reload` re-reads the configuration **between turns** — with the same
launch options, from the same files — applies what is safe to apply now,
and says exactly what it did. It never prompts (pipe-safe), and an
invalid configuration changes nothing: the report says the previous
configuration is still in use, and the session keeps running on it.

The report has three sections:

- **Applied from the next turn** — settings the agent re-reads per turn:
  row caps, timeouts, budgets, iteration limits, and the connection
  profiles (new or removed profiles are picked up; the completion and
  `@`-references follow).
- **Updated for this session** — the session copies re-seeded now:
  provider, model, default profile, and endpoint. If you overrode one of
  these with `/provider`, `/model`, or `/connect`, your override stays
  yours: the setting is named as *not applied* instead of being silently
  replaced.
- **Not applied in this session** — what a running session never
  changes, with the reason. Data sharing (`/privacy` is the way to change
  it in-session), host commands and session denies, theme and thinking
  display, and the output colour all take effect in a new session. Coding
  settings are read when a job is created or resumed, so `/reload`
  applies them to the next job in this session.

The reload is classified against your session: settings you overrode are
never silently replaced, and authority-sensitive settings never move for
a running session. Grants and the approval mode are untouched. To see
which file supplied a value in the first place, run
`saya config show --explain`.
