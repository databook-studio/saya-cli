//! Every sentence about spending, for every surface. A part that names a
//! command or a configuration key comes after a `; `, so a surface with no
//! terminal can leave it out.

use super::judge::{Against, LimitKind, Standing};
use super::notice::{SpendingNotice, Trouble};
use super::report::{SpendingReport, SumReport};
use super::settings::SettingsProblem;
use crate::interactive::cost_text;

/// An amount as a person reads one: cents from a cent up, exact below.
pub(crate) fn money(micros: u64) -> String {
    if micros == 0 || micros < 10_000 {
        return cost_text(micros);
    }
    let cents = (micros + 5_000) / 10_000;
    format!("${}.{:02}", cents / 100, cents % 100)
}

fn name(kind: LimitKind) -> &'static str {
    match kind {
        LimitKind::Chat => "this chat",
        LimitKind::Day => "today",
        LimitKind::Month => "this month",
    }
}

fn estimate(against: &Against) -> &'static str {
    match against.estimated {
        true => ", partly an estimate",
        false => "",
    }
}

/// How a terminal raises a limit.
fn raise(kind: LimitKind) -> &'static str {
    match kind {
        LimitKind::Chat => {
            "raise it with `/usage --limit <usd>` or `session_cost_usd` under `[limits]`"
        }
        LimitKind::Day => "raise it with `/usage --day <usd>` or `day_cost_usd` in `spending.toml`",
        LimitKind::Month => {
            "raise it with `/usage --month <usd>` or `month_cost_usd` in `spending.toml`"
        }
    }
}

/// Why no request was sent.
pub(crate) fn reached(against: &Against) -> String {
    format!(
        "The spending limit for {} ({}) is reached: {} spent{}; {}",
        name(against.kind),
        money(against.limit),
        money(against.spent),
        estimate(against),
        raise(against.kind),
    )
}

/// The same for a person who has a button for it.
pub(crate) fn reached_plainly(kind: LimitKind, limit: u64, spent: u64) -> String {
    format!(
        "Paused: the spending limit for {} ({}) is reached, with {} spent. Nothing is lost: raise \
         the limit and carry on.",
        name(kind),
        money(limit),
        money(spent),
    )
}

pub(crate) fn notice(notice: &SpendingNotice) -> String {
    match notice {
        SpendingNotice::Near(against) => format!(
            "{} of the {} spending limit for {} is used{}",
            money(against.spent),
            money(against.limit),
            name(against.kind),
            estimate(against),
        ),
        SpendingNotice::Unpriced {
            model,
            reported: false,
            ..
        } => format!(
            "the provider did not say what a call to {} used, so a spending limit cannot count it",
            shown(model),
        ),
        SpendingNotice::Unpriced { model, .. } => format!(
            "SAYA does not know what {} costs, so a spending limit cannot count it; state its \
             price in `spending.toml`, under `[ai.prices.\"{}\"]`",
            shown(model),
            shown(model),
        ),
        SpendingNotice::Trouble(found) => trouble(*found).to_owned(),
        SpendingNotice::Settings(found) => settings(found),
    }
}

/// What is wrong with `spending.toml`, and what holds meanwhile.
pub(crate) fn settings(problem: &SettingsProblem) -> String {
    match problem {
        SettingsProblem::Unread { why, held: true } => format!(
            "spending.toml could not be read, so the spending limits and prices it stated before \
             stay in force; {why}"
        ),
        SettingsProblem::Unread { why, held: false } => format!(
            "spending.toml, which states your spending limits, could not be read, so no request \
             that costs money starts until it is repaired or removed; {why}"
        ),
        SettingsProblem::Unknown(keys) => format!(
            "spending.toml states settings this SAYA does not know, and they limit nothing: {}",
            shown(&keys.join(", ")),
        ),
    }
}

pub(crate) const fn trouble(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::Unsaved => {
            "what model calls cost could not be saved: it counts until SAYA closes, and saving is \
             tried again with every call"
        }
        Trouble::Unread => {
            "the spending record could not be read: limits count only what this SAYA spends"
        }
        Trouble::Newer => {
            "the spending record was written by a newer SAYA: limits count only what this one \
             spends"
        }
        Trouble::Remade => {
            "the spending record was deleted while SAYA was running: it was made again with what \
             this SAYA spent, and limits do not count what was spent before"
        }
    }
}

/// A model name on one line without control characters.
fn shown(model: &str) -> String {
    model
        .chars()
        .filter(|character| !character.is_control())
        .take(120)
        .collect()
}

fn sum(sum: &SumReport) -> String {
    let mut line = money(sum.micros());
    if sum.estimated_micros > 0 {
        line.push_str(&format!(" ({} estimated)", money(sum.estimated_micros)));
    }
    line
}

/// The lines `/usage` adds: what was spent, against which limit.
pub(crate) fn panel(report: &SpendingReport) -> String {
    let mut lines = Vec::new();
    let sums = [
        (LimitKind::Chat, "This chat", report.chat.as_ref()),
        (LimitKind::Day, "Today", Some(&report.today)),
        (LimitKind::Month, "This month", Some(&report.month)),
    ];
    for (kind, label, found) in sums {
        let Some(found) = found else { continue };
        let limit = report.limits.iter().find(|limit| limit.kind == kind);
        let mut line = format!("  {label}: {}", sum(found));
        match limit {
            Some(limit) => {
                line.push_str(&format!(" of {}", money(limit.limit)));
                if limit.standing == Standing::Reached {
                    line.push_str(" — reached, no further request starts");
                }
            }
            None => line.push_str(", no limit"),
        }
        if found.unknown_calls > 0 {
            let calls = match found.unknown_calls {
                1 => "1 call".to_owned(),
                many => format!("{many} calls"),
            };
            line.push_str(&format!(" — not counting {calls} whose cost is not known"));
        }
        lines.push(line);
    }
    if !report.unpriced.is_empty() {
        let models: Vec<String> = (report.unpriced.iter())
            .map(|found| shown(&found.model))
            .collect();
        lines.push(format!(
            "  No known price: {} (a limit cannot count them; state one in `spending.toml`, under `[ai.prices.\"<model>\"]`)",
            models.join(", ")
        ));
    }
    if let Some(found) = &report.settings {
        lines.push(format!("  Note: {}", settings(found)));
    }
    if let Some(found) = report.trouble {
        lines.push(format!("  Note: {}", trouble(found)));
    }
    lines.push(
        "  Limits: /usage --limit <usd> (this chat), --day <usd|off>, --month <usd|off>".to_owned(),
    );
    lines.join("\n")
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
