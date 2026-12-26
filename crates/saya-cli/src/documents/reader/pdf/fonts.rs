//! Fonts whose letters nobody can name.

use std::collections::HashMap;

use hayro_interpret::font::{Glyph, OutlineFontData};
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::dict::keys;
use hayro_interpret::hayro_syntax::object::{Dict, Name, Object, Stream};

use super::parts::MOST_OBJECTS;

/// The bit that says a font uses letters of its own.
const SYMBOLIC: u32 = 4;

/// Embedded fonts whose codes mean something only to themselves: no letter
/// table, no encoding, and no letter names inside. Any letter read from one is
/// a guess, so none is.
#[derive(Default)]
pub(super) struct Mute {
    programs: Vec<Vec<u8>>,
    known: HashMap<u128, bool>,
}

impl Mute {
    pub(super) fn of(pdf: &Pdf) -> Self {
        let programs = pdf
            .objects()
            .into_iter()
            .take(MOST_OBJECTS)
            .filter_map(|object| match object {
                Object::Dict(dict) => program_without_letters(&dict),
                _ => None,
            })
            .collect();
        Self {
            programs,
            known: HashMap::new(),
        }
    }

    pub(super) fn drew(&mut self, glyph: &Glyph<'_>) -> bool {
        if self.programs.is_empty() {
            return false;
        }
        let Glyph::Outline(outline) = glyph else {
            return false;
        };
        let Some(OutlineFontData {
            data, cache_key, ..
        }) = outline.font_data()
        else {
            return false;
        };
        let programs = &self.programs;
        *self.known.entry(cache_key).or_insert_with(|| {
            let program = (*data).as_ref();
            programs.iter().any(|mute| mute.as_slice() == program)
        })
    }
}

fn program_without_letters(font: &Dict<'_>) -> Option<Vec<u8>> {
    let kind = font.get::<Name<'_>>(keys::SUBTYPE)?;
    if kind.as_ref() != b"TrueType"
        || font.contains_key(keys::TO_UNICODE)
        || font.contains_key(keys::ENCODING)
    {
        return None;
    }
    let about = font.get::<Dict<'_>>(keys::FONT_DESC)?;
    if about.get::<u32>(keys::FLAGS).unwrap_or(0) & SYMBOLIC == 0 {
        return None;
    }
    let program = about.get::<Stream<'_>>(keys::FONT_FILE2)?.decoded().ok()?;
    (!names_its_glyphs(&program)?).then(|| program.into_owned())
}

/// Whether the font's table of tables lists one of glyph names.
fn names_its_glyphs(program: &[u8]) -> Option<bool> {
    let count = u16::from_be_bytes([*program.get(4)?, *program.get(5)?]);
    let named = (0..usize::from(count)).any(|at| {
        let entry = 12 + 16 * at;
        program.get(entry..entry + 4) == Some(b"post".as_slice())
    });
    Some(named)
}
