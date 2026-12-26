//! What could not be read, said beside what was. The reader process states
//! kinds and numbers only: every word a person or the model reads is made here.

use serde::{Deserialize, Serialize};

use super::Unit;

/// The most sentences one document's losses are told in.
pub(crate) const MAX_SENTENCES: usize = 20;

/// One loss, on one page (from 1) or in the whole document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Note {
    pub page: Option<usize>,
    pub loss: Loss,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Loss {
    /// This many letters have no name; each stands as a mark in the text.
    Letters(usize),
    /// This many letters are named wrongly by the document itself.
    WrongLetters(usize),
    /// Letters of a font that could not be used are missing.
    Font,
    /// The page is a picture.
    Picture,
    /// A part is damaged or missing.
    Damaged,
    /// This many form fields hold a value that could not be read.
    Fields(usize),
    /// This many form fields or remarks are named and not there.
    FieldsGone(usize),
    /// A form in a format the pages do not show.
    OtherForm,
    /// Other files are packed inside.
    PackedFiles,
    /// The page has right-to-left text, whose order is not sure.
    RightToLeft,
    /// This many pictures, their text and what they show.
    Pictures(usize),
    /// This many charts.
    Charts(usize),
    /// This many drawings made by hand.
    Drawings(usize),
    /// This many sounds or films.
    Media(usize),
    /// This many formulas of mathematics, given as plain letters.
    Equations(usize),
    /// This many changes a person has not decided on; the text has them all.
    Changes(usize),
    /// Programs inside, which are never run.
    Macros,
    /// Ready-made pieces a template keeps and the document does not show.
    Pieces,
    /// This many formulas of cells have no result in the file.
    Unsaved(usize),
    /// Rows of a sheet there was no room for.
    Rows { from: u32, to: u32 },
    /// This many links and remarks there was no room for.
    NoRoom(usize),
    /// Formulas name this many other files, which were not opened.
    OtherFiles(usize),
    /// This many parts of the file are of a kind that is not read.
    OtherParts(usize),
}

impl Loss {
    /// Both as one, when they are the same kind of loss.
    pub(crate) fn and(self, other: Self) -> Option<Self> {
        let both = |more: usize, make: fn(usize) -> Self, less: usize| {
            Some(make(less.saturating_add(more)))
        };
        match (self, other) {
            (Self::Letters(a), Self::Letters(b)) => both(a, Self::Letters, b),
            (Self::Pictures(a), Self::Pictures(b)) => both(a, Self::Pictures, b),
            (Self::Charts(a), Self::Charts(b)) => both(a, Self::Charts, b),
            (Self::Drawings(a), Self::Drawings(b)) => both(a, Self::Drawings, b),
            (Self::Media(a), Self::Media(b)) => both(a, Self::Media, b),
            (Self::Equations(a), Self::Equations(b)) => both(a, Self::Equations, b),
            (Self::Changes(a), Self::Changes(b)) => both(a, Self::Changes, b),
            (Self::Unsaved(a), Self::Unsaved(b)) => both(a, Self::Unsaved, b),
            (Self::NoRoom(a), Self::NoRoom(b)) => both(a, Self::NoRoom, b),
            (a, b) => (a == b).then_some(a),
        }
    }
}

/// The most pages or rows of pages one sentence names.
const MAX_NAMED: usize = 12;

/// What is not sure of right-to-left text.
const ORDER: &str = "right-to-left text, where the order of words, numbers and \
                     table cells may be wrong; check the document";

/// The losses in words, in page order, pages with the same loss together.
pub(crate) fn sentences(notes: &[Note], unit: Unit) -> Vec<String> {
    let mut told: Vec<String> = Vec::new();
    // Before the rest, which may be cut: these pages are always named.
    told.extend(about_order(notes));
    let whole = notes.iter().filter(|note| note.page.is_none());
    told.extend(whole.map(|note| about_document(note.loss)));
    let mut on_pages: Vec<(usize, Loss)> = notes
        .iter()
        .filter(|note| note.loss != Loss::RightToLeft)
        .filter_map(|note| note.page.map(|page| (page, note.loss)))
        .collect();
    on_pages.sort_by_key(|(page, _)| *page);
    let mut done = vec![false; on_pages.len()];
    for at in 0..on_pages.len() {
        if done[at] {
            continue;
        }
        let (first, loss) = on_pages[at];
        let mut last = first;
        for next in at + 1..on_pages.len() {
            if on_pages[next] == (last + 1, loss) {
                last += 1;
                done[next] = true;
            }
        }
        told.push(about_pages(unit, first, last, loss));
    }
    told.dedup();
    if told.len() > MAX_SENTENCES {
        let more = told.len() - (MAX_SENTENCES - 1);
        told.truncate(MAX_SENTENCES - 1);
        told.push(format!("{more} more places could not be read in full"));
    }
    told
}

/// One sentence for all pages with right-to-left text.
fn about_order(notes: &[Note]) -> Option<String> {
    let mut pages: Vec<usize> = notes
        .iter()
        .filter(|note| note.loss == Loss::RightToLeft)
        .filter_map(|note| note.page)
        .collect();
    pages.sort_unstable();
    pages.dedup();
    let word = if pages.len() == 1 { "page" } else { "pages" };
    let mut named: Vec<String> = Vec::new();
    let mut rest = pages.as_slice();
    while let Some(first) = rest.first().filter(|_| named.len() < MAX_NAMED) {
        let row = (rest.iter().zip(*first..))
            .take_while(|(page, wanted)| *page == wanted)
            .count();
        named.push(match row {
            1 => first.to_string(),
            row => format!("{first}-{}", first + row - 1),
        });
        rest = &rest[row..];
    }
    let more = match rest.len() {
        0 => String::new(),
        more => format!(" and {more} more pages"),
    };
    (!named.is_empty()).then(|| format!("{word} {}{more}: {ORDER}", named.join(", ")))
}

fn about_document(loss: Loss) -> String {
    match loss {
        Loss::Damaged => "part of the document is damaged: some text may be missing".to_owned(),
        Loss::OtherForm => "the document holds a form in a format that is not read".to_owned(),
        Loss::PackedFiles => "files packed inside the document were not read".to_owned(),
        Loss::Macros => "the document holds macros: they were not run and not read".to_owned(),
        Loss::Pieces => {
            "ready-made pieces the file keeps and the document does not show were not read"
                .to_owned()
        }
        loss => format!("in the document, {}", what(loss, false)),
    }
}

fn about_pages(unit: Unit, first: usize, last: usize, loss: Loss) -> String {
    if first == last {
        format!("{} {first}: {}", unit.one(), what(loss, false))
    } else {
        format!("{} {first}-{last}: {}", unit.many(2), what(loss, true))
    }
}

fn what(loss: Loss, each: bool) -> String {
    let count = |number: usize, one: &str, more: &str| {
        let each = if each { " on each" } else { "" };
        match number {
            1 => format!("1 {one}{each}"),
            number => format!("{number} {more}{each}"),
        }
    };
    match loss {
        Loss::Letters(number) => {
            format!("{} could not be read", count(number, "letter", "letters"))
        }
        Loss::WrongLetters(number) => format!(
            "{} named wrongly by the document itself",
            count(number, "letter is", "letters are")
        ),
        Loss::Font => "letters of a font that cannot be used are missing".to_owned(),
        Loss::Picture if each => "each is a picture, and its text was not read".to_owned(),
        Loss::Picture => "this page is a picture, and its text was not read".to_owned(),
        Loss::Damaged => "a part is damaged: some text may be missing".to_owned(),
        Loss::Fields(number) => {
            format!(
                "{} could not be read",
                count(number, "form field", "form fields")
            )
        }
        Loss::FieldsGone(number) => format!(
            "{} missing from the document",
            count(
                number,
                "form field or remark is",
                "form fields or remarks are"
            )
        ),
        Loss::OtherForm => "a form is in a format that is not read".to_owned(),
        Loss::PackedFiles => "files packed inside were not read".to_owned(),
        Loss::RightToLeft => ORDER.to_owned(),
        Loss::Pictures(number) => not_read(count(number, "picture", "pictures"), number, each),
        Loss::Charts(number) => not_read(count(number, "chart", "charts"), number, each),
        Loss::Drawings(number) => {
            not_read(count(number, "hand drawing", "hand drawings"), number, each)
        }
        Loss::Media(number) => not_read(
            count(number, "sound or film", "sounds or films"),
            number,
            each,
        ),
        Loss::Equations(number) => format!(
            "{} given as plain letters, without the layout",
            count(number, "equation is", "equations are")
        ),
        Loss::Changes(number) => format!(
            "{} not decided on: the text is as if all were accepted",
            count(number, "tracked change is", "tracked changes are")
        ),
        Loss::Macros => "macros were not run and not read".to_owned(),
        Loss::Pieces => "ready-made pieces were not read".to_owned(),
        Loss::Unsaved(number) => format!(
            "{} no result saved in the file",
            count(number, "formula has", "formulas have")
        ),
        Loss::Rows { from, to } => {
            format!("the sheet goes on: rows {from} to {to} were not read, there is no room")
        }
        Loss::NoRoom(number) => format!(
            "{} left out, there is no room",
            count(number, "link or remark was", "links or remarks were")
        ),
        Loss::OtherFiles(number) => format!(
            "{} named by formulas and not opened",
            count(number, "other file is", "other files are")
        ),
        Loss::OtherParts(number) => format!(
            "{} of a kind that is not read",
            count(number, "part of the file is", "parts of the file are")
        ),
    }
}

fn not_read(counted: String, number: usize, each: bool) -> String {
    let were = if number == 1 && !each { "was" } else { "were" };
    format!("{counted} {were} not read")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(page: usize, loss: Loss) -> Note {
        Note {
            page: Some(page),
            loss,
        }
    }

    #[test]
    fn each_loss_names_its_page() {
        let notes = [
            on(7, Loss::Picture),
            on(4, Loss::Letters(12)),
            on(9, Loss::Fields(1)),
        ];
        assert_eq!(
            sentences(&notes, Unit::Page),
            [
                "page 4: 12 letters could not be read",
                "page 7: this page is a picture, and its text was not read",
                "page 9: 1 form field could not be read",
            ]
        );
    }

    #[test]
    fn pages_in_a_row_with_one_loss_are_told_together() {
        let mut notes: Vec<Note> = (2..=9).map(|page| on(page, Loss::Picture)).collect();
        notes.push(on(3, Loss::Letters(1)));
        assert_eq!(
            sentences(&notes, Unit::Page),
            [
                "pages 2-9: each is a picture, and its text was not read",
                "page 3: 1 letter could not be read",
            ]
        );
    }

    /// One sentence for all of them, first, so that no list pushes it out.
    #[test]
    fn right_to_left_pages_are_told_once_and_before_the_rest() {
        let mut notes: Vec<Note> = (1..=60).map(|p| on(p, Loss::Letters(p))).collect();
        for page in [9, 2, 3, 4, 60] {
            notes.push(on(page, Loss::RightToLeft));
        }
        let told = sentences(&notes, Unit::Page);
        let of_order = "right-to-left text, where the order of words, numbers and \
                        table cells may be wrong; check the document";
        assert_eq!(told[0], format!("pages 2-4, 9, 60: {of_order}"));
        assert_eq!(told.len(), MAX_SENTENCES);
        assert_eq!(told.iter().filter(|t| t.contains("order")).count(), 1);
        assert_eq!(
            sentences(&[on(5, Loss::RightToLeft)], Unit::Page),
            [format!("page 5: {of_order}")]
        );
        let scattered: Vec<Note> = (1..=300)
            .step_by(2)
            .map(|p| on(p, Loss::RightToLeft))
            .collect();
        let told = sentences(&scattered, Unit::Page);
        assert!(told[0].contains(", 23 and 138 more pages: "), "{told:?}");
    }

    #[test]
    fn a_long_list_says_how_much_it_leaves_out() {
        let notes: Vec<Note> = (1..=60).map(|p| on(p, Loss::Letters(p))).collect();
        let told = sentences(&notes, Unit::Page);
        assert_eq!(told.len(), MAX_SENTENCES);
        assert_eq!(told[19], "41 more places could not be read in full");
    }
}
