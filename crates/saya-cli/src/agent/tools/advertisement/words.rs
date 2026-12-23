//! Reading a message for a request for helpers.
//!
//! Two pure steps. [`own_words`] drops what a message carries for the person —
//! `!` command notes, attached files, editor buffers, `@path` mentions — since
//! that is data, not a request. [`asks_for_people`] then reads for "workers",
//! "agents", "teammates" or "a team", which count only when a request verb or a
//! count stands shortly before them: the same words name ordinary code.

/// The markers the engine writes around a `!` command note ahead of a message.
const NOTE_OPEN: &str = "<<<CONTEXT_BLOCK_BEGIN>>>";
const NOTE_CLOSE: &str = "<<<CONTEXT_BLOCK_END>>>";

/// How many words before a noun its verb or count may stand.
const REACH: usize = 4;

const VERBS: [&str; 7] = ["use", "start", "spawn", "launch", "run", "create", "assign"];
const COUNTS: [&str; 11] = [
    "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "several", "multiple",
];

/// What the person typed: the message without its leading command notes, cut at
/// the first attached block, without `@path` mentions.
pub(super) fn own_words(message: &str) -> String {
    let mut typed = message.trim_start();
    while typed.starts_with(NOTE_OPEN) {
        let Some(end) = typed.find(NOTE_CLOSE) else {
            break;
        };
        typed = typed[end + NOTE_CLOSE.len()..].trim_start();
    }
    typed
        .lines()
        .take_while(|line| !(line.starts_with("--- ") && line.ends_with(" ---")))
        .map(|line| {
            line.split_whitespace()
                .filter(|word| !word.starts_with('@'))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether the text asks for workers, agents, teammates or a team.
pub(super) fn asks_for_people(text: &str) -> bool {
    text.to_ascii_lowercase().lines().any(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        words
            .split_inclusive(|word| word.ends_with(['.', '!', '?', ';']))
            .any(|clause| {
                let bare: Vec<&str> = clause
                    .iter()
                    .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
                    .filter(|word| !word.is_empty())
                    .collect();
                clause_asks(&bare)
            })
    })
}

fn clause_asks(words: &[&str]) -> bool {
    let at = |index: usize| words.get(index).copied();
    let before = |index: usize| index.checked_sub(1).and_then(at);
    (0..words.len()).any(|noun| {
        let near = noun.saturating_sub(REACH)..noun;
        match words[noun] {
            // "web worker" and "user agent" are names of other things.
            "worker" | "workers" | "agent" | "agents" | "teammate" | "teammates" => {
                !matches!(before(noun), Some("web" | "user" | "service"))
                    && near.clone().any(|index| {
                        let word = words[index];
                        COUNTS.contains(&word)
                            || word.chars().all(|c| c.is_ascii_digit())
                            || (matches!(word, "between" | "across")
                                && words[..index].contains(&"split"))
                            || requests(words, index, noun)
                    })
            }
            // "a team" or "team of", and not "a team page".
            "team" => {
                (before(noun) == Some("a") || at(noun + 1) == Some("of"))
                    && matches!(at(noun + 1), None | Some("of" | "to" | "for" | "and"))
                    && near.clone().any(|index| {
                        requests(words, index, noun)
                            || (words[index] == "set" && at(index + 1) == Some("up"))
                    })
            }
            _ => false,
        }
    })
}

/// Whether the word at `verb` is a request verb whose object is the noun: not
/// itself a noun ("the run worker"), and not about one that exists ("use the
/// agent field").
fn requests(words: &[&str], verb: usize, noun: usize) -> bool {
    VERBS.contains(&words[verb])
        && !verb.checked_sub(1).is_some_and(|previous| {
            matches!(
                words[previous],
                "the" | "a" | "an" | "this" | "that" | "our" | "my"
            )
        })
        && !words[verb + 1..noun]
            .iter()
            .any(|word| matches!(*word, "the" | "its" | "our" | "my" | "their"))
}
