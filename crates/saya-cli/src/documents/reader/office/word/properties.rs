//! What a paragraph and a run of letters say of themselves.

use super::super::xml::{Bad, Token, Xml};

/// The list a paragraph belongs to, and how deep in it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct List {
    /// `Some(0)` takes the paragraph out of the list its style names.
    pub number: Option<u32>,
    pub level: Option<usize>,
}

impl List {
    pub(super) fn or(self, other: Self) -> Self {
        Self {
            number: self.number.or(other.number),
            level: self.level.or(other.level),
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Paragraph {
    pub style: Option<String>,
    pub outline: Option<usize>,
    pub list: List,
    /// Its end was struck out: it goes on in the next one.
    pub joined: bool,
    /// The parts a section that ends here has above and below its pages.
    pub around: Vec<String>,
}

#[derive(Debug, Default)]
pub(super) struct Run {
    pub style: Option<String>,
    pub hidden: Option<bool>,
}

/// Reads the properties just opened to their end.
pub(super) fn paragraph(xml: &mut Xml<'_>) -> Result<Paragraph, Bad> {
    let mut read = Paragraph::default();
    let mut depth = 1;
    while depth > 0 {
        match xml.next()? {
            Token::Open(tag) => match tag.name() {
                // How it was before a change.
                "pPrChange" => {
                    xml.pass()?;
                }
                name => {
                    match name {
                        "pStyle" => read.style = tag.get("val"),
                        "outlineLvl" => {
                            let level = tag.number::<usize>("val").filter(|level| *level < 9);
                            read.outline = level.map(|level| level + 1);
                        }
                        "numId" => read.list.number = tag.number("val"),
                        "ilvl" => read.list.level = tag.number("val"),
                        "del" => read.joined = true,
                        "headerReference" | "footerReference" => {
                            read.around.extend(tag.relation("id"));
                        }
                        _ => {}
                    }
                    depth += 1;
                }
            },
            Token::Close(_) => depth -= 1,
            Token::End => return Err(Bad),
            _ => {}
        }
    }
    Ok(read)
}

pub(super) fn run(xml: &mut Xml<'_>) -> Result<Run, Bad> {
    let mut read = Run::default();
    let mut depth = 1;
    while depth > 0 {
        match xml.next()? {
            Token::Open(tag) if tag.name() == "rPrChange" => {
                xml.pass()?;
            }
            Token::Open(tag) => {
                match tag.name() {
                    "vanish" => read.hidden = Some(tag.on()),
                    "rStyle" => read.style = tag.get("val"),
                    _ => {}
                }
                depth += 1;
            }
            Token::Close(_) => depth -= 1,
            Token::End => return Err(Bad),
            _ => {}
        }
    }
    Ok(read)
}

/// What a table cell says of itself.
#[derive(Debug, Default)]
pub(super) struct Cell {
    /// How many columns it covers.
    pub columns: usize,
}

pub(super) fn cell(xml: &mut Xml<'_>) -> Result<Cell, Bad> {
    let mut columns = 1;
    xml.inside(|tag| {
        if tag.name() == "gridSpan" {
            columns = tag.number("val").unwrap_or(1);
        }
    })?;
    Ok(Cell {
        // No table has more, whatever it says.
        columns: columns.clamp(1, 63),
    })
}

/// Whether the box of an older form is ticked.
pub(super) fn checked(xml: &mut Xml<'_>) -> Result<bool, Bad> {
    let (mut stated, mut usual) = (None, false);
    xml.inside(|tag| match tag.name() {
        "checked" => stated = Some(tag.on()),
        "default" => usual = tag.on(),
        _ => {}
    })?;
    Ok(stated.unwrap_or(usual))
}

/// The entry chosen in the list of an older form.
pub(super) fn chosen(xml: &mut Xml<'_>) -> Result<String, Bad> {
    let (mut at, mut entries) = (0, Vec::new());
    xml.inside(|tag| match tag.name() {
        "result" => at = tag.number("val").unwrap_or(0),
        "listEntry" => entries.push(tag.get("val").unwrap_or_default()),
        _ => {}
    })?;
    Ok(entries.into_iter().nth(at).unwrap_or_default())
}
