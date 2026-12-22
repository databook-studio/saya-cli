//! `/help <command>` text of the database commands.

/// The help of the database command `name`, or `None` for any other name.
pub(crate) fn command_help(name: &str) -> Option<&'static str> {
    match name {
        "connect" => {
            Some("connect <profile> — set the active database profile. Example: /connect prod")
        }
        "connections" => Some(
            "connections — list configured database connection profiles. Example: /connections",
        ),
        "include" => Some(
            "include <profile> — include an additional database profile. Example: /include staging",
        ),
        "exclude" => {
            Some("exclude <profile> — exclude a database profile. Example: /exclude staging")
        }
        "schema" => Some(
            "schema [refresh] — display or refresh database schema context. Example: /schema refresh",
        ),
        "sql" => Some(
            "sql <query> — execute a raw SQL query directly. Example: /sql SELECT * FROM users LIMIT 10;",
        ),
        "contracts" => Some(
            "contracts <list|show|queue|confirm|reject|confirm-all|export|import> — the knowledge store. `list` prints every recalled contract for the active profile; `show <catalog.schema.object>` prints one object's contract; `queue [limit]` lists the candidate claims awaiting review; `confirm <claim-id-prefix>` and `reject <claim-id-prefix>` decide one candidate; `confirm-all [--yes] [limit]` approves the whole queue (each candidate still gets the per-item validation `confirm` applies, and without --yes the queue is only printed); `export <path>` and `import <path>` move the context. Example: /contracts list   or   /contracts show analytics.public.orders",
        ),
        // The five deprecated spellings keep help of their own: it says they
        // are aliases, names the verb that replaces them, and describes the
        // operations that verb has.
        "contract" => Some(
            "contract <list|show|queue|confirm|reject|confirm-all|export|import> — deprecated alias of /contracts, removed in the next release: use /contracts. It runs the same operations: list every recalled contract, show one object's contract with /contracts show <catalog.schema.object>, review the queue, decide a candidate, and export or import the context. Example: /contracts show analytics.public.orders",
        ),
        "remember" => Some(
            "remember <catalog.schema.object> <kind> <value…> [because <reason…>] — store a confirmed claim. Kinds: description, alias, grain, time-column, column-description <column> <value…>, column-role <column> <role>. The optional `because <reason…>` (directive kinds only) records why the claim holds. Example: /remember analytics.public.orders time-column created_at because orders complete on return",
        ),
        "forget" => Some(
            "forget <claim-id> — tombstone a claim so recall excludes it. Example: /forget abc-123",
        ),
        "queue" => Some(
            "queue [limit] — deprecated alias of /contracts queue, removed in the next release: use /contracts queue. It lists candidate knowledge claims awaiting review. Example: /contracts queue 20",
        ),
        "confirm" => Some(
            "confirm <claim-id-prefix> — deprecated alias of /contracts confirm, removed in the next release: use /contracts confirm <claim-id-prefix>. It confirms the knowledge claim named by its short id prefix (the ki-xxxx form /contracts shows). Example: /contracts confirm ki-a86a3f",
        ),
        "reject" => Some(
            "reject <claim-id-prefix> — deprecated alias of /contracts reject, removed in the next release: use /contracts reject <claim-id-prefix>. It rejects the knowledge claim named by its short id prefix. Example: /contracts reject ki-a86a3f",
        ),
        "approve-all" => Some(
            "approve-all [--yes] [limit] — deprecated alias of /contracts confirm-all, removed in the next release: use /contracts confirm-all [--yes] [limit]. It confirms knowledge claims only, never job approvals — those are /job approve <id>. It approves every candidate in the review queue: the same set /contracts queue shows. Each candidate still gets the per-item validation /contracts confirm applies, so some may be refused; every confirmation and every refusal is reported by id. Without --yes the queue is printed and nothing is approved. Example: /contracts confirm-all --yes",
        ),
        "export" => Some(
            "export [--snapshot|--refresh] [--overwrite] [--rows N] [--format csv|json|md] <path> — \
             write the result to a file. The extension or --format selects it: a .csv or .json \
             path writes the rows; a .md path (or --format md) writes the shareable Markdown \
             report. The default (and --refresh) re-runs the last query and exports that fresh \
             read — the file reflects the fresh result, not the displayed table (/columns, \
             scroll, and folds do not apply). --snapshot exports the result you already have: \
             the latest /sql capture, held for this session only, with no query at all. A \
             Markdown report is always written from that capture, provenance included: connection \
             label, submitted-SQL hash, execution id, times, row counts, truncation, scope — \
             with the rows section reading that rows are omitted unless --rows N (at most 100) \
             adds a table of the first N. Cell values are neutralised, so spreadsheet formulas, \
             links, HTML, and control characters cannot be carried into the file — review a \
             report before sharing. An existing destination needs --overwrite. \
             Example: /export results.csv or /export notes.md --rows 20",
        ),
        "report" => Some(
            "report [--rows N] [--overwrite] <path> — deprecated alias for /export --format md \
             (removed next release): the same operation, the same bytes. It writes the \
             shareable Markdown report of the result you already inspected — the latest /sql \
             capture, held for this session only — and never queries a database. By default \
             the report carries the exact SQL and provenance only; pass --rows N (at most 100) \
             to add a table of the first N captured rows. Use /export for data files. \
             Example: /report notes.md   or   /export notes.md --rows 20",
        ),
        "investigation" => Some(
            "investigation <save|list|show|run|export|import|delete> — manage saved \
             investigations: portable JSON documents holding one exact, bounded, \
             read-only SQL query and nothing else. `/investigation save <name>` \
             saves the latest successful, concrete query on the connection that \
             actually ran it; pass --sql <SQL> (or --file <PATH>) to save \
             different SQL, and --connection <PROFILE> to save against another \
             profile. Saving validates the SQL with the same read-only gate \
             execution uses but never runs it; the exact SQL is stored verbatim, \
             so review it before sharing. `run <id>` replays one on its explicit \
             connection — it runs in the background like a /sql query, so the \
             transcript keeps working while it runs; Esc detaches it (the query \
             may still be running on the server). `list`, `show`, `delete`, \
             `export <id> <path>`, and \
             `import <path>` are the same operations the `saya investigation` \
             commands provide. Example: /investigation save recent orders   or   \
             /investigation list",
        ),
        "investigations" => Some(
            "investigations — open a searchable picker over the saved investigations \
             (type to filter · Enter shows the chosen one · r runs it · Esc closes); \
             `/investigations --list` or `/investigation list` prints the text list. \
             Example: /investigations",
        ),
        "chart" => Some(
            "chart [type] [path] — re-run the last query and render the fresh result as an interactive HTML chart, then open it. The chart reflects that fresh read, not the displayed table. type: bar|line|area|pie|doughnut|scatter (default auto)",
        ),
        "explain" => Some(
            "explain [sql] — show the query plan (EXPLAIN) for the given SQL, or the last query if omitted",
        ),
        "columns" => Some(
            "columns [name,name,… | all] — choose which columns wide result tables show in the TUI. Names match column headers (case-insensitive); unmatched names are ignored, and a filter that matches nothing falls back to all columns. /columns or /columns all resets. The full table is still copied by Ctrl+B; this only changes what is painted. Example: /columns id, total   or   /columns all",
        ),
        _ => None,
    }
}

/// `/help start`: a job may name a database profile.
pub(crate) const START_HELP: &str = "start [--id <id>] <task> [--write path] [--database-profile name] [--tools name,...] [--plan] [--in-place] [--checkout] [--approve]\nStarts a bounded job in this session's workspace for long or background work; ordinary work is just a message. The task is the whole remaining text, with the flags above removed wherever they appear (put `--` before task text that begins with `--`). The id is generated unless `--id` states one, and the start names the id it chose. With no `--write`, the job may edit the whole workspace (`.`); an explicit `--write` narrows it. Each job needs fresh scope approval. A job runs in this folder, alongside the session; `--checkout` runs it in a separate checkout of the repository, which needs a Git working tree, and its changes reach the folder only when you apply them. Helpers work in the job's one managed working checkout, or in place over a plain folder with `--in-place`.";
