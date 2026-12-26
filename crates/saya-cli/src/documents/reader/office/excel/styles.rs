//! How the cells of a workbook show their numbers.

use std::collections::HashMap;

use super::super::xml::{Bad, Token, Xml};
use super::code::{Format, built_in, parse};

#[derive(Debug, Default)]
pub(super) struct Styles(Vec<Format>);

impl Styles {
    pub(super) fn read(mut xml: Xml<'_>) -> Result<Self, Bad> {
        let mut codes: HashMap<u32, Format> = HashMap::new();
        let mut styles = Self::default();
        let mut in_cells = false;
        loop {
            match xml.next()? {
                Token::Open(tag) => match tag.name() {
                    "numFmt" => {
                        let code = tag.get("formatCode").unwrap_or_default();
                        // The later ones, for how a cell looks at times, have
                        // no number of their own in this list.
                        if let Some(number) = tag.number("numFmtId") {
                            codes.entry(number).or_insert_with(|| parse(&code));
                        }
                    }
                    "cellXfs" => in_cells = true,
                    "xf" if in_cells => {
                        let number = tag.number("numFmtId").unwrap_or(0);
                        let known = codes.get(&number).cloned();
                        styles.0.push(known.unwrap_or_else(|| built_in(number)));
                    }
                    _ => {}
                },
                Token::Close(tag) if tag.name() == "cellXfs" => in_cells = false,
                Token::End => return Ok(styles),
                _ => {}
            }
        }
    }

    pub(super) fn get(&self, style: usize) -> &Format {
        self.0.get(style).unwrap_or(&Format::General)
    }
}
