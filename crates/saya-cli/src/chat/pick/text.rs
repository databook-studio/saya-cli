//! The list as numbered text, for the surface with no pane.

use super::PickList;

/// The most rows the text form prints; the rest are counted, never printed.
pub(crate) const TEXT_ROWS: usize = 50;

/// The list as the line front prints it: a heading, up to [`TEXT_ROWS`]
/// numbered rows with the current one starred, the list's one note, and how to
/// choose.
pub(crate) fn text(list: &PickList) -> String {
    let mut out = format!("{}:", list.kind.title());
    for (index, entry) in list.entries.iter().take(TEXT_ROWS).enumerate() {
        let mark = if entry.current { '*' } else { ' ' };
        out.push_str(&format!(
            "\n {mark}{:>2}. {} — {}",
            index + 1,
            entry.value,
            entry.detail
        ));
    }
    let hidden = list.entries.len().saturating_sub(TEXT_ROWS);
    if hidden > 0 {
        out.push_str(&format!("\n    … {hidden} more"));
    }
    if let Some(note) = &list.note {
        out.push_str(&format!("\n{note}"));
    }
    let word = match list.kind {
        super::PickKind::Model => "model",
        super::PickKind::Provider => "provider",
    };
    out.push_str(&format!("\nChoose one with `/{word} <name>`."));
    out
}
