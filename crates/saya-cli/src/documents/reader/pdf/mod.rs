//! The text of a PDF, page by page.
//!
//! `hayro-interpret` reads the objects, filters, encryption and fonts, and says
//! where each glyph is drawn. What is written here says whether the file is
//! whole, before the library is given it, and what could not be read, after.

mod content;
mod device;
mod fields;
mod filters;
mod fonts;
mod index;
mod parts;
mod streams;
mod words;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use hayro_interpret::hayro_syntax::page::Page as Source;
use hayro_interpret::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro_interpret::kurbo::{Affine, Rect};
use hayro_interpret::{
    Context, InterpreterCache, InterpreterSettings, InterpreterWarning, RenderContent,
    interpret_page,
};

use super::layout::{self, letters, script};
use crate::documents::limits::{MAX_PAGES, MAX_TEXT_BYTES};
use crate::documents::{Document, Loss, Note, Refusal, Unit};

#[cfg(test)]
mod corpus_tests;
#[cfg(test)]
mod damage_tests;
#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod fixtures_font;
#[cfg(test)]
mod hostile_tests;
#[cfg(test)]
mod letters_tests;
#[cfg(test)]
mod loss_tests;
#[cfg(test)]
mod tests;

/// Fewer characters a page than this, where pictures are drawn, and the page is
/// a picture of its text.
const PICTURE_CHARS: usize = 20;
/// More than one letter in this many unread, and none of the text is given out.
const LOST_ONE_IN: usize = 5;
/// The area pages are drawn on: no page is larger, whatever it says.
const AREA: f64 = 1e6;

/// Whether the file starts as a PDF does.
pub(super) fn is_one(bytes: &[u8]) -> bool {
    bytes.windows(5).take(1024).any(|window| window == b"%PDF-")
}

pub(super) fn read(mut bytes: Vec<u8>) -> Result<Document, Refusal> {
    let damaged = index::damaged(&bytes);
    let damaged = streams::check(&mut bytes)? || damaged;
    let pdf = Pdf::new(bytes).map_err(refusal)?;
    let sources = pdf.pages();
    if sources.is_empty() {
        return Err(Refusal::Broken);
    }
    if sources.len() > MAX_PAGES {
        return Err(Refusal::TooManyPages);
    }
    let damage = parts::check(&pdf)?;
    let mut reading = Reading::new(&pdf);
    if damaged || damage.anywhere {
        reading.note(None, Loss::Damaged);
    }
    for (number, removed) in &damage.fields {
        reading.note(Some(*number), Loss::FieldsGone(*removed));
    }
    for (at, source) in sources.iter().enumerate() {
        if damage.pages.contains(&(at + 1)) || content::page_spoiled(source) {
            reading.note(Some(at + 1), Loss::Damaged);
        }
        reading.page(at + 1, source)?;
    }
    let (other_form, packed) = fields::beside(&pdf);
    if other_form {
        reading.note(None, Loss::OtherForm);
    }
    if packed {
        reading.note(None, Loss::PackedFiles);
    }
    reading.finish()
}

fn refusal(error: LoadPdfError) -> Refusal {
    match error {
        LoadPdfError::Decryption(DecryptionError::PasswordProtected) => Refusal::Password,
        LoadPdfError::Decryption(_) => Refusal::Locked,
        LoadPdfError::Invalid => Refusal::Broken,
    }
}

/// A document while its pages are read.
struct Reading<'a> {
    pdf: &'a Pdf,
    cache: InterpreterCache<'a>,
    settings: InterpreterSettings,
    /// How often the library had no font to draw with.
    without_font: Arc<AtomicUsize>,
    mute: fonts::Mute,
    pages: Vec<String>,
    notes: Vec<Note>,
    bytes: usize,
    shown: usize,
    lost: usize,
    pictures: usize,
}

impl<'a> Reading<'a> {
    fn new(pdf: &'a Pdf) -> Self {
        let without_font = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&without_font);
        let settings = InterpreterSettings {
            warning_sink: Arc::new(move |warning| {
                if matches!(warning, InterpreterWarning::UnsupportedFont) {
                    count.fetch_add(1, Ordering::Relaxed);
                }
            }),
            ..Default::default()
        };
        Self {
            pdf,
            cache: InterpreterCache::new(),
            settings,
            without_font,
            mute: fonts::Mute::of(pdf),
            pages: Vec::new(),
            notes: Vec::new(),
            bytes: 0,
            shown: 0,
            lost: 0,
            pictures: 0,
        }
    }

    fn note(&mut self, page: Option<usize>, loss: Loss) {
        self.notes.push(Note { page, loss });
    }

    fn page(&mut self, number: usize, source: &'a Source<'a>) -> Result<(), Refusal> {
        let fonts_before = self.without_font.load(Ordering::Relaxed);
        let mut mute = std::mem::take(&mut self.mute);
        let mut page = device::Page::new(&mut mute);
        for part in [RenderContent::PAGE, RenderContent::ANNOTATIONS] {
            if part == RenderContent::ANNOTATIONS {
                page.lies_over();
            }
            let mut settings = self.settings.clone();
            settings.render_content = part;
            let area = Rect::new(-AREA, -AREA, AREA, AREA);
            let mut context = Context::new(
                Affine::IDENTITY,
                area,
                &self.cache,
                self.pdf.xref(),
                settings,
            );
            interpret_page(source, &mut context, &mut page);
        }
        let device::Page {
            mut glyphs,
            shown,
            lost,
            pictures,
            flooded,
            ..
        } = page;
        self.mute = mute;
        if flooded {
            return Err(Refusal::TooMuchText);
        }
        let (values, unread) = fields::undrawn(source);
        glyphs.extend(values);
        let text = layout::text(&glyphs).trim_end().to_owned();
        self.bytes += text.len();
        if self.bytes > MAX_TEXT_BYTES {
            return Err(Refusal::TooMuchText);
        }
        self.shown += shown;
        self.lost += lost;
        self.pictures += pictures;
        let page = Some(number);
        if lost > 0 {
            self.note(page, Loss::Letters(lost));
        }
        if self.without_font.load(Ordering::Relaxed) > fonts_before {
            self.note(page, Loss::Font);
        }
        if characters(&text) < PICTURE_CHARS && pictures > 0 {
            self.note(page, Loss::Picture);
        }
        if unread > 0 {
            self.note(page, Loss::Fields(unread));
        }
        let misnamed = script::impossible_joins(&text);
        if misnamed > 0 {
            self.note(page, Loss::WrongLetters(misnamed));
        }
        self.pages.push(text);
        Ok(())
    }

    fn finish(mut self) -> Result<Document, Refusal> {
        if self.lost.saturating_mul(LOST_ONE_IN) > self.shown {
            return Err(Refusal::Unreadable);
        }
        let characters: usize = self.pages.iter().map(|text| characters(text)).sum();
        if characters < PICTURE_CHARS * self.pages.len() && self.pictures > 0 {
            return Err(Refusal::Scanned);
        }
        if characters == 0 {
            return Err(Refusal::Empty);
        }
        // Last: one page may tell the language of another, and the check for
        // impossible joins needs the shapes.
        letters::plain(&mut self.pages);
        if self.pages.iter().map(String::len).sum::<usize>() > MAX_TEXT_BYTES {
            return Err(Refusal::TooMuchText);
        }
        // Asked of the text itself, at the only place a document is given out.
        for (at, page) in self.pages.iter().enumerate() {
            if script::runs_right_to_left(page) {
                self.notes.push(Note {
                    page: Some(at + 1),
                    loss: Loss::RightToLeft,
                });
            }
        }
        Ok(Document {
            unit: Unit::Page,
            pages: self.pages,
            notes: self.notes,
        })
    }
}

fn characters(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}
