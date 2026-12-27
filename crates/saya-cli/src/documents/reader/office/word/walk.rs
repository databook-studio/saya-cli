//! One part of a Word file read forwards. What is open, a paragraph in a cell
//! in a box, is held on a stack, so that no nesting can use up the thread's.

use super::super::blocks::{Block, lose};
use super::super::math::Math;
use super::super::package::{Package, Relations};
use super::super::xml::{Bad, Tag, Token, Xml};
use super::marks::{Item, Marks};
use super::numbering::Numbering;
use super::paragraph::{Paragraph, symbol};
use super::properties;
use super::styles::Styles;
use crate::documents::limits::MAX_TEXT_BYTES;
use crate::documents::{Loss, Refusal};

/// What is open around the text now read.
pub(super) enum Frame {
    Paragraph(Paragraph),
    Table { rows: usize },
    Row { cells: Vec<String>, gone: bool },
    Cell { text: String, columns: usize },
    Shape(String),
    Item(Item),
}

/// What one part came to.
#[derive(Debug, Default)]
pub(super) struct Walked {
    pub blocks: Vec<Block>,
    pub items: Vec<Item>,
    /// The parts above and below the pages, by relation.
    pub around: Vec<String>,
    /// Losses with no block to stand by.
    pub losses: Vec<Loss>,
    pub letters: usize,
    pub pictures: usize,
    /// The part broke off.
    pub damaged: bool,
}

pub(super) struct Walk<'w, 'p> {
    pub(super) package: &'w Package<'p>,
    pub(super) relations: &'w Relations,
    styles: &'w Styles,
    pub(super) numbering: &'w mut Numbering,
    pub(super) marks: &'w mut Marks,
    pub(super) frames: Vec<Frame>,
    pub(super) walked: Walked,
    /// Losses since the last block.
    pub(super) lost: Vec<Loss>,
    pub(super) bytes: usize,
    pub(super) hidden: bool,
    in_text: bool,
    /// Whether each open alternative was read already.
    alternatives: Vec<bool>,
    /// The code of each open field, until its result begins.
    pub(super) fields: Vec<Field>,
    pub(super) math: Math,
    /// What the picture or drawing now open says of itself.
    pub(super) described: Option<String>,
    /// The end of the paragraph before was struck out.
    pub(super) joined: Option<String>,
}

#[derive(Debug, Default)]
pub(super) struct Field {
    pub code: String,
    pub linked: bool,
}

impl<'w, 'p> Walk<'w, 'p> {
    pub(super) fn new(
        package: &'w Package<'p>,
        relations: &'w Relations,
        styles: &'w Styles,
        numbering: &'w mut Numbering,
        marks: &'w mut Marks,
    ) -> Self {
        Self {
            package,
            relations,
            styles,
            numbering,
            marks,
            frames: Vec::new(),
            walked: Walked::default(),
            lost: Vec::new(),
            bytes: 0,
            hidden: false,
            in_text: false,
            alternatives: Vec::new(),
            fields: Vec::new(),
            math: Math::default(),
            described: None,
            joined: None,
        }
    }

    /// Reads the part to its end, or as far as it can be read.
    pub(super) fn read(mut self, mut xml: Xml<'_>) -> Result<Walked, Refusal> {
        loop {
            if self.bytes > MAX_TEXT_BYTES {
                return Err(Refusal::TooMuchText);
            }
            match self.step(&mut xml) {
                Ok(true) => {}
                Ok(false) => break,
                Err(Bad) => {
                    self.walked.damaged = true;
                    self.lose(Loss::Damaged);
                    break;
                }
            }
        }
        while !self.frames.is_empty() {
            self.close();
        }
        if let Some(left) = self.joined.take() {
            self.emit(left, false);
        }
        match self.walked.blocks.last_mut() {
            Some(block) => self
                .lost
                .drain(..)
                .for_each(|loss| lose(&mut block.losses, loss)),
            None => self.walked.losses.append(&mut self.lost),
        }
        Ok(self.walked)
    }

    fn step(&mut self, xml: &mut Xml<'_>) -> Result<bool, Bad> {
        match xml.next()? {
            Token::End => return Ok(false),
            Token::Text(text) if self.in_text => self.write(&text),
            Token::Text(text) => {
                // The code of a field is text of its own element.
                if let Some(field) = self
                    .fields
                    .last_mut()
                    .filter(|field| field.code.len() < 4_096)
                {
                    field.code.push_str(&text);
                }
            }
            Token::Nothing => {}
            Token::Close(tag) => match tag.name() {
                name if self.math_ends(name) => {}
                "t" => self.in_text = false,
                "p" | "tbl" | "tr" | "tc" | "txbxContent" | "footnote" | "endnote" | "comment" => {
                    self.close();
                }
                "hyperlink" => self.with_paragraph(Paragraph::end_link),
                "AlternateContent" => {
                    self.alternatives.pop();
                }
                _ => {}
            },
            Token::Open(tag) => {
                let name = tag.name().to_owned();
                self.open(&name, &tag)?;
                drop(tag);
                self.beyond(&name, xml)?;
            }
        }
        Ok(true)
    }

    /// What the start of an element says by itself.
    fn open(&mut self, name: &str, tag: &Tag<'_>) -> Result<(), Bad> {
        let (sign, equation) = self.math.open(name, tag);
        if equation {
            self.lose(Loss::Equations(1));
        }
        if let Some(sign) = sign {
            self.write(&sign);
        }
        match name {
            "t" => self.in_text = true,
            "p" => {
                let mut paragraph = Paragraph::default();
                paragraph.push(&self.joined.take().unwrap_or_default(), false);
                self.frames.push(Frame::Paragraph(paragraph));
                self.hidden = false;
            }
            "r" => self.hidden = self.paragraph().is_some_and(|open| open.style.hidden),
            "tab" | "ptab" => self.write("\t"),
            "br" | "cr" => self.write("\n"),
            "noBreakHyphen" => self.write("-"),
            "sym" => {
                let font = tag.get("font").unwrap_or_default();
                match symbol(&font, &tag.get("char").unwrap_or_default()) {
                    Some(letter) => self.write(&letter.to_string()),
                    None => self.write("\u{E000}"),
                }
            }
            "tbl" => self.frames.push(Frame::Table { rows: 0 }),
            "tr" => self.frames.push(Frame::Row {
                cells: Vec::new(),
                gone: false,
            }),
            "tc" => self.frames.push(Frame::Cell {
                text: String::new(),
                columns: 1,
            }),
            "txbxContent" => self.frames.push(Frame::Shape(String::new())),
            "footnote" | "endnote" | "comment" => self.frames.push(Frame::Item(Item {
                id: tag.get("id").unwrap_or_default(),
                author: tag.get("author"),
                text: String::new(),
            })),
            "AlternateContent" => self.alternatives.push(false),
            "ins" => self.lose(Loss::Changes(1)),
            "footnoteReference" | "endnoteReference" | "commentReference" => {
                self.refer(name, &tag.get("id").unwrap_or_default());
            }
            "hyperlink" => {
                let id = tag.relation("id").unwrap_or_default();
                let address = self.relations.outside(&id);
                self.with_paragraph(|open| open.link(address));
            }
            "fldChar" => self.field(&tag.get("fldCharType").unwrap_or_default()),
            "docPr" => self.described = tag.get("descr").filter(|text| !text.trim().is_empty()),
            "blip" => self.picture(tag.relation("embed").or_else(|| tag.relation("link"))),
            "imagedata" => {
                let id = tag.relation("id").or_else(|| tag.relation("pict"));
                self.picture(id);
            }
            "textpath" => self.write(&tag.get("string").unwrap_or_default()),
            "contentPart" => self.lose(Loss::Drawings(1)),
            "altChunk" | "subDoc" => self.packed(tag.relation("id")),
            "chart" => self.chart(tag.relation("id")),
            "relIds" => self.diagram(tag.relation("dm")),
            _ => {}
        }
        Ok(())
    }

    /// The elements whose inside is read, or passed over, as a whole.
    fn beyond(&mut self, name: &str, xml: &mut Xml<'_>) -> Result<(), Bad> {
        match name {
            "pPr" => {
                let read = properties::paragraph(xml)?;
                let style = read.style.as_deref().unwrap_or("Normal");
                let style = self.styles.get(style);
                self.walked.around.extend(read.around);
                self.with_paragraph(|open| {
                    open.style = style;
                    open.outline = read.outline;
                    open.list = read.list;
                    open.joined = read.joined;
                });
            }
            "rPr" => {
                let read = properties::run(xml)?;
                let by_style = (read.style.as_deref()).map(|style| self.styles.get(style).hidden);
                self.hidden = read.hidden.or(by_style).unwrap_or(self.hidden);
            }
            "tcPr" => {
                let read = properties::cell(xml)?;
                if let Some(Frame::Cell { columns, .. }) = self.frames.last_mut() {
                    *columns = read.columns;
                }
            }
            "trPr" => {
                let mut struck = false;
                xml.inside(|tag| struck |= tag.name() == "del")?;
                if let Some(Frame::Row { gone, .. }) = self.frames.last_mut() {
                    *gone = struck;
                }
            }
            "sectPr" => {
                let around = &mut self.walked.around;
                xml.inside(|tag| {
                    if matches!(tag.name(), "headerReference" | "footerReference") {
                        around.extend(tag.relation("id"));
                    }
                })?;
            }
            "naryPr" => {
                if let Some(sign) = self.math.sum(xml)? {
                    self.write(&sign);
                }
            }
            "tblPr" | "tblGrid" | "sdtPr" | "sdtEndPr" => {
                xml.pass()?;
            }
            "del" | "moveFrom" => {
                xml.pass()?;
                self.lose(Loss::Changes(1));
            }
            "Choice" => {
                if self.alternatives.last() == Some(&true) {
                    self.pass_related(xml)?;
                } else if let Some(read) = self.alternatives.last_mut() {
                    *read = true;
                }
            }
            "Fallback" if self.alternatives.last() == Some(&true) => self.pass_related(xml)?,
            "object" => {
                self.pass_related(xml)?;
                self.packed(None);
            }
            "checkBox" => self.write(if properties::checked(xml)? {
                "[x]"
            } else {
                "[ ]"
            }),
            "ddList" => {
                let chosen = properties::chosen(xml)?;
                self.write(&chosen);
            }
            _ => {}
        }
        Ok(())
    }
}
