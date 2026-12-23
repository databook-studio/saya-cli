//! Whether something typed sounds meant to last. The tool is offered once it
//! has, so other sessions carry none of its bytes.

/// Cues wherever they stand.
const ANYWHERE: &[&str] = &[
    "always",
    "never",
    "remember",
    "prefer",
    "from now on",
    "going forward",
    "in future",
    "in the future",
    "by default",
    "every time",
    "each time",
    "whenever",
    "instead",
    "don't",
    "dont",
    "do not",
    "stop",
    "we use",
    "i use",
    "i like",
    "please use",
];

/// Cues only where a sentence or line opens with them: inside one they are
/// ordinary words of a task.
const OPENING: &[&str] = &[
    "use",
    "keep",
    "every",
    "make sure",
    "favour",
    "favor",
    "call me",
    "i want",
    "i'd rather",
];

/// Politeness and joining words an opening may follow.
const LEADING: &[&str] = &["please", "also", "and"];

pub(super) fn cued(text: &str) -> bool {
    let text = text.to_lowercase().replace('\u{2019}', "'");
    let line = words(&text).join(" ");
    let line = format!(" {line} ");
    // "How do I use this?" asks; it states nothing.
    let line = line
        .replace(" do i use ", " ")
        .replace(" should i use ", " ");
    ANYWHERE
        .iter()
        .any(|cue| line.contains(&format!(" {cue} ")))
        || sentences(&text).any(opens)
}

fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
        .collect()
}

/// Split at line ends, and at a full stop or the like that ends a word.
fn sentences(text: &str) -> impl Iterator<Item = &str> {
    text.split(['\n', '\u{3002}', '\u{ff01}', '\u{ff1f}'])
        .flat_map(|line| line.split(". "))
        .flat_map(|part| part.split("! "))
        .flat_map(|part| part.split("? "))
        .flat_map(|part| part.split("; "))
}

fn opens(sentence: &str) -> bool {
    let mut words = words(sentence);
    while words.first().is_some_and(|first| LEADING.contains(first)) {
        words.remove(0);
    }
    let opening = format!("{} ", words.join(" "));
    OPENING
        .iter()
        .any(|cue| opening.starts_with(&format!("{cue} ")))
}
