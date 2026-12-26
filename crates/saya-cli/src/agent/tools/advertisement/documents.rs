//! Reading a message for a request for a Word, Excel or PowerPoint file.
//!
//! The names of the programs are also ordinary words, and "slides" and
//! "presentation" are words of code. So a name counts where a file is meant by
//! it, and the ordinary words count behind a verb that asks for something.

/// How many words before a thing the verb that asks for it may stand.
const REACH: usize = 7;

const ASKING: [&str; 24] = [
    "make", "create", "write", "build", "generate", "prepare", "draft", "produce", "export",
    "save", "turn", "convert", "need", "want", "give", "send", "put", "do", "crea", "erstelle",
    "crée", "crie", "fais", "haz",
];

/// Whether the person's own words ask for such a file.
pub(super) fn asks_for_one(text: &str) -> bool {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == '-')
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric() && c != '.'))
        .filter(|word| !word.is_empty())
        .collect();
    let lower: Vec<String> = words.iter().map(|word| word.to_lowercase()).collect();
    (0..words.len()).any(|at| names_one(&words, &lower, at))
}

fn names_one(words: &[&str], lower: &[String], at: usize) -> bool {
    let word = lower[at].trim_end_matches('.');
    if [".docx", ".xlsx", ".pptx"]
        .iter()
        .any(|end| word.ends_with(end))
    {
        return true;
    }
    let next = lower
        .get(at + 1)
        .map_or("", |next| next.trim_end_matches('.'));
    let before = at.checked_sub(1).map_or("", |at| lower[at].as_str());
    let asked = || {
        lower[at.saturating_sub(REACH)..at]
            .iter()
            .any(|word| ASKING.contains(&word.as_str()))
    };
    match word {
        "docx" | "xlsx" | "pptx" | "powerpoint" | "spreadsheet" | "spreadsheets" => true,
        // "Excel at" something is a verb.
        "excel" => {
            words[at].starts_with('E') && next != "at"
                || is_file(next)
                || is_file(before)
                || matches!(before, "in" | "to" | "as" | "an" | "the" | "for" | "into")
        }
        // "in Word" and "a Word file", never "in a word" or "word count".
        "word" => {
            let placed = matches!(before, "in" | "to" | "as" | "for" | "into");
            is_file(next) || words[at].starts_with('W') && (placed || is_file(before))
        }
        "presentation" | "slides" | "slideshow" | "deck" => asked(),
        _ => false,
    }
}

/// The words for a file, in the languages asked in most.
fn is_file(word: &str) -> bool {
    matches!(
        word,
        "file"
            | "files"
            | "document"
            | "documents"
            | "doc"
            | "docs"
            | "format"
            | "sheet"
            | "sheets"
            | "workbook"
            | "table"
            | "template"
            | "report"
            | "datei"
            | "dokument"
            | "fichier"
            | "archivo"
            | "documento"
            | "arquivo"
            | "bestand"
    )
}

#[cfg(test)]
mod tests {
    use super::asks_for_one;

    #[test]
    fn a_request_for_a_file_is_heard() {
        for text in [
            "save this as report.docx.",
            "Put the numbers in Excel",
            "make me an excel sheet of the costs",
            "I need a Word document with the terms",
            "Write it in Word, please",
            "turn my notes into a short presentation",
            "Create ten slides about bees",
            "a PowerPoint for Monday",
            "export the table to a spreadsheet",
            "Erstelle eine Präsentation als PowerPoint",
            "crea un documento Word",
            "fais un fichier Excel",
            "bitte als Word-Dokument",
        ] {
            assert!(asks_for_one(text), "{text}");
        }
    }

    #[test]
    fn ordinary_words_and_code_ask_for_nothing() {
        for text in [
            "in a word, no",
            "fix the word count in the parser",
            "the word-wrap of this file",
            "Word boundaries are wrong in the regex",
            "we excel at this",
            "move this to the presentation layer",
            "the carousel slides are too fast",
            "read the file notes.docs.md",
            "fix the failing test",
            "",
        ] {
            assert!(!asks_for_one(text), "{text}");
        }
    }
}
