//! The ordering of the `@` list: filter, rank, grouping and the shown bound.

use super::{MAX_SHOWN, MentionKind, rank};

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn texts(rows: &[super::MentionRow]) -> Vec<&str> {
    rows.iter().map(|row| row.text.as_str()).collect()
}

/// The fragment is a substring of the relative path, whatever the case.
#[test]
fn a_fragment_filters_on_the_relative_path() {
    let files = names(&["docs/readme.md", "src/lib.rs", "src/Main.rs"]);
    assert_eq!(texts(&rank(&[], &files, "main", 10)), vec!["src/Main.rs"]);
    assert_eq!(texts(&rank(&[], &files, "c/l", 10)), vec!["src/lib.rs"]);
    assert!(rank(&[], &files, "zzz", 10).is_empty());
}

/// A match that starts a path segment outranks one inside a word.
#[test]
fn a_segment_match_ranks_before_a_mid_word_match() {
    let files = names(&["src/domain.rs", "src/main.rs", "a/b/main_loop.rs"]);
    let rows = rank(&[], &files, "main", 10);
    assert_eq!(
        texts(&rows),
        vec!["src/main.rs", "a/b/main_loop.rs", "src/domain.rs"],
        "both segment starts first; 'domain' has it mid-word and is last"
    );
    let rows = rank(&[], &files, "ain", 10);
    assert_eq!(rows.len(), 3, "mid-word matches are still offered");
    let rows = rank(&[], &names(&["src/domain.rs", "src/ain.rs"]), "ain", 10);
    assert_eq!(texts(&rows), vec!["src/ain.rs", "src/domain.rs"]);
}

/// Tables stay in the list, grouped ahead of the files, each row says which.
#[test]
fn tables_and_files_are_listed_together_and_labelled() {
    let rows = rank(
        &names(&["orders", "customers"]),
        &names(&["src/orders.rs", "README.md"]),
        "order",
        10,
    );
    assert_eq!(texts(&rows), vec!["orders", "src/orders.rs"]);
    assert_eq!(rows[0].kind, MentionKind::Table);
    assert_eq!(rows[1].kind, MentionKind::File);
    let all = rank(&names(&["t"]), &names(&["f"]), "", 10);
    assert_eq!(
        all.iter().map(|row| row.kind).collect::<Vec<_>>(),
        vec![MentionKind::Table, MentionKind::File],
        "an empty fragment offers both groups, tables first"
    );
}

/// The list shows at most the bound it is given, however many match.
#[test]
fn the_shown_rows_are_bounded() {
    let files: Vec<String> = (0..MAX_SHOWN + 50)
        .map(|n| format!("f/{n:04}.rs"))
        .collect();
    assert_eq!(rank(&[], &files, "", MAX_SHOWN).len(), MAX_SHOWN);
    assert_eq!(MAX_SHOWN, 200);
    assert_eq!(rank(&[], &files, "", 5).len(), 5);
}
