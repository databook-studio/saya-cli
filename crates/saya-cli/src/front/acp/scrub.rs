//! Replaces a run's own folder in recorded text, however the platform spells it.

use std::path::Path;

use serde_json::Value;

const VERBATIM: &str = r"\\?\";

/// Every way `path` can appear in text: as displayed, without or with the
/// Windows `\\?\` prefix, with forward slashes, and each of those escaped as
/// inside a JSON string. Longest first, so a prefixed spelling is replaced whole.
pub(super) fn spellings(path: &str) -> Vec<String> {
    let plain = path.strip_prefix(VERBATIM).unwrap_or(path);
    let mut out = Vec::new();
    for base in [
        path.to_owned(),
        plain.to_owned(),
        format!("{VERBATIM}{plain}"),
    ] {
        let slashed = base.replace('\\', "/");
        for form in [base, slashed] {
            out.push(form.replace('\\', "\\\\"));
            out.push(form);
        }
    }
    out.sort_by_key(|form| std::cmp::Reverse(form.len()));
    out.dedup();
    out
}

/// `text` with `path` in every spelling replaced by `placeholder`.
pub(super) fn path_in(text: &str, path: &Path, placeholder: &str) -> String {
    replace_spellings(text, &path.display().to_string(), placeholder)
}

pub(super) fn replace_spellings(text: &str, path: &str, placeholder: &str) -> String {
    spellings(path).iter().fold(text.to_owned(), |text, form| {
        text.replace(form, placeholder)
    })
}

/// `value` with `path` replaced by `placeholder` in every string, and the path
/// tail that follows a placeholder spelled with forward slashes.
pub(super) fn path_in_value(value: Value, path: &Path, placeholder: &str) -> Value {
    let scrub = |item| path_in_value(item, path, placeholder);
    match value {
        Value::String(text) => {
            let text = path_in(&text, path, placeholder);
            Value::String(slashed_tails(&text, placeholder))
        }
        Value::Array(items) => Value::Array(items.into_iter().map(scrub).collect()),
        Value::Object(map) => Value::Object(map.into_iter().map(|(k, v)| (k, scrub(v))).collect()),
        other => other,
    }
}

/// A tail starts at a separator right after `placeholder` and ends at
/// whitespace, a quote or the end of the text.
fn slashed_tails(text: &str, placeholder: &str) -> String {
    let mut parts = text.split(placeholder);
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let end = match part.starts_with(['\\', '/']) {
            true => part
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\''))
                .unwrap_or(part.len()),
            false => 0,
        };
        let (tail, rest) = part.split_at(end);
        out.push_str(placeholder);
        out.push_str(&tail.replace('\\', "/"));
        out.push_str(rest);
    }
    out
}
