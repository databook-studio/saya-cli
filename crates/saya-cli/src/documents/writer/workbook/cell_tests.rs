//! What the text of a cell is taken for.

use super::*;

fn number(text: &str) -> Option<(String, String)> {
    match Value::of(text) {
        Value::Number(value, look, _) => Some((value, look.code)),
        _ => None,
    }
}

#[test]
fn a_number_is_one_only_where_nothing_is_lost_by_it() {
    for (text, value, code) in [
        ("12", "12", ""),
        ("-3.75", "-3.75", ""),
        ("1.50", "1.50", "0.00"),
        ("1,234,567.8", "1234567.8", "#,##0.0"),
        ("12.5%", "0.125", "0.0%"),
        ("-7%", "-0.07", "0%"),
        ("250%", "2.50", "0%"),
        ("$1,234.50", "1234.50", "\"$\"#,##0.00"),
        ("€99", "99", "\"€\"#,##0"),
        ("0.5", "0.5", ""),
        ("2026-03-04", "46085", "yyyy-mm-dd"),
        ("2026-03-04 18:00", "46085.7500000000", "yyyy-mm-dd hh:mm"),
        ("1900-03-01", "61", "yyyy-mm-dd"),
    ] {
        assert_eq!(
            number(text),
            Some((value.to_owned(), code.to_owned())),
            "{text}"
        );
    }
    for text in [
        "007",
        "1234567890123456",
        "1e5",
        "1,23",
        "12,3456",
        "1.",
        ".5",
        "--1",
        "1 000",
        "3/4/2026",
        "2026-02-30",
        "1900-02-28",
        "2026-3-4",
        "+1",
        "١٢",
        "=1",
        "%",
        "$",
        "",
        "-",
        "1.2.3",
        "NaN",
        "infinity",
        "'5",
    ] {
        assert_eq!(number(text), None, "{text}");
    }
}

#[test]
fn text_is_kept_letter_by_letter() {
    let text = |typed: &str| match Value::of(typed) {
        Value::Text { text, bold } => (text, bold),
        other => panic!("{typed}: {other:?}"),
    };
    assert_eq!(text("'007"), ("007".into(), false));
    assert_eq!(text("**Total**"), ("Total".into(), true));
    assert_eq!(text("2**3**4"), ("2**3**4".into(), false));
    assert_eq!(text("a<br>b"), ("a\nb".into(), false));
    assert_eq!(kept("_x000D_ max_x _x"), "_x005F_x000D_ max_x _x");
}
