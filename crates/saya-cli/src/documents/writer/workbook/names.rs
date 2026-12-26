//! The names of sheets and columns.

/// The most letters Excel takes in the name of a sheet.
const MAX_NAME: usize = 31;

/// Whether Excel takes these names. It opens a file with one it does not take
/// as a damaged one.
pub(super) fn check<'n>(names: impl Iterator<Item = &'n str>) -> Result<(), String> {
    let mut seen: Vec<String> = Vec::new();
    for name in names {
        let wrong = |why: &str| Err(format!("the sheet name \"{name}\" cannot be used: {why}"));
        if name.is_empty() {
            return wrong("it is empty");
        }
        if name.encode_utf16().count() > MAX_NAME {
            return wrong("Excel takes 31 letters at most");
        }
        let odd = |c: char| matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\') || c.is_control();
        if name.contains(odd) {
            return wrong("Excel takes none of [ ] : * ? / \\ in one");
        }
        if name.starts_with('\'') || name.ends_with('\'') {
            return wrong("it starts or ends with '");
        }
        let lower = name.to_lowercase();
        if lower == "history" {
            return wrong("Excel keeps it for itself");
        }
        if seen.contains(&lower) {
            return wrong("another sheet has it, and capitals do not count");
        }
        seen.push(lower);
    }
    Ok(())
}

/// The letters of a column, from 0.
fn column(at: usize) -> String {
    let mut name = Vec::new();
    let mut left = at + 1;
    while left > 0 {
        left -= 1;
        name.push(char::from(b'A' + u8::try_from(left % 26).unwrap_or(0)));
        left /= 26;
    }
    name.iter().rev().collect()
}

/// The address of a cell, from 0.
pub(super) fn address(row: usize, at: usize) -> String {
    format!("{}{}", column(at), row + 1)
}
