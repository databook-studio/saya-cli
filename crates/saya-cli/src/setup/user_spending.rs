//! The user's spending limits and own prices, as a person changes them from the
//! terminal or an app: spliced into their file the way the `[ai]` edits are, and
//! checked by the real parser. The day's and the month's limit and the prices
//! are in `spending.toml`, the chat's limit in `config.toml`.

use std::path::Path;

use saya_config::{ModelPriceFile, SpendingSettings};

use super::user_ai::{ProfileChange, SpendingPlan, UserAiPlan, plan_edits};
use super::user_spending_edit as edit;
use super::{
    CONFIG_FILE, MAX_FILE_BYTES, SPENDING_FILE, SetupError, atomic, commit_expecting, plan,
};
use crate::spending::LimitKind;

/// The most a limit or a price may be, in US dollars.
const MAX_USD: f64 = 1_000_000.0;
const MAX_MODEL_CHARS: usize = 200;

/// One change: `None` takes the limit or the price away.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SpendingChange {
    Limit(LimitKind, Option<f64>),
    Price(String, Option<ModelPriceFile>),
}

impl SpendingChange {
    /// Why the change cannot be asked for, in words for whoever asked.
    pub(crate) fn invalid(&self) -> Option<String> {
        let amount = |usd: f64, least: f64| usd.is_finite() && usd >= least && usd <= MAX_USD;
        match self {
            Self::Limit(_, Some(usd)) if !amount(*usd, 0.000_001) => {
                Some("a limit is an amount in US dollars, above 0 and up to 1000000".into())
            }
            Self::Price(model, price) => {
                let named = !model.is_empty()
                    && model.chars().count() <= MAX_MODEL_CHARS
                    && !model.chars().any(char::is_control)
                    && saya_types::redact(model) == *model;
                if !named {
                    return Some("a price needs the model's name, on one line".into());
                }
                let price = (*price)?;
                let stated = [price.input_per_mtok, price.output_per_mtok];
                let all = stated.into_iter().chain([price.cached_input_per_mtok]);
                let good =
                    stated.iter().all(Option::is_some) && all.flatten().all(|usd| amount(usd, 0.0));
                (!good).then(|| {
                    "a price is an input and an output amount in US dollars per million tokens, \
                     from 0 to 1000000"
                        .into()
                })
            }
            Self::Limit(..) => None,
        }
    }
}

/// The user's `spending.toml` in `dir`, with nothing changed yet.
fn unchanged(dir: &Path) -> Result<SpendingPlan, SetupError> {
    let path = dir.join(SPENDING_FILE);
    let snapshot = atomic::read_optional_bounded(&path, MAX_FILE_BYTES)?;
    let content = match &snapshot {
        Some(bytes) => String::from_utf8(bytes.clone())
            .map_err(|_| SetupError::Existing(format!("{} is not valid UTF-8", path.display())))?,
        None => String::new(),
    };
    SpendingSettings::from_toml(&content).map_err(|error| {
        SetupError::Existing(format!("{} cannot be read: {error}", path.display()))
    })?;
    Ok(SpendingPlan {
        changes: Vec::new(),
        content,
        snapshot,
    })
}

/// Applies one change to `content`, with a change row when it moves something.
fn changed(
    content: &mut String,
    change: &SpendingChange,
) -> Result<Option<ProfileChange>, SetupError> {
    let before = edit::stated(content, change)?;
    let edited = edit::spliced(content, change);
    let after = edit::stated(&edited, change)?;
    let (path, wanted) = match change {
        SpendingChange::Limit(kind, usd) => (kind.key().to_owned(), usd.map(edit::dollars)),
        SpendingChange::Price(model, price) => (
            format!("ai.prices.{model}"),
            price.as_ref().map(edit::price_words),
        ),
    };
    if after != wanted {
        let file = edit::file_of(change);
        return Err(edit::unsafe_edit(file, "the change did not take"));
    }
    *content = edited;
    Ok((before != after).then_some(ProfileChange {
        path,
        before,
        after,
    }))
}

/// Applies the changes to `planned`, each to the file that states it, with a
/// change row for each that moves something.
pub(crate) fn apply(
    dir: &Path,
    planned: &mut UserAiPlan,
    changes: &[SpendingChange],
) -> Result<(), SetupError> {
    for change in changes {
        if edit::file_of(change) == CONFIG_FILE {
            let row = changed(&mut planned.content, change)?;
            planned.profile_changes.extend(row);
            continue;
        }
        let mut spending = match planned.spending.take() {
            Some(plan) => plan,
            None => unchanged(dir)?,
        };
        let row = changed(&mut spending.content, change)?;
        spending.changes.extend(row);
        planned.spending = Some(spending);
    }
    let seen = plan::connections_seen(dir, &[])?;
    plan::validate_config_content(&planned.content, None, &seen)
}

/// Plans one change against the user's file in `dir` and writes it at once: the
/// terminal's way, where the typed command is the person's yes.
pub(crate) fn write(dir: &Path, change: SpendingChange) -> Result<(), SetupError> {
    let mut planned = plan_edits(dir, None, Vec::new())?;
    apply(dir, &mut planned, &[change])?;
    commit_expecting(dir, &planned.setup_plan(), &planned.expected(), || Ok(())).map(|_| ())
}

#[cfg(test)]
#[path = "user_spending_tests.rs"]
mod tests;
