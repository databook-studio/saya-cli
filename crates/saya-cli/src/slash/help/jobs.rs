fn command_help_jobs(name: &str) -> Option<&'static str> {
    match name {
        "start" => Some(db::START_HELP),
        "work" => Some(
            "work\nLists the running work: every background helper still running and the finished ones kept for five minutes (the last 20), with the jobs this session started. Ctrl+J opens the same list in the full-screen terminal; the line surface prints the rows. Each helper row names its id, its type, its state (running, waiting for your approval, done, stopped or failed) and its task.",
        ),
        "bg" => Some(
            "bg <task>\nStarts a read-only explore helper in the background and returns at once. It is the model's `helpers` call with `background: true`: the same admission, the same cap (`[agents] max_background`) and the same refusals, and it is refused where no result could come back to the model. When the helper ends its result is sent with your next message; it never wakes the model on its own. Example: /bg map the auth module",
        ),
        "stop" => Some(
            "stop <id|all>\nStops one background helper by the id /work lists, or every running one. A stopped helper queues no result and says so once. Esc stops only the current turn, never a background helper; quitting, /clear and /resume stop them all. Example: /stop helper-2",
        ),
        "follow-up" => Some(
            "follow-up <id> <agent> --expected-completion-sequence <sequence> <instruction> [--approve] — deprecated alias of /job follow-up, removed in the next release: it runs a bounded new invocation of a completed child in its original owned checkout. The instruction is at most 4096 bytes and grants nothing; --approve renews the job's exact current scope for this invocation. Example: /job follow-up job-a child-a --expected-completion-sequence 3 'check the null case' --approve",
        ),
        "job" => Some(
            "job <export|events|review|apply|resume|notes|accept|promote|list|show|cancel|doctor|setup|reconcile|worktrees|rewind|approve|deny|message|pause|continue|cancel-child|follow-up> …\nThe durable-job lifecycle verbs, the same grammar `saya job` runs, and the child controls. `/start` is the one launch with a spelling of its own; `/approve`, `/deny`, `/message`, `/pause`, `/continue <id> <agent>`, `/cancel-child` and `/follow-up` are `/job`'s verbs under a deprecated top-level spelling for this release.",
        ),
        "approve" => Some(
            "approve <id> — deprecated alias of /job approve, removed in the next release: it approves the exact pending job scope this session is showing, opening the write surface for that job. Example: /job approve job-a",
        ),
        "deny" => Some(
            "deny <id> — deprecated alias of /job deny, removed in the next release: it refuses the exact pending job scope this session is showing; the job stops without writing. Example: /job deny job-a",
        ),
        "message" => Some(
            "message <id> <agent> <text> — deprecated alias of /job message, removed in the next release: it sends bounded steering to one child in this session's active job. Example: /job message job-a child-a check the null case",
        ),
        "pause" => Some(
            "pause <id> <agent> — deprecated alias of /job pause, removed in the next release: it pauses one active child at its next safe boundary. Example: /job pause job-a child-a",
        ),
        "cancel-child" => Some(
            "cancel-child <id> <agent> — deprecated alias of /job cancel-child, removed in the next release: it cancels one child, preserving its siblings. Example: /job cancel-child job-a child-a",
        ),
        _ => None,
    }
}
