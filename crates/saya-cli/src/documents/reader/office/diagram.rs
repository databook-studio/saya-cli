//! The words of a diagram. They are kept apart from how it is drawn.

use super::package::Package;
use super::xml::{Bad, Token};

/// The text of each shape of a diagram, in the order the file holds them.
pub(super) fn lines(package: &Package<'_>, part: &str) -> Result<Vec<String>, Bad> {
    let mut xml = package.xml(part)?;
    let mut lines = Vec::new();
    let mut line = String::new();
    // The element around a body has the same name as the one around letters:
    // what follows it is another element, never a letter.
    let mut in_text = false;
    loop {
        match xml.next()? {
            Token::Open(tag) => in_text = tag.name() == "t",
            Token::Text(text) if in_text => line.push_str(&text),
            Token::Close(tag) => match tag.name() {
                "p" => {
                    let done = std::mem::take(&mut line);
                    if !done.trim().is_empty() {
                        lines.push(done.trim().to_owned());
                    }
                }
                "t" => in_text = false,
                _ => {}
            },
            Token::End => return Ok(lines),
            _ => {}
        }
    }
}
