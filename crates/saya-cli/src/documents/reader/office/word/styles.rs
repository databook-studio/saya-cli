//! What the styles of a Word file say of a paragraph: that it is a heading,
//! an entry of a list, or hidden.

use std::collections::HashMap;

use super::super::xml::{Bad, Token, Xml};
use super::properties::{self, List};

/// A style is based on another at most this many times.
const MAX_CHAIN: usize = 20;

#[derive(Debug, Default)]
struct Style {
    based_on: Option<String>,
    heading: Option<usize>,
    list: List,
    hidden: Option<bool>,
}

#[derive(Debug, Default)]
pub(super) struct Styles(HashMap<String, Style>);

/// What a style comes to with everything it is based on.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Resolved {
    /// The level of a heading, from 1.
    pub heading: Option<usize>,
    pub list: List,
    pub hidden: bool,
}

impl Styles {
    pub(super) fn read(mut xml: Xml<'_>) -> Result<Self, Bad> {
        let mut styles = Self::default();
        let mut open: Option<(String, Style)> = None;
        loop {
            match xml.next()? {
                Token::Open(tag) => match (tag.name(), &mut open) {
                    ("style", open) => {
                        *open = Some((tag.get("styleId").unwrap_or_default(), Style::default()));
                    }
                    ("name", Some((_, style))) => {
                        let name = tag.get("val").unwrap_or_default();
                        style.heading = named_heading(&name).or(style.heading);
                    }
                    ("basedOn", Some((_, style))) => style.based_on = tag.get("val"),
                    ("pPr", Some((_, style))) => {
                        let read = properties::paragraph(&mut xml)?;
                        style.heading = style.heading.or(read.outline);
                        style.list = read.list;
                    }
                    ("rPr", Some((_, style))) => {
                        style.hidden = properties::run(&mut xml)?.hidden;
                    }
                    _ => {}
                },
                Token::Close(tag) if tag.name() == "style" => {
                    if let Some((id, style)) = open.take() {
                        styles.0.insert(id, style);
                    }
                }
                Token::End => return Ok(styles),
                _ => {}
            }
        }
    }

    pub(super) fn get(&self, id: &str) -> Resolved {
        let mut resolved = Resolved::default();
        let mut hidden = None;
        let mut next = Some(id);
        for _ in 0..MAX_CHAIN {
            let Some(style) = next.and_then(|id| self.0.get(id)) else {
                break;
            };
            resolved.heading = resolved.heading.or(style.heading);
            resolved.list = resolved.list.or(style.list);
            hidden = hidden.or(style.hidden);
            next = style.based_on.as_deref();
        }
        resolved.hidden = hidden.unwrap_or(false);
        resolved
    }
}

/// The built-in names are the same in every language Word speaks.
fn named_heading(name: &str) -> Option<usize> {
    let name = name.to_lowercase();
    if name == "title" {
        return Some(1);
    }
    let level: usize = name.strip_prefix("heading ")?.trim().parse().ok()?;
    (1..=9).contains(&level).then_some(level)
}
