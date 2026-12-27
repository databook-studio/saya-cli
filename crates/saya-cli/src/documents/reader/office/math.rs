//! The letters of an equation on one line. How they are laid out carries
//! meaning, so a fraction, a root, a raised or lowered part and the entries of
//! a matrix keep a sign for it.

use super::xml::{Bad, Tag, Xml};

#[derive(Debug, Default)]
pub(super) struct Math {
    depth: usize,
    /// The last thing read was the end of one of several parts side by side.
    after_part: bool,
}

impl Math {
    /// The sign that goes before what an element holds. True with it for the
    /// start of a new equation.
    pub(super) fn open(&mut self, name: &str, tag: &Tag<'_>) -> (Option<String>, bool) {
        let beside = std::mem::take(&mut self.after_part) && name == "e";
        if name == "oMath" {
            self.depth += 1;
            return (None, true);
        }
        if self.depth == 0 {
            return (None, false);
        }
        let sign = match name {
            "e" if beside => ", ",
            "num" | "d" | "m" => "(",
            "den" => "/(",
            "sup" => "^(",
            "sub" => "_(",
            "rad" => "√(",
            "chr" => return (tag.get("val"), false),
            _ => return (None, false),
        };
        (Some(sign.to_owned()), false)
    }

    pub(super) fn close(&mut self, name: &str) -> Option<&'static str> {
        self.after_part = false;
        if self.depth == 0 {
            return None;
        }
        match name {
            "oMath" => self.depth -= 1,
            "e" => self.after_part = true,
            "num" | "d" | "m" | "den" | "sup" | "sub" | "rad" => return Some(")"),
            "mr" => return Some("; "),
            _ => {}
        }
        None
    }

    /// The sign of a sum or an integral, whose properties were just opened. An
    /// integral is what it is when the file names none.
    pub(super) fn sum(&self, xml: &mut Xml<'_>) -> Result<Option<String>, Bad> {
        let mut sign = None;
        xml.inside(|tag| {
            if tag.name() == "chr" {
                sign = tag.get("val");
            }
        })?;
        Ok((self.depth > 0).then(|| sign.unwrap_or_else(|| "∫".to_owned())))
    }
}
