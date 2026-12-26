//! The pieces of a text and how they are cut into parts, and the cells of a
//! table on one line.

use crate::documents::limits::{MAX_PAGES, MAX_TEXT_BYTES};
use crate::documents::{Loss, Note, Refusal};

/// About what one page of text holds. A longer document has longer parts,
/// so that none has too many.
const PART_BYTES: usize = 4_000;

/// One paragraph, or one row of a table.
#[derive(Debug, Default)]
pub(super) struct Block {
    pub text: String,
    /// It follows the one before without an empty line.
    pub tight: bool,
    pub losses: Vec<Loss>,
}

/// Adds a loss to a list, with an equal one where there is one.
pub(super) fn lose(losses: &mut Vec<Loss>, loss: Loss) {
    for known in losses.iter_mut() {
        if let Some(both) = known.and(loss) {
            *known = both;
            return;
        }
    }
    losses.push(loss);
}

#[derive(Debug, Default)]
pub(super) struct Blocks {
    blocks: Vec<Block>,
    bytes: usize,
}

impl Blocks {
    pub(super) fn push(&mut self, block: Block) -> Result<(), Refusal> {
        self.bytes += block.text.len() + 2;
        if self.bytes > MAX_TEXT_BYTES {
            return Err(Refusal::TooMuchText);
        }
        self.blocks.push(block);
        Ok(())
    }

    /// The parts, each of whole blocks, and what was lost in which.
    pub(super) fn cut(self) -> (Vec<String>, Vec<Note>) {
        let target = PART_BYTES.max(self.bytes / (MAX_PAGES / 2));
        let mut pages: Vec<String> = Vec::new();
        let mut losses: Vec<Vec<Loss>> = Vec::new();
        for block in self.blocks {
            let full = pages
                .last()
                .is_none_or(|page| !page.is_empty() && page.len() + block.text.len() > target);
            if full {
                pages.push(String::new());
                losses.push(Vec::new());
            }
            if let (Some(page), Some(lost)) = (pages.last_mut(), losses.last_mut()) {
                if !page.is_empty() {
                    page.push_str(if block.tight { "\n" } else { "\n\n" });
                }
                page.push_str(&block.text);
                for loss in block.losses {
                    lose(lost, loss);
                }
            }
        }
        (pages, notes(losses))
    }
}

/// The losses of each part, as notes.
pub(super) fn notes(losses: Vec<Vec<Loss>>) -> Vec<Note> {
    let numbered = losses.into_iter().enumerate();
    numbered
        .flat_map(|(at, losses)| {
            losses.into_iter().map(move |loss| Note {
                page: Some(at + 1),
                loss,
            })
        })
        .collect()
}

/// The cells of one row of a table on one line.
pub(super) fn row(cells: &[String]) -> String {
    let mut line = String::from("|");
    for cell in cells {
        line.push(' ');
        line.push_str(&one_line(cell).replace('|', "\\|"));
        line.push_str(" |");
    }
    line
}

/// Text of more lines on one, the breaks still to be seen.
pub(super) fn one_line(text: &str) -> String {
    let text = text.trim();
    if text.contains('\n') {
        let lines: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        lines.join("<br>")
    } else {
        text.to_owned()
    }
}
