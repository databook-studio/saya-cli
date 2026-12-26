//! A presentation from Markdown: a slide for each heading, with its points,
//! its tables and what is to be said with it.

mod content;
mod fit;
mod shape;
mod template;

use super::columns;
use super::markdown::Block;
use super::package::{Package, Relations, escaped};
use super::spans::{Span, words};
use super::{Made, NOTHING};
use content::{Line, Mark, Piece, Slide};
use template::{BODY, FIRST_BODY, FIRST_TITLE, NAMESPACES, POINT, Place, TITLE};

const MAIN: &str = "ppt/presentation.xml";
/// The most slides of one file, as many as are read of one.
const MAX_SLIDES: usize = 300;
/// The most columns a table on a slide can have and still be read.
const MAX_COLUMNS: usize = 20;

pub(super) fn make(blocks: &[Block]) -> Result<Made, String> {
    let slides = content::slides(blocks);
    if slides.is_empty() {
        return Err(NOTHING.to_owned());
    }
    let mut writing = Writing::default();
    let mut long = 0;
    for (at, slide) in slides.into_iter().enumerate() {
        long += usize::from(writing.slide(slide, at == 0)?);
    }
    let (count, noted) = (writing.slides.len(), writing.noted);
    if count > MAX_SLIDES {
        return Err(format!(
            "this comes to {count} slides: at most {MAX_SLIDES} are made"
        ));
    }
    let bytes = writing.finish().ok_or("the presentation is too large")?;
    let mut notes = Vec::new();
    if long > 0 {
        notes.push(format!(
            "{long} slides held more than fits: each goes on on slides of the same title"
        ));
    }
    Ok(Made {
        bytes,
        holds: format!("{count} slides, {noted} with notes"),
        notes,
    })
}

#[derive(Default)]
struct Writing {
    package: Package,
    /// The place of each slide written, in the order they are shown.
    slides: Vec<String>,
    noted: usize,
}

impl Writing {
    /// Writes one slide, or more where it holds too much. True for more.
    fn slide(&mut self, slide: Slide, first: bool) -> Result<bool, String> {
        for piece in &slide.pieces {
            if let Piece::Table(rows, _) = piece
                && columns::count(rows) > MAX_COLUMNS
            {
                return Err(format!(
                    "a table on a slide has {} columns: at most {MAX_COLUMNS} can be read there",
                    columns::count(rows)
                ));
            }
        }
        let opening = first && slide.pieces.len() <= 3 && slide.pieces.iter().all(is_short);
        if opening && !slide.title.is_empty() {
            self.opening(&slide);
            return Ok(false);
        }
        let pages = fit::pages(slide.pieces);
        let more = pages.len() > 1;
        for (at, page) in pages.into_iter().enumerate() {
            let mut relations = Relations::default();
            let layout = relations.to("slideLayout", "../slideLayouts/slideLayout2.xml");
            debug_assert_eq!(layout, "rId1");
            let mut shapes = String::new();
            if !words(&slide.title).trim().is_empty() {
                let mut title = slide.title.clone();
                if at > 0 {
                    title.push(Span::plain(&format!(" ({})", at + 1)));
                }
                let size = title_size(&title);
                let body = shape::plain(&title, size, &mut relations);
                shapes.push_str(&shape::text(2, "type=\"title\"", TITLE, &body));
            }
            shapes.push_str(&stacked(page, &mut relations));
            // What is said belongs to the first of them.
            let notes = if at == 0 { &slide.notes[..] } else { &[] };
            self.write(&shapes, relations, notes);
        }
        Ok(more)
    }

    fn opening(&mut self, slide: &Slide) {
        let mut relations = Relations::default();
        relations.to("slideLayout", "../slideLayouts/slideLayout1.xml");
        let size = title_size(&slide.title) + 4;
        let title = shape::plain(&slide.title, size, &mut relations);
        let mut shapes = shape::text(2, "type=\"ctrTitle\"", FIRST_TITLE, &title);
        let below: String = (slide.pieces.iter())
            .filter_map(|piece| match piece {
                Piece::Line(line) => {
                    Some(shape::lines(std::slice::from_ref(line), 20, &mut relations))
                }
                Piece::Table(..) => None,
            })
            .collect();
        if !below.is_empty() {
            shapes.push_str(&shape::text(
                3,
                "type=\"subTitle\" idx=\"1\"",
                FIRST_BODY,
                &below,
            ));
        }
        self.write(&shapes, relations, &slide.notes);
    }

    fn write(&mut self, shapes: &str, mut relations: Relations, notes: &[String]) {
        let number = self.slides.len() + 1;
        let name = format!("ppt/slides/slide{number}.xml");
        if !notes.is_empty() {
            self.noted += 1;
            relations.to(
                "notesSlide",
                &format!("../notesSlides/notesSlide{number}.xml"),
            );
            self.notes(number, notes);
        }
        let body = format!(
            "<p:sld {NAMESPACES}><p:cSld>{}</p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>\
             </p:sld>",
            template::tree(shapes)
        );
        self.package.add(&name, "presentationml.slide", &body);
        self.package.relate(&name, &relations);
        self.slides.push(format!("slides/slide{number}.xml"));
    }

    fn notes(&mut self, number: usize, notes: &[String]) {
        let name = format!("ppt/notesSlides/notesSlide{number}.xml");
        let mut relations = Relations::default();
        relations.to("notesMaster", "../notesMasters/notesMaster1.xml");
        relations.to("slide", &format!("../slides/slide{number}.xml"));
        let lines: String = notes
            .iter()
            .map(|line| {
                format!(
                    "<a:p><a:r><a:rPr lang=\"en-US\"/><a:t>{}</a:t></a:r></a:p>",
                    escaped(line)
                )
            })
            .collect();
        let body = format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/>\
             </p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody>\
             <a:bodyPr/><a:lstStyle/>{lines}</p:txBody></p:sp>"
        );
        let page = format!(
            "<p:notes {NAMESPACES}><p:cSld>{}</p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>\
             </p:notes>",
            template::tree(&(template::notes_picture() + &body))
        );
        self.package.add(&name, "presentationml.notesSlide", &page);
        self.package.relate(&name, &relations);
    }

    fn finish(mut self) -> Option<Vec<u8>> {
        let package = &mut self.package;
        let mut relations = Relations::default();
        let master = relations.to("slideMaster", "slideMasters/slideMaster1.xml");
        relations.to("theme", "theme/theme1.xml");
        let mut listed = String::new();
        for (at, slide) in self.slides.iter().enumerate() {
            let id = relations.to("slide", slide);
            listed.push_str(&format!("<p:sldId id=\"{}\" r:id=\"{id}\"/>", 256 + at));
        }
        let mut noted = String::new();
        if self.noted > 0 {
            let id = relations.to("notesMaster", "notesMasters/notesMaster1.xml");
            noted = format!(
                "<p:notesMasterIdLst><p:notesMasterId r:id=\"{id}\"/></p:notesMasterIdLst>"
            );
            let name = "ppt/notesMasters/notesMaster1.xml";
            package.add(
                name,
                "presentationml.notesMaster",
                &template::notes_master(),
            );
            let mut own = Relations::default();
            own.to("theme", "../theme/theme2.xml");
            package.relate(name, &own);
            package.add("ppt/theme/theme2.xml", "theme", &template::theme());
        }
        let main = format!(
            "<p:presentation {NAMESPACES}><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" \
             r:id=\"{master}\"/></p:sldMasterIdLst>{noted}<p:sldIdLst>{listed}</p:sldIdLst>\
             <p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/>\
             </p:presentation>"
        );
        package.add(MAIN, "presentationml.presentation.main", &main);
        package.relate(MAIN, &relations);

        let mut own = Relations::default();
        let layouts = [1, 2].map(|at| {
            own.to(
                "slideLayout",
                &format!("../slideLayouts/slideLayout{at}.xml"),
            )
        });
        own.to("theme", "../theme/theme1.xml");
        let name = "ppt/slideMasters/slideMaster1.xml";
        package.add(
            name,
            "presentationml.slideMaster",
            &template::master(&layouts),
        );
        package.relate(name, &own);
        for (at, first) in [(1, true), (2, false)] {
            let name = format!("ppt/slideLayouts/slideLayout{at}.xml");
            package.add(
                &name,
                "presentationml.slideLayout",
                &template::layout(first),
            );
            let mut own = Relations::default();
            own.to("slideMaster", "../slideMasters/slideMaster1.xml");
            package.relate(&name, &own);
        }
        package.add("ppt/theme/theme1.xml", "theme", &template::theme());
        self.package.finish(MAIN)
    }
}

/// A line that can stand below the title of the first slide.
fn is_short(piece: &Piece) -> bool {
    matches!(piece, Piece::Line(Line { spans, kind: Mark::None }) if words(spans).chars().count() <= 200)
}

/// The size of a title's letters, in points: a long one is smaller.
fn title_size(title: &[Span]) -> usize {
    match words(title).chars().count() {
        0..=80 => 36,
        81..=140 => 28,
        _ => 20,
    }
}

/// The pieces of a page below each other: the first text in the place the
/// layout keeps for it, the others in boxes of their own.
fn stacked(page: fit::Page, relations: &mut Relations) -> String {
    let fit::Page { size, pieces } = page;
    let mut shapes = String::new();
    let (mut id, mut y, mut filled) = (3, BODY.y, false);
    let mut waiting: Vec<Line> = Vec::new();
    let mut pieces = pieces.into_iter().peekable();
    while let Some(piece) = pieces.next() {
        let tall = fit::height(&piece, size) * POINT;
        match piece {
            Piece::Line(line) => {
                waiting.push(line);
                if matches!(pieces.peek(), Some(Piece::Line(_))) {
                    continue;
                }
                let lines = std::mem::take(&mut waiting);
                let held: usize = (lines.iter())
                    .map(|line| fit::height(&Piece::Line(line.clone()), size))
                    .sum();
                // Alone on the slide it has the whole place.
                let height = if id == 3 && pieces.peek().is_none() {
                    BODY.height
                } else {
                    held * POINT + 10 * POINT
                };
                let place = Place { y, height, ..BODY };
                let kind = if filled { "" } else { "idx=\"1\"" };
                filled = true;
                let body = shape::lines(&lines, size, relations);
                shapes.push_str(&shape::text(id, kind, place, &body));
                y += height;
            }
            Piece::Table(rows, named) => {
                let place = Place {
                    y,
                    height: tall,
                    ..BODY
                };
                shapes.push_str(&shape::table(id, place, &rows, named, size, relations));
                y += tall + size * POINT / 2;
            }
        }
        id += 1;
    }
    shapes
}
