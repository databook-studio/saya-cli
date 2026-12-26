//! A Word file from Markdown: headings, lists, tables, links and code in the
//! program's own styles, so that a person can go on with it as with any other.

mod runs;
mod styles;

use super::columns;
use super::markdown::{Block, Item};
use super::package::Package;
use super::spans::{Span, words};
use super::{Made, NOTHING};
use runs::Runs;

const MAIN: &str = "word/document.xml";
/// The width between the margins, in twentieths of a point.
const WIDTH: usize = 9_026;
/// The usual size of letters and the smallest in a table, and the room a cell
/// keeps free beside its words, in points.
const USUAL: usize = 11;
const SMALLEST: usize = 7;
const CELL: usize = 12;
/// The most columns the program takes in a table.
const MAX_COLUMNS: usize = 63;

pub(super) fn make(blocks: &[Block]) -> Result<Made, String> {
    let mut writing = Writing::default();
    for block in blocks {
        writing.block(block)?;
    }
    if !writing.any {
        return Err(NOTHING.to_owned());
    }
    let Writing {
        body,
        mut runs,
        lists,
        headings,
        tables,
        ..
    } = writing;
    let relations = &mut runs.relations;
    relations.to("styles", "styles.xml");
    relations.to("numbering", "numbering.xml");
    relations.to("settings", "settings.xml");
    let document = format!(
        "<w:document xmlns:w=\"{}\" xmlns:r=\"{}\"><w:body>{body}<w:sectPr>\
         <w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" \
         w:bottom=\"1440\" w:left=\"1440\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/>\
         </w:sectPr></w:body></w:document>",
        styles::NAMESPACE,
        styles::RELATED
    );
    let mut package = Package::default();
    let part = |name: &str| format!("wordprocessingml.{name}");
    package.add(MAIN, &part("document.main"), &document);
    package.relate(MAIN, relations);
    package.add("word/styles.xml", &part("styles"), &styles::styles());
    package.add(
        "word/numbering.xml",
        &part("numbering"),
        &styles::numbering(&lists),
    );
    package.add("word/settings.xml", &part("settings"), &styles::settings());
    let bytes = package.finish(MAIN).ok_or("the document is too large")?;
    Ok(Made {
        bytes,
        holds: format!(
            "{} blocks of text, {headings} of them headings, and {tables} tables",
            blocks.len() - tables
        ),
        notes: Vec::new(),
    })
}

#[derive(Default)]
struct Writing {
    body: String,
    runs: Runs,
    /// The numbered lists: how deep each is, and the number it begins with.
    lists: Vec<(usize, u32)>,
    /// The list each level is now in.
    open: [Option<usize>; 9],
    headings: usize,
    tables: usize,
    any: bool,
}

impl Writing {
    fn block(&mut self, block: &Block) -> Result<(), String> {
        if !matches!(block, Block::Item(_)) {
            self.open = [None; 9];
        }
        match block {
            Block::Heading(level, spans) => {
                self.headings += 1;
                self.paragraph(&format!("<w:pStyle w:val=\"Heading{level}\"/>"), spans);
            }
            Block::Paragraph(spans) => self.paragraph("", spans),
            Block::Quote(spans) => self.paragraph("<w:pStyle w:val=\"Quote\"/>", spans),
            Block::Item(item) => self.item(item),
            Block::Code(lines) => {
                for line in lines {
                    self.paragraph("<w:pStyle w:val=\"Code\"/>", &[Span::plain(line)]);
                }
            }
            Block::Table(rows, named) => self.table(rows, *named)?,
            Block::Rule => self.body.push_str(
                "<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" \
                 w:color=\"A6A6A6\"/></w:pBdr></w:pPr></w:p>",
            ),
        }
        Ok(())
    }

    fn paragraph(&mut self, properties: &str, spans: &[Span]) {
        self.any |= !words(spans).trim().is_empty();
        let paragraph = self.runs.paragraph(properties, spans, None);
        self.body.push_str(&paragraph);
    }

    fn item(&mut self, item: &Item) {
        let level = item.level.min(8);
        // What was open further in ends here.
        self.open[level + 1..].fill(None);
        let list = match item.number {
            None => {
                self.open[level] = None;
                styles::BULLETS
            }
            Some(first) => {
                let known = self.open[level].unwrap_or_else(|| {
                    self.lists.push((level, first));
                    self.lists.len() - 1
                });
                self.open[level] = Some(known);
                styles::BULLETS + 1 + known
            }
        };
        let properties = format!(
            "<w:pStyle w:val=\"ListParagraph\"/><w:numPr><w:ilvl w:val=\"{level}\"/>\
             <w:numId w:val=\"{list}\"/></w:numPr>"
        );
        self.paragraph(&properties, &item.spans);
    }

    fn table(&mut self, rows: &[Vec<Vec<Span>>], named: bool) -> Result<(), String> {
        let columns = columns::count(rows);
        if columns > MAX_COLUMNS {
            return Err(format!(
                "a table has {columns} columns: Word takes {MAX_COLUMNS}"
            ));
        }
        self.tables += 1;
        // Twenty to a point. Letters get smaller before a word is broken.
        let total = WIDTH / 20;
        let whole = |size: &usize| columns::whole(rows, total, *size, CELL).is_some();
        let size = (SMALLEST..=USUAL).rev().find(whole).unwrap_or(SMALLEST);
        let widths = columns::broken(rows, total, size, CELL);
        let grid: String = (widths.iter())
            .map(|width| format!("<w:gridCol w:w=\"{}\"/>", width * 20))
            .collect();
        self.body.push_str(&format!(
            "<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"0\" w:type=\"auto\"/>\
             <w:tblBorders>{}</w:tblBorders>{}<w:tblLook w:val=\"04A0\"/></w:tblPr><w:tblGrid>{grid}</w:tblGrid>",
            styles::borders(),
            styles::room("tblCellMar")
        ));
        for (at, row) in rows.iter().enumerate() {
            let head = named && at == 0;
            self.body.push_str("<w:tr>");
            if head {
                self.body.push_str("<w:trPr><w:tblHeader/></w:trPr>");
            }
            let shade = if head {
                "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"E7E6E6\"/>"
            } else {
                ""
            };
            let room = styles::room("tcMar");
            for (column, width) in widths.iter().enumerate() {
                let width = width * 20;
                let cell = row.get(column).map_or(&[][..], Vec::as_slice);
                self.any |= !words(cell).trim().is_empty();
                let text =
                    self.runs
                        .paragraph("<w:spacing w:after=\"0\"/>", cell, Some((size, head)));
                self.body.push_str(&format!(
                    "<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/>{shade}{room}</w:tcPr>{text}</w:tc>"
                ));
            }
            self.body.push_str("</w:tr>");
        }
        // Two tables with nothing between them would become one, and the last
        // thing of a document is a paragraph.
        self.body
            .push_str("</w:tbl><w:p><w:pPr><w:spacing w:after=\"0\"/></w:pPr></w:p>");
        Ok(())
    }
}
