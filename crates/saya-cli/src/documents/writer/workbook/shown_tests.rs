//! What a formula is shown as beside money, shares, days and plain numbers.

use super::super::evaluate::results;
use super::*;

/// The code of `formula` in F1, beside $10.00, $4, 25%, a day and 3.
fn code(formula: &str) -> String {
    let (formula, look) = stated(formula).unwrap();
    let mut row: Vec<Value> = ["$10.00", "$4", "25%", "2026-03-04", "3"]
        .map(Value::of)
        .into();
    row.push(Value::Formula(formula.to_owned(), look));
    let tables = vec![vec![row, vec![Value::of("$1,000"), Value::of("word")]]];
    let held: Vec<Vec<Vec<Held>>> = (tables.iter())
        .map(|rows| {
            rows.iter()
                .map(|row| row.iter().map(Value::held).collect())
                .collect()
        })
        .collect();
    let result = results(&held, &["S"]).remove(&(0, 0, 5));
    let look = Shown::new(&tables, &["S"]).look((0, 0, 5), result.as_ref());
    look.code().to_owned()
}

#[test]
fn a_formula_is_shown_as_what_it_rests_on() {
    const MONEY: &str = "\"$\"#,##0.00";
    for (formula, expected) in [
        ("A1*E1", MONEY),
        ("E1*A1", MONEY),
        ("A1*C1", MONEY),
        ("A1/E1", MONEY),
        ("A1+B1", MONEY),
        ("SUM(A1:B2)", MONEY),
        ("B1*2", "\"$\"#,##0"),
        ("B1/3", "\"$\"#,##0.00"),
        ("ROUND(A1/3,2)", MONEY),
        ("IF(E1>1,A1,0)", MONEY),
        ("MAX(C1,10%)", "0%"),
        ("C1/2", "0.0%"),
        ("D1+30", "yyyy-mm-dd"),
        ("MIN(D1:D2)", "yyyy-mm-dd"),
        ("D1-D1", ""),
        ("A1/B1", "0.00"),
        ("A1*(1+C1)", MONEY),
        ("E1*2", ""),
        ("E1/2", "0.00"),
        ("COUNT(A1:E1)", ""),
        ("A1*B1", ""),
        ("SUM(A1:E1)", "0.00"),
        ("A1>B1", ""),
        ("A1/0", ""),
        ("\"x\"", ""),
        ("TODAY()", "yyyy-mm-dd"),
        ("COUNTIF(A1:E1,3)", ""),
        ("VLOOKUP(1,A1:E1,2)", "0.00"),
        ("F1+A1", "0.00"),
        // As it is stated.
        ("A1/B1 {0.0%}", "0.0%"),
        ("A1/B1{%}", "0.0%"),
        ("E1 {$}", "\"$\"#,##0.00"),
        ("E1 {€#,##0}", "\"€\"#,##0"),
        ("E1 {yyyy-mm-dd}", "yyyy-mm-dd"),
    ] {
        assert_eq!(code(formula), expected, "{formula}");
    }
}

#[test]
fn a_format_that_is_not_known_is_refused_and_braces_of_values_are_kept() {
    for wrong in [
        "A1 {red}",
        "A1 {0.0\"x\"}",
        "A1 {}",
        "A1 {[Red]0}",
        "A1 {0;0}",
    ] {
        assert!(
            stated(wrong).unwrap_err().contains("is not known"),
            "{wrong}"
        );
    }
    for kept in ["SUM({1,2})", "A1", "={1,2}", "{1,2}"] {
        assert_eq!(stated(kept).unwrap(), (kept, None));
    }
}

#[test]
fn a_circle_and_a_long_chain_end() {
    let chain = |next: &dyn Fn(usize) -> usize| {
        let row = |n: usize| vec![Value::Formula(format!("A{}+1", next(n) + 1), None)];
        vec![(0..3_000).map(row).collect::<Vec<_>>()]
    };
    for tables in [chain(&|n| (n + 1) % 3_000), chain(&|n| n)] {
        let mut shown = Shown::new(&tables, &["S"]);
        assert_eq!(shown.look((0, 0, 0), None).code(), "0.00");
    }
}
