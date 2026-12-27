//! The documents one chat holds, in memory only: they are gone with the chat,
//! and nothing of them is written anywhere.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::limits::MAX_HELD;
use super::{Document, Stop};

/// One document of the chat.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Held {
    /// What the model calls it by. A number is never given twice in one chat.
    pub id: u32,
    /// Its name as words ([`super::show::clean_name`]).
    pub name: String,
    pub document: Document,
}

#[derive(Debug, Default)]
struct Inside {
    held: Vec<Arc<Held>>,
    given: u32,
    reading: Option<Stop>,
    /// The message that brought each document, by its number.
    brought: BTreeMap<u32, usize>,
}

/// Shared by every run of one chat.
#[derive(Debug, Default)]
pub(crate) struct Shelf(Mutex<Inside>);

impl Shelf {
    /// Holds a document. The same one again keeps its number; one too many
    /// puts the oldest out, which is returned so that it can be said.
    pub(crate) fn hold(&self, name: String, document: Document) -> (Arc<Held>, Option<Arc<Held>>) {
        let mut inside = self.lock();
        let same = |held: &Arc<Held>| held.name == name && held.document == document;
        if let Some(at) = inside.held.iter().position(same) {
            let again = inside.held.remove(at);
            inside.held.push(Arc::clone(&again));
            return (again, None);
        }
        let out = (inside.held.len() >= MAX_HELD).then(|| inside.held.remove(0));
        inside.given += 1;
        let held = Arc::new(Held {
            id: inside.given,
            name,
            document,
        });
        inside.held.push(Arc::clone(&held));
        (held, out)
    }

    pub(crate) fn get(&self, id: u32) -> Option<Arc<Held>> {
        self.lock().held.iter().find(|held| held.id == id).cloned()
    }

    /// Every document held, oldest first.
    pub(crate) fn all(&self) -> Vec<Arc<Held>> {
        self.lock().held.clone()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.lock().held.is_empty()
    }

    /// Notes which message of the chat brought a document. The first one counts.
    pub(crate) fn brought_by(&self, id: u32, message: usize) {
        self.lock().brought.entry(id).or_insert(message);
    }

    /// Takes over what `before` held after its message `upto`: the same chat,
    /// put back to that message.
    pub(crate) fn go_on_from(&self, before: &Self, upto: usize) {
        let mut inside = {
            let before = before.lock();
            Inside {
                held: before.held.clone(),
                given: before.given,
                reading: None,
                brought: before.brought.clone(),
            }
        };
        inside.brought.retain(|_, message| *message <= upto);
        let Inside { held, brought, .. } = &mut inside;
        held.retain(|held| brought.contains_key(&held.id));
        *self.lock() = inside;
    }

    /// Lets go of everything: the conversation it belongs to is gone.
    pub(crate) fn clear(&self) {
        self.lock().held.clear();
    }

    /// States that documents are being read, until the guard is dropped. A
    /// surface that takes a stop while it reads states it before it starts.
    pub(crate) fn reading(self: &Arc<Self>) -> Reading {
        let stop = Stop::default();
        self.lock().reading = Some(stop.clone());
        Reading {
            shelf: Arc::clone(self),
            stop,
        }
    }

    /// Ends a read under way. False when there was none.
    pub(crate) fn stop_reading(&self) -> bool {
        let stop = self.lock().reading.clone();
        stop.inspect(Stop::now).is_some()
    }

    fn lock(&self) -> MutexGuard<'_, Inside> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(crate) struct Reading {
    shelf: Arc<Shelf>,
    pub(crate) stop: Stop,
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.shelf.lock().reading = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(text: &str) -> Document {
        Document {
            unit: Default::default(),
            pages: vec![text.to_owned()],
            notes: Vec::new(),
        }
    }

    #[test]
    fn a_number_is_never_given_twice() {
        let shelf = Shelf::default();
        let (first, _) = shelf.hold("a.pdf".into(), document("one"));
        shelf.clear();
        assert!(shelf.is_empty());
        let (second, _) = shelf.hold("a.pdf".into(), document("one"));
        assert_ne!(first.id, second.id);
        assert!(shelf.get(first.id).is_none());
    }

    #[test]
    fn the_same_document_again_is_held_once_and_a_changed_one_beside_it() {
        let shelf = Shelf::default();
        let (first, _) = shelf.hold("a.pdf".into(), document("one"));
        let (again, _) = shelf.hold("a.pdf".into(), document("one"));
        assert_eq!(first.id, again.id);
        shelf.hold("a.pdf".into(), document("two"));
        assert_eq!(shelf.all().len(), 2);
    }

    #[test]
    fn one_too_many_puts_the_oldest_out_and_names_it() {
        let shelf = Shelf::default();
        for n in 0..MAX_HELD {
            let (_, out) = shelf.hold(format!("{n}.pdf"), document("x"));
            assert!(out.is_none());
        }
        let (_, out) = shelf.hold("new.pdf".into(), document("x"));
        assert_eq!(out.expect("one goes").name, "0.pdf");
        assert_eq!(shelf.all().len(), MAX_HELD);
    }

    #[test]
    fn a_chat_put_back_keeps_what_it_held_then() {
        let shelf = Shelf::default();
        let (first, _) = shelf.hold("a.pdf".into(), document("one"));
        shelf.brought_by(first.id, 1);
        let (second, _) = shelf.hold("b.pdf".into(), document("two"));
        shelf.brought_by(second.id, 3);
        shelf.brought_by(first.id, 4);
        let back = Shelf::default();
        back.go_on_from(&shelf, 2);
        assert_eq!(back.all(), [first]);
        let (third, _) = back.hold("c.pdf".into(), document("three"));
        assert!(third.id > second.id);
    }

    #[test]
    fn a_read_is_stopped_only_while_it_runs() {
        let shelf = Arc::new(Shelf::default());
        assert!(!shelf.stop_reading());
        let reading = shelf.reading();
        assert!(shelf.stop_reading());
        assert!(reading.stop.asked());
        drop(reading);
        assert!(!shelf.stop_reading());
    }
}
