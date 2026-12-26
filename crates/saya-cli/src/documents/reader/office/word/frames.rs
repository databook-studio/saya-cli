//! Writing into what is open, and what closing it gives to what is around it.

use super::super::blocks::{Block, lose, row};
use super::super::xml::{Bad, Xml};
use super::super::{diagram, letters};
use super::paragraph::{Paragraph, private};
use super::walk::{Frame, Walk};
use crate::documents::Loss;

impl Walk<'_, '_> {
    /// Passes over an element whose parts are told of in another way.
    pub(super) fn pass_related(&mut self, xml: &mut Xml<'_>) -> Result<(), Bad> {
        for id in xml.pass()? {
            if let Some(part) = self.relations.inside(&id) {
                self.package.tick_related(part);
            }
        }
        Ok(())
    }

    /// Writes the sign an equation ends a part of with. True when there is one.
    pub(super) fn math_ends(&mut self, name: &str) -> bool {
        let sign = self.math.close(name);
        sign.inspect(|sign| self.write(sign)).is_some()
    }

    /// Text of the file. A letter that only its font has a meaning for is
    /// marked and counted.
    pub(super) fn write(&mut self, text: &str) {
        let unnamed = text.chars().filter(|c| private(*c)).count();
        let text = if unnamed > 0 {
            self.lose(Loss::Letters(unnamed));
            text.replace(private, "\u{FFFD}")
        } else {
            text.to_owned()
        };
        self.walked.letters += letters(&text);
        self.mark(&text);
    }

    /// A mark written here, which is no text of the file.
    pub(super) fn mark(&mut self, text: &str) {
        self.bytes += text.len();
        let hidden = self.hidden;
        match self.frames.last_mut() {
            Some(Frame::Paragraph(open)) => open.push(text, hidden),
            // Text outside a paragraph is odd, and still text.
            _ if !text.trim().is_empty() => self.emit(text.to_owned(), true),
            _ => {}
        }
    }

    pub(super) fn below(&mut self, text: String) {
        self.bytes += text.len();
        self.walked.letters += letters(&text);
        if let Some(open) = self.paragraph() {
            open.after.push(text);
        } else {
            self.emit(text, true);
        }
    }

    pub(super) fn lose(&mut self, loss: Loss) {
        lose(&mut self.lost, loss);
    }

    pub(super) fn a_picture(&mut self) {
        self.walked.pictures += 1;
        self.lose(Loss::Pictures(1));
    }

    pub(super) fn paragraph(&mut self) -> Option<&mut Paragraph> {
        self.frames.iter_mut().rev().find_map(|frame| match frame {
            Frame::Paragraph(open) => Some(open),
            _ => None,
        })
    }

    pub(super) fn with_paragraph(&mut self, act: impl FnOnce(&mut Paragraph)) {
        if let Some(open) = self.paragraph() {
            act(open);
        }
    }

    pub(super) fn diagram(&mut self, id: Option<String>) {
        let part = id.and_then(|id| self.relations.inside(&id).map(str::to_owned));
        let Some(part) = part else { return };
        match diagram::lines(self.package, &part) {
            Ok(lines) if lines.is_empty() => {}
            Ok(lines) => self.below(format!("[diagram] {}", lines.join("; "))),
            Err(_) => self.lose(Loss::Damaged),
        }
        self.package.tick_related(&part);
    }

    /// Ends what was opened last and gives it to what is around it.
    pub(super) fn close(&mut self) {
        match self.frames.pop() {
            Some(Frame::Paragraph(mut open)) => {
                let list = open.list.or(open.style.list);
                let mark = self.numbering.mark(list);
                let tight = mark.is_some();
                if open.joined {
                    // The room between two words can be the end of this one.
                    let room = if open.text.ends_with(' ') { " " } else { "" };
                    self.joined = Some(open.finish(None) + room);
                } else {
                    let whole = open.finish(mark);
                    self.emit(whole, tight);
                }
            }
            Some(Frame::Cell { text, columns }) => {
                if let Some(Frame::Row { cells, .. }) = self.frames.last_mut() {
                    cells.push(text);
                    cells.extend(std::iter::repeat_n(String::new(), columns - 1));
                } else {
                    self.emit(text, false);
                }
            }
            Some(Frame::Row { cells, gone }) => {
                let mut first = true;
                if let Some(Frame::Table { rows }) = self.frames.last_mut() {
                    first = *rows == 0;
                    *rows += 1;
                }
                if !gone && cells.iter().any(|cell| !cell.trim().is_empty()) {
                    self.emit(row(&cells), !first);
                }
            }
            Some(Frame::Shape(text)) if !text.trim().is_empty() => {
                self.with_paragraph(|open| open.after.push(format!("[text box] {text}")));
                if self.paragraph().is_none() {
                    self.emit(format!("[text box] {text}"), false);
                }
            }
            Some(Frame::Item(item)) => self.walked.items.push(item),
            Some(Frame::Table { .. } | Frame::Shape(_)) | None => {}
        }
    }

    /// Gives finished text to the nearest thing that holds text, or to the
    /// document itself.
    pub(super) fn emit(&mut self, text: String, tight: bool) {
        if text.trim().is_empty() {
            return;
        }
        for frame in self.frames.iter_mut().rev() {
            match frame {
                Frame::Cell { text: held, .. } | Frame::Shape(held) => {
                    return joined(held, &text);
                }
                Frame::Item(item) => return joined(&mut item.text, &text),
                _ => {}
            }
        }
        self.walked.blocks.push(Block {
            text,
            tight,
            losses: std::mem::take(&mut self.lost),
        });
    }
}

fn joined(held: &mut String, text: &str) {
    if !held.is_empty() {
        held.push('\n');
    }
    held.push_str(text);
}
