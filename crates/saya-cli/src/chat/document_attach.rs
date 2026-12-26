//! Documents a message carries: read before the turn starts, held for the
//! chat, and put ahead of the message as untrusted blocks.
//!
//! One path for every surface. A terminal message names them with `@path`; an
//! app sends their bytes. What is recorded of either is one line with the name
//! and the pages, never the text.

use std::path::PathBuf;
use std::sync::Arc;

use saya_harness::workspace::Workspace;

use super::mention_attach::{HEADER, mentioned, private_sentence};
use crate::documents::kinds::is_document_name;
use crate::documents::limits::{MAX_DOCUMENTS, MAX_FILE_BYTES, MAX_HELD};
use crate::documents::note::sentences;
use crate::documents::shelf::{Held, Shelf};
use crate::documents::show::{
    FIRST_LOOK_BYTES, FIRST_LOOKS_BYTES, From, SMALLEST_LOOK_BYTES, clean_name, reminder, show,
};
use crate::documents::{self, Document, Refusal, Stop, Unit};

/// The largest document a mention reads: the most one read of the folder
/// gives. An attached one may be larger.
const MENTIONED_BYTES: u64 = 8 * 1024 * 1024;

/// A document's bytes, before they are read.
#[derive(Debug)]
pub(crate) struct Unread {
    pub(crate) name: String,
    pub(crate) bytes: Vec<u8>,
}

/// One document of a message: its text, or why there is none.
#[derive(Debug)]
pub(crate) struct Taken {
    pub(crate) name: String,
    pub(crate) read: Result<Document, String>,
}

/// The documents of a message, read before it is composed: the ones its text
/// names, and the ones a surface was given as bytes.
#[derive(Debug, Default)]
pub(crate) struct ReadDocuments {
    pub(crate) named: Vec<Taken>,
    pub(crate) attached: Vec<(String, Document)>,
}

/// What a read ended with that is no fault of one document.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Stopped;

/// The documents `message` mentions, by path.
pub(crate) fn named(message: &str) -> Vec<String> {
    let mut paths = mentioned(message);
    paths.retain(|path| is_document_name(path));
    paths
}

/// Reads one document outside the caller's thread, which stays free to stop it.
/// A stop asked before the answer is taken wins, also when the read had ended.
pub(crate) async fn read(bytes: Vec<u8>, stop: &Stop) -> Result<Document, Refusal> {
    let asked = stop.clone();
    let read = tokio::task::spawn_blocking(move || documents::read(bytes, &asked)).await;
    if stop.asked() {
        return Err(Refusal::Stopped);
    }
    read.unwrap_or(Err(Refusal::Broken))
}

/// Reads every document `message` mentions, one after another. A document that
/// cannot be read is no reason to refuse the message: its line says why. A run
/// with no `folder` reads none.
///
/// This is the last step of every surface's read, so a stop that was asked by
/// its end is reported here: the message is then not sent.
pub(crate) async fn take_named(
    message: &str,
    folder: Option<PathBuf>,
    stop: &Stop,
) -> Result<Vec<Taken>, Stopped> {
    let names = named(message);
    let Some(folder) = folder.filter(|_| !names.is_empty()) else {
        return unless_stopped(Vec::new(), stop);
    };
    let folder = Workspace::open(&folder).ok();
    let mut taken = Vec::new();
    for (at, name) in names.into_iter().enumerate() {
        let read = if at >= MAX_DOCUMENTS {
            Err(format!(
                "only {MAX_DOCUMENTS} documents go with one message"
            ))
        } else {
            match bytes_of(&name, folder.as_ref()) {
                Err(why) => Err(why),
                Ok(bytes) => match read(bytes, stop).await {
                    Err(Refusal::Stopped) => return Err(Stopped),
                    read => read.map_err(|refusal| refusal.to_string()),
                },
            }
        };
        taken.push(Taken { name, read });
    }
    unless_stopped(taken, stop)
}

fn unless_stopped(taken: Vec<Taken>, stop: &Stop) -> Result<Vec<Taken>, Stopped> {
    match stop.asked() {
        true => Err(Stopped),
        false => Ok(taken),
    }
}

fn bytes_of(path: &str, folder: Option<&Workspace>) -> Result<Vec<u8>, String> {
    let folder = folder.ok_or("no workspace is available in this run")?;
    if saya_harness::workspace::private_path(path) {
        return Err(private_sentence(path));
    }
    let file = folder
        .read(path, MENTIONED_BYTES)
        .map_err(|error| error.to_string())?;
    let most = MENTIONED_BYTES.min(MAX_FILE_BYTES as u64);
    if file.size > most {
        return Err(format!(
            "{} bytes is over the {most}-byte bound for a mentioned document",
            file.size
        ));
    }
    Ok(file.bytes)
}

/// One document that went with a message.
#[derive(Debug)]
pub(crate) struct Sent {
    /// Its name as the surface gave it.
    pub(crate) name: String,
    pub(crate) held: Arc<Held>,
    pub(crate) first_page: usize,
    pub(crate) last_page: usize,
    /// What of it could not be read, in words.
    pub(crate) notes: Vec<String>,
}

impl Sent {
    fn pages(&self) -> usize {
        self.held.document.pages.len()
    }

    /// What the person is told of it: the pages left out and the losses.
    pub(crate) fn told(&self) -> Vec<String> {
        let name = &self.held.name;
        let mut told = Vec::new();
        if self.last_page < self.pages() {
            let unit = self.held.document.unit;
            let meaning = unit.meaning();
            let meaning = meaning.map_or(String::new(), |meaning| format!(" ({meaning})"));
            told.push(format!(
                "{name}: {} {}-{} of {} go with the message; the others can be read when \
                 needed{meaning}",
                unit.many(2),
                self.first_page,
                self.last_page,
                self.pages()
            ));
        }
        told.extend(self.notes.iter().map(|note| format!("{name}: {note}")));
        told
    }
}

/// The line the record keeps of a document: what was attached, and none of its
/// text.
pub(crate) fn line(name: &str, document: &Document) -> String {
    let pages = document.pages.len();
    let word = document.unit.many(pages);
    format!(
        "--- {} (attached document, {pages} {word}) ---\n",
        clean_name(name)
    )
}

/// A document as the record names it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Named {
    pub(crate) name: String,
    /// What one of its pages is.
    pub(crate) unit: &'static str,
    pub(crate) pages: usize,
}

/// A recorded message without the lines that name its documents, and those
/// documents: a surface that is told of them as data shows what was typed.
pub(crate) fn apart(message: &str) -> (String, Vec<Named>) {
    let mut documents = Vec::new();
    let mut typed = String::new();
    for line in message.split_inclusive('\n') {
        match named_in(line.trim_end_matches('\n')) {
            Some(named) => documents.push(named),
            None => typed.push_str(line),
        }
    }
    if documents.is_empty() {
        return (typed, documents);
    }
    let kept = typed.trim_end();
    let kept = kept.strip_suffix(HEADER).unwrap_or(kept).trim_end();
    (kept.to_owned(), documents)
}

/// The document a line of [`line`] names.
fn named_in(line: &str) -> Option<Named> {
    let inside = line.strip_prefix("--- ")?.strip_suffix(") ---")?;
    let (name, count) = inside.rsplit_once(" (attached document, ")?;
    let (pages, word) = count.split_once(' ')?;
    let pages = pages.parse().ok()?;
    let units = [Unit::Page, Unit::Slide, Unit::Stretch];
    let unit = units.into_iter().find(|unit| unit.many(pages) == word)?;
    Some(Named {
        name: name.to_owned(),
        unit: unit.one(),
        pages,
    })
}

/// The documents of one message, held and shown.
#[derive(Debug, Default)]
pub(crate) struct Carried {
    pub(crate) sent: Vec<Sent>,
    /// The blocks that go ahead of the message; empty when the chat holds no
    /// document, and the message is then what it was.
    pub(crate) blocks: String,
    /// The names of documents the chat let go of to make room.
    pub(crate) put_out: Vec<String>,
}

impl Carried {
    /// What the person is told of the documents of this message.
    pub(crate) fn told(&self) -> Vec<String> {
        let mut told: Vec<String> = self.sent.iter().flat_map(Sent::told).collect();
        told.extend(self.put_out.iter().map(|name| {
            format!("{name} is no longer held: a chat holds {MAX_HELD} documents, attach it again")
        }));
        told
    }
}

/// The room `count` documents of one message are sure of. What else the message
/// carries is bounded without it.
pub(crate) fn reserved(count: usize) -> usize {
    count.min(MAX_DOCUMENTS) * SMALLEST_LOOK_BYTES
}

/// Holds what was read and shows the first pages of each, sharing the room
/// what else the message carries left. Documents held from earlier messages
/// are named, so that they can be asked for.
pub(crate) fn carry(read: Vec<(String, Document)>, spent: usize, shelf: &Shelf) -> Carried {
    let earlier = shelf.all();
    let share = FIRST_LOOKS_BYTES.saturating_sub(spent) / read.len().max(1);
    let room = share.clamp(SMALLEST_LOOK_BYTES, FIRST_LOOK_BYTES);
    let mut carried = Carried::default();
    let mut blocks: Vec<String> = Vec::new();
    for (name, document) in read {
        let (held, out) = shelf.hold(clean_name(&name), document);
        carried.put_out.extend(out.map(|out| out.name.clone()));
        let pages = held.document.pages.len();
        let shown = show(&held, From::START, pages, room);
        blocks.push(shown.block);
        carried.sent.push(Sent {
            name,
            first_page: shown.first_page,
            last_page: shown.last_page,
            notes: sentences(&held.document.notes, held.document.unit),
            held,
        });
    }
    let still_held: Vec<Arc<Held>> = earlier
        .into_iter()
        .filter(|held| shelf.get(held.id).is_some())
        .filter(|held| carried.sent.iter().all(|sent| sent.held.id != held.id))
        .collect();
    blocks.extend(reminder(&still_held));
    carried.blocks = blocks.join("\n\n");
    carried
}

#[cfg(test)]
#[path = "document_attach_tests.rs"]
mod tests;
