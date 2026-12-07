# Coding work in a project

Start `saya` inside a project and describe the task. Saya reads and searches the code, edits files, and runs commands through its `shell` tool, asking first according to the session's [permission mode](approvals-and-modes.md). Larger work runs as a tracked [job](../capabilities/helpers-and-jobs.md), optionally with helper agents. The tools themselves are described in [files and shell](../capabilities/files-and-shell.md).

## What the coordinator advertises and how its tools behave

Jobs are always available. `[coding] enabled` was removed, and a config that
still sets it fails to parse. `[agents] max_concurrent_model_requests` accepts 2
through 4 (default 4), in both bounded and uncapped modes. One slot belongs to
the coordinator, leaving at least one usable child slot;
`[agents] max_children` bounds how many helpers run at once (default 3, maximum
3). Both are top-level settings, beside the registry they bound.

The coordinator (the root) works directly in one managed working checkout `W`.
By default it advertises `read`, `write`, `edit`, `glob`, `grep`, `shell` and
`checklist`, plus `notebook_edit` where the checkout holds a notebook,
`submit_plan` in plan mode, the background shell readers after a background
run, and every configured MCP tool. `list` and `delete` are composed but
withheld — `shell` covers both — and `web_fetch`, `web_search` and `helpers`
appear only when the request or configuration gives evidence for them (see
below). Naming a withheld tool in `[tools] allow` advertises it again. A job
that needs no help does the work itself. There is no
coordinator mode or setting: the `coding.coordinator_mode` key existed only in
unreleased builds and is gone, and a config that still sets it is refused as an
unknown key like any other. Delegation is the coordinator's own choice.

A `read` selects at most a 2,000-line window and retains at most 256 KiB of
the file per call; a larger file is served truncated with its whole-file
digest, and the result still passes through the model's bounded result cap.
Every text read returns its lines numbered in `content` (`   123→text`, a
prefix that is not in the file), sent once. The whole-file digest an `edit`
precondition states is unchanged. A `read` of an image — `.png`, `.jpg`, `.jpeg`, `.gif` or `.webp`
whose bytes carry that image's own signature — serves the image itself beside a
`content` naming its media type and size, never a text view of its bytes; an
image over 3 MiB is refused whole rather than truncated, and a line range does
not apply to one. An `edit` replaces one anchored string, or — with
`replace_all: true` — every non-overlapping occurrence of that one anchor,
resolved against the one file snapshot and published once, with the count
reported as `replacements`; the default keeps the exactly-once refusal. With
`edits` it applies up to 32 `old_text`/`new_text` pairs against that one
snapshot in a single call. A stale `expected_digest` is re-anchored onto the
current content — with a `note` saying the file changed since it was read —
when the anchor still resolves under the call's own count rule: exactly once,
or at least once with `replace_all`. Zero or several matches keep the
moved-anchor refusal, a stale `expected_size` alone never refuses, and the
commit still re-verifies the digest it resolved against, so a concurrent
change between the tool's read and the write refuses. A zero-match edit names
up to three nearest regions of the current file (`lines a-b` and their text,
bounded at 2 KiB) so the anchor can be corrected without a fresh read; the
hint is skipped for a file over 1 MiB or an anchor over 4 KiB. A successful
single-file shell view inside the workspace — `cat`, `head`, `tail` (not `-f`),
`sed -n '<a>,<b>p'` or `nl` — is a read witness for that file's current
content, exactly as a `read` is; anything compound, redirected or piped is
not. A `read`
whose content is exactly the digest this run's last write or edit of that path
produced is still served whole, with a one-line `note` saying it is unchanged
since that edit. An `edit` result carries `changed_excerpt`: the changed lines
numbered as a read numbers them, with a few lines of context and bounded at 40
lines / 4 KiB per hunk and 12 KiB per result (`... (cut)` marks a trim). A
`write` result carries a short numbered head of the file it wrote.

A `read` of a notebook — a `*.ipynb` whose bytes carry a `cells` array beside a
numeric `nbformat` — shows the notebook rather than its JSON: one block per cell
with its index, type, id and source, then each output's own text. Each image
output is sent to the model as the image itself — the same image block a `read`
of an image file builds, so its base64 never appears in `content` — and an image
output that is not sent stands in as a short `[image output not sent (cell N,
<reason>): <mime>, <n> bytes]` line naming the cell and why. At most 200 cells
are shown and the rest are counted in `[N more cell(s) not shown]`, one cell
contributes at most 8 KiB of output text, and one read carries at most 8 images
(one over the 3 MiB image bound, or past that count, is a placeholder line). A
file named `.ipynb` that is not a notebook keeps the text path, and a
line range always reads the file's own raw lines. `notebook_edit` changes one
cell — `replace`, `insert` or `delete`, naming it by `index` or `cell_id` —
under `edit`'s own rules: the same write scope, the same `expected_digest`
precondition and stale-read refusal, the same checkpoint capture and redaction
guard, and the same approval path. Cells the call does not name keep their exact
bytes, and the file that lands is valid nbformat JSON.

`glob` serves its matches newest-modified first — ties by path, and an entry
whose filesystem reports no usable time sorts last — so the first hit is the
path changed last and the 500-match cap keeps the newest rather than an
arbitrary slice. An optional `type` of `file` or `dir` keeps one entry kind;
omitted serves both, and a `dir`-only call never reads file content.

`grep` reports what it actually served. `output_mode` picks the shape of each
entry: `content` (the default) one matching line, `files_with_matches` one path
per matching file, `count` one `{path, count}` per matching file — and
`matches_found`, `total_matches` and `omitted` count matching lines in the first
mode and matching files in the other two, so coverage stays true in every mode.
In `content` mode `context` serves up to 10 unchanged neighbouring lines around
each hit, each marked `context=true` and never counted as a match, and
`multiline` matches the pattern against the whole file instead of each line; the
two cannot be combined, and that combination is refused rather than silently
dropping one. `head_limit` caps the entries served, never above the 500-match
ceiling, and `omitted` still counts the rest. An optional `type` keeps one
language's extensions by ripgrep-style name (`rust`, `py`, `md`, …); a name
outside that fixed list is refused with the list itself, never answered as an
empty search.

Every workspace tool takes a path relative to the root, and an absolute path
under the root is accepted as the same file; an absolute path outside it is
refused, naming the root. The advertised schemas state the filters the engine
already bounds — `glob` and `grep` `type`, and `grep` `multiline` and
`head_limit` — and a literal `grep` that finds nothing while its pattern holds
regex metacharacters carries a one-line note to pass `regex: true`.

The root runs shell commands whenever the job's approval mode is not `never`;
`[tools] allow` is the one switch that takes `shell` away, and it takes it from
the root and every helper at once. A call runs on the host by default and
asks the operator per call under `ask`, or runs in the sandbox when the call
sets `sandbox: true`. A headless job (`--non-interactive`, or no terminal)
defaults to `never` and advertises no `shell`; under `ask` a host call it
cannot ask about runs in the sandbox and its result says so in `lane_notice`,
and `--approval-mode bypass` is how it reaches the host instead. See
`docs/commands.md` for the lanes, the conditions and the sandbox's rules.

A command is capped at 64 KiB. A foreground call waits up to its `timeout`
(default 120000 ms, ceiling 600000). Where the surface advertises the
background family, a call that hits that timeout is moved to the background
instead of killed: it answers with the
run's `id`, `status: "running"`, `timed_out: true` and a notice to read it with
`shell_output`, and the output written before the move is the first read's. If
all four background slots are held, the run is killed and the result says
`timed_out` with no id.

`run_in_background: true` starts the same call detached and answers at once
with an `id` and `status: "running"`, so a long `npm install` or a watch-style
command does not hold the turn. When a run exits, the loop appends one short
notice to the next request — after that turn's tool results, one line per exit
and no command output — naming the id, the exit code or kill, how long it ran,
and how many output lines it wrote. `shell_output`'s first read of an id
answers at once with the output written since the last read, the status and the
exit code. A read that follows a silent read of the same live run waits inside
the call for new output or the exit — 30 s, then 60 s, then 120 s for further
silent reads, clamped to the job's remaining wall clock; any output or the exit
resets that sequence. A live run's result says it is still running and that the
exit will be announced. A headless job whose model replies without a tool call
while a run is live does not finish and opens no request: it waits one
request-deadline slice at a time, bounded by the job's remaining wall clock, for
the next exit, then sends one request carrying the notice. When the wall clock
is spent it finishes as before, and the existing cleanup kills the runs. An
interactive turn ends as it always did, the notice rides the user's next
message, and the TUI shows the same line in its activity transcript.
`shell_kill` ends the run's
whole process group. At most four runs are live per shell at once; a fifth is
refused with a message naming `shell_kill`, never queued. A run needs no approval of its own: the start takes exactly the lane
decision a foreground call takes — `lane_notice` included when a headless `ask`
call is rerouted to the sandbox — and the readers reach only runs that shell
started. The coding root, its helpers and the interactive session advertise the
family; each run is killed and reaped with its surface, so a job, a helper or a
session that ends leaves no process behind. A `saya run` step's shell lives for
one call and advertises no background family.

Every shell result the model reads — a foreground call or a `shell_output`
read — is capped at 30,000 characters across stdout and stderr. A larger
result keeps both ends and carries a marker naming how many bytes were
elided and the file that holds the full captured output. That file is written
under the job's private state directory, never inside the workspace, and is
bounded per file and per job. The marker names the path and says to read it
with `read`/`grep`: this job's own tools reach exactly that spool directory,
under the existing read caps, and no other session's. A surface with no job
state directory — an interactive session's shell, a `saya run` step — saves
nothing, and its marker says so.
The result's `truncated` flag is set for either cut, the capture's own ring or
the inline bound, so a dropped middle is never silent. The shell description
asks for the narrowest relevant test first, a full suite only when the task
asks for it or the change is cross-cutting, and says that a long result comes
back as its head and tail with the exit code.
