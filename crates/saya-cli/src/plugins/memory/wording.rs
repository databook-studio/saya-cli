//! Whether a line to be saved is made of the user's own words, so that a
//! genuine quote cannot carry an unrelated line. Works on any script.

/// Words that say nothing about what was chosen.
const STOP: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "by", "for", "from", "here", "i", "in", "is", "it",
    "me", "my", "of", "on", "or", "our", "please", "so", "that", "the", "there", "these", "this",
    "those", "to", "us", "we", "with", "you", "your",
];

/// At least one, and 60 in 100, of `line`'s content words occur in `source`.
pub(super) fn made_of(line: &str, source: &str) -> bool {
    let source = tokens(source);
    let content: Vec<String> = tokens(line)
        .into_iter()
        .filter(|word| !STOP.contains(&word.as_str()))
        .collect();
    let found = content
        .iter()
        .filter(|word| source.iter().any(|held| same(word, held)))
        .count();
    found > 0 && found * 5 >= content.len() * 3
}

/// The most words an answer has for the line to need every one of them.
const SHORT_ANSWER: usize = 3;

/// Whether `line` holds the answer it is saved for: every word of a short one;
/// for a longer one, the line is made of the answer alone.
pub(super) fn answers(line: &str, answer: &str) -> bool {
    let words = tokens(answer);
    if words.len() > SHORT_ANSWER {
        return made_of(line, answer);
    }
    let line = tokens(line);
    words
        .iter()
        .all(|word| line.iter().any(|held| same(word, held)))
}

/// Lowercased words. A script written without spaces counts each character.
pub(super) fn tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    for c in text.to_lowercase().chars() {
        if c == '\'' || c == '\u{2019}' {
            continue;
        }
        let alone = unspaced(c);
        if !alone && !separates(c) {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            tokens.push(std::mem::take(&mut word));
        }
        if alone {
            tokens.push(c.to_string());
        }
    }
    if !word.is_empty() {
        tokens.push(word);
    }
    tokens
}

/// Thai, Lao, Myanmar, Khmer, kana and the Chinese characters.
fn unspaced(c: char) -> bool {
    matches!(c,
        '\u{0e00}'..='\u{0eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}'
        | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// Spaces and punctuation. Not "anything that is not a letter": that would cut
/// a word at the vowel marks several scripts write it with.
fn separates(c: char) -> bool {
    c.is_whitespace()
        || c.is_control()
        || c.is_ascii_punctuation()
        || matches!(c,
            '\u{a1}'..='\u{bf}' | '\u{2010}'..='\u{2bff}' | '\u{3000}'..='\u{303f}'
            | '\u{fe10}'..='\u{fe6f}' | '\u{ff01}'..='\u{ff0f}' | '\u{ff1a}'..='\u{ff20}'
            | '\u{060c}' | '\u{061b}' | '\u{061f}' | '\u{0964}' | '\u{0965}')
}

/// The same word, give or take a plural, `-s` or `-ing`.
fn same(one: &str, other: &str) -> bool {
    let other = forms(other);
    forms(one).iter().any(|form| other.contains(form))
}

fn forms(word: &str) -> Vec<String> {
    let mut forms = vec![word.to_owned()];
    for suffix in ["s", "es", "ing"] {
        let Some(base) = word.strip_suffix(suffix) else {
            continue;
        };
        if base.chars().count() < 2 {
            continue;
        }
        forms.push(base.to_owned());
        if suffix == "ing" {
            forms.push(format!("{base}e"));
            let mut end = base.chars().rev();
            if end.next() == end.next() {
                forms.push(base[..base.len() - 1].to_owned());
            }
        }
    }
    forms
}
