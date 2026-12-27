//! The text of a Word file: the body in order, what stands above and below its
//! pages, and beside a paragraph its notes and remarks.

mod frames;
mod inline;
mod marks;
mod numbering;
mod paragraph;
mod properties;
mod styles;
mod walk;

use super::blocks::{Block, Blocks, lose};
use super::package::{Package, Relations};
use super::{Read, letters};
use crate::documents::{Loss, Refusal, Unit};
use marks::{Beside, Marks};
use numbering::Numbering;
use styles::Styles;
use walk::{Walk, Walked};

pub(super) fn read(package: &Package<'_>, main: &str) -> Result<Read, Refusal> {
    let relations = package.relations(main).map_err(|_| package.broken())?;
    let read = document(package, main, &relations)?;
    if read.letters > 0 {
        return Ok(read);
    }
    // A template that is only a store of pieces: they are all it says.
    let pieces = relations.of("glossaryDocument");
    let Some(part) = pieces.first().filter(|part| package.has(part)) else {
        return Ok(read);
    };
    let related = package.relations(part).map_err(|_| package.broken())?;
    let mut pieces = document(package, part, &related)?;
    package.tick_related(part);
    if pieces.letters > 0
        && let Some(first) = pieces.pages.first_mut()
    {
        first.insert_str(
            0,
            "[the document is empty; these are the ready-made pieces it keeps]\n\n",
        );
    }
    Ok(pieces)
}

fn document(package: &Package<'_>, main: &str, relations: &Relations) -> Result<Read, Refusal> {
    let mut lost: Vec<Loss> = Vec::new();
    let styles = match relations.of("styles").first() {
        Some(part) => package.xml(part).and_then(Styles::read),
        None => Ok(Styles::default()),
    };
    let styles = styles.unwrap_or_else(|_| {
        lose(&mut lost, Loss::Damaged);
        Styles::default()
    });
    let numbering = match relations.of("numbering").first() {
        Some(part) => package.xml(part).and_then(Numbering::read),
        None => Ok(Numbering::default()),
    };
    let mut numbering = numbering.unwrap_or_else(|_| {
        lose(&mut lost, Loss::Damaged);
        Numbering::default()
    });
    let mut marks = Marks::default();
    for (kind, beside) in [
        ("footnotes", Beside::Note),
        ("endnotes", Beside::EndNote),
        ("comments", Beside::Remark),
    ] {
        for part in relations.of(kind) {
            let walked = aside(package, part, &styles)?;
            lost.extend(walked.losses);
            marks.add(beside, walked.items);
        }
    }
    let xml = package.xml(main).map_err(|_| package.broken())?;
    let body = Walk::new(package, relations, &styles, &mut numbering, &mut marks).read(xml)?;
    package.still_small()?;
    if body.damaged && body.letters == 0 {
        return Err(Refusal::Broken);
    }
    let mut count = body.letters;
    let mut pictures = body.pictures;
    let mut blocks = Blocks::default();
    // Above and below the pages, once however many sections say the same.
    let mut said: Vec<String> = Vec::new();
    for id in &body.around {
        let Some(part) = relations.inside(id) else {
            continue;
        };
        let place = if relations.get(id).is_some_and(|r| r.kind == "footer") {
            "below"
        } else {
            "above"
        };
        let walked = aside(package, part, &styles)?;
        pictures += walked.pictures;
        let lines: Vec<String> = walked.blocks.into_iter().map(|block| block.text).collect();
        let text = format!("[{place} the pages] {}", lines.join("\n"));
        if walked.letters == 0 && walked.losses.is_empty() || said.contains(&text) {
            continue;
        }
        count += walked.letters;
        said.push(text.clone());
        blocks.push(Block {
            text,
            tight: false,
            losses: walked.losses,
        })?;
    }
    for block in body.blocks {
        blocks.push(block)?;
    }
    for text in marks.unused() {
        count += letters(&text);
        blocks.push(Block {
            text,
            ..Block::default()
        })?;
    }
    package.still_small()?;
    let (pages, mut notes) = blocks.cut();
    notes.extend(
        lost.into_iter()
            .chain(body.losses)
            .map(|loss| crate::documents::Note { page: None, loss }),
    );
    Ok(Read {
        unit: Unit::Stretch,
        pages,
        notes,
        letters: count,
        pictures,
    })
}

/// A part beside the body: its own relations, and lists that count anew.
fn aside(package: &Package<'_>, part: &str, styles: &Styles) -> Result<Walked, Refusal> {
    let damaged = || Walked {
        losses: vec![Loss::Damaged],
        ..Walked::default()
    };
    let (Ok(relations), Ok(xml)) = (package.relations(part), package.xml(part)) else {
        package.still_small()?;
        return Ok(damaged());
    };
    let (mut numbering, mut marks) = (Numbering::default(), Marks::default());
    let walked = Walk::new(package, &relations, styles, &mut numbering, &mut marks).read(xml)?;
    package.still_small()?;
    Ok(walked)
}
