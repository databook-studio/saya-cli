//! Replaces a run's own folder in recorded text, however the platform spells it.

use std::path::Path;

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
