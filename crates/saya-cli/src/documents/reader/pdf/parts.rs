//! The second look at a file: the library's own view of it, before a page is
//! read. Every stream is opened inside a bound, and pages, fonts and forms are
//! asked for what they name and the file does not hold.

use std::collections::{BTreeSet, HashMap};

use hayro_interpret::hayro_syntax::object::dict::keys;
use hayro_interpret::hayro_syntax::object::{
    Array, Dict, MaybeRef, Name, Null, Object, ObjectIdentifier, Stream,
};
use hayro_interpret::hayro_syntax::{Pdf, page::Page};

use super::filters::{Trouble, opened};
use crate::documents::Refusal;
use crate::documents::limits::{MAX_CONTENT_BYTES, MAX_OPENED_BYTES, MAX_STREAM_BYTES};

/// The most objects looked at.
pub(super) const MOST_OBJECTS: usize = 500_000;

/// What is missing or spoiled.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Damage {
    /// Somewhere in the file.
    pub anywhere: bool,
    /// On these pages, from 1.
    pub pages: BTreeSet<usize>,
    /// Form fields and notes named by these pages that are not in the file.
    pub fields: Vec<(usize, usize)>,
}

pub(super) fn check(pdf: &Pdf) -> Result<Damage, Refusal> {
    let mut damage = Damage::default();
    let mut sizes: HashMap<ObjectIdentifier, Option<usize>> = HashMap::new();
    let mut spent = 0usize;
    for object in pdf.objects().into_iter().take(MOST_OBJECTS) {
        match &object {
            Object::Dict(dict) => damage.anywhere |= lacks_part(pdf, dict),
            Object::Stream(stream) => {
                damage.anywhere |= lacks_part(pdf, stream.dict());
                if skipped(stream.dict()) {
                    continue;
                }
                let size = size_of(stream)?;
                if is(stream.dict(), keys::SUBTYPE, b"Form") {
                    damage.anywhere |= super::content::form_spoiled(stream);
                }
                spent += size.unwrap_or(0);
                sizes.insert(stream.obj_id(), size);
            }
            _ => {}
        }
        if spent > MAX_OPENED_BYTES {
            return Err(Refusal::Swells);
        }
    }
    let mut content = 0usize;
    let mut on_pages: BTreeSet<ObjectIdentifier> = BTreeSet::new();
    for (at, page) in pdf.pages().iter().enumerate() {
        let number = at + 1;
        // A page may draw one stream many times over, and each is kept.
        for stream in contents(page) {
            let id = stream.obj_id();
            on_pages.insert(id);
            let size = match sizes.get(&id) {
                Some(size) => *size,
                None => size_of(&stream)?,
            };
            match size {
                Some(size) => content = content.saturating_add(size),
                None => {
                    damage.pages.insert(number);
                }
            }
            if content > MAX_CONTENT_BYTES {
                return Err(Refusal::Swells);
            }
        }
        if page_lacks_part(pdf, page) {
            damage.pages.insert(number);
        }
        let gone = missing_in_list(pdf, page.raw(), keys::ANNOTS);
        if gone > 0 {
            damage.fields.push((number, gone));
        }
    }
    // Damage in a page's own stream is said of the page.
    damage.anywhere |= sizes
        .iter()
        .any(|(id, size)| size.is_none() && !on_pages.contains(id));
    damage.anywhere |= pages_missing(pdf);
    Ok(damage)
}

/// What a stream opens to, or `None` for a damaged one.
fn size_of(stream: &Stream<'_>) -> Result<Option<usize>, Refusal> {
    match opened(&stream.raw_data(), &stream.filters(), MAX_STREAM_BYTES) {
        Ok(size) => Ok(Some(size)),
        Err(Trouble::Damaged) => Ok(None),
        Err(Trouble::TooLarge) => Err(Refusal::Swells),
    }
}

fn is(dict: &Dict<'_>, key: &[u8], value: &[u8]) -> bool {
    dict.get::<Name<'_>>(key)
        .is_some_and(|name| name.as_ref() == value)
}

/// Pictures are never opened, and descriptions of the file are not its text.
fn skipped(dict: &Dict<'_>) -> bool {
    is(dict, keys::SUBTYPE, b"Image") || is(dict, keys::TYPE, b"Metadata")
}

/// Whether the file holds nothing under a reference.
fn gone(pdf: &Pdf, value: &MaybeRef<Object<'_>>) -> bool {
    let MaybeRef::Ref(reference) = value else {
        return false;
    };
    let found = pdf.xref().get::<Object<'_>>((*reference).into());
    matches!(found, None | Some(Object::Null(Null)))
}

/// The entries of `dict` that name something the file does not hold.
fn missing(pdf: &Pdf, dict: &Dict<'_>) -> Vec<Vec<u8>> {
    dict.entries()
        .filter(|(_, value)| gone(pdf, value))
        .map(|(key, _)| key.as_ref().to_vec())
        .collect()
}

fn missing_in_list(pdf: &Pdf, dict: &Dict<'_>, key: &[u8]) -> usize {
    let Some(list) = dict.get::<Array<'_>>(key) else {
        return 0;
    };
    list.raw_iter()
        .take(MOST_OBJECTS)
        .filter(|value| gone(pdf, value))
        .count()
}

/// A font, or a set of resources, without a part that carries text.
fn lacks_part(pdf: &Pdf, dict: &Dict<'_>) -> bool {
    const OF_A_FONT: [&[u8]; 4] = [
        b"ToUnicode",
        b"DescendantFonts",
        b"FontDescriptor",
        b"Encoding",
    ];
    if is(dict, keys::TYPE, b"Font")
        && missing(pdf, dict)
            .iter()
            .any(|key| OF_A_FONT.contains(&key.as_slice()))
    {
        return true;
    }
    dict.get::<Dict<'_>>(keys::RESOURCES)
        .is_some_and(|resources| resources_lack_part(pdf, &resources))
}

fn resources_lack_part(pdf: &Pdf, resources: &Dict<'_>) -> bool {
    missing(pdf, resources)
        .iter()
        .any(|key| key == b"Font" || key == b"XObject")
        || [keys::FONT, keys::XOBJECT]
            .into_iter()
            .filter_map(|key| resources.get::<Dict<'_>>(key))
            .any(|named| !missing(pdf, &named).is_empty())
}

fn contents<'a>(page: &Page<'a>) -> Vec<Stream<'a>> {
    let raw = page.raw();
    if let Some(stream) = raw.get::<Stream<'_>>(keys::CONTENTS) {
        return vec![stream];
    }
    let Some(list) = raw.get::<Array<'_>>(keys::CONTENTS) else {
        return Vec::new();
    };
    list.filter_iter::<Stream<'_>>()
        .take(MOST_OBJECTS)
        .collect()
}

fn page_lacks_part(pdf: &Pdf, page: &Page<'_>) -> bool {
    let raw = page.raw();
    let not_a_stream = raw
        .get::<Array<'_>>(keys::CONTENTS)
        .is_some_and(|list| list.raw_iter().take(MOST_OBJECTS).count() != contents(page).len());
    not_a_stream
        || missing(pdf, raw)
            .iter()
            .any(|key| key == b"Contents" || key == b"Resources")
        || [&page.resources().fonts, &page.resources().x_objects]
            .into_iter()
            .any(|named| !missing(pdf, named).is_empty())
}

/// Whether the file says it has another number of pages than were found.
fn pages_missing(pdf: &Pdf) -> bool {
    let said = pdf
        .xref()
        .get::<Dict<'_>>(pdf.xref().root_id())
        .and_then(|root| root.get::<Dict<'_>>(keys::PAGES))
        .and_then(|pages| pages.get::<u32>(keys::COUNT));
    said.is_none_or(|said| said as usize != pdf.pages().len())
}
