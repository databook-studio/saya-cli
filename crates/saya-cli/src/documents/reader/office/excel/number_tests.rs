//! Numbers as their formats show them.

use super::super::code::{built_in, parse};
use super::*;

fn show(saved: &str, code: &str) -> String {
    shown(saved, &parse(code), false)
}

#[test]
fn dates_and_times_are_written_in_one_order() {
    for (saved, code, text) in [
        ("46085", "m/d/yy", "2026-03-04"),
        ("46085.5", "dd.mm.yyyy hh:mm", "2026-03-04 12:00"),
        ("46085", "[$-407]d. mmmm yyyy", "2026-03-04"),
        ("46085", "mmm-yy", "2026-03-04"),
        // A time the format leaves out is still told.
        ("46085.75", "yyyy-mm-dd", "2026-03-04 18:00"),
        ("0.604236111111111", "h:mm AM/PM", "14:30:06"),
        ("1.104166666666667", "[h]:mm", "26:30"),
        ("1", "yyyy", "1900-01-01"),
        ("59", "d", "1900-02-28"),
        ("60", "d", "1900-02-29"),
        ("61", "d", "1900-03-01"),
        // The last second before a day is over is not the 24th hour.
        ("46084.99999999", "yyyy-mm-dd hh:mm", "2026-03-04 00:00"),
        // No day at all: as it is saved.
        ("-5", "yyyy-mm-dd", "-5"),
        ("9999999", "yyyy-mm-dd", "9999999"),
    ] {
        assert_eq!(show(saved, code), text, "{saved} as {code}");
    }
    let format = parse("yyyy-mm-dd");
    assert_eq!(shown("0", &format, true), "1904-01-01");
    assert_eq!(shown("44623", &format, true), "2026-03-04");
}

#[test]
fn a_shown_number_that_gives_up_digits_has_the_saved_one_beside_it() {
    for (saved, code, text) in [
        ("0.25", "0%", "25%"),
        ("0.12345", "0.0%", "12.3% (saved 0.12345)"),
        ("1234.5", "\"$\"#,##0.00", "$1,234.50"),
        ("1234.5", "#,##0.00\\ [$€-407]", "1,234.50 €"),
        ("-1234.5", "#,##0.00;(#,##0.00)", "(1,234.50)"),
        ("-1234.5", "#,##0.00", "-1,234.50"),
        ("0", "#,##0;-#,##0;\"none\"", "none (saved 0)"),
        ("5", ";;;", "5 (not shown by its format)"),
        ("7", "000", "007"),
        ("1234567", "#,##0,", "1,235 (saved 1234567)"),
        ("0.30000000000000004", "0.0", "0.3"),
        ("12.3456", "0.00", "12.35 (saved 12.3456)"),
        ("123456", "0.00E+00", "1.23E+05 (saved 123456)"),
        (
            "1234.5",
            "_(* #,##0.00_);_(* \\(#,##0.00\\);_(* \"-\"??_);_(@_)",
            "1,234.50",
        ),
    ] {
        assert_eq!(show(saved, code), text, "{saved} as {code}");
    }
}

#[test]
fn a_code_that_would_have_to_be_guessed_leaves_the_saved_number() {
    for code in [
        "General",
        "# ?/?",
        "[>100]0;0.00",
        "000\\-0000",
        "@",
        "",
        "\"x",
        "[",
        "\\",
    ] {
        let shown = show("5551234", code);
        assert!(shown.contains("5551234"), "{code}: {shown}");
    }
    assert_eq!(show("not a number", "0.00"), "not a number");
    assert_eq!(shown("0.5", &built_in(9), false), "50%");
    assert_eq!(shown("46085", &built_in(14), false), "2026-03-04");
    assert_eq!(shown("46085", &built_in(200), false), "46085");
}

proptest::proptest! {
    #[test]
    fn any_code_and_any_number_come_out_as_something(code in ".{0,24}", value: f64) {
        proptest::prop_assert!(!show(&value.to_string(), &code).is_empty());
    }
}
