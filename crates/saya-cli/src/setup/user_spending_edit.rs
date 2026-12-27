//! The line edits behind a change to `spending.toml` and to the chat's limit in
//! `config.toml`: every other line stays as it is.

use saya_config::{ConfigFile, ModelPriceFile, SpendingSettings};

use super::user_ai::splice_table;
use super::user_spending::SpendingChange;
use super::{CONFIG_FILE, SPENDING_FILE, SetupError};
use crate::spending::LimitKind;

/// The file that states a change's setting. The chat's limit stays where it
/// always was; the others are in the file older versions do not read.
pub(super) fn file_of(change: &SpendingChange) -> &'static str {
    match change {
        SpendingChange::Limit(LimitKind::Chat, _) => CONFIG_FILE,
        SpendingChange::Limit(..) | SpendingChange::Price(..) => SPENDING_FILE,
    }
}

pub(super) fn unsafe_edit(file: &str, why: impl std::fmt::Display) -> SetupError {
    SetupError::InvalidResult(format!(
        "{file} could not be edited safely ({why}); edit it by hand"
    ))
}

pub(super) fn dollars(usd: f64) -> String {
    toml::Value::Float(usd).to_string()
}

fn limit_field(kind: LimitKind) -> &'static str {
    kind.key().trim_start_matches("limits.")
}

/// What the file says about one change's setting, as a change row states it.
pub(super) fn stated(content: &str, change: &SpendingChange) -> Result<Option<String>, SetupError> {
    let file = file_of(change);
    // The typed read refuses a file SAYA itself would refuse.
    let read = match file {
        CONFIG_FILE => ConfigFile::from_toml(content).map(|_| ()),
        _ => SpendingSettings::from_toml(content).map(|_| ()),
    };
    read.map_err(|error| unsafe_edit(file, error))?;
    let table: toml::Table = toml::from_str(content).map_err(|error| unsafe_edit(file, error))?;
    match change {
        SpendingChange::Limit(kind, _) => {
            let limits = table.get("limits");
            let value = limits.and_then(|limits| limits.get(limit_field(*kind)));
            Ok(value.map(ToString::to_string))
        }
        SpendingChange::Price(model, _) => {
            let prices = table.get("ai").and_then(|ai| ai.get("prices"));
            let price = prices.and_then(|prices| prices.get(model)).cloned();
            let price = price.map(toml::Value::try_into::<ModelPriceFile>);
            let price = price
                .transpose()
                .map_err(|error| unsafe_edit(file, error))?;
            Ok(price.as_ref().map(price_words))
        }
    }
}

pub(super) fn price_words(price: &ModelPriceFile) -> String {
    let parts = [
        ("input", price.input_per_mtok),
        ("output", price.output_per_mtok),
        ("cached input", price.cached_input_per_mtok),
    ];
    let parts = parts
        .into_iter()
        .filter_map(|(name, usd)| usd.map(|usd| format!("{name} {}", dollars(usd))));
    parts.collect::<Vec<_>>().join(", ")
}

/// The header the file already uses for `model`'s prices, else the one to add.
fn price_table(content: &str, model: &str) -> String {
    let quoted = format!("ai.prices.{}", toml::Value::String(model.to_owned()));
    let spellings = [
        format!("ai.prices.\"{model}\""),
        format!("ai.prices.'{model}'"),
        format!("ai.prices.{model}"),
    ];
    let used = spellings.into_iter().find(|table| {
        let header = format!("[{table}]");
        content.lines().any(|line| line.trim().starts_with(&header))
    });
    used.unwrap_or(quoted)
}

/// `content` without the header of `table`, once nothing is set under it.
fn without_empty_table(content: &str, table: &str) -> String {
    let header = format!("[{table}]");
    let lines: Vec<&str> = content.split_inclusive('\n').collect();
    let Some(at) = lines
        .iter()
        .position(|line| line.trim().starts_with(&header))
    else {
        return content.to_owned();
    };
    let set = lines[at + 1..]
        .iter()
        .take_while(|line| !line.trim_start().starts_with('['))
        .any(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'));
    if set {
        return content.to_owned();
    }
    let kept = lines.iter().enumerate().filter(|(index, _)| *index != at);
    kept.map(|(_, line)| *line).collect()
}

pub(super) fn spliced(content: &str, change: &SpendingChange) -> String {
    match change {
        SpendingChange::Limit(kind, usd) => {
            splice_table(content, "limits", &[(limit_field(*kind), usd.map(dollars))])
        }
        SpendingChange::Price(model, price) => {
            let table = price_table(content, model);
            let price_of = price.unwrap_or_default();
            let edits = [
                ("cached_input_per_mtok", price_of.cached_input_per_mtok),
                ("output_per_mtok", price_of.output_per_mtok),
                ("input_per_mtok", price_of.input_per_mtok),
            ]
            .map(|(key, usd)| (key, usd.map(dollars)));
            let edited = splice_table(content, &table, &edits);
            match price {
                Some(_) => edited,
                None => without_empty_table(&edited, &table),
            }
        }
    }
}
