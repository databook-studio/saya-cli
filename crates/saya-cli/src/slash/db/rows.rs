//! The catalogue rows of the database commands, placed where the parser's
//! `match` declares them, and the headings they are listed under.

use crate::slash::catalog::{Alias, BOTH, Category, CommandSpec, aliased, cmd};

use Category::Memory;

/// The `/help` headings only a database has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DbCategory {
    Connections,
    Query,
}

impl DbCategory {
    /// The heading this category prints.
    pub(crate) const fn heading(self) -> &'static str {
        match self {
            Self::Connections => "Connections",
            Self::Query => "Query & data",
        }
    }
}

const CONNECTIONS: Category = Category::Db(DbCategory::Connections);
const QUERY: Category = Category::Db(DbCategory::Query);

/// The headings that sit before and after the provider heading.
pub(crate) const BEFORE_MODEL: &[Category] = &[CONNECTIONS];
pub(crate) const AFTER_MODEL: &[Category] = &[QUERY];

/// `/start`'s usage line: a job may name a database profile.
pub(crate) const START_USAGE: &str = "/start [--id <id>] <task> [--write path] [--database-profile name] [--tools name,...] [--plan] [--in-place] [--checkout] [--approve]";

#[rustfmt::skip]
pub(crate) const AFTER_CONTINUE: &[CommandSpec] = &[
    cmd("connect", CONNECTIONS, BOTH, "Replace the active database profile",
        Some(("/connect <profile>", 10))),
    cmd("connections", CONNECTIONS, BOTH, "List configured database connections",
        Some(("/connections", 11))),
    cmd("include", CONNECTIONS, BOTH, "Add a secondary database profile to query scope",
        Some(("/include <profile>", 12))),
    cmd("exclude", CONNECTIONS, BOTH, "Remove a database profile from query scope",
        Some(("/exclude <profile>", 13))),
];

#[rustfmt::skip]
pub(crate) const AFTER_MODE: &[CommandSpec] = &[
    cmd("schema", QUERY, BOTH, "Inspect or refresh database schema",
        Some(("/schema [refresh]", 20))),
    cmd("sql", QUERY, BOTH, "Run a raw SQL query against the active profile",
        Some(("/sql <query>", 21))),
    aliased("export", QUERY, BOTH, "Export the last query's fresh result, or the captured /sql result with --snapshot; a .md path writes today's Markdown report",
        Some(("/export [--snapshot|--refresh] [--overwrite] [--rows N] [--format csv|json|md] <path>", 22)),
        &[Alias { name: "report", description: "Deprecated alias for /export --format md (removed next release)" }]),
    aliased("investigation", QUERY, BOTH, "Save, list, show, run, export, import, or delete a saved investigation",
        Some(("/investigation save|list|show|run|export|import|delete", 24)),
        &[Alias { name: "investigations", description: "Open a picker over saved investigations (TUI); /investigation list prints" }]),
    cmd("chart", QUERY, BOTH, "Re-run the last query and render the fresh result as an HTML chart",
        Some(("/chart [type] [path]", 25))),
    cmd("explain", QUERY, BOTH, "Explain the given or last SQL statement",
        Some(("/explain [sql]", 26))),
];

#[rustfmt::skip]
pub(crate) const AFTER_RELOAD: &[CommandSpec] = &[
    cmd("columns", QUERY, BOTH, "Choose which columns wide result tables show",
        Some(("/columns [name,name,… | all]", 27))),
    aliased("contracts", Memory, BOTH, "The knowledge store: list every contract, show one object's contract, review and decide the queue, and export or import the context",
        Some(("/contracts <list|show|queue|confirm|reject|confirm-all|export|import>", 45)),
        &[Alias { name: "contract", description: "Deprecated alias for /contracts (removed next release)" },
          Alias { name: "queue", description: "Deprecated alias for /contracts queue (removed next release)" },
          Alias { name: "confirm", description: "Deprecated alias for /contracts confirm (removed next release)" },
          Alias { name: "reject", description: "Deprecated alias for /contracts reject (removed next release)" },
          Alias { name: "approve-all", description: "Deprecated alias for /contracts confirm-all: it confirms knowledge claims, not job approvals (removed next release)" }]),
    cmd("remember", Memory, BOTH, "Store a confirmed contract claim",
        Some(("/remember <table> <kind> <value…>", 46))),
    cmd("forget", Memory, BOTH, "Tombstone a contract claim so recall excludes it",
        Some(("/forget <id>", 47))),
];
