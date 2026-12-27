//! Results that are sure, and the ones that are left to the program.

use super::*;

/// The result of `formula` in D1 beside 2, 3 and "x", with a second sheet.
fn result(formula: &str) -> Option<Held> {
    let text = |text: &str| Held::Text(text.into());
    let sheets = vec![
        vec![
            vec![
                Held::Number(2.0),
                Held::Number(3.0),
                text("x"),
                Held::Formula(formula.into()),
            ],
            vec![Held::Empty, Held::Truth(true), Held::Error("#N/A")],
            vec![Held::Number(0.1), Held::Number(0.2), Held::Number(0.3)],
        ],
        vec![vec![Held::Number(40.0), Held::Formula("A1*2".into())]],
    ];
    results(&sheets, &["Costs", "Year 'one'"]).remove(&(0, 0, 3))
}

#[test]
fn a_sure_result_is_given() {
    for (formula, value) in [
        ("A1+B1*2", 8.0),
        ("(A1+B1)*2", 10.0),
        ("-A1^2", 4.0),
        ("0-A1^2", -4.0),
        ("2^3^2", 64.0),
        ("2^-1", 0.5),
        ("50%+1", 1.5),
        ("$A$1/4", 0.5),
        ("A2", 0.0),
        ("Z99+1", 1.0),
        ("B2+1", 2.0),
        ("'Year ''one'''!B1+costs!a1", 82.0),
        ("SUM(A1:B1,5)", 10.0),
        ("SUM(B1:A1)", 5.0),
        ("SUM(A1:C1)", 5.0),
        ("SUM(A2:B2)", 0.0),
        ("AVERAGE(A1:B1)", 2.5),
        ("MIN(A1:B1,1)", 1.0),
        ("MAX(A2)", 0.0),
        ("COUNT(A1:C2)", 2.0),
        ("COUNTA(A1:C2)", 5.0),
        ("ROUND(2.675,2)", 2.68),
        ("ROUND(-1234.5,-2)", -1200.0),
        ("ROUND(0.5,0)", 1.0),
        ("IF(A1>1,A1*10,0)", 20.0),
        ("IF(A2=0,7,1)", 7.0),
        ("IF(B1=0,1,A1/B1)*3", 2.0),
        (" SUM( A1 , B1 ) ", 5.0),
    ] {
        assert_eq!(result(formula), Some(Held::Number(value)), "{formula}");
    }
    for (formula, truth) in [
        ("A1=2", true),
        ("A1<>B1", true),
        ("A1>=B1", false),
        ("C1=\"X\"", true),
        ("C1=1", false),
        ("A2=\"\"", true),
        ("IF(A1=1,1)", false),
    ] {
        assert_eq!(result(formula), Some(Held::Truth(truth)), "{formula}");
    }
    let over = result("IF(A1>1,\"over \"\"it\"\"\",\"\")");
    assert_eq!(over, Some(Held::Text("over \"it\"".into())));
}

#[test]
fn an_error_is_the_error_it_is() {
    for (formula, name) in [
        ("A1/0", "#DIV/0!"),
        ("A1/A2", "#DIV/0!"),
        ("AVERAGE(A2)", "#DIV/0!"),
        ("SUM(A1:C2)", "#N/A"),
        ("C2+1", "#N/A"),
        ("0^0", "#NUM!"),
        ("10^400", "#NUM!"),
    ] {
        assert_eq!(result(formula), Some(Held::Error(name)), "{formula}");
    }
}

#[test]
fn what_is_in_doubt_has_no_result() {
    for formula in [
        "C1+1",
        "SUM(\"3\",1)",
        "A1:B1",
        "A1:B1*2",
        "VLOOKUP(1,A1:B1,2)",
        "SUM(A:A)",
        "A1&\"x\"",
        "SUM(A1,,B1)",
        "C1>\"a\"",
        "A1<C1",
        "A1 B1",
        "D1",
        "D1+1",
        "SUM(A1:D1)",
        "IF(A1>1,1,D1)",
        "A3+B3-C3",
        "A3+B3=C3",
        "SUM(A3:B3,-C3)",
        "1E5",
        "Rate*2",
        "ROUND(1,1.5)",
        "(-8)^(1/3)",
        "Other!A1",
        "A0",
        "XFE1",
        "IF(\"x\",1,2)",
        "SUM()",
        "A1..B1",
        "LOG10(A1)",
        "",
    ] {
        assert_eq!(result(formula), None, "{formula}");
    }
}

fn column(formulas: impl Iterator<Item = String>) -> Sheets {
    vec![
        formulas
            .map(|formula| vec![Held::Formula(formula)])
            .collect(),
    ]
}

#[test]
fn circles_and_long_chains_end() {
    let circle = column((1..=3).map(|n| format!("A{}", n % 3 + 1)));
    assert!(results(&circle, &["S"]).is_empty());
    // A total that runs down a sheet is worked out from its top.
    let down = column((0..5_000).map(|n| {
        if n == 0 {
            "1".into()
        } else {
            format!("A{n}+1")
        }
    }));
    let found = results(&down, &["S"]);
    assert_eq!(found[&(0, 4_999, 0)], Held::Number(5_000.0));
    // One that runs up can lead too deep: what is found is right, and the rest
    // is left.
    let up = column((1..=5_000).map(|n| {
        if n == 5_000 {
            "1".into()
        } else {
            format!("A{}+1", n + 1)
        }
    }));
    for ((_, row, _), held) in results(&up, &["S"]) {
        assert_eq!(held, Held::Number((5_000 - row) as f64));
    }
    let deep = column([format!("{}1{}", "(".repeat(4_000), ")".repeat(4_000))].into_iter());
    assert!(results(&deep, &["S"]).is_empty());
}

#[test]
fn work_without_end_is_given_up() {
    let started = std::time::Instant::now();
    let wide = column((0..3_000).map(|_| "SUM(B1:C3000)+COUNTA(B1:Z9999)".to_owned()));
    let mut wide = wide;
    for row in &mut wide[0] {
        row.extend([Held::Number(1.0), Held::Number(1.0)]);
    }
    let found = results(&wide, &["S"]);
    assert!(!found.is_empty() && found.len() < 3_000);
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
}

proptest::proptest! {
    #[test]
    fn any_formula_ends(formula in "[A-D1-3SUMIF(),:+*/^%=<>\"' .!$-]{0,40}") {
        let _ = result(&formula);
    }
}
