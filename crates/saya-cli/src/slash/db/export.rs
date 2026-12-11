//! `/export` and its `/report` alias: the request the parser produces and the
//! grammar of its tail.

use crate::slash::SlashParseError;

/// Which result an `/export` writes: the result the user already inspected
/// (a snapshot of the latest captured `/sql` success, no query) or a fresh
/// read (the last query re-run on its original connection).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportMode {
    /// Export the captured result; nothing is executed.
    Snapshot,
    /// Re-run the last query and export the fresh result.
    Refresh,
}

/// Which file one `/export` writes: rows as a data file, or today's Markdown
/// report. The extension or `--format` selects it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    /// Rows as CSV.
    Csv,
    /// Rows as JSON.
    Json,
    /// Today's `/report` bytes: the Markdown document with provenance.
    Markdown,
}

impl ExportFormat {
    /// The format a `--format` word names; `None` for anything else, so an
    /// unknown word is a usage error rather than a silent default.
    pub(crate) fn parse(word: &str) -> Option<Self> {
        match word {
            "csv" => Some(Self::Csv),
            "json" => Some(Self::Json),
            "md" => Some(Self::Markdown),
            _ => None,
        }
    }

    /// The format a destination's extension names; `None` for an extension
    /// that names no format (`/export out.txt` is refused by the writer).
    pub(crate) fn of_path(path: &str) -> Option<Self> {
        let lowered = path.to_lowercase();
        if lowered.ends_with(".csv") {
            Some(Self::Csv)
        } else if lowered.ends_with(".json") {
            Some(Self::Json)
        } else if lowered.ends_with(".md") {
            Some(Self::Markdown)
        } else {
            None
        }
    }

    /// The `--format` word that names this format.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Markdown => "md",
        }
    }
}

/// The parsed arguments of one `/export`: the mode (`None` is the legacy
/// form, which refreshes), whether an existing destination may be replaced,
/// how many rows a Markdown report carries, the format stated with
/// `--format`, and the destination path — everything after the flags,
/// whitespace included, so paths with spaces keep working.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExportRequest {
    pub mode: Option<ExportMode>,
    pub overwrite: bool,
    /// `--rows N` — the Markdown report's table bound.
    pub rows: Option<usize>,
    /// `--format` as stated; `None` lets the destination's extension select.
    pub format: Option<ExportFormat>,
    pub path: String,
    /// The deprecated `/report` spelling stated it (one release only).
    pub via_report_alias: bool,
}

impl ExportRequest {
    /// The format this request writes: `--format` when stated, else the
    /// destination's extension. `None` names no format at all.
    pub fn format(&self) -> Option<ExportFormat> {
        self.format.or(ExportFormat::of_path(&self.path))
    }

    /// Whether this request writes today's Markdown report — a `.md`
    /// destination, or `--format md`.
    pub fn is_report(&self) -> bool {
        self.format() == Some(ExportFormat::Markdown)
    }
}

/// The `--rows` cap for `/report`: at most this many rows of the captured
/// result land in the report's table. The report renderer clamps to the
/// same bound — one source — so a caller that skips the parser cannot
/// exceed it either.
pub(crate) const MAX_REPORT_ROWS: usize = 100;

/// Parses the `/export` tail: leading flags in any order, then the path —
/// the rest of the tail verbatim. The extension or `--format csv|json|md`
/// selects the file; `.md` (or `--format md`) writes today's Markdown report.
/// Unknown `--flag`s, both modes together, an unknown or repeated `--format`,
/// a bad `--rows`, and a missing path are usage errors, so a flag is never
/// read as path text and a path is never read as a flag.
pub(super) fn parse_export(tail: &str) -> Result<ExportRequest, SlashParseError> {
    parse_export_tail(tail, false)
}

/// Parses the `/report` tail — the one-release alias of `/export … --format
/// md`: the same grammar, the format fixed to Markdown, and the alias
/// recorded so the answer carries its note. A `.csv`/`.json` destination
/// keeps today's hint that data files belong to `/export`, and a `--format`
/// naming another format is refused with the same pointer: a report is
/// Markdown, one document, whatever spelling asked for it.
pub(super) fn parse_report(tail: &str) -> Result<ExportRequest, SlashParseError> {
    parse_export_tail(tail, true)
}

fn parse_export_tail(tail: &str, report: bool) -> Result<ExportRequest, SlashParseError> {
    let usage = if report {
        " (usage: /report [--rows N] [--overwrite] <path>)"
    } else {
        " (usage: /export [--snapshot|--refresh] [--overwrite] [--rows N] \
         [--format csv|json|md] <path>)"
    };
    let spelling = if report { "report" } else { "export" };
    let mut mode: Option<ExportMode> = None;
    let mut overwrite = false;
    let mut rows: Option<usize> = None;
    let mut format: Option<ExportFormat> = None;
    let mut rest = tail;
    loop {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let (token, remainder) = (&rest[..end], rest[end..].trim_start());
        match token {
            // `/report` reads the capture only, so the modes have no meaning
            // there: they stay unknown flags under that spelling.
            "--snapshot" | "--refresh" if !report => {
                let next = if token == "--snapshot" {
                    ExportMode::Snapshot
                } else {
                    ExportMode::Refresh
                };
                if let Some(previous) = mode
                    && previous != next
                {
                    return Err(SlashParseError(format!(
                        "use either --snapshot or --refresh, not both{usage}"
                    )));
                }
                mode = Some(next);
            }
            "--overwrite" => overwrite = true,
            "--rows" => {
                let (value, after) = take_value(remainder);
                if value.is_empty() {
                    return Err(SlashParseError(format!("--rows needs a number{usage}")));
                }
                let parsed = value
                    .parse::<usize>()
                    .map_err(|_| SlashParseError(format!("--rows needs a number{usage}")))?;
                if parsed > MAX_REPORT_ROWS {
                    return Err(SlashParseError(format!(
                        "--rows is capped at {MAX_REPORT_ROWS}{usage}"
                    )));
                }
                if rows.is_some() {
                    return Err(SlashParseError(format!("--rows given twice{usage}")));
                }
                rows = Some(parsed);
                rest = after;
                continue;
            }
            "--format" => {
                let (value, after) = take_value(remainder);
                if value.is_empty() {
                    return Err(SlashParseError(format!(
                        "--format needs a value (csv, json or md){usage}"
                    )));
                }
                let Some(parsed) = ExportFormat::parse(value) else {
                    return Err(SlashParseError(format!(
                        "--format csv|json|md, got: {value}{usage}"
                    )));
                };
                if report && parsed != ExportFormat::Markdown {
                    return Err(SlashParseError(format!(
                        "a report is Markdown: use /export --format {} for a data file{usage}",
                        parsed.word()
                    )));
                }
                if format.is_some() {
                    return Err(SlashParseError(format!("--format given twice{usage}")));
                }
                format = Some(parsed);
                rest = after;
                continue;
            }
            other if other.starts_with("--") => {
                return Err(SlashParseError(format!(
                    "unknown {spelling} flag: {other}{usage}"
                )));
            }
            _ => break,
        }
        rest = remainder;
    }
    let path = rest.trim();
    if path.is_empty() {
        return Err(SlashParseError(format!(
            "{spelling} requires a file path, e.g. /{spelling} out.{}",
            if report { "md" } else { "csv" }
        )));
    }
    if report
        && matches!(
            ExportFormat::of_path(path),
            Some(ExportFormat::Csv | ExportFormat::Json)
        )
    {
        return Err(SlashParseError(format!(
            "a report is Markdown text; {path} looks like a data file — use /export for \
             data files{usage}"
        )));
    }
    Ok(ExportRequest {
        mode,
        overwrite,
        rows,
        format: if report {
            Some(ExportFormat::Markdown)
        } else {
            format
        },
        path: path.to_string(),
        via_report_alias: report,
    })
}

/// The next whitespace-delimited token of `tail`, and the rest after it — the
/// one splitter a flag value uses, so `--rows`/`--format` consume exactly one
/// word and the path keeps everything else verbatim.
fn take_value(tail: &str) -> (&str, &str) {
    let end = tail.find(char::is_whitespace).unwrap_or(tail.len());
    (&tail[..end], tail[end..].trim_start())
}
