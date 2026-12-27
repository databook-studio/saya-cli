//! The texts cells share. There can be a million of them, so they are held in
//! one piece.

use super::super::xml::{Bad, Token, Xml};

/// The most of them held; a workbook with more has more than can be read.
const MAX_BYTES: usize = 96 * 1024 * 1024;

#[derive(Debug, Default)]
pub(super) struct Strings {
    text: String,
    ends: Vec<usize>,
    /// The part broke off: cells may name texts that are not here.
    pub broken: bool,
}

impl Strings {
    pub(super) fn read(mut xml: Xml<'_>) -> Result<Self, Bad> {
        let mut read = Self::default();
        let mut in_text = false;
        loop {
            match xml.next() {
                Ok(Token::Open(tag)) => match tag.name() {
                    "t" => in_text = true,
                    // How a word is said, beside how it is written.
                    "rPh" => {
                        read.broken = xml.pass().is_err();
                        if read.broken {
                            return Ok(read);
                        }
                    }
                    _ => {}
                },
                Ok(Token::Text(text)) if in_text => {
                    if read.text.len() + text.len() > MAX_BYTES {
                        return Err(Bad);
                    }
                    read.text.push_str(&text);
                }
                Ok(Token::Close(tag)) => match tag.name() {
                    "t" => in_text = false,
                    "si" => read.ends.push(read.text.len()),
                    _ => {}
                },
                Ok(Token::End) => return Ok(read),
                Ok(_) => {}
                Err(Bad) => {
                    read.broken = true;
                    return Ok(read);
                }
            }
        }
    }

    pub(super) fn get(&self, at: usize) -> Option<&str> {
        let end = *self.ends.get(at)?;
        let start = at.checked_sub(1).map_or(0, |before| self.ends[before]);
        self.text.get(start..end)
    }
}

/// Letters XML cannot hold are written `_x000D_`.
pub(super) fn unescaped(text: &str) -> String {
    let mut left = text;
    let mut whole = String::new();
    while let Some(at) = left.find("_x") {
        let code = left.get(at + 2..at + 6);
        let letter = code
            .filter(|code| {
                code.bytes().all(|b| b.is_ascii_hexdigit()) && left[at + 6..].starts_with('_')
            })
            .and_then(|code| u32::from_str_radix(code, 16).ok())
            .and_then(char::from_u32);
        if let Some(letter) = letter {
            whole.push_str(&left[..at]);
            match letter {
                '\n' | '\t' => whole.push(letter),
                letter if letter.is_control() => {}
                letter => whole.push(letter),
            }
            left = &left[at + 7..];
        } else {
            whole.push_str(&left[..at + 2]);
            left = &left[at + 2..];
        }
    }
    whole.push_str(left);
    whole
}

#[cfg(test)]
mod tests {
    use super::unescaped;

    #[test]
    fn escaped_letters_are_put_back_and_likenesses_left() {
        assert_eq!(unescaped("a_x000D__x000A_b"), "a\nb");
        assert_eq!(unescaped("_x005F_x000D_"), "_x000D_");
        assert_eq!(unescaped("max_x_y _x00é_"), "max_x_y _x00é_");
    }
}
