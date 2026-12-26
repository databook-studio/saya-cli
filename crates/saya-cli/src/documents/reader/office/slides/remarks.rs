//! Remarks about a slide, in the two forms the format has had.

use std::collections::HashMap;

use super::super::blocks::one_line;
use super::super::package::{Package, Relations};
use super::super::xml::{Bad, Token};

/// Who wrote, by number. A name that cannot be read is left out.
#[derive(Debug, Default)]
pub(super) struct Authors(HashMap<String, String>);

impl Authors {
    pub(super) fn read(package: &Package<'_>, relations: &Relations) -> Self {
        let mut authors = Self::default();
        for part in relations
            .of("commentAuthors")
            .into_iter()
            .chain(relations.of("authors"))
        {
            let Ok(mut xml) = package.xml(part) else {
                continue;
            };
            while let Ok(token) = xml.next() {
                match token {
                    Token::Open(tag) if matches!(tag.name(), "cmAuthor" | "author") => {
                        if let (Some(id), Some(name)) = (tag.get("id"), tag.get("name")) {
                            authors.0.insert(id, one_line(&name));
                        }
                    }
                    Token::End => break,
                    _ => {}
                }
            }
        }
        authors
    }
}

pub(super) fn lines(
    package: &Package<'_>,
    part: &str,
    authors: &Authors,
) -> Result<Vec<String>, Bad> {
    let mut xml = package.xml(part)?;
    let mut lines = Vec::new();
    // An answer stands inside the remark it is to, and before its text.
    let mut answers = Vec::new();
    let mut open: Vec<(String, String)> = Vec::new();
    let mut in_text = false;
    let told = |(author, text): (String, String), word: &str| {
        let by = authors.0.get(&author);
        let by = by.map_or(String::new(), |name| format!(", {name}"));
        format!("[{word}{by}: {}]", one_line(&text))
    };
    loop {
        match xml.next()? {
            Token::Open(tag) => match tag.name() {
                "cm" | "reply" => {
                    open.push((tag.get("authorId").unwrap_or_default(), String::new()));
                }
                name => in_text = matches!(name, "text" | "t"),
            },
            Token::Text(text) if in_text => {
                if let Some((_, held)) = open.last_mut() {
                    held.push_str(&text);
                }
            }
            Token::Close(tag) => {
                in_text = false;
                match tag.name() {
                    "p" => {
                        if let Some((_, held)) = open.last_mut() {
                            held.push('\n');
                        }
                    }
                    "reply" => answers.extend(open.pop().map(|done| told(done, "answer"))),
                    "cm" => {
                        lines.extend(open.pop().map(|done| told(done, "comment")));
                        lines.append(&mut answers);
                    }
                    _ => {}
                }
            }
            Token::End => return Ok(lines),
            _ => {}
        }
    }
}
