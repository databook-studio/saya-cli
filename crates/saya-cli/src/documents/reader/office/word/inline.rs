//! What stands in the middle of a paragraph and is no plain text: fields,
//! pictures, charts, packed files, and the marks of notes.

use super::marks::Beside;
use super::walk::{Field, Walk};
use crate::documents::Loss;

impl Walk<'_, '_> {
    pub(super) fn refer(&mut self, name: &str, id: &str) {
        let beside = match name {
            "footnoteReference" => Beside::Note,
            "endnoteReference" => Beside::EndNote,
            _ => Beside::Remark,
        };
        if let Some((mark, below)) = self.marks.name(beside, id) {
            self.mark(&mark);
            self.below(below);
        }
    }

    /// A field shows its result; of its code only a link's address is wanted.
    pub(super) fn field(&mut self, place: &str) {
        match place {
            "begin" => self.fields.push(Field::default()),
            "separate" => {
                if let Some(field) = self.fields.last_mut()
                    && let Some(address) = link(&field.code)
                {
                    field.linked = true;
                    self.with_paragraph(|open| open.link(Some(&address)));
                }
            }
            "end" if self.fields.pop().is_some_and(|field| field.linked) => {
                self.with_paragraph(|open| open.end_link());
            }
            _ => {}
        }
    }

    pub(super) fn picture(&mut self, id: Option<String>) {
        if let Some(part) = id.and_then(|id| self.relations.inside(&id).map(str::to_owned)) {
            self.package.tick(&part);
        }
        self.a_picture();
        let words = self.described.take();
        match words {
            Some(words) => {
                self.mark("[picture: ");
                self.write(&words);
                self.mark("]");
            }
            None => self.mark("[picture]"),
        }
    }

    pub(super) fn chart(&mut self, id: Option<String>) {
        if let Some(part) = id.and_then(|id| self.relations.inside(&id).map(str::to_owned)) {
            self.package.tick_related(&part);
            self.lose(Loss::Charts(1));
            self.mark("[chart]");
        }
    }

    pub(super) fn packed(&mut self, id: Option<String>) {
        if let Some(part) = id.and_then(|id| self.relations.inside(&id).map(str::to_owned)) {
            self.package.tick_related(&part);
        }
        self.lose(Loss::PackedFiles);
        self.mark("[packed file]");
    }
}

/// The address in the code of a link field.
fn link(code: &str) -> Option<String> {
    let rest = code.trim_start().strip_prefix("HYPERLINK")?;
    // `\l` names a place in this document.
    let rest = rest.trim_start().strip_prefix('"')?;
    let address = rest.split('"').next()?.trim();
    (!address.is_empty()).then(|| address.to_owned())
}
