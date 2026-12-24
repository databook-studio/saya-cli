//! The words a shell hands a program: quotes joined and removed, redirect
//! operators taken out. The vetted set decides on these, so that what it reads
//! is what runs (`.e""nv` is `.env`).

/// Every way the words of one segment may reach the program, all of which have
/// to be harmless. `cmd.exe` takes `'` as text, and some programs started from
/// it still read it as a quote, so there a `'` has both readings.
pub(super) fn readings(segment: &str, cmd: bool) -> Option<Vec<Vec<String>>> {
    let mut readings = vec![words(segment, true)?];
    if cmd && segment.contains('\'') {
        readings.push(words(segment, false)?);
    }
    Some(readings)
}

/// The words of one segment, or `None` where the shell would do something this
/// reading does not follow: brace expansion, a read-write redirect, a control
/// character, an open quote. `'` is a quote only where `single` says so.
fn words(segment: &str, single: bool) -> Option<Vec<String>> {
    let mut reader = Reader::default();
    let mut chars = segment.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => reader.end(),
            '\'' if single => loop {
                match chars.next()? {
                    '\'' => {
                        reader.open();
                        break;
                    }
                    inner => reader.push(literal(inner)?),
                }
            },
            '"' => loop {
                match chars.next()? {
                    '"' => {
                        reader.open();
                        break;
                    }
                    '\\' if matches!(chars.peek(), Some('"' | '\\' | '$' | '`')) => {
                        reader.push(chars.next()?);
                    }
                    inner => reader.push(literal(inner)?),
                }
            },
            '\\' => {
                let next = literal(chars.next()?)?;
                // Kept: the path rule refuses a backslash, which is a Windows
                // separator, and an escaped word keeps asking.
                reader.push('\\');
                reader.push(next);
            }
            '>' => {
                // The scanner consumed the target; a descriptor number or `&`
                // in front of the operator is part of it.
                reader.drop_descriptor();
                if matches!(chars.peek(), Some('>' | '|')) {
                    chars.next();
                }
            }
            '<' => {
                reader.drop_descriptor();
                // `<>` opens for writing, and creates the file.
                if chars.peek() == Some(&'>') {
                    return None;
                }
            }
            other => {
                reader.braces(other)?;
                reader.push(literal(other)?);
            }
        }
    }
    reader.end();
    Some(reader.words)
}

/// A character a word may carry: no control character but the tab.
fn literal(c: char) -> Option<char> {
    (c == '\t' || !c.is_control()).then_some(c)
}

#[derive(Default)]
struct Reader {
    words: Vec<String>,
    current: Option<String>,
    /// Unquoted `{` still open in the current word.
    braces: usize,
    /// The last unquoted character, to see `..` inside braces.
    last: Option<char>,
}

impl Reader {
    fn open(&mut self) -> &mut String {
        self.current.get_or_insert_with(String::new)
    }

    fn push(&mut self, c: char) {
        self.open().push(c);
    }

    fn end(&mut self) {
        self.words.extend(self.current.take());
        self.braces = 0;
        self.last = None;
    }

    fn drop_descriptor(&mut self) {
        let descriptor = self
            .current
            .as_deref()
            .is_some_and(|word| word == "&" || word.chars().all(|c| c.is_ascii_digit()));
        if descriptor {
            self.current = None;
        }
        self.end();
    }

    /// `{a,b}` and `{1..3}` expand to words the command never wrote.
    fn braces(&mut self, c: char) -> Option<()> {
        match c {
            '{' => self.braces += 1,
            '}' => self.braces = self.braces.saturating_sub(1),
            ',' if self.braces > 0 => return None,
            '.' if self.braces > 0 && self.last == Some('.') => return None,
            _ => {}
        }
        self.last = Some(c);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::readings;

    #[test]
    fn a_single_quote_is_read_both_ways_for_cmd_only() {
        let both = readings("type 'a b'", true).unwrap();
        assert_eq!(both, [vec!["type", "a b"], vec!["type", "'a", "b'"]]);
        assert_eq!(
            readings("type 'a b'", false).unwrap(),
            [vec!["type", "a b"]]
        );
        assert_eq!(readings("type a", true).unwrap(), [vec!["type", "a"]]);
    }
}
