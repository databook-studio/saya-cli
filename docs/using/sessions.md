# Sessions

Saya saves every session. This page covers listing and resuming them, notes, rotating a long session, and undoing file edits.

## Saved sessions: `saya sessions`

`saya sessions list` prints one line per stored session, newest first: the
id, its size in KiB, a status (`ok`, or `near-limit` at the store's warning
band), and its age. Sessions whose deletion is pending — a previous `delete`
could not remove every path — are listed separately as
`pending deletion: <id>` instead of reappearing as rows, and the last line
names the storage root. A pending deletion shown by `saya sessions list`
is finished by running `saya sessions delete <id>` again.

`saya sessions delete <id>` deletes exactly one saved session with everything
kept for it: its record, its state directory (the recovery checkpoints
included), staged temps and quarantined copies, the records of its helpers, and
the jobs of its runs and writing workers. A job holds the commands the chat ran
and their output, what undo needs to put files back, its checkouts, its
snapshots and its rows in the state database; all of it goes, whether or not
the job ever finished. A forked chat stays, as does a job another saved chat
uses, and a job you started yourself with `saya job`. While a writing worker
holds changes that were not applied, the delete is refused; apply them first, or
pass `--force` to delete them with the session. It goes through the same
lifecycle owner the interactive session holds its lock with. It never prompts,
so scripted runs behave identically. A session another process holds live is
refused with the holder's pid and nothing is deleted; deleting the id of the
session you are running is refused the same way.

When some paths could not be removed, the command says so (`N paths could not be
removed; run the same command again to retry`), the chat stays listed as
pending, and a repeat run, or the next start of `saya acp`, finishes it.
Deleting an id that has no saved session and nothing left behind says so and
creates nothing.

Versions up to 0.5.11 removed the record and state directory but left the chat's
job (commands, their output and the file contents kept for undo).
`saya sessions list` names such leftovers, and `saya sessions delete <id>` on
that id removes them. Nothing removes them by itself: a chat saved in another
sessions folder looks the same from here.

What stays, because it is not one chat's: remembered choices and typed database
knowledge ("Remembered choices and typed database knowledge are stored
separately and were not deleted."), the database audit log (that a query ran,
with no contents), and the shared files under the state folder (the folder
locks, the empty Git settings and the list of Git processes).

`saya sessions export <id> [--output <path>] [--overwrite]` writes one saved
session as a Markdown transcript, to keep or hand over. The header names the
session id, its folder (shown as `~/…`), when it started and was last updated,
the provider and model names, and the connection names — never a connection
string, host, user name or key. Each settled turn then shows your message, the
assistant's answer, and each tool step as one line (the step's own words, the
tool name, and its outcome). Database result rows are never part of a saved
session, so they are never in the file, and tool arguments are not saved
either. Direct commands you ran yourself are counted, not replayed
(`3 direct commands not replayed.`). Every string passes through the same
redaction saved sessions use, plus key-shaped tokens, bearer values and your
home directory. The file is `./saya-session-<id>.md` unless `--output` names
another path, is created readable by you alone on Unix, and is never written
over an existing file unless you pass `--overwrite`. An export holds at most
500 turns and 2 MiB; past either limit it ends with a `Transcript cut at turn
N of M` footer saying where and why.

Exit codes follow the global scheme: `0` on success; `2` for every refusal
or failure — unknown or invalid id, live session, the current session, an
incomplete cleanup, an export that would overwrite an existing file, or a
store error.

In an interactive session the same operations are slash commands with the
same behaviour: `/sessions list` prints the same listing (rows, pending
deletions, storage root) and `/sessions delete <id>` performs the same
delete — it never prompts, refuses the current session and any live session
with the same words, and reports pending cleanup the same way. `/sessions
export [<path>] [--overwrite]` writes the session you are in through the same
export, to the same file `saya sessions export` would write. Bare
`/sessions` keeps its per-surface meaning: the text history list in the
headless REPL, and the session picker in the TUI.

A turn saved from an editor (`saya acp`) also keeps one short line per tool call (its kind, title,
status, file and, for a shell step, the redacted command), never arguments, output, file contents or
SQL, so a reopened chat shows its steps. At most 100 steps a turn and 256 KiB a record are kept, the
oldest going first.

An editor can also search what was said in saved chats of every folder. An editor that asks for titles also gets a short model-written name for each chat, saved with it.

For a model the built-in table does not know, an editor session takes the context window from the
provider's model list; the terminal looks past a routing suffix such as `:floor`. `[ai]
context_window_tokens` overrides both, and an unknown window shows no meter.

## Session notes: `/notes`

`/notes` manages your own notes attached to **this session's** saved
summary (its continuation record): short guidance you write yourself,
kept apart from the generated summary and from everything the model
produces. **"Session notes (yours; guidance only — they grant
nothing)."** Nothing is created by the model, and a note never grants a
permission, an approval, or a capability.

- `/notes` — show the current notes, or say there are none.
- `/notes set <text>` — store the notes; the text is kept verbatim
  (outer ends trimmed, interior spacing kept).
- `/notes clear` — remove the notes.

Notes attach to the saved summary a compaction creates, so `set` and
`clear` refuse until you run `/compact` (or auto-compaction has run):
"Notes attach to the session's saved summary, which /compact creates;
run /compact first." The text is at most 8192 bytes of plain text —
newlines and tabs allowed, no other control characters — and
secret-shaped text (keys, tokens, passwords) is refused, never stored.
Notes ride later compactions of the same session unchanged and are
saved with the session: they come back on `/resume <id>` and are carried by
`/rotate`, and they disappear only through `/notes clear` or deleting the
session (`/sessions delete <id>`). They are separate from project
remembered choices (`/preferences`, `MEMORY.md`) and from typed database knowledge
(`/remember`), and are never a model-callable tool.

## Rotating a long session: `/rotate`

A session record is capped at **4 MiB**; the store warns at **3 MiB**.
Compaction (`/compact`) keeps the model's working memory small, but the
saved record still grows with the verbatim tail it keeps. When a session
has grown large — a long conversation, many turns — `/rotate` continues
your work in a **new, smaller session** instead of growing the old record
further.

- `/rotate` takes no argument. Run `/compact` first: a session with no
  saved summary has nothing to carry over, and the command refuses with
  that remedy.
- What carries over: the saved summary (the compaction narrative), your
  session notes (`/notes`), the file and check facts recorded with it,
  and the not-yet-summarised tail of the conversation, verbatim.
- What does **not**: grants (`/allow`), approvals, denials, and the
  recovery setting. The successor starts empty on all of them — nothing
  is inherited.
- The old session stays on disk, complete and resumable any time with
  `/resume <old id>`. Nothing is pruned or deleted.

The rotation saves the current session, publishes the successor linked
to it (the link is lineage only — it records where the session came from
and grants nothing), and continues in the successor. If the successor
would still exceed the 4 MiB cap, the rotation refuses and asks you to
compact further. If the successor cannot be opened — for example its
session lock is held by another process — the rotation stops with the
successor saved and resumable and your current session untouched.

### When the record nears the cap

The session tells you before the cap: after a save whose stored record
has reached **3 MiB** of the **4 MiB** limit, it says this once:

> This session's saved record is 3.4 MiB of its 4 MiB limit. Run
> /compact, then /rotate to continue in a smaller successor session.

At the cap itself a save is refused — the latest turn is not saved, the
last good record stays on disk untouched, and the session says:

> This session's record has reached its 4 MiB limit, so the latest turn
> could not be saved. Run /compact, then /rotate to continue in a smaller
> successor session; /resume &lt;id&gt; restores the last saved state.

Nothing is ever truncated or pruned to fit. Run `/compact`, then
`/rotate`; `/resume <id>` re-opens the last saved state at any time.

## Undoing agent file edits: `/recovery`

`/recovery` covers the agent's **direct file edits** inside the bound
workspace: it is **opt-in per session, off by default**, and the flag
dies with the session (a resumed session starts off again). While it is
on, `write` and `edit` keep the file's previous
contents — the exact bytes — before each edit, so a later restore can put
them back.

- **What is stored and where.** Owner-only files under the saya sessions
  directory, outside your project: each edit's before-image, its
  post-edit digest and the path. Nothing else — never the conversation,
  never database results. The recorded edits are deleted with the session:
  `/sessions delete <id>` removes the session's directory, checkpoints
  included, and they are gone when the session is gone.
- **Limits.** At most 128 edits and 64 MiB per session, 8 MiB per file.
  At the quota, an edit that would need recovery is refused before
  anything is mutated; you can delete the recorded edits
  (`/sessions delete`) or turn recovery off for later edits.
- **What it does NOT cover.** Restoring never undoes commands, downloads, or database effects, and files that look like credentials
  or secrets are edited without a copy.

- `/recovery` — the flag, how many edits are recorded, and the quota use.
- `/recovery on` — turn recording on (it explains the terms). Recording
  starts with the NEXT file edit; edits made before were not recorded.
- `/recovery off` — stop recording; what was recorded stays available.
- `/recovery list` — the recorded edits, one line each, with their
  `ck-…` ids and whether each is restorable now.
- `/recovery diff <id>` — preview what restoring that edit would change.
- `/diff` — what the session changed in total: one net diff per file, from the
  first recorded version to the file as it is now, listing at most 20 files and
  saying how many it left out. A file whose bytes are not text is named with its
  sizes, and a file that is no longer what Saya last wrote is marked as changed
  on disk. `/diff turn` is the last turn's pane (`Ctrl+D`), which needs no recovery. Only
  edits recorded while recovery was on are in the whole-session form
  (`/diff session`); with recovery off and nothing recorded, `/diff` in the
  full-screen terminal opens the last turn's pane when that turn changed a file,
  and otherwise says which form needs `/recovery on`.
- `/recovery restore <id>` — undo that edit. `<id>` is the full `ck-…`
  id from `/recovery list` or a unique prefix of at least 6 characters
  after `ck-`.

A restore runs only when the file **still is, digest for digest, the
recorded edit's result** — a restore never overwrites newer work: restore
the newer edits first, or edit the file yourself. After a successful
restore the copy is consumed. The forms never prompt and are never a
model-callable tool.

```text
saya> /recovery on
Recovery is on. From the next file edit, write and edit
keep the file's previous contents so you can undo an edit. ...
saya> /recovery list
Recorded edits this session (1 of 128 · 1 KiB of 64 MiB):
ck-1a2b… notes.txt write committed absent -> 24 B (sha 9f2c…) ·
just now · restorable now: the file still matches the recorded edit
saya> /recovery restore ck-1a2b
Restored notes.txt to its state before the edit (checkpoint ck-1a2b… removed).
Restoring a file does not undo commands, downloads or database effects.
```
