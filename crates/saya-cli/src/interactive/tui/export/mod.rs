//! Writes a query result to a file as CSV or JSON, chosen by extension.
//!
//! Every write is two phases: encode into memory under a hard ceiling
//! (checked while encoding, so an oversize result stops early), then
//! publish atomically — private temp file in the destination's directory,
//! fsync, rename — behind an explicit overwrite decision. A failed or
//! refused export leaves any existing destination byte-for-byte unchanged
//! and no temp file behind.

use saya_types::{ExecutionEvidence, QueryResult};
use std::path::Path;

mod atomic;
mod csv;
mod json;
mod markdown;
mod markdown_text;
mod shared;

/// The hard ceiling on one encoded export, checked while encoding.
pub(crate) const MAX_EXPORT_BYTES: usize = 32 * 1024 * 1024;

/// Writes the Markdown report for the captured result and its
/// execution evidence to `path`: the same two-phase write as the data
/// exports — the document is rendered under the report ceiling first, then
/// published atomically behind an explicit overwrite decision — so a failed
/// or refused report leaves any existing destination byte-for-byte
/// unchanged. Returns the rows the report's table includes, `None` when
/// rows were omitted. Nothing here queries a database.
pub(crate) fn write_report(
    result: &QueryResult,
    evidence: &ExecutionEvidence,
    rows: Option<usize>,
    path: &Path,
    overwrite: bool,
) -> Result<Option<usize>, String> {
    // Fail fast on the destination before rendering anything.
    atomic::guard(path, overwrite)?;
    let document = markdown::render_report(&markdown::ReportInput {
        result,
        evidence,
        rows,
        generated_unix_ms: super::capture::unix_now_ms(),
    })?;
    atomic::publish(path, document.as_bytes(), overwrite)?;
    Ok(markdown::clamped_rows(rows, result))
}

/// The extension-selecting write, with no request at all: the seam the
/// export tests pin. A slash command states its format through
/// [`write_result_for`], so the two can never disagree about which file a
/// `.md`/`.csv`/`.json` destination gets.
#[cfg(test)]
pub(crate) fn write_result_overwrite(
    result: &QueryResult,
    path: &Path,
    overwrite: bool,
) -> Result<usize, String> {
    write_within(result, path, None, overwrite, MAX_EXPORT_BYTES)
}

/// Writes one `/export` request's data file: the format it states
/// (`--format`), or the destination's extension when it states none. The
/// Markdown report is not written here — the dispatch writes it from the
/// capture, through `write_report`, so a `.md` destination never reaches this
/// function from a slash command.
pub(crate) fn write_result_for(
    result: &QueryResult,
    request: &crate::slash::db::ExportRequest,
) -> Result<usize, String> {
    write_within(
        result,
        Path::new(&request.path),
        request.format(),
        request.overwrite,
        MAX_EXPORT_BYTES,
    )
}

/// Test seam: a smaller ceiling exercises the while-encoding stop without
/// allocating a 32 MiB result.
#[cfg(test)]
pub(crate) fn write_result_with_ceiling(
    result: &QueryResult,
    path: &Path,
    overwrite: bool,
    ceiling: usize,
) -> Result<usize, String> {
    write_within(result, path, None, overwrite, ceiling)
}

fn write_within(
    result: &QueryResult,
    path: &Path,
    format: Option<crate::slash::db::ExportFormat>,
    overwrite: bool,
    ceiling: usize,
) -> Result<usize, String> {
    // A stated format wins; the destination's extension selects otherwise.
    let format =
        format.or_else(|| crate::slash::db::ExportFormat::of_path(&path.to_string_lossy()));
    // Fail fast on the destination before encoding anything.
    atomic::guard(path, overwrite)?;
    let bytes = match format {
        Some(crate::slash::db::ExportFormat::Csv) => csv::encode_csv(result, ceiling)?,
        Some(crate::slash::db::ExportFormat::Json) => json::encode_json(result, ceiling)?,
        Some(crate::slash::db::ExportFormat::Markdown) | None => {
            return Err("unsupported export format; use a .csv or .json path".into());
        }
    };
    atomic::publish(path, &bytes, overwrite)?;
    Ok(result.rows.len())
}

// Re-exported so the `#[path]` sibling test module (which resolves `super::`
// to this module) keeps seeing the names the inline tests saw.
#[cfg(test)]
pub(crate) use csv::neutralize_formula;
#[cfg(test)]
pub(crate) use json::disambiguated_columns;

#[cfg(test)]
#[path = "export_tests.rs"]
mod tests;

// The writer's publication rules, ported from the deleted surface's `/export`
// tests: a refusal, an atomic replace, no write through a link, and nothing
// left behind on failure.
#[cfg(test)]
#[path = "publication_tests.rs"]
mod publication_tests;
