//! The slides of a presentation, in the order they are shown, each with what
//! was typed below it and the remarks about it.

mod remarks;

use std::collections::HashSet;

use super::blocks::{lose, notes, one_line};
use super::package::{Package, Relations};
use super::shapes::{self, Shapes, Want};
use super::xml::{Bad, Token};
use super::{Read, letters};
use crate::documents::limits::{MAX_PAGES, MAX_TEXT_BYTES};
use crate::documents::{Loss, Refusal, Unit};
use remarks::Authors;

pub(super) fn read(package: &Package<'_>, main: &str) -> Result<Read, Refusal> {
    let relations = package.relations(main).map_err(|_| package.broken())?;
    let slides = order(package, main).map_err(|_| package.broken())?;
    if slides.len() > MAX_PAGES {
        return Err(Refusal::TooManyPages);
    }
    let authors = Authors::read(package, &relations);
    let mut read = Read {
        unit: Unit::Slide,
        pages: Vec::new(),
        notes: Vec::new(),
        letters: 0,
        pictures: 0,
    };
    let mut losses = Vec::new();
    let mut grounds = HashSet::new();
    let mut bytes = 0;
    for id in &slides {
        let part = relations.inside(id).unwrap_or_default();
        let slide = slide(package, part, &authors, &mut grounds);
        package.still_small()?;
        read.letters += slide.letters;
        read.pictures += slide.pictures;
        let text = slide.lines.join("\n");
        bytes += text.len();
        if bytes > MAX_TEXT_BYTES {
            return Err(Refusal::TooMuchText);
        }
        read.pages.push(text);
        losses.push(slide.losses);
    }
    if read.letters == 0 && losses.iter().flatten().any(|loss| *loss == Loss::Damaged) {
        return Err(Refusal::Broken);
    }
    read.notes = notes(losses);
    Ok(read)
}

/// The slides by relation, as they are shown.
fn order(package: &Package<'_>, main: &str) -> Result<Vec<String>, Bad> {
    let mut xml = package.xml(main)?;
    let mut slides = Vec::new();
    loop {
        match xml.next()? {
            Token::Open(tag) if tag.name() == "sldId" => slides.extend(tag.relation("id")),
            Token::End => return Ok(slides),
            _ => {}
        }
    }
}

fn slide(
    package: &Package<'_>,
    part: &str,
    authors: &Authors,
    grounds: &mut HashSet<String>,
) -> Shapes {
    let read = package.relations(part).and_then(|relations| {
        Ok((
            shapes::read(package, part, &relations, Want::Slide)?,
            relations,
        ))
    });
    let Ok((mut slide, relations)) = read else {
        // It keeps its place, so that the others keep their numbers.
        return Shapes {
            losses: vec![Loss::Damaged],
            ..Shapes::default()
        };
    };
    if slide.hidden {
        slide.lines.insert(0, "[this slide is hidden]".to_owned());
    }
    if !slide.without_master {
        ground(package, &relations, "slideLayout", grounds, &mut slide);
    }
    for part in relations.of("notesSlide") {
        let related = package.relations(part).unwrap_or_default();
        match shapes::read(package, part, &related, Want::Plain) {
            Ok(typed) if typed.letters > 0 => {
                slide.lines.push("Notes:".to_owned());
                add(&mut slide, typed);
            }
            Ok(_) => {}
            Err(Bad) => lose(&mut slide.losses, Loss::Damaged),
        }
    }
    for part in relations.of("comments") {
        match remarks::lines(package, part, authors) {
            Ok(lines) => {
                slide.letters += lines.iter().map(|line| letters(line)).sum::<usize>();
                slide.lines.extend(lines);
            }
            Err(Bad) => lose(&mut slide.losses, Loss::Damaged),
        }
    }
    slide
}

/// The words a layout and its master show on every slide that uses them, told
/// with the first of these.
fn ground(
    package: &Package<'_>,
    relations: &Relations,
    kind: &str,
    grounds: &mut HashSet<String>,
    slide: &mut Shapes,
) {
    for part in relations.of(kind) {
        if !grounds.insert(part.to_owned()) {
            continue;
        }
        let Ok(related) = package.relations(part) else {
            continue;
        };
        // A layout that cannot be read costs the look, and at worst a line
        // that is the same on all slides.
        let Ok(fixed) = shapes::read(package, part, &related, Want::Fixed) else {
            lose(&mut slide.losses, Loss::Damaged);
            continue;
        };
        if fixed.letters > 0 {
            let words = one_line(&fixed.lines.join("\n"));
            slide.letters += fixed.letters;
            slide.lines.push(format!(
                "[on the background of this slide and others like it] {words}"
            ));
        }
        if kind == "slideLayout" && !fixed.without_master {
            ground(package, &related, "slideMaster", grounds, slide);
        }
    }
}

fn add(slide: &mut Shapes, more: Shapes) {
    slide.lines.extend(more.lines);
    slide.letters += more.letters;
    slide.pictures += more.pictures;
    for loss in more.losses {
        lose(&mut slide.losses, loss);
    }
}
