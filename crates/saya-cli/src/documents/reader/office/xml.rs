//! One XML part, read forwards. Elements are told by their local names: the
//! strict and the usual form of the format differ in namespaces only. A part
//! that declares a document type is refused, so no entity is ever defined.

use std::io::{BufRead, Cursor, Read as _};

use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use super::zip::Archive;

/// Deeper than any program nests, and nothing here recurses.
const MAX_DEPTH: usize = 1_000;
/// The most bytes of a part in another encoding than UTF-8.
const MAX_CONVERTED: usize = 16 * 1024 * 1024;

/// The part cannot be read any further.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Bad;

pub(super) enum Token<'t> {
    Open(Tag<'t>),
    Close(Ended<'t>),
    Text(String),
    /// A remark or an instruction of the file, which says nothing.
    Nothing,
    End,
}

/// The end of an element.
pub(super) struct Ended<'t>(BytesEnd<'t>);

impl Ended<'_> {
    pub(super) fn name(&self) -> &str {
        local(self.0.name().0)
    }
}

/// The start of an element.
pub(super) struct Tag<'t>(BytesStart<'t>);

impl Tag<'_> {
    pub(super) fn name(&self) -> &str {
        local(self.0.name().0)
    }

    /// An attribute by its local name.
    pub(super) fn get(&self, name: &str) -> Option<String> {
        self.find(|key| local(key) == name)
    }

    /// An attribute that names a relation: always one with a prefix, where a
    /// plain one of the same name is a number of the element.
    pub(super) fn relation(&self, name: &str) -> Option<String> {
        self.find(|key| key.contains(':') && !key.starts_with("xml") && local(key) == name)
    }

    /// Every attribute whose value names a relation, whatever it is for.
    fn relations(&self) -> Vec<String> {
        let mut all = self.0.attributes();
        let all = all.with_checks(false).flatten();
        all.filter(|found| found.key.0.contains(':'))
            .filter_map(|found| found.normalized_value(XmlVersion::Implicit1_0).ok())
            .map(|value| value.into_owned())
            .collect()
    }

    pub(super) fn number<N: std::str::FromStr>(&self, name: &str) -> Option<N> {
        self.get(name)?.trim().parse().ok()
    }

    /// Whether a switch is on: stated with no value, or with a true one.
    pub(super) fn on(&self) -> bool {
        self.get("val")
            .is_none_or(|value| !matches!(value.as_str(), "0" | "false" | "off" | "none"))
    }

    /// Whether an attribute is stated and true.
    pub(super) fn is(&self, name: &str) -> bool {
        self.get(name)
            .is_some_and(|value| matches!(value.as_str(), "1" | "true" | "on"))
    }

    fn find(&self, wanted: impl Fn(&str) -> bool) -> Option<String> {
        let mut all = self.0.attributes();
        let found = all
            .with_checks(false)
            .flatten()
            .find(|found| wanted(found.key.0))?;
        Some(readable(
            &found.normalized_value(XmlVersion::Implicit1_0).ok()?,
        ))
    }
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// Text without the control characters no program writes on purpose.
fn readable(text: &str) -> String {
    let odd = |c: char| c.is_control() && !matches!(c, '\n' | '\t');
    if text.contains(odd) {
        text.replace("\r\n", "\n").replace(odd, " ")
    } else {
        text.to_owned()
    }
}

pub(super) struct Xml<'a> {
    reader: Reader<Box<dyn BufRead + 'a>>,
    held: Vec<u8>,
    depth: usize,
}

impl<'a> Xml<'a> {
    pub(super) fn open(archive: &'a Archive<'a>, number: usize) -> Result<Self, Bad> {
        let mut part = archive.read(number).ok_or(Bad)?;
        let start = part.fill_buf().map_err(|_| Bad)?;
        let source: Box<dyn BufRead + 'a> = match start.get(..2) {
            Some([0xFF, 0xFE]) => converted(part, u16::from_le_bytes)?,
            Some([0xFE, 0xFF]) => converted(part, u16::from_be_bytes)?,
            _ => Box::new(part),
        };
        let mut reader = Reader::from_reader(source);
        reader.config_mut().expand_empty_elements = true;
        Ok(Self {
            reader,
            held: Vec::new(),
            depth: 0,
        })
    }

    /// The next piece. The names in it are held until the one after is asked for.
    pub(super) fn next(&mut self) -> Result<Token<'_>, Bad> {
        self.held.clear();
        let event = self.reader.read_event_into(&mut self.held);
        Ok(match event.map_err(|_| Bad)? {
            Event::Start(_) if self.depth == MAX_DEPTH => return Err(Bad),
            Event::Start(tag) => {
                self.depth += 1;
                Token::Open(Tag(tag))
            }
            Event::End(tag) => {
                self.depth = self.depth.saturating_sub(1);
                Token::Close(Ended(tag))
            }
            Event::Text(text) => Token::Text(readable(&text.xml10_content())),
            Event::CData(text) => Token::Text(readable(&text.xml10_content())),
            Event::GeneralRef(name) => {
                let letter = match name.resolve_char_ref().map_err(|_| Bad)? {
                    Some(letter) => letter.to_string(),
                    None => resolve_predefined_entity(&name).ok_or(Bad)?.to_owned(),
                };
                Token::Text(readable(&letter))
            }
            // An entity could be defined here, and no program writes one.
            Event::DocType(_) => return Err(Bad),
            Event::Eof if self.depth == 0 => Token::End,
            Event::Eof => return Err(Bad),
            Event::Empty(_) | Event::Comment(_) | Event::Decl(_) | Event::PI(_) => Token::Nothing,
        })
    }

    /// Passes over the element just opened, and gives the relations it names.
    pub(super) fn pass(&mut self) -> Result<Vec<String>, Bad> {
        let outside = self.depth - 1;
        let mut named = Vec::new();
        while self.depth > outside {
            if let Token::Open(tag) = self.next()? {
                named.extend(tag.relations());
            }
        }
        Ok(named)
    }

    /// The text of the element just opened, whatever it is nested in.
    pub(super) fn text(&mut self) -> Result<String, Bad> {
        let outside = self.depth - 1;
        let mut text = String::new();
        while self.depth > outside {
            if let Token::Text(more) = self.next()? {
                text.push_str(&more);
            }
        }
        Ok(text)
    }

    /// Calls `each` for every element inside the one just opened.
    pub(super) fn inside(&mut self, mut each: impl FnMut(&Tag<'_>)) -> Result<(), Bad> {
        let outside = self.depth - 1;
        while self.depth > outside {
            if let Token::Open(tag) = self.next()? {
                each(&tag);
            }
        }
        Ok(())
    }
}

/// A part in one of the two encodings XML may have beside UTF-8, as UTF-8.
fn converted<'a>(
    part: impl BufRead,
    unit: fn([u8; 2]) -> u16,
) -> Result<Box<dyn BufRead + 'a>, Bad> {
    let mut bytes = Vec::new();
    let mut part = part.take(MAX_CONVERTED as u64 + 1);
    part.read_to_end(&mut bytes).map_err(|_| Bad)?;
    if bytes.len() > MAX_CONVERTED || bytes.len() % 2 != 0 {
        return Err(Bad);
    }
    let units = bytes.as_chunks().0.iter().skip(1).map(|two| unit(*two));
    let text: Result<String, _> = char::decode_utf16(units).collect();
    Ok(Box::new(Cursor::new(text.map_err(|_| Bad)?.into_bytes())))
}
