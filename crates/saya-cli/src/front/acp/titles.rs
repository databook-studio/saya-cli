//! A chat's name: the first question until a model-written one is saved, and a
//! worker's from its task. Text only, no model call.

use saya_store::{RedactedSession, RedactedTurn};

/// The longest derived title, in characters.
const DERIVED_CHARS: usize = 80;
/// The longest written or worker title, in characters.
pub(super) const NAME_CHARS: usize = 60;

/// The title `session/list` and `session_info_update` show: the saved one, else
/// the first question.
pub(super) fn of(saved: Option<&str>, turns: &[RedactedTurn]) -> Option<String> {
    if let Some(saved) = saved {
        return Some(saved.to_owned());
    }
    derived(&turns.first()?.user)
}

/// The title a first question gives.
pub(super) fn derived(question: &str) -> Option<String> {
    let line = super::updates::one_line(question);
    let title = cut_at_word(&line, DERIVED_CHARS);
    (!title.is_empty()).then_some(title)
}

pub(super) fn of_record(record: &RedactedSession) -> Option<String> {
    of(record.title.as_deref(), &record.turns)
}

/// `line` within `max` characters, cut at a word with an ellipsis.
pub(super) fn cut_at_word(line: &str, max: usize) -> String {
    if line.chars().count() <= max {
        return line.to_owned();
    }
    let kept: String = line.chars().take(max - 1).collect();
    let next_is_space = line.chars().nth(max - 1).is_some_and(char::is_whitespace);
    let kept = match kept.rfind(char::is_whitespace) {
        Some(at) if !next_is_space && at >= kept.len() / 2 => &kept[..at],
        _ => &kept,
    };
    format!("{}…", kept.trim_end())
}

/// A short name for a worker from its task: the first sentence, without an
/// opening that only says where the work happens.
pub(super) fn worker_name(task: &str) -> Option<String> {
    let line = saya_types::redact(task.lines().find(|line| !line.trim().is_empty())?);
    let rest = without_place(line.trim());
    let end = [". ", "! ", "? "]
        .iter()
        .filter_map(|mark| rest.find(mark))
        .min()
        .unwrap_or(rest.len());
    let sentence = rest[..end].trim_end_matches(['.', ':', ';', ',']).trim();
    let mut chars = sentence.chars();
    let first = chars.next()?;
    let name: String = first.to_uppercase().chain(chars).collect();
    Some(cut_at_word(&name, NAME_CHARS))
}

/// `text` after an opening such as "In the workspace checkout at /x:".
fn without_place(text: &str) -> &str {
    const PLACES: [&str; 6] = [
        "workspace",
        "checkout",
        "repository",
        "repo",
        "directory",
        "folder",
    ];
    let lower = text.to_ascii_lowercase();
    let opens = [
        "in ",
        "inside ",
        "within ",
        "work in ",
        "working in ",
        "you are in ",
    ]
    .iter()
    .any(|word| lower.starts_with(word));
    if !opens {
        return text;
    }
    let mut named = false;
    let mut at = 0;
    for (index, word) in text.split_whitespace().take(10).enumerate() {
        at = text[at..].find(word).map_or(at, |found| at + found) + word.len();
        let bare = word.trim_matches(['`', '\'', '"', '(', ')', ',', ':', ';', '.']);
        named |= PLACES.contains(&bare.to_ascii_lowercase().as_str());
        let is_path = bare.starts_with('/')
            || bare.starts_with("~/")
            || bare.get(1..3).is_some_and(|drive| drive == ":\\");
        if index > 0 && named && is_path {
            let rest = text[at..].trim_start_matches([' ', ',', ':', ';', '.', '-']);
            return rest.strip_prefix("and ").unwrap_or(rest);
        }
    }
    text
}

/// A model's reply as a title, or nothing when it gave none.
pub(super) fn written(reply: &str) -> Option<String> {
    let line = reply.lines().map(str::trim).find(|line| !line.is_empty())?;
    let line = line.strip_prefix("Title:").unwrap_or(line);
    let trim = |c: char| c.is_whitespace() || "\"'`*#“”‘’«»".contains(c);
    let line = line
        .trim_matches(trim)
        .trim_end_matches(['.', '。'])
        .trim_matches(trim);
    let line = super::updates::one_line(line);
    let title = cut_at_word(&line, NAME_CHARS);
    (!title.is_empty()).then_some(title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_title_is_cut_at_a_word_with_an_ellipsis() {
        let line =
            "make the importer accept quoted commas and escaped quotes in every column of the file";
        let cut = cut_at_word(line, 80);
        assert_eq!(
            cut,
            "make the importer accept quoted commas and escaped quotes in every column of…"
        );
        assert_eq!(cut_at_word("short", 80), "short");
        assert_eq!(cut_at_word(&"x".repeat(90), 80).chars().count(), 80);
    }

    #[test]
    fn a_worker_is_named_by_its_task_without_the_place() {
        for (task, name) in [
            (
                "In the workspace checkout at /tmp/a/b, add a test for the parser. Then run it.",
                "Add a test for the parser",
            ),
            (
                "Work in the repository at `/srv/x`: fix the build",
                "Fix the build",
            ),
            ("In the parser, handle tabs.", "In the parser, handle tabs"),
        ] {
            assert_eq!(worker_name(task).as_deref(), Some(name), "{task}");
        }
        assert_eq!(worker_name("In the workspace checkout at /tmp/a/b."), None);
    }

    #[test]
    fn a_reply_loses_its_quotes_and_stays_short() {
        assert_eq!(
            written("\n\"Tidy the parser.\"\n").as_deref(),
            Some("Tidy the parser")
        );
        assert_eq!(written("**Title: x**").as_deref(), Some("Title: x"));
        assert_eq!(written("  \n"), None);
        assert!(written(&"word ".repeat(40)).unwrap().chars().count() <= NAME_CHARS);
    }
}
