//! Documents attached to a prompt over the protocol: an embedded `resource`
//! block with a `blob`, and `_meta.saya.documents` on both ends.
//!
//! The bytes are read by the one reader every surface uses. A document that
//! cannot be read refuses the prompt by its name, before a turn starts; what
//! was read is held in memory while the session is open and is written nowhere.

use std::rc::Rc;

use base64::Engine as _;
use serde_json::{Value, json};

use super::content::Prompt;
use super::server::Server;
use super::session::Session;
use super::updates::one_line;
use super::wire::{self, INVALID_PARAMS};
use crate::chat::document_attach::{Named, ReadDocuments, Sent, Unread, named, read, take_named};
use crate::documents::kinds::{is_media_type, media_types};
use crate::documents::limits::{MAX_DOCUMENTS, MAX_FILE_BYTES, MAX_PAGES};
use crate::documents::show::clean_name;
use crate::documents::{Document, Refusal, Stop};

/// How the address of a block without a file of its own starts.
const SCHEME: &str = "attachment:";
/// The longest name a client may give a document.
const MAX_NAME_BYTES: usize = 1024;

/// What `initialize` states.
pub(super) fn capability() -> Value {
    json!({
        "types": media_types(),
        "maxBytes": MAX_FILE_BYTES,
        "maxPages": MAX_PAGES,
        "maxDocuments": MAX_DOCUMENTS,
    })
}

/// The document a `resource` block carries: `None` when it carries text.
pub(super) fn attached(resource: &Value) -> Result<Option<Unread>, String> {
    let Some(blob) = resource.get("blob") else {
        return Ok(None);
    };
    let uri = resource
        .get("uri")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let name = uri.strip_prefix(SCHEME).unwrap_or_else(|| {
        // A file's address: its last part is the name, and nothing is opened.
        uri.rsplit(['/', '\\']).next().unwrap_or_default()
    });
    if name.len() > MAX_NAME_BYTES {
        return Err(format!("a document's name is over {MAX_NAME_BYTES} bytes"));
    }
    let shown = clean_name(name);
    let refuse = |why: &dyn std::fmt::Display| Err(format!("{shown}: {why}"));
    let stated = resource.get("mimeType").and_then(Value::as_str);
    if !stated.is_some_and(is_media_type) {
        return refuse(&Refusal::OtherKind);
    }
    let Some(blob) = blob.as_str() else {
        return refuse(&"the document's blob must be a string");
    };
    // Refused whole, before decoding: base64 is four bytes for every three.
    if blob.len() / 4 * 3 > MAX_FILE_BYTES + 3 {
        return refuse(&Refusal::TooLarge);
    }
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(blob) else {
        return refuse(&"the document's data is not valid base64");
    };
    if bytes.len() > MAX_FILE_BYTES {
        return refuse(&Refusal::TooLarge);
    }
    Ok(Some(Unread {
        name: name.to_owned(),
        bytes,
    }))
}

/// Why the documents of a prompt were not read.
enum Unreadable {
    /// The client cancelled the prompt.
    Cancelled,
    /// One of them was refused; the sentence names it.
    Refused(String),
}

/// Whether a prompt carries documents that take time to read.
pub(super) fn waits(attached: &[Unread], text: &str) -> bool {
    !attached.is_empty() || !named(text).is_empty()
}

impl Session {
    /// Notes which message brought the documents it carries.
    pub(super) fn note_documents(&self, sent: &[Sent], message: usize) {
        if !sent.is_empty() {
            let shelf = self.line.borrow().documents();
            for sent in sent {
                shelf.brought_by(sent.held.id, message);
            }
        }
    }

    /// Reads the documents of one prompt, one after another. The session is
    /// held busy by the caller; a cancel stops the read.
    async fn read_documents(
        &self,
        attached: Vec<Unread>,
        text: &str,
        stop: &Stop,
    ) -> Result<ReadDocuments, Unreadable> {
        let folder = self.line.borrow().mention_folder();
        let mut whole: Vec<(String, Document)> = Vec::new();
        for document in attached {
            match read(document.bytes, stop).await {
                Ok(text) => whole.push((document.name, text)),
                Err(Refusal::Stopped) => return Err(Unreadable::Cancelled),
                Err(why) => {
                    let name = clean_name(&document.name);
                    return Err(Unreadable::Refused(format!("{name}: {why}")));
                }
            }
        }
        let named = take_named(text, folder, stop)
            .await
            .map_err(|_| Unreadable::Cancelled)?;
        Ok(ReadDocuments {
            named,
            attached: whole,
        })
    }
}

impl Server {
    /// Starts the turn `prompt` asks for, or the frame that refuses it.
    pub(super) fn composed(
        self: &Rc<Self>,
        id: &Value,
        session: Rc<Session>,
        prompt: Prompt,
        documents: ReadDocuments,
    ) -> Option<String> {
        session.record.borrow().state.typed.record(&prompt.said);
        match session.compose(prompt, documents) {
            Ok(composed) => {
                self.turn(id, session, composed, false);
                None
            }
            Err(message) => {
                session.busy.set(false);
                Some(wire::error(id, INVALID_PARAMS, &one_line(&message)))
            }
        }
    }

    /// Reads the prompt's documents beside the read loop, which stays free to
    /// take a cancel, and then goes on as any prompt does.
    pub(super) fn prompt_with_documents(
        self: &Rc<Self>,
        id: &Value,
        session: Rc<Session>,
        mut prompt: Prompt,
    ) {
        let server = Rc::clone(self);
        let id = id.clone();
        // Stated before the task starts: a cancel may be the next frame read.
        let reading = session.line.borrow().documents().reading();
        let holding = Some(Rc::clone(&session));
        self.answering(id.clone(), holding, async move |reply| {
            let attached = std::mem::take(&mut prompt.documents);
            let read = session
                .read_documents(attached, &prompt.text, &reading.stop)
                .await;
            // From here on a cancel is the turn's.
            drop(reading);
            let refused = match read {
                Ok(documents) => server.composed(&id, session, prompt, documents),
                Err(Unreadable::Cancelled) => {
                    session.busy.set(false);
                    Some(wire::response(&id, json!({"stopReason": "cancelled"})))
                }
                Err(Unreadable::Refused(why)) => {
                    session.busy.set(false);
                    Some(wire::error(&id, INVALID_PARAMS, &one_line(&why)))
                }
            };
            if let Some(frame) = refused {
                reply.send(frame).await;
            }
        });
    }
}

/// What a prompt's answer says of the documents it carried.
pub(super) fn meta(sent: &[Sent]) -> Option<Value> {
    if sent.is_empty() {
        return None;
    }
    let one = |sent: &Sent| {
        json!({
            "name": sent.name,
            // What one of them is: `page`, `slide`, or `part` of a text or sheet.
            "unit": sent.held.document.unit.one(),
            "pages": sent.held.document.pages.len(),
            "firstPage": sent.first_page,
            "lastPage": sent.last_page,
            "notes": sent.notes,
        })
    };
    Some(sent.iter().map(one).collect())
}

/// What a replayed message says of the documents it carried.
pub(super) fn replayed(documents: &[Named]) -> Value {
    let one = |named: &Named| json!({"name": named.name, "unit": named.unit, "pages": named.pages});
    documents.iter().map(one).collect()
}
