//! Form fields whose value the file holds and does not draw.

use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::String as Value;
use hayro_interpret::hayro_syntax::object::dict::keys;
use hayro_interpret::hayro_syntax::object::{Array, Dict, Name, Object, Rect, Stream};
use hayro_interpret::hayro_syntax::page::Page;

use super::words::{readable, text_string};
use crate::documents::reader::layout::Glyph;

/// Marks a field the page does not show.
const HIDDEN: u32 = 2 | 32;
/// How far up a field's value and kind are looked for.
const MOST_PARENTS: usize = 16;
/// The most fields of one page.
const MOST_FIELDS: usize = 10_000;
/// The letter size a value without one is given, at most.
const LETTER: f64 = 12.0;

/// The values of the page's fields that nothing draws, as glyphs in their
/// place, and how many fields hold one that could not be read.
pub(super) fn undrawn(page: &Page<'_>) -> (Vec<Glyph>, usize) {
    let mut unread = 0;
    let mut values = Vec::new();
    let Some(over) = page.raw().get::<Array<'_>>(keys::ANNOTS) else {
        return (values, unread);
    };
    for field in over.filter_iter::<Dict<'_>>().take(MOST_FIELDS) {
        let is_field = field
            .get::<Name<'_>>(keys::SUBTYPE)
            .is_some_and(|kind| kind.as_ref() == b"Widget");
        let hidden = field.get::<u32>(keys::F).unwrap_or(0) & HIDDEN != 0;
        if !is_field || hidden || drawn(&field) {
            continue;
        }
        match value(&field) {
            None => {}
            Some(text) => match readable(&text).zip(field.get::<Rect>(keys::RECT)) {
                Some((text, place)) => values.push(placed(text, place)),
                None => unread += 1,
            },
        }
    }
    (values, unread)
}

/// Whether the file holds a drawing of the field as it is now.
fn drawn(field: &Dict<'_>) -> bool {
    let shown = field
        .get::<Dict<'_>>(keys::AP)
        .and_then(|looks| looks.get::<Object<'_>>(keys::N));
    match shown {
        Some(Object::Stream(_)) => true,
        // One drawing for each state: a tick box, or one of a set.
        Some(Object::Dict(states)) => field.get::<Name<'_>>(keys::AS).is_none_or(|state| {
            state.as_ref() == b"Off" || states.get::<Stream<'_>>(state).is_some()
        }),
        _ => false,
    }
}

/// What the field says it holds, itself or through the field it belongs to.
fn value(field: &Dict<'_>) -> Option<String> {
    let mut at = field.clone();
    for _ in 0..MOST_PARENTS {
        match at.get::<Object<'_>>(keys::V) {
            Some(Object::String(text)) => return written(&text),
            Some(Object::Name(name)) if name.as_ref() == b"Off" => return None,
            Some(Object::Name(name)) => return Some(text_string(name.as_ref())),
            Some(Object::Array(several)) => {
                let several: Vec<String> = several
                    .filter_iter::<Value<'_>>()
                    .take(MOST_FIELDS)
                    .filter_map(|text| written(&text))
                    .collect();
                return (!several.is_empty()).then(|| several.join(", "));
            }
            Some(Object::Stream(_)) => return Some(String::new()),
            _ => at = at.get::<Dict<'_>>(keys::PARENT)?,
        }
    }
    None
}

fn written(text: &Value<'_>) -> Option<String> {
    let text = text_string(text.as_bytes());
    (!text.trim().is_empty()).then_some(text)
}

fn placed(text: String, place: Rect) -> Glyph {
    let size = ((place.y1 - place.y0) * 0.7).clamp(1.0, LETTER);
    let width = text.chars().count() as f64 * size * 0.5;
    Glyph {
        x: place.x0 as f32,
        y: (f64::midpoint(place.y0, place.y1) - 0.35 * size) as f32,
        end: (place.x0 + width) as f32,
        size: size as f32,
        angle: 0,
        over: true,
        text,
    }
}

/// What the file says it holds beside its pages: a form in a format of its own
/// that the pages do not show, and files packed into this one.
pub(super) fn beside(pdf: &Pdf) -> (bool, bool) {
    let Some(root) = pdf.xref().get::<Dict<'_>>(pdf.xref().root_id()) else {
        return (false, false);
    };
    let other_form = root.get::<bool>(b"NeedsRendering".as_slice()) == Some(true)
        && root
            .get::<Dict<'_>>(keys::ACRO_FORM)
            .is_some_and(|form| form.contains_key(b"XFA".as_slice()));
    let packed = root
        .get::<Dict<'_>>(b"Names".as_slice())
        .is_some_and(|names| names.contains_key(b"EmbeddedFiles".as_slice()));
    (other_form, packed)
}
