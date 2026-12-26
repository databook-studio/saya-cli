//! A formula before it is written: one that a program would call damage, or
//! that reaches out of the workbook, is refused with the reason.

/// The longest formula the format takes.
const MAX_LETTERS: usize = 8_192;

/// Functions that fetch from an address, ask another program, or run one.
const REACHING: [&str; 9] = [
    "WEBSERVICE",
    "FILTERXML",
    "RTD",
    "CALL",
    "REGISTER",
    "REGISTER.ID",
    "EXEC",
    "IMAGE",
    "DDE",
];

/// Functions whose result fills cells beside their own, which need more in
/// the file than a formula.
const SPILLING: [&str; 13] = [
    "FILTER",
    "SORT",
    "SORTBY",
    "UNIQUE",
    "SEQUENCE",
    "RANDARRAY",
    "TEXTSPLIT",
    "VSTACK",
    "HSTACK",
    "TOROW",
    "TOCOL",
    "LAMBDA",
    "LET",
];

/// Functions the format knows by a longer name.
const LATER: [&str; 41] = [
    "XLOOKUP",
    "XMATCH",
    "IFS",
    "SWITCH",
    "MAXIFS",
    "MINIFS",
    "CONCAT",
    "TEXTJOIN",
    "IFNA",
    "DAYS",
    "ISOWEEKNUM",
    "XOR",
    "NUMBERVALUE",
    "FORMULATEXT",
    "UNICODE",
    "UNICHAR",
    "TEXTBEFORE",
    "TEXTAFTER",
    "ISFORMULA",
    "SHEET",
    "SHEETS",
    "STDEV.S",
    "STDEV.P",
    "VAR.S",
    "VAR.P",
    "PERCENTILE.INC",
    "PERCENTILE.EXC",
    "QUARTILE.INC",
    "QUARTILE.EXC",
    "RANK.EQ",
    "RANK.AVG",
    "MODE.SNGL",
    "NORM.DIST",
    "NORM.INV",
    "NORM.S.DIST",
    "NORM.S.INV",
    "T.TEST",
    "CEILING.MATH",
    "FLOOR.MATH",
    "FORECAST.LINEAR",
    "COVARIANCE.P",
];

pub(super) fn checked(formula: &str, sheets: &[&str]) -> Result<String, String> {
    let formula = formula.trim();
    if formula.is_empty() || formula.chars().count() > MAX_LETTERS {
        return Err("a formula has between 1 and 8,192 letters".to_owned());
    }
    let mut out = String::new();
    let mut open = 0usize;
    let mut last = ' ';
    let mut rest = formula;
    while let Some(letter) = rest.chars().next() {
        let length = match letter {
            '"' => quoted(rest, '"').ok_or("a text in the formula has no end")?,
            '\'' => {
                let length = quoted(rest, '\'').ok_or("a name in the formula has no end")?;
                let name = rest[1..length - 1].replace("''", "'");
                if !rest[length..].starts_with('!') {
                    return Err("a name in ' ' is a sheet, and `!` follows it".to_owned());
                }
                sheet(&name, sheets)?;
                length
            }
            letter if letter.is_alphabetic() || matches!(letter, '_' | '\\') => {
                let word = word(rest);
                let after = &rest[word.len()..];
                if after.starts_with('!') {
                    sheet(word, sheets)?;
                } else if after.starts_with('(') {
                    out.push_str(function(word)?);
                }
                word.len()
            }
            '(' => {
                open += 1;
                1
            }
            ')' => {
                open = open
                    .checked_sub(1)
                    .ok_or("a ) in the formula closes nothing")?;
                1
            }
            '[' | ']' | '|' => {
                return Err(
                    "the formula reaches out of this workbook, or names a table: neither is made"
                        .to_owned(),
                );
            }
            ';' => return Err("`,` goes between the values of a function, not `;`".to_owned()),
            letter => letter.len_utf8(),
        };
        out.push_str(&rest[..length]);
        last = rest[..length].chars().next_back().unwrap_or(' ');
        rest = &rest[length..];
    }
    if open > 0 {
        return Err("a ( in the formula is not closed".to_owned());
    }
    if matches!(
        last,
        '+' | '-' | '*' | '/' | '^' | '&' | '=' | '<' | '>' | ',' | ':' | '!'
    ) {
        return Err("the formula ends in the middle".to_owned());
    }
    Ok(out)
}

/// The length of a text in quotes. A quote said twice is a letter of it.
fn quoted(rest: &str, quote: char) -> Option<usize> {
    let mut letters = rest.char_indices().skip(1).peekable();
    while let Some((at, letter)) = letters.next() {
        if letter == quote {
            match letters.peek() {
                Some((_, next)) if *next == quote => {
                    letters.next();
                }
                _ => return Some(at + 1),
            }
        }
    }
    None
}

fn word(rest: &str) -> &str {
    let end = rest.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | '\\')));
    &rest[..end.unwrap_or(rest.len())]
}

fn sheet(name: &str, sheets: &[&str]) -> Result<(), String> {
    let known = sheets
        .iter()
        .any(|sheet| sheet.to_lowercase() == name.to_lowercase());
    if known {
        Ok(())
    } else {
        Err(format!(
            "the formula names a sheet that is not here: {name}"
        ))
    }
}

/// What goes before the name of a function in the file.
fn function(name: &str) -> Result<&'static str, String> {
    let upper = name.to_uppercase();
    if REACHING.contains(&upper.as_str()) {
        return Err(format!(
            "{upper} reaches out of the workbook and is not written"
        ));
    }
    if SPILLING.contains(&upper.as_str()) {
        return Err(format!(
            "{upper} cannot be written yet: its result can fill more than one cell"
        ));
    }
    Ok(if LATER.contains(&upper.as_str()) {
        "_xlfn."
    } else {
        ""
    })
}

#[cfg(test)]
mod tests {
    use super::checked;

    #[test]
    fn a_whole_formula_is_kept_and_newer_functions_get_their_long_name() {
        for (typed, written) in [
            ("SUM(A1:A3)*2", "SUM(A1:A3)*2"),
            (
                "IF(A1>1,\"a;[b]|\"\"c\",'My ''x'''!B2)",
                "IF(A1>1,\"a;[b]|\"\"c\",'My ''x'''!B2)",
            ),
            (
                "xlookup(A1,Costs!A:A,Costs!B:B)",
                "_xlfn.xlookup(A1,Costs!A:A,Costs!B:B)",
            ),
            ("STDEV.S(A1:A9)+$B$1%", "_xlfn.STDEV.S(A1:A9)+$B$1%"),
            (
                "HYPERLINK(\"https://a.example\",\"x\")",
                "HYPERLINK(\"https://a.example\",\"x\")",
            ),
        ] {
            assert_eq!(checked(typed, &["costs", "My 'x'"]).unwrap(), written);
        }
    }

    #[test]
    fn one_that_is_damage_or_reaches_out_is_refused() {
        for (typed, why) in [
            ("", "between 1"),
            ("SUM(A1", "not closed"),
            ("SUM(A1))", "closes nothing"),
            ("\"open", "no end"),
            ("SUM(A1;A2)", "`,` goes between"),
            ("A1+", "ends in the middle"),
            ("[book.xlsx]S!A1", "out of this workbook"),
            ("'[/tmp/b.xlsx]S'!A1", "not here"),
            ("'\\\\host\\x'!A1", "not here"),
            ("cmd|'/C calc'!A0", "out of this workbook"),
            ("WebService(\"http://a.example\")", "WEBSERVICE reaches out"),
            ("Other!A1", "not here: Other"),
            ("UNIQUE(A1:A9)", "cannot be written yet"),
        ] {
            let said = checked(typed, &["S"]).unwrap_err();
            assert!(said.contains(why), "{typed}: {said}");
        }
    }
}
