//! The Markdown a document is made from, read into the pieces it is made of.
//! What is not one of these is kept as the text it is.

use super::spans::{Span, spans};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Block {
    /// A heading and its level, from 1.
    Heading(usize, Vec<Span>),
    Paragraph(Vec<Span>),
    Quote(Vec<Span>),
    Item(Item),
    /// The lines of a piece of code, as they are.
    Code(Vec<String>),
    /// Rows of cells; true when the first row names the columns.
    Table(Vec<Vec<Vec<Span>>>, bool),
    Rule,
}

/// One entry of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Item {
    /// How deep it is, from 0.
    pub level: usize,
    /// Its number, for one of a numbered list.
    pub number: Option<u32>,
    pub spans: Vec<Span>,
}

/// The deepest level of a list the programs know.
const MAX_LEVEL: usize = 8;

/// Text that goes on over more lines, until something else begins.
enum Open {
    Nothing,
    Paragraph(String),
    Quote(String),
    Item(usize, Option<u32>, String),
}

pub(super) fn blocks(text: &str) -> Vec<Block> {
    let mut reading = Reading {
        blocks: Vec::new(),
        open: Open::Nothing,
        indents: Vec::new(),
    };
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let bare = line.trim();
        if let Some(fence) = fence(bare) {
            reading.end();
            let mut code = Vec::new();
            // One without an end goes to the end of the text.
            for line in lines.by_ref() {
                if line.trim().starts_with(fence) && line.trim().trim_matches(['`', '~']).is_empty()
                {
                    break;
                }
                code.push(line.to_owned());
            }
            reading.blocks.push(Block::Code(code));
        } else if bare.starts_with('|') && bare.len() > 1 {
            reading.end();
            let mut rows = vec![cells(bare)];
            while let Some(next) = lines.next_if(|line| line.trim().starts_with('|')) {
                rows.push(cells(next.trim()));
            }
            reading.table(rows);
        } else {
            reading.line(line, bare);
        }
    }
    reading.end();
    reading.blocks
}

struct Reading {
    blocks: Vec<Block>,
    open: Open,
    /// How far each open level of a list is moved in.
    indents: Vec<usize>,
}

impl Reading {
    fn line(&mut self, line: &str, bare: &str) {
        let indent = line.len() - line.trim_start().len();
        if bare.is_empty() {
            return self.end();
        }
        if let Some((level, words)) = heading(bare) {
            self.end();
            self.indents.clear();
            return self.blocks.push(Block::Heading(level, spans(words)));
        }
        // A line of signs below a line of words makes it a heading.
        if let Open::Paragraph(words) = &self.open
            && (all(bare, '=') || (all(bare, '-') && bare.len() > 1))
        {
            let level = if bare.starts_with('=') { 1 } else { 2 };
            let block = Block::Heading(level, spans(words));
            self.open = Open::Nothing;
            return self.blocks.push(block);
        }
        if bare.len() > 2 && ['-', '*', '_'].iter().any(|sign| all(bare, *sign)) {
            self.end();
            self.indents.clear();
            return self.blocks.push(Block::Rule);
        }
        if let Some((number, words)) = item(bare) {
            self.end();
            while self.indents.last().is_some_and(|last| *last > indent) {
                self.indents.pop();
            }
            if self.indents.last().is_none_or(|last| *last < indent) {
                self.indents.push(indent);
            }
            let level = (self.indents.len() - 1).min(MAX_LEVEL);
            self.open = Open::Item(level, number, ticked(words));
            return;
        }
        if let Some(words) = bare.strip_prefix('>') {
            if let Open::Quote(open) = &mut self.open {
                return goes_on(open, words.trim(), line);
            }
            self.end();
            self.open = Open::Quote(broken(words.trim(), line));
            return;
        }
        match &mut self.open {
            Open::Paragraph(open) | Open::Quote(open) | Open::Item(_, _, open) => {
                goes_on(open, bare, line);
            }
            Open::Nothing => {
                // Text moved in below an entry belongs to it.
                if indent == 0 || self.indents.is_empty() {
                    self.indents.clear();
                    self.open = Open::Paragraph(broken(bare, line));
                } else if let Some(Block::Item(item)) = self.blocks.last_mut() {
                    item.spans.push(Span::plain("\n"));
                    item.spans.extend(spans(bare));
                } else {
                    self.open = Open::Paragraph(broken(bare, line));
                }
            }
        }
    }

    fn end(&mut self) {
        let block = match std::mem::replace(&mut self.open, Open::Nothing) {
            Open::Nothing => return,
            Open::Paragraph(text) => Block::Paragraph(spans(text.trim_end())),
            Open::Quote(text) => Block::Quote(spans(text.trim_end())),
            Open::Item(level, number, text) => Block::Item(Item {
                level,
                number,
                spans: spans(text.trim_end()),
            }),
        };
        self.blocks.push(block);
    }

    fn table(&mut self, mut rows: Vec<Vec<String>>) {
        self.indents.clear();
        let named = rows.get(1).is_some_and(|row| is_divider(row));
        if named {
            rows.remove(1);
        }
        let cell = |text: &String| spans(&text.replace("<br>", "\n"));
        let rows = rows
            .iter()
            .map(|row| row.iter().map(cell).collect())
            .collect();
        self.blocks.push(Block::Table(rows, named));
    }
}

/// Adds a line to text that goes on. Two spaces or a `\` at the end of the
/// line before broke it there.
fn goes_on(open: &mut String, words: &str, line: &str) {
    if !open.ends_with('\n') {
        open.push(' ');
    }
    open.push_str(&broken(words, line));
}

fn broken(words: &str, line: &str) -> String {
    match words.strip_suffix('\\') {
        Some(words) => format!("{words}\n"),
        None if line.ends_with("  ") => format!("{words}\n"),
        None => words.to_owned(),
    }
}

/// The signs around code. The word after them names a language and is no text;
/// signs that end on the same line are marks within it.
fn fence(line: &str) -> Option<&'static str> {
    let signs = ["```", "~~~"].into_iter();
    let mut found = signs.filter(|signs| {
        let named = line.strip_prefix(signs);
        named.is_some_and(|named| !named.trim_start_matches(&signs[..1]).contains(&signs[..1]))
    });
    found.next()
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    let words = line[level..].strip_prefix(' ')?;
    (1..=6)
        .contains(&level)
        .then(|| (level, words.trim().trim_end_matches('#').trim_end()))
}

fn all(line: &str, sign: char) -> bool {
    line.chars().all(|c| c == sign)
}

/// The number and the words of an entry of a list.
fn item(line: &str) -> Option<(Option<u32>, &str)> {
    for sign in ["- ", "* ", "+ ", "• "] {
        if let Some(words) = line.strip_prefix(sign) {
            return Some((None, words.trim_start()));
        }
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=6).contains(&digits) {
        return None;
    }
    let words = line[digits..]
        .strip_prefix(". ")
        .or_else(|| line[digits..].strip_prefix(") "))?;
    Some((line[..digits].parse().ok(), words.trim_start()))
}

/// The box of a task, as a letter.
fn ticked(words: &str) -> String {
    for (sign, letter) in [("[ ] ", "☐ "), ("[x] ", "☒ "), ("[X] ", "☒ ")] {
        if let Some(rest) = words.strip_prefix(sign) {
            return format!("{letter}{rest}");
        }
    }
    words.to_owned()
}

/// The cells of a line that starts with `|`. `\|` is a letter of a cell.
pub(super) fn cells(line: &str) -> Vec<String> {
    let mut cells = vec![String::new()];
    let mut letters = line.trim().trim_start_matches('|').chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' if letters.peek() == Some(&'|') => {
                letters.next();
                if let Some(cell) = cells.last_mut() {
                    cell.push('|');
                }
            }
            '|' => cells.push(String::new()),
            letter => {
                if let Some(cell) = cells.last_mut() {
                    cell.push(letter);
                }
            }
        }
    }
    // The sign that ends a line begins no cell.
    if cells.len() > 1 && cells.last().is_some_and(|cell| cell.trim().is_empty()) {
        cells.pop();
    }
    cells.iter().map(|cell| cell.trim().to_owned()).collect()
}

/// The line that parts the names of the columns from the rows.
pub(super) fn is_divider(row: &[String]) -> bool {
    !row.is_empty()
        && row.iter().all(|cell| {
            let dashes = cell.trim_matches(':');
            !dashes.is_empty() && all(dashes, '-')
        })
}

#[cfg(test)]
#[path = "markdown_tests.rs"]
mod tests;
