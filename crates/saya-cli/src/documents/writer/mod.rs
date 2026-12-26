//! Making a new Word, Excel or PowerPoint file from plain content: Markdown
//! for a text or slides, tables of rows for a workbook. What the content asks
//! for and the file will not have is said, never dropped in silence.

use std::path::Path;

mod columns;
mod markdown;
mod package;
mod slides;
mod spans;
mod word;
mod workbook;
mod zip;

use markdown::Block;

#[cfg(test)]
mod tests;

/// The kind of file to make, told by how its name ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Word,
    Excel,
    PowerPoint,
}

impl Kind {
    pub(crate) fn of(path: &str) -> Option<Self> {
        let ending = Path::new(path).extension()?.to_str()?;
        match ending.to_ascii_lowercase().as_str() {
            "docx" => Some(Self::Word),
            "xlsx" => Some(Self::Excel),
            "pptx" => Some(Self::PowerPoint),
            _ => None,
        }
    }
}

/// A file ready to be written.
#[derive(Debug)]
pub(crate) struct Made {
    pub bytes: Vec<u8>,
    /// What is in it, in a few words.
    pub holds: String,
    /// What the content asked for and the file does not have, or has in
    /// another way.
    pub notes: Vec<String>,
}

/// The words for content that is not enough to make a file of.
const NOTHING: &str = "`content` holds nothing to put in the file";

/// Makes the file, or says why not. With `formulas`, a cell that starts with
/// `=` is one; without, it is the text it is.
pub(crate) fn make(kind: Kind, content: &str, formulas: bool) -> Result<Made, String> {
    let odd = content.chars().filter(|c| package::unwritable(*c)).count();
    let content = content.replace("\r\n", "\n");
    let mut made = match kind {
        Kind::Excel => workbook::make(&content, formulas)?,
        Kind::Word | Kind::PowerPoint => {
            if formulas {
                return Err("`formulas` is for .xlsx files only".to_owned());
            }
            let blocks = markdown::blocks(&content);
            let mut made = if kind == Kind::Word {
                word::make(&blocks)?
            } else {
                slides::make(&blocks)?
            };
            let pictures = pictures(&blocks);
            if pictures > 0 {
                made.notes.push(format!(
                    "pictures cannot be put in yet: {pictures} left out, each with its words in \
                     its place"
                ));
            }
            made
        }
    };
    if odd > 0 {
        made.notes
            .push(format!("{odd} control characters were left out"));
    }
    Ok(made)
}

/// How many pictures the content names.
fn pictures(blocks: &[Block]) -> usize {
    let count = |spans: &[spans::Span]| spans.iter().filter(|span| span.picture).count();
    blocks
        .iter()
        .map(|block| match block {
            Block::Heading(_, spans) | Block::Paragraph(spans) | Block::Quote(spans) => {
                count(spans)
            }
            Block::Item(item) => count(&item.spans),
            Block::Table(rows, _) => rows.iter().flatten().map(|cell| count(cell)).sum(),
            Block::Code(_) | Block::Rule => 0,
        })
        .sum()
}
