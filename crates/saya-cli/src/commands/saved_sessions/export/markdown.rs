//! The Markdown document for one session record: a header, then each settled
//! turn (message, answer, one-line steps), then the direct-command count.
//! Everything written passes [`scrub`] first, and the document is cut — with
//! a footer saying where and why — at the turn or byte bound.

use super::ExportContext;
use super::scrub::scrub;
use crate::front::{Step, StepState, step_line};
use crate::interactive::session::lifecycle::resume::civil_from_days;
use saya_store::{RedactedSession, RedactedTurn};

/// The widest a header value or a step status is written, in characters.
const FIELD_MAX: usize = 200;
const CONNECTIONS_MAX: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cut {
    Turns,
    Bytes,
}

pub(crate) struct Rendered {
    pub(crate) text: String,
    pub(crate) turns_written: usize,
    pub(crate) cut: Option<Cut>,
}

pub(crate) fn render_markdown(record: &RedactedSession, ctx: &ExportContext) -> Rendered {
    let home = ctx.home.as_deref();
    let clean = |value: &str| scrub(value, home);
    let total = record.turns.len();
    let mut text = header(record, ctx);
    let mut turns_written = 0;
    let mut cut = None;
    for (index, turn) in record.turns.iter().enumerate() {
        if index >= ctx.bounds.turns {
            cut = Some(Cut::Turns);
            break;
        }
        let block = turn_block(index + 1, turn, &clean);
        let footer_room = FOOTER_RESERVE;
        if text.len() + block.len() + footer_room > ctx.bounds.bytes {
            cut = Some(Cut::Bytes);
            break;
        }
        text.push_str(&block);
        turns_written += 1;
    }
    match cut {
        Some(reason) => text.push_str(&footer(reason, turns_written, total, ctx)),
        None => text.push_str(&direct_commands_line(record.direct_commands)),
    }
    if text.len() > ctx.bounds.bytes {
        let mut end = ctx.bounds.bytes;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    Rendered {
        text,
        turns_written,
        cut,
    }
}

/// Room kept for the footer and the count line when a block is admitted.
const FOOTER_RESERVE: usize = 256;

fn header(record: &RedactedSession, ctx: &ExportContext) -> String {
    let home = ctx.home.as_deref();
    let clean = |value: &str| bounded(&scrub(value, home), FIELD_MAX);
    let mut out = format!("# Saya session {}\n\n", clean(&record.id));
    out.push_str(&format!("- Session: `{}`\n", clean(&record.id)));
    if let Some(root) = &record.workspace_root {
        out.push_str(&format!("- Folder: {}\n", clean(root)));
    }
    if let Some(started) = started_from_id(&record.id) {
        out.push_str(&format!("- Started: {started}\n"));
    }
    if let Some(updated) = ctx.updated_unix_ms.map(|ms| utc_stamp((ms / 1000) as u64)) {
        out.push_str(&format!("- Updated: {updated}\n"));
    }
    // The preset a person chose, when one is in force; the wire protocol is the
    // fallback, since `provider` records only that.
    let provider = record
        .provider_preset
        .as_deref()
        .unwrap_or(&record.provider);
    out.push_str(&format!("- Provider: {}\n", clean(provider)));
    out.push_str(&format!("- Model: {}\n", clean(&record.model)));
    let names: Vec<String> = record
        .profile_names
        .iter()
        .chain(record.profile.iter())
        .chain(record.included_profiles.iter())
        .fold(Vec::new(), |mut seen, name| {
            if !seen.contains(name) {
                seen.push(name.clone());
            }
            seen
        })
        .iter()
        .take(CONNECTIONS_MAX)
        .map(|name| clean(name))
        .collect();
    if !names.is_empty() {
        out.push_str(&format!("- Connections: {}\n", names.join(", ")));
    }
    out.push('\n');
    out
}

fn turn_block(number: usize, turn: &RedactedTurn, clean: &dyn Fn(&str) -> String) -> String {
    let mut out = format!("## Turn {number}\n\n**You**\n\n");
    for line in clean(&turn.user).lines() {
        out.push_str(&format!("> {line}\n"));
    }
    out.push_str("\n**Assistant**\n\n");
    out.push_str(&answer_with_steers(turn, clean));
    if let Some(ended) = &turn.ended {
        let words = clean(&crate::turn_ending::how_words(ended));
        out.push_str(&format!("_Not finished: {}._\n\n", one_line(&words)));
    }
    if !turn.tools.is_empty() {
        out.push_str("**Steps**\n\n");
        for tool in &turn.tools {
            out.push_str(&step_row(&tool.name, &tool.status, clean));
        }
        out.push('\n');
    }
    out
}

/// The answer, with each steer the operator sent into the turn quoted where it
/// arrived: what came before it, the steer, then what followed. A steer's offset
/// is read clamped to the text and to a character boundary.
fn answer_with_steers(turn: &RedactedTurn, clean: &dyn Fn(&str) -> String) -> String {
    let answer = clean(&turn.assistant);
    let mut out = String::new();
    let mut from = 0;
    for steer in &turn.steers {
        let mut at = steer.after.min(answer.len()).max(from);
        while !answer.is_char_boundary(at) {
            at -= 1;
        }
        let part = answer[from..at].trim();
        if !part.is_empty() {
            out.push_str(part);
            out.push_str("\n\n");
        }
        from = at;
        let mut lines = clean(&steer.text)
            .lines()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        lines.retain(|line| !line.is_empty());
        for (index, line) in lines.iter().enumerate() {
            let lead = if index == 0 { "↳ steered: " } else { "" };
            out.push_str(&format!("> {lead}{line}\n"));
        }
        out.push('\n');
    }
    out.push_str(answer[from..].trim());
    format!("{}\n\n", out.trim_end())
}

/// One tool step: the TUI's own step line for the tool, the tool name, and
/// the outcome — arguments are not part of a saved record, so none appear.
fn step_row(name: &str, status: &str, clean: &dyn Fn(&str) -> String) -> String {
    let name = clean(name);
    let step = Step {
        tool: name.clone(),
        arguments: serde_json::Value::Null,
        state: StepState::Running,
        output: None,
    };
    let line = step_line(&step, None);
    let outcome = bounded(&one_line(&clean(status)), FIELD_MAX);
    format!("- {line} (`{name}`): {outcome}\n")
}

fn direct_commands_line(count: u32) -> String {
    match count {
        0 => String::new(),
        1 => "---\n\n1 direct command not replayed.\n".to_owned(),
        n => format!("---\n\n{n} direct commands not replayed.\n"),
    }
}

fn footer(reason: Cut, written: usize, total: usize, ctx: &ExportContext) -> String {
    let limit = match reason {
        Cut::Turns => format!("turn limit {}", ctx.bounds.turns),
        Cut::Bytes => format!("byte limit {}", ctx.bounds.bytes),
    };
    format!("---\n\nTranscript cut at turn {written} of {total} ({limit}).\n")
}

fn one_line(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn bounded(value: &str, max: usize) -> String {
    let single = one_line(value);
    if single.chars().count() <= max {
        return single;
    }
    let mut cut: String = single.chars().take(max).collect();
    cut.push('…');
    cut
}

/// `YYYY-MM-DD HH:MM:SS UTC` for a unix second count.
fn utc_stamp(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let (year, month, day) = civil_from_days(days);
    let today = seconds % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        today / 3600,
        (today % 3600) / 60,
        today % 60
    )
}

/// The start time a session id carries (`YYYYMMDD-HHMMSS-…`), when it has one.
fn started_from_id(id: &str) -> Option<String> {
    let mut parts = id.split('-');
    let (date, time) = (parts.next()?, parts.next()?);
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(date, 8) || !digits(time, 6) {
        return None;
    }
    Some(format!(
        "{}-{}-{} {}:{}:{} UTC",
        &date[..4],
        &date[4..6],
        &date[6..],
        &time[..2],
        &time[2..4],
        &time[4..]
    ))
}
