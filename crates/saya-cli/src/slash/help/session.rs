fn command_help_session(name: &str) -> Option<&'static str> {
    match name {
        "init" => Some(
            "init [guidance] — draft this workspace's AGENTS.md, the project instructions file \
             saya reads. It starts an ordinary model turn with a short built-in prompt: the \
             model looks at the layout, the manifests and the conventions with its normal \
             read tools and writes a concise AGENTS.md at the workspace root. If one already \
             exists the model proposes improvements and edits it in place, never replacing it \
             wholesale. The write asks for approval like any edit in your current mode. Words \
             after /init are added to the prompt as extra guidance. Refused when the session \
             has no workspace. Example: /init   or   /init focus on the test commands",
        ),
        "review" => Some(
            "review [guidance] — review the working diff without changing anything. It starts \
             an ordinary model turn with a short built-in prompt: the model runs git diff, git \
             diff --staged and lists the untracked files with its normal tools, then reports \
             findings ranked by severity with file:line, covering correctness, security, tests \
             and the repository's own conventions (AGENTS.md if present). The turn runs read-only \
             like plan mode, so no file is edited; your mode is back as it was when the turn \
             ends, however it ends. Words after /review are added as extra guidance. Refused \
             when the session is not in a git workspace. Example: /review   or   /review focus \
             on error handling",
        ),
        "clear" => Some("clear — clear the conversation and context. Example: /clear"),
        "compact" => Some(
            "compact [--new-session] — summarise the older turns into a short summary the model \
             replays ahead of the newest verbatim turns. Working memory only: the transcript is \
             unchanged (/export first if you want the full text). Automatic at 95% of the known \
             context window when `[ai] compaction` is `auto` (the default); `manual` keeps only \
             this command, `off` additionally silences the 70% warning — and a failed compaction \
             leaves the conversation exactly as it was. `--new-session` compacts and then \
             continues in a smaller successor (`/rotate`, this command's one-release alias). \
             Example: /compact   or   /compact --new-session",
        ),
        "history" => Some(
            "history — deprecated alias of /sessions, removed in the next release: it prints the \
             same saved-session listing, and says so the first time. Example: /history",
        ),
        "sessions" => Some(
            "sessions — browse saved sessions: `/sessions list` prints the saved-session \
                 listing the headless `saya sessions list` shows, `/sessions delete <id>` \
                 deletes one saved session the same way (never prompts; the current session \
                 and any live session are refused), `/sessions export [<path>] [--overwrite]` \
                 writes this session as a redacted Markdown transcript (default \
                 `./saya-session-<id>.md`; never over an existing file unasked), and bare `/sessions` opens a picker in \
                 the TUI. Example: /sessions list",
        ),
        "preferences" | "memory" => Some(
            "preferences [list|add <text>|edit <id> <text>|forget <id>|forget-all] — the choices \
             you asked Saya to remember, kept in MEMORY.md in its data folder: never permissions, \
             and stored separately from /remember and the typed contract knowledge. Bare or `list` \
             prints \
             what applies here and the file's path, `add <text>` keeps one for this project and \
             `add --everywhere <text>` for every project, `edit <id> <text>` replaces one, \
             `forget <id>` removes one, and `forget-all` removes this project's. /memory is the \
             same command. Never prompts. Example: /preferences add prefer tabs over spaces   or   \
             /preferences list   or   /preferences edit pp-… <new text>   or   \
             /preferences forget pp-…   or   /preferences forget-all",
        ),
        "context" => Some(
            "context — deprecated alias of /status, removed in the next release: it opens the \
             panel's Instructions section, which shows which project and personal instruction \
             files are loaded into requests: names, whole-file and included sizes, short digests, \
             truncation and redaction counts, plus why any source was skipped (symlink, not a \
             regular file, too large, not UTF-8, unreadable) or omitted for budget, and the \
             effective settings. Never their text: the files carry project guidance only and \
             grant no permissions. Example: /context",
        ),
        "status" => Some(
            "status — the one panel, in five sections: Session (the id, how full the saved record \
             is, and the run it belongs to), Model (provider, model, context use, and this \
             session's token totals), Workspace (the bound root and whether the host lane \
             composed), Instructions (the instruction sources the next request would load), and \
             Limits (the `[limits.job]` guards, plus `[limits.database]` when a database is \
             bound). Every fact is one the session already holds or one read without a probe: no \
             provider call, no database query, no network — /doctor is the command that checks. \
             Example: /status",
        ),
        "doctor" => Some(
            "doctor — diagnose configuration: secrets resolve? provider endpoint? Example: /doctor",
        ),
        "usage" => Some(
            "usage [--limit <usd> | --day <usd|off> | --month <usd|off>] — this session's usage \
             panel: how many requests it has made, the tokens and the cost the provider reported \
             (or an estimate, called one), the share of the model's window the last request used, \
             and what this chat, today and this month cost against their limits. --limit sets this \
             chat's limit while Saya runs; --day and --month write theirs to your config, for \
             every chat and job. Saya says when a limit is 80 % used; once it is used up no \
             further request starts and the turn pauses. Calls to a model without a known price \
             are not counted, and the panel names them. \
             Example: /usage   or   /usage --day 5",
        ),
        "workspace" => Some(
            "workspace — deprecated alias of /status, removed in the next release: it opens the \
             panel's Workspace section — the session's bound workspace root, the one tree every \
             file tool is contained to, and whether the host lane composed. \
             Unbound means the write-shaped tools are hidden and workspace reads refuse. \
             Example: /workspace",
        ),
        "thinking" => Some(
            "thinking [on|off] — toggle display of the model's chain-of-thought in the transcript. Off by default: thinking is verbose (often longer than the answer) and restates database contents in prose. With no argument, toggles; with on/off, sets explicitly. Display only — reasoning is never written to a saved session, and the copy keys (Ctrl+Y, Ctrl+B) leave it out. Selection mode (Ctrl+O) hands the screen to your terminal, so a mouse drag can still copy thinking that is visible. Example: /thinking on",
        ),
        "tasks" => Some(
            "tasks [clear] — show the session's task list: what the model is tracking, one line per task with its state. Bare /tasks shows the list (No tasks are being tracked. when empty); /tasks clear empties it, so the next turn injects no task block. The model's list to write, yours to inspect or clear — no per-task editing lives here. Example: /tasks   or   /tasks clear",
        ),
        "skills" => Some(
            "skills — list the skills this session loaded: name, where it came from (user or \
             project) and a shortened description, then any skill file the loader skipped and \
             why. A skill is a folder with a SKILL.md in the skills folder of your config home \
             or in .saya/skills/ of the workspace; the model loads one only when it asks for \
             it, and a skill grants nothing. Read when the session starts. Example: /skills",
        ),
        "notes" => Some(
            "notes [set <text>|clear] — your own notes attached to this session's saved summary \
             (its continuation record): /notes shows them, /notes set <text> stores them \
             (interior spacing kept), /notes clear removes them. Yours; guidance only — they \
             grant nothing, the model never writes them, and they are separate from /preferences \
             (per worktree) and /remember (database knowledge). A record exists only after \
             /compact: with none, set and clear refuse with that remedy. Text is at most 8192 \
             bytes of plain text (newlines and tabs allowed), and secret-shaped text is refused, \
             never stored. Example: /notes set prefer bounded queries",
        ),
        "resume" => Some("resume <id> — resume a previous session by ID. Example: /resume 12345"),
        "continue" => Some(
            "continue — continue the turn that paused. A progress guard stopping a turn is a \
             pause the run stays open from, so /continue sends the message Continue. through \
             the same path a typed line uses: one turn of the same run, nothing else. Takes no \
             argument. Refused with `nothing to continue — the last turn did not pause` when \
             the last turn answered, failed or was cancelled, and refused while a turn runs \
             (it waits, it is not queued). The <id> <agent> form is the job control \
             /job continue for this release. Example: /continue",
        ),
        "rotate" => Some(
            "rotate — deprecated alias of /compact --new-session, removed in the next release: it \
             compacts and continues in a new, smaller session: saves this session, publishes a \
             successor linked to it (the link is lineage only), and continues there. Requires \
             /compact first: a session with no saved summary has nothing to carry over. The \
             successor keeps the saved summary, your notes and file/check facts, and the \
             not-yet-summarised tail of the conversation; it inherits no grants, approvals, \
             denials, or recovery setting. The parent stays on disk, unchanged and resumable \
             (/resume <old id>). Run it when the session record nears the 4 MiB cap (the \
             store warns at 3 MiB) and compaction alone no longer keeps it small. \
             Example: /compact --new-session   (or, for one release, /rotate)",
        ),
        "recovery" => Some(
            "recovery [on|off|list|diff <id>|restore <id>] — record this session's direct \
             file edits so you can undo them (opt-in, off by default). /recovery shows the \
             flag and the quota use; /recovery on turns recording on (from the NEXT file \
             edit) and says what the copies are, where they live, and what recovery never \
             covers; /recovery off stops recording and keeps what was recorded; /recovery \
             list shows the recorded edits with their ids and restore status; /recovery \
             diff <id> previews what restoring would change; /recovery restore <id> puts \
             the file back to its exact pre-edit state — only while the file still is \
             exactly that edit's result, so restore newer edits first. <id> is the full \
             ck-… id from /recovery list or a unique prefix of at least 6 characters \
             after ck-. Never prompts; never a model-callable tool. \
             Example: /recovery   or   /recovery on   or   /recovery off   or   \
             /recovery list   or   /recovery diff ck-123456…   or   /recovery restore ck-123456…",
        ),
        "setup" => Some(
            "setup — run the guided setup from the full-screen TUI: it hands the terminal \
             to the same wizard `saya setup` runs and takes it back when the wizard \
             finishes, is cancelled (Ctrl-D), or fails. Takes no argument. The wizard \
             writes your user configuration. When it finishes, the new configuration \
             is applied right away, as /reload does; settings that cannot change in \
             a running session (data sharing, host commands) are listed as not \
             applied. Headless surfaces (piped REPL, --turn-file) refuse with the \
             pointer to run `saya setup` from your shell. Example: /setup",
        ),
        "reload" => Some(
            "reload — re-read the configuration with the SAME launch options between turns: \
              the report has three sections. `Applied from the next turn` lists settings the \
              agent re-reads per turn (row caps, timeouts, budgets, connections); `Updated \
              for this session` lists the session copies re-seeded now (provider, model, \
              default profile, endpoint) unless you overrode them with /provider, /model or \
              /connect — an override stays yours and is named instead; `Not applied in this \
              session` lists what a running session never changes: data sharing (use /privacy), \
              host commands and session denies (new session), theme and \
              thinking display. An invalid configuration changes nothing and says the previous \
              one is still in use. Never prompts. Takes no argument. \
              Example: /reload   or   /help reload   (see also: saya config show --explain)",
        ),
        _ => None,
    }
}
