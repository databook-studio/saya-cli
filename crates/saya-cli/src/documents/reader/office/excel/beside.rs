//! What a sheet has beside its cells: remarks, and the drawing laid over it.
//! And the letters columns are called by.

use std::collections::{BTreeMap, HashMap};

use super::super::blocks::{lose, one_line};
use super::super::package::{Package, Relations};
use super::super::shapes::{self, Shapes, Want};
use super::super::xml::{Bad, Token, Xml};
use crate::documents::Loss;

/// Who wrote remarks, by the name the file uses for each.
#[derive(Debug, Default)]
pub(super) struct People(HashMap<String, String>);

impl People {
    pub(super) fn read(package: &Package<'_>, relations: &Relations) -> Self {
        let mut people = Self::default();
        for part in relations.of("person") {
            let Ok(mut xml) = package.xml(part) else {
                continue;
            };
            while let Ok(token) = xml.next() {
                match token {
                    Token::Open(tag) if tag.name() == "person" => {
                        if let (Some(id), Some(name)) = (tag.get("id"), tag.get("displayName")) {
                            people.0.insert(id, one_line(&name));
                        }
                    }
                    Token::End => break,
                    _ => {}
                }
            }
        }
        people
    }
}

/// The remarks on a sheet by the cell each is on.
pub(super) fn remarks(
    package: &Package<'_>,
    relations: &Relations,
    people: &People,
) -> Result<BTreeMap<String, String>, Bad> {
    let mut remarks: BTreeMap<String, String> = BTreeMap::new();
    let mut add = |address: String, by: &str, text: &str| {
        let by = if by.is_empty() {
            String::new()
        } else {
            format!(", {by}")
        };
        let told = format!("[comment{by}: {}]", one_line(text));
        let held = remarks.entry(address).or_default();
        if !held.is_empty() {
            held.push(' ');
        }
        held.push_str(&told);
    };
    for part in relations.of("threadedComment") {
        each(
            package.xml(part)?,
            "threadedComment",
            "text",
            |tag| tag.person,
            |found| {
                let by = people.0.get(&found.by).map_or("", String::as_str);
                add(found.address, by, &found.text);
            },
        )?;
    }
    for part in relations.of("comments") {
        let mut authors = Vec::new();
        each_author(package.xml(part)?, &mut authors)?;
        each(
            package.xml(part)?,
            "comment",
            "t",
            |tag| tag.author,
            |found| {
                // A copy of a newer remark, for programs that do not know those.
                if found.text.trim_start().starts_with("[Threaded comment]") {
                    return;
                }
                let by = found
                    .by
                    .parse::<usize>()
                    .ok()
                    .and_then(|at| authors.get(at));
                add(found.address, by.map_or("", String::as_str), &found.text);
            },
        )?;
    }
    Ok(remarks)
}

struct Found {
    address: String,
    by: String,
    text: String,
}

/// The two ways a remark names its author.
struct By {
    person: Option<String>,
    author: Option<String>,
}

fn each(
    mut xml: Xml<'_>,
    element: &str,
    words: &str,
    by: fn(By) -> Option<String>,
    mut done: impl FnMut(Found),
) -> Result<(), Bad> {
    let mut open: Option<Found> = None;
    let mut in_text = false;
    loop {
        match xml.next()? {
            Token::Open(tag) if tag.name() == element => {
                open = Some(Found {
                    address: tag.get("ref").unwrap_or_default(),
                    by: by(By {
                        person: tag.get("personId"),
                        author: tag.get("authorId"),
                    })
                    .unwrap_or_default(),
                    text: String::new(),
                });
            }
            Token::Open(tag) => in_text = tag.name() == words,
            Token::Text(text) if in_text => {
                if let Some(found) = &mut open {
                    found.text.push_str(&text);
                }
            }
            Token::Close(tag) => {
                in_text = false;
                if tag.name() == element
                    && let Some(found) = open.take()
                {
                    done(found);
                }
            }
            Token::End => return Ok(()),
            _ => {}
        }
    }
}

fn each_author(mut xml: Xml<'_>, authors: &mut Vec<String>) -> Result<(), Bad> {
    loop {
        match xml.next()? {
            Token::Open(tag) if tag.name() == "author" => {
                drop(tag);
                authors.push(one_line(&xml.text()?));
            }
            Token::Open(tag) if tag.name() == "commentList" => return Ok(()),
            Token::End => return Ok(()),
            _ => {}
        }
    }
}

/// The words, pictures and charts laid over a sheet.
pub(super) fn drawing(package: &Package<'_>, relations: &Relations) -> Shapes {
    let mut all = Shapes::default();
    for part in relations.of("drawing") {
        let read = package
            .relations(part)
            .and_then(|related| shapes::read(package, part, &related, Want::Plain));
        match read {
            Ok(more) => {
                all.lines.extend(more.lines);
                all.letters += more.letters;
                all.pictures += more.pictures;
                for loss in more.losses {
                    lose(&mut all.losses, loss);
                }
            }
            Err(Bad) => lose(&mut all.losses, Loss::Damaged),
        }
    }
    all
}

/// Whether text is the address of one cell.
pub(super) fn is_address(text: &str) -> bool {
    let letters = text.bytes().take_while(u8::is_ascii_uppercase).count();
    let digits = &text[letters..];
    (1..=3).contains(&letters)
        && (1..=7).contains(&digits.len())
        && digits.bytes().all(|b| b.is_ascii_digit())
}

/// The number of the column an address starts with, from 1.
pub(super) fn column_of(address: &str) -> u32 {
    let letters = address.bytes().take_while(u8::is_ascii_uppercase);
    letters.fold(0, |column, letter| {
        column * 26 + u32::from(letter - b'A') + 1
    })
}

pub(super) fn column_name(mut column: u32) -> String {
    let mut name = Vec::new();
    while column > 0 {
        column -= 1;
        name.push(b'A' + u8::try_from(column % 26).unwrap_or(0));
        column /= 26;
    }
    name.reverse();
    String::from_utf8(name).unwrap_or_default()
}

/// Ranges of columns as they are called.
pub(super) fn columns(ranges: &[(u32, u32)]) -> Vec<String> {
    let called = |(from, to): &(u32, u32)| {
        if from == to {
            column_name(*from)
        } else {
            format!("{}:{}", column_name(*from), column_name(*to))
        }
    };
    ranges.iter().map(called).collect()
}
