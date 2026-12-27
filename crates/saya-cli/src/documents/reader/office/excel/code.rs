//! What a format code asks for: a date, a share of a hundred, an amount of
//! money. A code that is not understood is no reason to guess: the number is
//! then given as it is saved.

/// How a number is shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) enum Format {
    /// As it is saved.
    #[default]
    General,
    When(When),
    /// For positive numbers, negative ones and nothing, as many as are stated.
    Amount(Vec<Amount>),
}

/// The parts of a moment that are shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct When {
    pub day: bool,
    pub time: bool,
    /// Hours that go on past a day: a length of time.
    pub elapsed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Amount {
    pub before: String,
    pub after: String,
    /// The fewest digits before the point.
    pub whole: usize,
    /// The fewest and the most after it.
    pub least: usize,
    pub most: usize,
    pub grouped: bool,
    /// How many places the point moves before it is shown.
    pub moved: i32,
    /// Written with a power of ten.
    pub power: bool,
    /// It holds no place for a digit: only its own words are shown.
    pub silent: bool,
}

/// The codes that are known by number and are not in the file.
pub(super) fn built_in(number: u32) -> Format {
    let code = match number {
        1 => "0",
        2 | 39 | 40 | 43 | 44 => "#,##0.00",
        3 | 37 | 38 | 41 | 42 => "#,##0",
        4 => "#,##0.00",
        9 => "0%",
        10 => "0.00%",
        11 | 48 => "0.00E+00",
        14..=17 | 27..=31 | 34..=36 | 50..=54 | 57 | 58 => "yyyy-mm-dd",
        18..=21 | 32 | 33 | 45 | 47 | 55 | 56 => "h:mm",
        22 => "yyyy-mm-dd h:mm",
        46 => "[h]:mm",
        _ => return Format::General,
    };
    parse(code)
}

/// One sign of a code, once quotes, escapes and brackets are told apart.
enum Sign {
    Words(String),
    Bracket(String),
    Plain(char),
}

pub(super) fn parse(code: &str) -> Format {
    let mut sections: Vec<Vec<Sign>> = vec![Vec::new()];
    let mut letters = code.chars();
    while let Some(letter) = letters.next() {
        let sign = match letter {
            ';' => {
                sections.push(Vec::new());
                continue;
            }
            '"' => Sign::Words(letters.by_ref().take_while(|c| *c != '"').collect()),
            '\\' => Sign::Words(letters.next().into_iter().collect()),
            // Room as wide as the next letter, or filled with it.
            '_' | '*' => {
                letters.next();
                continue;
            }
            '[' => Sign::Bracket(letters.by_ref().take_while(|c| *c != ']').collect()),
            letter => Sign::Plain(letter),
        };
        if let Some(section) = sections.last_mut() {
            section.push(sign);
        }
    }
    let when = when(&sections[0]);
    if when != When::default() {
        return Format::When(when);
    }
    let amounts: Option<Vec<Amount>> = sections.iter().take(3).map(|one| amount(one)).collect();
    amounts.map_or(Format::General, Format::Amount)
}

fn when(section: &[Sign]) -> When {
    let mut when = When::default();
    let mut months = false;
    let plain: String = (section.iter())
        .filter_map(|sign| match sign {
            Sign::Plain(letter) => Some(letter.to_ascii_lowercase()),
            _ => None,
        })
        .collect();
    if plain.contains("general") {
        return when;
    }
    // `AM/PM` and `A/P` go with hours, and an `e` after a digit is a power.
    let digits = plain.contains(['0', '#', '?']);
    for letter in plain.chars() {
        match letter {
            'y' | 'd' => when.day = true,
            'e' | 'g' | 'b' if !digits => when.day = true,
            'h' | 's' => when.time = true,
            'm' => months = true,
            _ => {}
        }
    }
    for sign in section {
        if let Sign::Bracket(inside) = sign
            && !inside.is_empty()
            && (inside.chars()).all(|c| matches!(c, 'h' | 'H' | 'm' | 'M' | 's' | 'S'))
        {
            when.time = true;
            when.elapsed = true;
        }
    }
    when.day |= months && !when.time;
    when
}

/// `None` for a code with words between its digits, a fraction, a condition,
/// or anything else that would have to be guessed.
fn amount(section: &[Sign]) -> Option<Amount> {
    let mut amount = Amount {
        silent: true,
        ..Amount::default()
    };
    let (mut point, mut ended, mut commas) = (false, false, 0);
    for sign in section {
        let words = match sign {
            Sign::Words(words) => words.clone(),
            Sign::Bracket(inside) => match inside.strip_prefix('$') {
                Some(money) => money.split('-').next().unwrap_or_default().to_owned(),
                None if inside.starts_with(['<', '>', '=']) => return None,
                // A colour.
                None => continue,
            },
            // The digits of the power itself.
            Sign::Plain('+' | '-' | '0' | '#' | '?') if amount.power && amount.after.is_empty() => {
                continue;
            }
            Sign::Plain(letter @ ('0' | '#' | '?')) => {
                if ended {
                    return None;
                }
                amount.silent = false;
                amount.grouped |= commas > 0 && !point;
                commas = 0;
                match (point, *letter == '0') {
                    (false, true) => amount.whole += 1,
                    (false, false) => {}
                    (true, must) => {
                        amount.most += 1;
                        if must {
                            amount.least = amount.most;
                        }
                    }
                }
                continue;
            }
            Sign::Plain('.') if !point && !ended => {
                point = true;
                continue;
            }
            Sign::Plain(',') if !amount.silent => {
                commas += 1;
                continue;
            }
            Sign::Plain('E' | 'e') if !amount.silent && !amount.power => {
                amount.power = true;
                ended = true;
                continue;
            }
            Sign::Plain('%') => {
                amount.moved += 2;
                "%".to_owned()
            }
            Sign::Plain('@' | '/') => return None,
            Sign::Plain(letter) if letter.is_alphabetic() && letter.is_ascii() => return None,
            Sign::Plain(letter) => letter.to_string(),
        };
        if amount.silent {
            amount.before.push_str(&words);
        } else {
            ended = true;
            amount.after.push_str(&words);
        }
    }
    // Commas after the last digit make it thousands, or millions.
    amount.moved -= 3 * commas;
    Some(amount)
}
