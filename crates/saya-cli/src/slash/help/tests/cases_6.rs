#[cfg(feature = "databases")]
/// K1 pinned the user-visible `/help` listing byte for byte: the catalogue
/// replaces the four hand-maintained tables, and the bytes the user reads must
/// not move. K2 folded `/approvals` into `/mode`. K3 is the one deliberate move
/// since — the knowledge store is one command, `/contracts <verb>`: the
/// `/contracts` row widens to its eight verbs and the four rows `/queue`,
/// `/confirm`, `/reject`, `/approve-all` are gone (they are catalogue aliases
/// now, folded out of the listing). `/undo` and `/rewind` then join the Session
/// section after `/clear`, where the run's checkpoints are undone. K5 folds
/// `/history` into `/sessions`, `/rotate` into `/compact [--new-session]`, and
/// `/usage`, `/workspace`, `/context` into the one `/status` row (all five are
/// catalogue aliases now). K8 is the last deliberate move: `/run`, `/runs`
/// (O5 — out of scope for the new TUI, which points at `saya run`) and
/// `/recovery` (O6 — hidden this release, removed next) are hidden rows, so
/// their three lines leave the listing, and the `Runs` heading leaves with the
/// only two rows it had — a heading with nothing under it is not a listing.
/// K4 is the last deliberate move: `/approve`, `/deny`, `/message`, `/pause`,
/// `/continue <id> <agent>`, `/cancel-child` and `/follow-up` are `/job`'s own
/// verbs under a one-release top-level spelling (row 171), so their seven rows
/// fold into the `/job` row; bare `/continue` is the paused turn's command and
/// moves to the Session section, where the conversation's commands live.
/// The running-work commands then join the Jobs section after `/job`: `/work`
/// lists the jobs and background helpers, `/bg` starts one, `/stop` ends one.
/// The `/sessions` row names `export [path]` (the saved-session transcript
/// export, one operation with `saya sessions export`).
/// Any other difference is a regression.
#[test]
fn help_listing_is_byte_identical() {
    assert_eq!(help_text(), LISTING);
}

#[cfg(feature = "databases")]
const LISTING: &str = r#"Slash commands:

Jobs
  /start [--id <id>] <task> [--write path] [--database-profile name] [--tools name,...] [--plan] [--in-place] [--checkout] [--approve] — Start a job for long or background work; ordinary work is just a message
  /job <export|events|review|apply|resume|list|show|cancel|doctor|setup|reconcile|worktrees|rewind|approve|deny|message|pause|continue|cancel-child|follow-up> … — Operate a durable job's lifecycle (review, apply, resume, list, show, cancel, and the rest) and its child controls
  /work — List the running work: jobs and background helpers (Ctrl+J opens the same list)
  /bg <task> — Start a read-only explore helper in the background; its result joins your next message
  /stop <id|all> — Stop one background helper by id, or all of them; Esc still stops only the turn

Connections
  /connect <profile> — Replace the active database profile
  /connections — List configured database connections
  /include <profile> — Add a secondary database profile to query scope
  /exclude <profile> — Remove a database profile from query scope

Provider, model & privacy
  /provider [name] — Set or view the AI provider
  /model [name] — Set or view the AI model
  /privacy [on|off] — Enable or disable data sharing privacy
  /mode [ask|accept-edits|plan|bypass|read-only|never] — Set the session's consent mode: ask, accept-edits, plan, bypass, read-only, or never
  /allow <scopes…> — Seed pre-authorised scopes into this session's grant store
  /permissions — One read-only view: the mode, the grant store, the deny list, the host lane and data sharing; `saved` lists and `forget <prefix>` removes always-allow rules

Query & data
  /schema [refresh] — Inspect or refresh database schema
  /sql <query> — Run a raw SQL query against the active profile
  /export [--snapshot|--refresh] [--overwrite] [--rows N] [--format csv|json|md] <path> — Export the last query's fresh result, or the captured /sql result with --snapshot; a .md path writes today's Markdown report
  /investigation save|list|show|run|export|import|delete — Save, list, show, run, export, import, or delete a saved investigation
  /chart [type] [path] — Re-run the last query and render the fresh result as an HTML chart
  /explain [sql] — Explain the given or last SQL statement
  /columns [name,name,… | all] — Choose which columns wide result tables show

Session
  /review [guidance] — Review the working diff read-only: findings ranked by severity with file:line
  /continue [<id> <agent>] — Continue the turn that paused: it sends the message Continue. The <id> <agent> spelling is the job control /job continue for this release
  /init [guidance] — Draft this workspace's AGENTS.md: the model reads the project and writes it through the normal edit approvals
  /diff [session|turn] — What this session changed, net per file; /diff turn is the last turn's pane
  /clear — Clear current session context
  /undo — Undo the last turn's file edits: restore the run's checkpoint taken before that turn
  /rewind [<id>] — List the run's checkpoints, newest first, or restore the one you name
  /compact [--new-session] — Summarise older turns to shrink working memory; --new-session continues in a smaller successor
  /sessions [list|delete <id>|export [path]] — Browse saved sessions: list, delete or export one; bare opens the picker, and choosing a row resumes it
  /resume [<id>] — Resume a saved session by id, in a running session too; bare opens the picker (the recent ids on the line REPL)
  /setup — Run the guided setup (full-screen terminal only)
  /reload — Re-read the configuration between turns: applies what is safe now, says what needs a new session. Data sharing and host commands never change in a running session.
  /doctor — Diagnose config: secrets, provider endpoint
  /status — One panel: the session, the model, the workspace, the instruction sources and the limits in force. It only reads; /doctor is the command that checks
  /usage [--limit <usd>|--day <usd|off>|--month <usd|off>] — This session's requests, tokens, cost and context share, and what the chat, the day and the month cost; --limit, --day or --month <usd> sets that spending limit
  /thinking [on|off] — Toggle display of the model's chain-of-thought
  /notes [set <text>|clear] — Your notes on this session's saved summary: show, set, clear; separate from /preferences and /remember
  /tasks [clear] — Show the session's task list, or clear it with /tasks clear
  /skills — List the skills this session loaded: your own and the workspace's, and any it skipped
  /help [command] — Show help for slash commands
  /exit  (alias /quit) — Exit the REPL
  /escalate — Move this phase to the escalate model now, for this session

Memory
  /contracts <list|show|queue|confirm|reject|confirm-all|export|import> — The knowledge store: list every contract, show one object's contract, review and decide the queue, and export or import the context
  /remember <table> <kind> <value…> — Store a confirmed contract claim
  /forget <id> — Tombstone a contract claim so recall excludes it
  /preferences [list|add <text>|edit <id> <text>|forget <id>|forget-all] — What Saya remembers for you (MEMORY.md): list, add, edit, forget; never permissions; separate from /remember"#;
