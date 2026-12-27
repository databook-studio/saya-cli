//! The shapes of a slide as the format writes them.

use super::super::package::{Relations, escaped, right_to_left};
use super::super::spans::{Span, words};
use super::content::{Line, Mark};
use super::fit::{row_height, widths};
use super::template::{POINT, Place};

/// How far each level of a list is moved in, and the room for its marks.
const STEP: usize = 36 * POINT;
const MARK: usize = 285_750;
const NUMBER: usize = 457_200;
/// The colours of a table, stated cell by cell: programs do not agree on the
/// looks they have built in. Words on a ground: 7 to 1 and more.
const HEAD: (&str, &str) = ("bg1", "accent1");
const BODY: [(&str, &str); 2] = [("tx1", "bg1"), ("tx1", "bg2")];
const LINE: &str = "accent3";

/// A box of text. `kind` is the place of the layout it fills, if any.
pub(super) fn text(id: usize, kind: &str, place: Place, body: &str) -> String {
    let (own, filled) = if kind.is_empty() {
        ("<p:cNvSpPr txBox=\"1\"/>", "<p:nvPr/>".to_owned())
    } else {
        (
            "<p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr>",
            format!("<p:nvPr><p:ph {kind}/></p:nvPr>"),
        )
    };
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Text {id}\"/>{own}{filled}</p:nvSpPr><p:spPr>{}\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody>\
         <a:bodyPr wrap=\"square\"><a:normAutofit/></a:bodyPr><a:lstStyle/>{body}</p:txBody></p:sp>",
        place.xml("a")
    )
}

/// The words of a title, or of the lines below the one on the first slide.
pub(super) fn plain(spans: &[Span], size: usize, relations: &mut Relations) -> String {
    let right = if right_to_left(&words(spans)) {
        " rtl=\"1\""
    } else {
        ""
    };
    format!(
        "<a:p><a:pPr{right}/>{}</a:p>",
        runs(spans, size, Base::default(), relations)
    )
}

pub(super) fn lines(lines: &[Line], size: usize, relations: &mut Relations) -> String {
    let mut out = String::new();
    // The number each level's list began with here, and the last one given.
    let mut counted: [Option<(u32, u32)>; 9] = [None; 9];
    for line in lines {
        let right = right_to_left(&words(&line.spans));
        let direction = if right { " algn=\"r\" rtl=\"1\"" } else { "" };
        // A third of a line stays free above each: what the fit reckons with.
        let above = format!(
            "<a:spcBef><a:spcPts val=\"{}\"/></a:spcBef>",
            size * 100 / 3
        );
        let listed = |level: usize, room: usize, mark: &str| {
            format!(
                "<a:pPr marL=\"{}\" lvl=\"{level}\" indent=\"-{room}\"{direction}>{above}{mark}</a:pPr>",
                STEP * level + room
            )
        };
        let base = Base {
            bold: line.kind == Mark::Strong,
            slanted: line.kind == Mark::Quote,
            colour: None,
        };
        let properties = match line.kind {
            Mark::Bullet(level) => {
                counted[level..].fill(None);
                listed(
                    level,
                    MARK,
                    "<a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/>",
                )
            }
            Mark::Number(level, number) => {
                counted[level + 1..].fill(None);
                let first = match counted[level] {
                    Some((first, last)) if last.checked_add(1) == Some(number) => first,
                    _ => number,
                };
                counted[level] = Some((first, number));
                // From 1 a program counts by itself. In any other list each
                // entry states its own number: to state the first one on all
                // gives them all that number in some programs.
                let start = if first == 1 {
                    String::new()
                } else {
                    format!(" startAt=\"{}\"", number.clamp(1, 32_767))
                };
                listed(
                    level,
                    NUMBER,
                    &format!(
                        "<a:buFont typeface=\"+mj-lt\"/><a:buAutoNum type=\"arabicPeriod\"{start}/>"
                    ),
                )
            }
            kind => {
                counted = [None; 9];
                let room = if kind == Mark::Quote { STEP } else { 0 };
                format!("<a:pPr marL=\"{room}\" indent=\"0\"{direction}>{above}<a:buNone/></a:pPr>")
            }
        };
        let mut spans = line.spans.clone();
        for span in &mut spans {
            span.look.code |= line.kind == Mark::Code;
        }
        let runs = runs(&spans, size, base, relations);
        out.push_str(&format!("<a:p>{properties}{runs}</a:p>"));
    }
    out
}

fn filled(colour: &str) -> String {
    format!("<a:solidFill><a:schemeClr val=\"{colour}\"/></a:solidFill>")
}

/// How all words of a line look, before their own marks.
#[derive(Clone, Copy, Default)]
struct Base {
    bold: bool,
    slanted: bool,
    /// The colour of the words, where the place they stand in gives none.
    colour: Option<&'static str>,
}

fn runs(spans: &[Span], size: usize, base: Base, relations: &mut Relations) -> String {
    let mut out = String::new();
    for span in spans {
        let mut look = format!("lang=\"en-US\" sz=\"{}\"", size * 100);
        for (on, stated) in [
            (base.bold || span.look.bold, " b=\"1\""),
            (base.slanted || span.look.slanted, " i=\"1\""),
            (span.look.struck, " strike=\"sngStrike\""),
        ] {
            if on {
                look.push_str(stated);
            }
        }
        let mut inside = String::new();
        if let Some(colour) = base.colour {
            inside.push_str(&filled(colour));
        }
        // Said for every run: some programs go on with the font of the last.
        inside.push_str(if span.look.code {
            "<a:latin typeface=\"Courier New\"/><a:cs typeface=\"Courier New\"/>"
        } else {
            "<a:latin typeface=\"+mn-lt\"/><a:cs typeface=\"+mn-cs\"/>"
        });
        if let Some(address) = &span.link {
            let id = relations.link(address);
            inside.push_str(&format!("<a:hlinkClick r:id=\"{id}\"/>"));
        }
        for (at, line) in span.text.split('\n').enumerate() {
            if at > 0 {
                out.push_str("<a:br/>");
            }
            if !line.is_empty() {
                out.push_str(&format!(
                    "<a:r><a:rPr {look}>{inside}</a:rPr><a:t>{}</a:t></a:r>",
                    escaped(line)
                ));
            }
        }
    }
    out
}

pub(super) fn table(
    id: usize,
    place: Place,
    rows: &[Vec<Vec<Span>>],
    named: bool,
    size: usize,
    relations: &mut Relations,
) -> String {
    let widths = widths(rows, size);
    let grid: String = (widths.iter())
        .map(|width| format!("<a:gridCol w=\"{}\"/>", width * POINT))
        .collect();
    let mut body = String::new();
    for (at, row) in rows.iter().enumerate() {
        let tall = row_height(row, &widths, size) * POINT;
        let head = named && at == 0;
        let (words_in, ground) = if head { HEAD } else { BODY[at % 2] };
        let base = Base {
            bold: head,
            slanted: false,
            colour: Some(words_in),
        };
        let sides = ["lnL", "lnR", "lnT", "lnB"]
            .map(|side| format!("<a:{side} w=\"6350\">{}</a:{side}>", filled(LINE)));
        let look = sides.concat() + &filled(ground);
        body.push_str(&format!("<a:tr h=\"{tall}\">"));
        for column in 0..widths.len() {
            let cell = row.get(column).map_or(&[][..], Vec::as_slice);
            let right = if right_to_left(&words(cell)) {
                " algn=\"r\" rtl=\"1\""
            } else {
                ""
            };
            let runs = runs(cell, size, base, relations);
            body.push_str(&format!(
                "<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:pPr{right}/>{runs}</a:p></a:txBody>\
                 <a:tcPr>{look}</a:tcPr></a:tc>"
            ));
        }
        body.push_str("</a:tr>");
    }
    let first = u8::from(named);
    format!(
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"{id}\" name=\"Table {id}\"/>\
         <p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/>\
         </p:nvGraphicFramePr>{}<a:graphic>\
         <a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl>\
         <a:tblPr firstRow=\"{first}\" bandRow=\"1\"/>\
         <a:tblGrid>{grid}</a:tblGrid>{body}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
        place.xml("p")
    )
}
