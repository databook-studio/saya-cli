# Files and shell

Reading, editing and running commands in a project, with the approval model that governs them.

## The `shell` tool

The `shell` tool runs commands in the working checkout. The coding root, its
helpers, and the interactive session all advertise it,
and each builds it from the same implementation, so what a call costs the
operator cannot differ between them. A surface advertises it unless the mode is
`never`, and `[tools] allow` is the one switch that takes it away — for the
coding root that takes it from the root and every helper at once. A helper's
shell follows the job's mode, except a helper's that cannot write (an `explore`
one, or any type `[agents]` declares read-only), which is sandbox-only with
nothing writable.

By default a call runs on this machine — the host lane — and the approval mode
decides who answers. Under `ask` every host call is put to the operator in the
coding panel, which shows the exact command and working directory, sanitised so
no control or invisible format character can rewrite the line being read; the
answer is `/approve <job-id>` or `/deny <job-id>`, and no answer
within 120 s is a denial. A command or working directory longer than the
panel's 2,048-character prompt is refused before the operator is asked — the
operator never answers for text it cannot read in full. A session puts the same
call to its own approval prompt, in the same sanitised words. A helper's prompt
goes to the same panel, naming the helper, and several helpers asking at once
queue: one prompt is pending at a time. No approval is remembered for a later
call. Under `bypass` a host call runs without asking.

A call that sets `sandbox: true` runs in the sandbox instead. Under `ask`, with
somebody there to answer, it is put to you first, because it can change files in
the project; the question says it runs in the sandbox, with no network. It is not
asked when an `allow` rule or an earlier answer covers it, or when it is one of
the vetted read-only commands (`git status`, `ls`); a command naming the git
directory is asked whatever the rules say. A yes runs it in the sandbox, never
on the host. `accept-edits`, `bypass`, `read-only`, `plan` and a run with nobody
to ask run it without a question.

*Allow for this session* covers the same command prefix (its first two words).
Given for a sandboxed command it is recorded as `sandbox:<prefix>` and never
admits that command on the host; given for a host command (`shell:<prefix>`) it
covers the sandbox too. *Always allow* is not offered for a sandboxed command,
because a saved rule also admits the host. A compound or redirected command names
no prefix, so it is allowed one call at a time.

Inside the sandbox the command
runs as `/bin/sh -c <command>`, with the working directory set to the root's
working checkout or a folder inside it. Writes are allowed only inside the
working checkout — `.git` included — and all network access is denied; the
environment is empty except `PATH` (the toolchain directories below, then `/usr/bin:/bin:/usr/sbin:/sbin`), `HOME` (the
working checkout), `LANG=C.UTF-8` and `TERM=dumb`, so no API keys or database
credentials are visible. The sandbox may also read and run the host's toolchain
directories, never write them: for each of `cargo`, `rustc`, `rustup`, `node`,
`npm`, `npx`, `python3`, `pip3`, `go`, `uv` and `make` that resolves on the
host's own `PATH`, the directory holding the program (symlinks resolved), plus
the rustup toolchain root above its `bin`. At most 16 directories qualify, and
they lead the command's `PATH`, so `cargo test` finds the compiler. Your home
directory itself, Saya's state directories, and any path with a `.ssh`, `.aws`,
`.gnupg`, `.config` or `.docker` component are never added. So a program
runs only from `/bin`, `/usr/bin`, `/sbin`, `/usr/sbin` or one of those
toolchain directories; a binary anywhere else, such as one under `~/bin`,
cannot run. The sandbox is proven
at startup, on macOS and Linux; a host the probe refuses has no sandbox lane, so a
`sandbox: true` call is an ordinary host call there. Windows has no sandbox (see
[What Saya contains on Windows](#what-saya-contains-on-windows)).

### The sandbox on Linux

On Linux the same lane is built from Landlock and an unprivileged user and
network namespace, applied in the child before it runs:

- **Files.** Landlock handles every filesystem right, so a path with no rule is
  neither readable nor writable. The working checkout is read-write, including
  creating, removing and truncating files. `/bin`, `/usr/bin`, `/sbin`,
  `/usr/sbin`, whichever of `/lib`, `/lib64` and `/usr/lib` exist, and the
  host's toolchain directories are read and execute only. `/dev/null` alone is
  granted among devices, on macOS too. `no_new_privs` is set, so a command cannot gain
  privilege through a setuid program.
- **Network.** The command runs in a fresh network namespace with no network,
  so all egress is denied, not only some hosts.
- **What the host needs.** Landlock ABI 3 or newer (Linux 6.2 and later) and
  unprivileged user namespaces. At startup Saya runs canaries through the real
  confinement: a write outside the checkout must be denied, egress must be
  denied, and a program in `/bin` must still run. If the kernel lacks Landlock
  or the ABI, user namespaces are disabled, or any canary fails, the sandbox is
  not proven: there is no sandbox lane, nothing is downgraded to a weaker
  confinement, and the behaviour is that of a host with no sandbox described
  above. `saya job doctor` reports `confinement_proven: false` on such a host,
  without naming which check failed.
- **`read-only` on Linux.** The whole checkout is granted read and execute
  only, so a command can read and run programs but every create, write, delete
  and rename under it is refused. At startup a canary proves the checkout
  refuses a write and still opens for reading. A denial of only part of a
  writable checkout (for example `.git` alone) cannot be expressed and is
  refused rather than widened.

A host call inherits this process's environment minus saya's own secrets: every
environment-variable name the resolved config names as a secret (provider keys
and every database profile's credentials), `SAYA_API_KEY`, and every name
already in the environment that starts with `SAYA_`. A child that echoes one of
those values is scrubbed from the captured output.

With no operator to answer a host call — a headless run or session under `ask`
— the call runs in the sandbox when one is proven, and its result says so: a
`lane_notice` field states that no operator could approve a host call, that the
command ran in the sandbox with no network, and that a job or session
reaches the host with `--mode bypass`. The reroute is never silent, so
a command that fails for want of network is attributable to the lane it ran in.
With no operator and no proven sandbox the call is refused instead, with a
reason naming the same way out. Under `read-only` a host call is served from
the sandbox, whose root is write-denied, so the command can read and run but
change nothing; a host that proves no sandbox has no shell under `read-only`.
Under `never` the root has no `shell` tool.

**Switching mode mid-session** takes effect on the next call. Whether a sandboxed
command may write is decided by the mode in force when it runs, not the mode the
session opened in: under `read-only` and `plan` it runs in the write-denied
sandbox, and if that cannot be proven the call is refused. Leaving them restores
the writable sandbox. A command already running in the background keeps the
sandbox it started in. A job opened from the session with `/start` takes the mode
in force at that moment; a job or writing helper already running keeps its own.

A command is capped at 65536 bytes (64 KiB). The timeout defaults to 120 s and
never exceeds 600 s; stdout and stderr are each capped at 64 KiB and redacted; a
timeout or a cancel kills the command and every process it started.

### Running a command yourself: `!command`

A line that starts with `!` is a command you run, not a message to the model:
`!git status`, `!cargo test -p saya-cli`. It works in the full-screen session
and in the line REPL (`--plain`, or piped input), and it runs in the session's
working folder through the same `shell` the model uses, under the same policy:

- **Deny rules still win.** A program matched by a `[permissions]` `deny` rule (or
  `--deny-command`) is refused with the rule's own words, whoever typed it, and
  never spawns. Typing a command does not widen anything else either:
  `read-only` serves it from the sandbox, `never` runs no shell, and a session
  with no shell (no working folder, or a host that proves no sandbox where the
  session has no host lane) says so.
- **Under `ask`, typing it is your approval** for that one command: the host
  runs it without the prompt a model call would get. `accept-edits` and
  `bypass` run it the same way. Nothing is remembered for a later command.
- **`plan` refuses**, in the words of the `/run` refusal: this session is in
  Plan mode, switch to Build with `/mode build`.
- **No `!` inside a running turn.** A line typed while a turn runs is queued like
  any message and runs, as a command, when the turn ends.

The command is shown as a command block, the same step a model `shell` call
draws: the command, how it ended (`exit 0`, or `failed: exit 2`, `failed: timed
out`), and its output. The command runs under the shell's own limits (a 120 s
default timeout, 600 s at most; a longer command moves to the background); what
is shown and noted is redacted with the shared redactor and cut to 40 lines and
4 KiB, head and tail around a cut marker.

The command and that output are added to the conversation: the **next message you
send** carries them ahead of it as a labelled block marked as data, so the model
can read what you ran. No turn starts by itself, and a session that never uses
`!` sends exactly what it sent before. At most 8 commands wait for a message
(the oldest is dropped), each note is at most 5 KiB, and `/clear` forgets them.
A resumed session does not replay them.

`!` alone prints a one-line hint. To send a message that begins with `!`, escape
it: `\!important: read this` sends `!important: read this`. In `saya -p` and
`--turn-file` `!` is not special: the line goes to the model as typed.

## Check your edits: `[job.check]`

A project's own check (`cargo check`, a type checker, a linter) can run after the
model edits files, and its failure goes back to the model in the same turn. It is
off until you state it, in your **user** config:

```toml
[job.check]
argv = ["cargo", "check", "--message-format=short"]   # an argv array, never a shell string
timeout_seconds = 60       # default 60, 1 to 300
max_output_bytes = 8192    # default 8192, 256 to 32768
```

- **Only your user config can state it.** It runs a program, so a project's
  `.saya` file cannot: the `[job]` table is ignored from the project layer and
  `saya config doctor` names it as an ignored project setting. Doctor also prints
  one `job check:` line with the program and bounds (never the arguments).
- **The program is a bare name** found on `PATH` (no slash, no `..`); there are at
  most 64 arguments of 8 KiB each. Each argument reaches the program as exactly
  one argument; nothing is interpreted by a shell.
- **It runs once per safe point, not per edit.** A committed `write`, `edit`,
  `delete` or `notebook_edit` by the main agent marks the turn; the check runs
  when the loop next reads steering and background results, or before the turn
  may end, so ten edits cost one check. A `shell` call, and a `helpers` call (a helper
  writes the same folder), also owe the check when they changed files: Saya reads
  the folder's Git status (paths, sizes and modification times; no tree walk, no
  file contents) before and after the call and runs the check only if it moved. A
  command that changed nothing does not trigger it, a folder that is not a Git
  working tree is never read this way, and a read-only or `never` mode reads
  nothing. The same limits apply (5 checks, 3 identical failures).
- **What the model reads** is one message headed `[check · untrusted tool output]
  <program> exit=1 in 4.2s` followed by the output, redacted and cut to
  `max_output_bytes` keeping the **end**. A pass from a clean state says nothing;
  a pass after a failure is one line. It adds no tool and no text to the request
  until a check has something to say.
- **It cannot loop.** At most 5 checks run in one turn, an identical failure is
  shortened the second time, and the same failure three times in a row stops the
  check for the rest of the turn (said once). A check that is cancelled delivers
  nothing and is owed again.
- **It is a host command under the shell's policy, with no extra approval of its
  own.** The command line is decided exactly as if the model had typed it to
  `shell`: a `deny` rule refuses it in every mode, `read-only` and `never` refuse
  it, `ask` puts it to you like any host command (and with nobody to ask, as in
  `saya -p`, it is refused and never runs), and `bypass` or an `allow` rule runs
  it. It runs in the working folder with the host shell's environment scrubbing,
  the wall-clock timeout, and the process-group kill on timeout or cancel; its
  output goes through the shared redactor. Its time counts against the job's
  elapsed limit. There is no sandbox lane: toolchains live outside the sandbox's
  directories and builds need dependencies.

## What Saya contains on Windows

Windows has no OS sandbox. The startup check records `sandbox_available` as a
required failure there, so the sandbox lane is never composed and `sandbox:
true` is an ordinary host call. A command runs through `cmd.exe` as you, with
your files and network, and its children are stopped on a
timeout or cancel by terminating the job object each command runs in (with
`taskkill /T` as the fallback). The job object only ties the process tree's
lifetime to one handle; it restricts nothing. Nothing limits what a command or its children read, write or
reach; the header says `host:unsandboxed` and `saya job doctor` says
confinement is not available. What gates a command instead:

| Situation | What happens on Windows |
| --- | --- |
| Interactive, `ask` or `accept-edits` | Every host command is put to you with its exact text and folder; no answer in 120 s is a denial. |
| Interactive, a command your `[permissions] allow` or `--allow-command` rules cover | Runs without asking, matched word by word. A deny rule refuses first, in every mode. |
| `bypass` | Runs without asking, as you. The status shows `approval:bypass` in red. |
| `read-only` | No `shell`: with no sandbox there is no way to run a command that cannot write. |
| `never` | No `shell`. |
| Headless (`saya -p`, `saya start`, a turn file), not `bypass` | The job root is offered no `shell`, whatever the allow rules say. A helper's command is refused unless an allow rule covers it, because nobody can approve and there is no sandbox to take it. |

The file tools are not affected: `write`, `edit` and `delete` stay inside the
job's `--write` scope, replacing a file needs the digest of what was read,
`saya job rewind` restores what they changed, and read-only SQL is the same
safety layer. The environment a host command inherits has Saya's own secrets
removed and their values are scrubbed from its output. These are policy, not
containment: a command you approve can still do anything you can.

To keep a job's effects reviewable on Windows, work in a managed checkout
(`saya start --managed`, or `--checkout` / `--worktree` on `/start`) so changes
reach your folder only when you apply them; keep per-call approvals on; add
`--deny-command` rules for programs that must not run; and prefer `--mode
read-only` or `accept-edits` with a narrow `--write` for anything unattended.
A command's own effects are not rewound by any of this.

## Work in place

`saya start <id> <task>` edits the stated folder in place by default, including
a Git working tree: tool edits land in the working tree and are captured as
before-images, and no managed checkout is created. `[job] root_mode =
"managed"` restores the managed-checkout default; `--managed` selects it for
one job, and `--in-place` still forces the folder even when the configured
default is managed. A folder that is not a Git working tree always binds in
place. The job keeps an edit-time baseline marker in its private records: the
first bytes each tool saw at a path, bounded at 4,096 paths, 8 MiB per file and
512 MiB in total, with no whole-tree walk and no file-count cap. The job's
durable repository identity is the folder's local id (`loc-…`), and `list`,
`show`, `notes` and preferences all resolve through that path; in a Git
worktree `list` also shows the jobs started under the repository id (`repo-…`),
so both roots are visible. A session started in a plain folder binds it as the workspace,
so `/start` reaches the same in-place path; a session in a Git worktree says at
startup that edits land in the folder and `/job rewind` undoes tool edits. A
dangerous root still binds nothing.

In a session, ordinary work is just a message; `/start <task>` is the opt-in
for long or background work. The id is generated (use `--id` to state one),
and with no `--write` the job may edit the whole workspace, the way `saya -p`
behaves; an explicit `--write` narrows it. The session still shows that exact
scope for approval and names the id it chose. The positional
`/start <id> "<task>"` form is gone: an unquoted first word is task text.

A `--managed` start (or a configured managed default) that cannot use a
checkout — an unborn or conflicted index, a sparse or partial clone, an
included config or a filter attribute, a nested repository, an unsupported
worktree, or an inventory/snapshot bound — falls back to the same in-place
start and states one line on stderr: `managed checkout unavailable (<reason>);
working in place — tool edits can be rewound with saya job rewind`. The start
result and `job show` carry `"managed_fallback": {"reason": …}`, and the reason
is recorded privately under the job. Cancellation, a timeout, an I/O failure, a
changed repository, and a state-directory error stay errors.

A job with no `--write` path, and an in-place job that states no scope, composes
the read-only workspace tools (`read`, `glob`, `grep`) over the stated folder
and can answer from what it reads. It composes no workspace write tool and no
shell, so writes stay refused.

An in-place job with a `--write` scope gets the full direct-mode workspace
toolset rooted at the folder, and the scope is enforced at the tool boundary:
`write`, `edit`, `notebook_edit` and `delete` refuse a path outside it, and
`--write .` is the whole folder. An in-place job that selects a write tool but
states no `--write` is refused at start; the exception is `saya -p` under an
edit-capable consent, where no `--write` means the whole workspace (`.`).
`saya job review` shows the folder's
changed paths — the job's own edits from its before-image store, plus the
changes Git status reports for the shell — with evidence binding, and reports
`shell_changes` separately (or `unrecorded` with a reason). `saya job apply`
finalizes it: apply copies nothing, it verifies the folder is still exactly what
was reviewed and records a private acknowledgement, so a second apply reports
`already_applied` and a changed folder is refused as stale. The job's outcome
states the folder, the `edit_time` baseline, `recorded {files, bytes,
overflowed}`, the changed paths, finalize state and the `--baseline` undo, with
a notice only when the job changed something; shell-made changes are reported,
never rewound. The filesystem root, the home directory, and saya's own state
directory are refused at start.

Every file the job commits in place is recorded in a private journal: path,
digest and turn. `saya job review` marks a changed path the journal does not
account for as `foreign_changes`; a rewind reports such a path as
`foreign_paths` and leaves it exactly as it stands unless `--force` is passed.
Without a journal there is no basis, so nothing is called foreign.

The baseline is an edit-time marker: the folder's identity and snapshot id,
with no inventory, so a large folder starts without a walk. What the job
changed comes from the before-image store, bounded at 4,096 paths, 8 MiB per
file, and 512 MiB in total. A path over a bound is recorded as `unrecorded`
with its reason: the edit proceeds, the path is labelled not recorded, and
`--baseline` reports it as `not_restorable` rather than putting bytes back.

## What a managed checkout snapshots

A Git job's baseline is the working tree at start: tracked content plus
untracked files, minus ignored paths. Untracked credential-shaped paths and
configured private prefixes are omitted, and the plan names each omission and
its reason. The credential shapes are one fixed set, shared by the snapshot
and the in-place workspace predicates:

- directory components `.aws`, `.ssh`, `.azure`, `.gnupg`, `.kube`, `.codex`,
  and `.saya`;
- exact file names `.env`, `.netrc`, `.npmrc`, `.pypirc`, `credentials.json`,
  `id_rsa`, and `id_ed25519`;
- the `.env.*` family;
- the `.pem`, `.key`, `.p12`, and `.pfx` extensions.

Names that merely contain `secret` or `credentials` — a module such as
`secrets_manager.py`, say — and files under a generic `.config`, `.claude`, or
`.docker` directory are ordinary repository content: they are snapshotted, not
omitted. A **tracked** credential-shaped
path is repository content: it is included, and the plan, the job events, and
`saya job show` (`snapshot_warnings`) carry a non-fatal
`sensitive_tracked_included` fact naming the path, never its content. At most
64 such facts are listed; `snapshot_warnings_truncated` states how many
further paths the capped list does not name. An in-place job's own omissions
are reported under `in_place_omissions`, never as snapshot warnings. Env
stripping, redaction, and read-only SQL are unchanged.

A symlink whose target is relative and resolves inside the repository is
snapshotted as a link: its target string is its content, bounded to 4 KiB and
counted toward the file bounds, and it materializes as a symlink. An absolute
target, a target that escapes the root, or one that enters `.git` refuses with
a message naming the path and the reason; submodules and other non-regular
types refuse as unsupported.

## Review managed changes

Helpers write the one working checkout directly, so there is nothing to merge
and nothing for the model to inspect through a separate tool. The operator
reviews with `saya job review`, which builds an isolated candidate under
fresh approval and returns bounded change previews and source identity, and
applies with `saya job apply`, which verifies the digest and the unchanged
original tree first. There is no model-controlled apply tool, and no check
receipt gates either command: the operator's review and apply **is** the check.

A foreign candidate refuses before any review effect, leaving job accounting and
fresh approved resume usable. Failures after review starts retain ordinary
effect accounting; they are not declared harmless.

The review delta follows the checkout's own Git ignore rules: an ignored path is
not job content and never appears as a change, so an ignored build tree costs
one bounded listing rather than a walk over every generated file. A nested
repository or special file is reported under `not_included` with its reason
instead of failing the review. If a file, byte, or time bound is reached, the
delta keeps the included paths, sets `changes_truncated`, and reports
`included_files`, `included_bytes`, `not_included_overflow`; apply-back
preflight covers exactly that included set.

## Rewind the working checkout

At each turn boundary where the job's own tools changed the working checkout
`W`, the owner takes a checkpoint: the changed paths and the exact bytes each
held then. `saya job rewind <job>` (or `/job rewind <job>`) lists them,
and `saya job rewind <job> --to <turn>` — `/job rewind <job> <turn>` in a
session — restores `W` to one. Both spellings reach one operation; stating a
turn twice is refused rather than resolved.

A checkpoint covers exactly what the job's file tools wrote inside `W`: a
rewind restores file content and nothing else. It never undoes a command, a
download, a database effect, or anything outside the checkout, and it grants no
authority — every restored path is one the job's write scope already admits, and
a recorded path outside that scope is reported and never touched. A rewind is
refused while the job is running a turn, and a turn with no checkpoint is
refused by name. A rewind also reports `foreign_paths`: paths whose current
bytes the job's own journal does not account for. They are left as they stand
unless `--force` is passed, so a concurrent edit is never silently lost. After a rewind the next run's context states which checkpoint
the checkout was rewound to, so the model re-reads rather than trusting what it
wrote earlier.

`saya job rewind <job> --baseline` is the undo of last resort for an in-place
job: it restores every baseline path the job's `--write` scope admits and
removes in-scope paths added after it. A baseline over the rewind bounds is
refused without writing, and an out-of-scope path is reported and never
touched. It changes file content only.

The model can reach the same store with the `rewind` tool. It is offered from
the run's first request — before the first checkpoint it lists an empty set —
and only to the job's root: a helper advertises no rewind.
Called without `checkpoint` it lists the newest 20 checkpoints with their id,
turn, and changed paths;
`checkpoint` takes one of those ids or `last`, and `paths` restricts the
restore to named workspace-relative files. The restore is the operator
command's own code over the same checkpoints: it writes back the recorded
bytes and removes a file the run created since that checkpoint, and it never
touches a file the run did not change. It is a workspace write, so it follows
the same approval and permission mode as `write` and `edit`. The result names
the restored and removed paths with the new digest and size, so a following
`edit` can use them without another read. Files only: it never undoes a
command, a download, a database effect, or conversation history.

Bounds: 32 checkpoints per job (the oldest dropped first), 16 MiB of image bytes
and 512 paths per checkpoint, 8 MiB per file. A turn over a bound records
nothing at all rather than a partial checkpoint, and the listing says so.
