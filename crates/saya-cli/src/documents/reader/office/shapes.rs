//! The shapes of a slide, and of a drawing on a sheet: boxes of text, tables,
//! pictures and charts, in the order the file holds them, which is from the
//! back to the front and in most files the order they are read in.

use super::blocks::{lose, row};
use super::math::Math;
use super::package::{Package, Relations};
use super::xml::{Bad, Tag, Token, Xml};
use super::{diagram, letters};
use crate::documents::Loss;

/// What is wanted of a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Want {
    Slide,
    /// Text a person typed beside a slide, or on a sheet: no list marks.
    Plain,
    /// What a layout shows on every slide, not the places it keeps free.
    Fixed,
}

#[derive(Debug, Default)]
pub(super) struct Shapes {
    pub lines: Vec<String>,
    pub losses: Vec<Loss>,
    pub letters: usize,
    pub pictures: usize,
    /// The part shows nothing where it is used, as a hidden slide does.
    pub hidden: bool,
    /// The part does not show what its master does.
    pub without_master: bool,
}

#[derive(Default)]
struct Line {
    text: String,
    level: usize,
    /// Its mark, when it states one itself.
    mark: Option<Mark>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    None,
    Bullet,
    Number(u32),
}

struct Reading<'r, 'p> {
    package: &'r Package<'p>,
    relations: &'r Relations,
    want: Want,
    out: Shapes,
    /// The kind of place the open shape fills, if it fills one.
    place: Option<String>,
    line: Option<Line>,
    /// How far each level of a numbered list has counted.
    counted: [u32; 9],
    cell: Option<String>,
    cells: Vec<String>,
    link: Option<String>,
    described: Option<String>,
    alternatives: Vec<bool>,
    in_text: bool,
    math: Math,
}

pub(super) fn read(
    package: &Package<'_>,
    part: &str,
    relations: &Relations,
    want: Want,
) -> Result<Shapes, Bad> {
    let mut xml = package.xml(part)?;
    let mut reading = Reading {
        package,
        relations,
        want,
        out: Shapes::default(),
        place: None,
        line: None,
        counted: [0; 9],
        cell: None,
        cells: Vec::new(),
        link: None,
        described: None,
        alternatives: Vec::new(),
        in_text: false,
        math: Math::default(),
    };
    loop {
        match reading.step(&mut xml) {
            Ok(true) => {}
            Ok(false) => break,
            // What came before is kept; a part with nothing is no part.
            Err(Bad) if reading.out.lines.is_empty() => return Err(Bad),
            Err(Bad) => {
                reading.end_line();
                reading.lose(Loss::Damaged);
                break;
            }
        }
    }
    Ok(reading.out)
}

impl Reading<'_, '_> {
    fn step(&mut self, xml: &mut Xml<'_>) -> Result<bool, Bad> {
        match xml.next()? {
            Token::End => return Ok(false),
            Token::Text(text) if self.in_text => self.write(&text),
            Token::Text(_) | Token::Nothing => {}
            Token::Close(tag) => match tag.name() {
                name if self.math_ends(name) => {}
                "t" => self.in_text = false,
                "r" | "fld" => self.end_link(),
                "p" => self.end_line(),
                "sp" | "cxnSp" => self.place = None,
                "tc" => {
                    self.cells.extend(self.cell.take());
                }
                "tr" => {
                    let cells = std::mem::take(&mut self.cells);
                    if cells.iter().any(|cell| !cell.trim().is_empty()) {
                        self.out.lines.push(row(&cells));
                    }
                }
                "AlternateContent" => {
                    self.alternatives.pop();
                }
                _ => {}
            },
            Token::Open(tag) => {
                let name = tag.name().to_owned();
                self.open(&name, &tag);
                drop(tag);
                self.beyond(&name, xml)?;
            }
        }
        Ok(true)
    }

    fn open(&mut self, name: &str, tag: &Tag<'_>) {
        let (sign, equation) = self.math.open(name, tag);
        if equation {
            self.lose(Loss::Equations(1));
        }
        if let Some(sign) = sign {
            self.write(&sign);
        }
        match name {
            "t" => self.in_text = true,
            "sld" | "sldLayout" => {
                let off = |name| {
                    tag.get(name)
                        .is_some_and(|value| value == "0" || value == "false")
                };
                self.out.hidden = off("show");
                self.out.without_master = off("showMasterSp");
            }
            "ph" => self.place = Some(tag.get("type").unwrap_or_else(|| "obj".to_owned())),
            "txBody" => self.counted = [0; 9],
            "p" => self.line = Some(Line::default()),
            "pPr" => {
                if let Some(line) = &mut self.line {
                    line.level = tag.number::<usize>("lvl").unwrap_or(0).min(8);
                }
            }
            "buNone" => self.set_mark(Mark::None),
            "buChar" | "buBlip" => self.set_mark(Mark::Bullet),
            "buAutoNum" => self.set_mark(Mark::Number(tag.number("startAt").unwrap_or(1))),
            "br" => self.write("\n"),
            "tc" => {
                // The cells a wide one covers are in the file, and empty.
                self.cell = Some(String::new());
            }
            "hlinkClick" if self.line.is_some() => {
                let id = tag.relation("id").unwrap_or_default();
                self.link = self.relations.outside(&id).map(str::to_owned);
            }
            "cNvPr" => self.described = tag.get("descr").filter(|text| !text.trim().is_empty()),
            "blip" => {
                self.tick(
                    tag.relation("embed").or_else(|| tag.relation("link")),
                    false,
                );
                self.out.pictures += 1;
                self.lose(Loss::Pictures(1));
                let words = self.described.take();
                self.out.letters += words.as_deref().map_or(0, letters);
                let words = words.map_or(String::new(), |words| format!(": {words}"));
                self.add(format!("[picture{words}]"));
            }
            "videoFile" | "audioFile" | "wavAudioFile" | "quickTimeFile" => {
                self.tick(
                    tag.relation("link").or_else(|| tag.relation("embed")),
                    false,
                );
                self.lose(Loss::Media(1));
                self.add("[sound or film]".to_owned());
            }
            "chart" => {
                if self.tick(tag.relation("id"), true) {
                    self.lose(Loss::Charts(1));
                    self.add("[chart]".to_owned());
                }
            }
            "relIds" => self.diagram(tag.relation("dm")),
            "oleObj" => {
                self.tick(tag.relation("id"), true);
                self.lose(Loss::PackedFiles);
                self.add("[packed file]".to_owned());
            }
            "contentPart" => {
                self.tick(tag.relation("id"), true);
                self.lose(Loss::Drawings(1));
            }
            "AlternateContent" => self.alternatives.push(false),
            _ => {}
        }
    }

    fn beyond(&mut self, name: &str, xml: &mut Xml<'_>) -> Result<(), Bad> {
        if name == "naryPr" {
            if let Some(sign) = self.math.sum(xml)? {
                self.write(&sign);
            }
            return Ok(());
        }
        let read_already = self.alternatives.last() == Some(&true);
        let pass = match name {
            "Choice" if !read_already => {
                if let Some(read) = self.alternatives.last_mut() {
                    *read = true;
                }
                false
            }
            "Choice" | "Fallback" => read_already,
            // How it moves, how its ground looks, and what other programs add.
            "timing" | "transition" | "bg" | "extLst" | "oleObj" | "tblPr" | "ln" => true,
            _ => false,
        };
        if pass {
            for id in xml.pass()? {
                self.tick(Some(id), true);
            }
        }
        Ok(())
    }

    fn math_ends(&mut self, name: &str) -> bool {
        let sign = self.math.close(name);
        sign.inspect(|sign| self.write(sign)).is_some()
    }

    fn tick(&self, id: Option<String>, related: bool) -> bool {
        let Some(id) = id else { return false };
        if let Some(part) = self.relations.inside(&id) {
            if related {
                self.package.tick_related(part);
            } else {
                self.package.tick(part);
            }
        }
        self.relations.get(&id).is_some()
    }

    fn lose(&mut self, loss: Loss) {
        lose(&mut self.out.losses, loss);
    }

    fn set_mark(&mut self, mark: Mark) {
        if let Some(line) = &mut self.line {
            line.mark = Some(mark);
        }
    }

    fn write(&mut self, text: &str) {
        if let Some(line) = &mut self.line {
            line.text.push_str(text);
        }
    }

    fn end_link(&mut self) {
        let Some(address) = self.link.take() else {
            return;
        };
        let shown = address.strip_prefix("mailto:").unwrap_or(&address);
        let there = (self.line.as_ref())
            .is_some_and(|line| line.text.contains(shown.trim_end_matches('/')));
        if !there {
            let address: String = address.chars().take(2_000).collect();
            self.write(&format!(" <{address}>"));
        }
    }

    fn end_line(&mut self) {
        let Some(line) = self.line.take() else { return };
        let place = self.place.as_deref();
        // The number of a slide is told with it.
        let kept = self.want == Want::Fixed && place.is_some();
        if line.text.trim().is_empty() || kept || place == Some("sldNum") {
            return;
        }
        self.out.letters += letters(&line.text);
        let text = line.text.trim_end();
        if let Some(cell) = &mut self.cell {
            if !cell.is_empty() {
                cell.push('\n');
            }
            cell.push_str(text);
            return;
        }
        if matches!(place, Some("title" | "ctrTitle")) && self.want == Want::Slide {
            return self
                .out
                .lines
                .push(format!("# {}", text.replace('\n', " ")));
        }
        let listed = self.want == Want::Slide && matches!(place, Some("obj" | "body"));
        let usual = if listed { Mark::Bullet } else { Mark::None };
        let room = "  ".repeat(line.level);
        let written = match line.mark.unwrap_or(usual) {
            Mark::None => format!("{room}{text}"),
            Mark::Bullet => format!("{room}- {}", text.trim_start()),
            Mark::Number(first) => {
                let counted = &mut self.counted[line.level];
                *counted = (*counted + 1).max(first);
                format!("{room}{counted}. {}", text.trim_start())
            }
        };
        self.counted[line.level + 1..].fill(0);
        self.out.lines.push(written);
    }

    /// Adds a mark written here at the place now read.
    fn add(&mut self, text: String) {
        if self.want == Want::Fixed {
            return;
        }
        match (&mut self.cell, &mut self.line) {
            (Some(cell), None) => cell.push_str(&text),
            (_, Some(line)) => line.text.push_str(&text),
            (None, None) => self.out.lines.push(text),
        }
    }

    fn diagram(&mut self, id: Option<String>) {
        let part = id.and_then(|id| self.relations.inside(&id).map(str::to_owned));
        let Some(part) = part else { return };
        match diagram::lines(self.package, &part) {
            Ok(lines) if lines.is_empty() => {}
            Ok(lines) => {
                self.out.letters += lines.iter().map(|line| letters(line)).sum::<usize>();
                self.add(format!("[diagram] {}", lines.join("; ")));
            }
            Err(Bad) => self.lose(Loss::Damaged),
        }
        self.package.tick_related(&part);
    }
}
