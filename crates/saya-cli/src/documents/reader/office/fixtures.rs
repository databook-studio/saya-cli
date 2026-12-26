//! Office files made in the tests, part by part, so that each says exactly
//! what a test is about.

use std::io::Write as _;

use flate2::write::DeflateEncoder;

const MAIN: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// One part as it is packed, with what the list says of it.
#[derive(Clone)]
pub(crate) struct Packed {
    pub name: String,
    pub body: Vec<u8>,
    pub crc: u32,
    pub size: u32,
}

impl Packed {
    pub(crate) fn of(name: &str, data: &[u8]) -> Self {
        let mut deflate = DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        deflate.write_all(data).unwrap();
        let mut sum = flate2::Crc::new();
        sum.update(data);
        Self {
            name: name.to_owned(),
            body: deflate.finish().unwrap(),
            crc: sum.sum(),
            size: u32::try_from(data.len()).unwrap(),
        }
    }

    /// Its own header and its bytes.
    fn local(&self) -> Vec<u8> {
        let mut out = b"PK\x03\x04\x14\0\0\0\x08\0\0\0\0\0".to_vec();
        for number in [self.crc, u32::try_from(self.body.len()).unwrap(), self.size] {
            out.extend(number.to_le_bytes());
        }
        out.extend(u16::try_from(self.name.len()).unwrap().to_le_bytes());
        out.extend([0, 0]);
        out.extend(self.name.as_bytes());
        out.extend(&self.body);
        out
    }

    fn listed(&self, at: u32) -> Vec<u8> {
        let mut out = b"PK\x01\x02\x14\0\x14\0\0\0\x08\0\0\0\0\0".to_vec();
        for number in [self.crc, u32::try_from(self.body.len()).unwrap(), self.size] {
            out.extend(number.to_le_bytes());
        }
        out.extend(u16::try_from(self.name.len()).unwrap().to_le_bytes());
        out.extend([0; 12]);
        out.extend(at.to_le_bytes());
        out.extend(self.name.as_bytes());
        out
    }
}

/// A container of these parts. The list also names `again`: parts by number,
/// under another name.
pub(crate) fn container(parts: &[Packed], again: &[(usize, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut starts = Vec::new();
    for part in parts {
        starts.push(u32::try_from(out.len()).unwrap());
        out.extend(part.local());
    }
    let list = out.len();
    for (part, at) in parts.iter().zip(&starts) {
        out.extend(part.listed(*at));
    }
    for (number, name) in again {
        let mut part = parts[*number].clone();
        part.name = (*name).to_owned();
        out.extend(part.listed(starts[*number]));
    }
    let size = out.len() - list;
    let count = u16::try_from(parts.len() + again.len()).unwrap();
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(u32::try_from(size).unwrap().to_le_bytes());
    out.extend(u32::try_from(list).unwrap().to_le_bytes());
    out.extend([0, 0]);
    out
}

/// An Office file while it is put together.
pub(crate) struct File {
    parts: Vec<(String, Vec<u8>)>,
    types: String,
    relations: Vec<(String, String)>,
}

impl File {
    pub(crate) fn new(main: &str, kind: &str) -> Self {
        let mut file = Self {
            parts: Vec::new(),
            types: String::new(),
            relations: Vec::new(),
        };
        file.typed(main, kind);
        file.related("", "rId1", "officeDocument", main);
        file
    }

    pub(crate) fn part(mut self, name: &str, data: impl AsRef<[u8]>) -> Self {
        self.parts.push((name.to_owned(), data.as_ref().to_vec()));
        self
    }

    fn typed(&mut self, part: &str, kind: &str) {
        self.types.push_str(&format!(
            "<Override PartName=\"/{part}\" ContentType=\"{kind}\"/>"
        ));
    }

    /// Relates `from` to a part, or to an address outside when it has `://`.
    pub(crate) fn related(&mut self, from: &str, id: &str, kind: &str, to: &str) {
        let (folder, name) = from.rsplit_once('/').unwrap_or(("", from));
        let slash = if folder.is_empty() { "" } else { "/" };
        let list = format!("{folder}{slash}_rels/{name}.rels");
        let outside = to.contains("://");
        let (to, mode) = if outside {
            (to.to_owned(), " TargetMode=\"External\"")
        } else {
            (format!("/{to}"), "")
        };
        let entry =
            format!("<Relationship Id=\"{id}\" Type=\"{MAIN}/{kind}\" Target=\"{to}\"{mode}/>");
        match self.relations.iter_mut().find(|(name, _)| *name == list) {
            Some((_, entries)) => entries.push_str(&entry),
            None => self.relations.push((list, entry)),
        }
    }

    /// A part, its type and its relation in one.
    pub(crate) fn with(
        mut self,
        from: &str,
        id: &str,
        kind: &str,
        name: &str,
        data: impl AsRef<[u8]>,
    ) -> Self {
        self.typed(name, &format!("application/x.{}+xml", kind.to_lowercase()));
        self.related(from, id, kind, name);
        self.part(name, data)
    }

    pub(crate) fn link(mut self, from: &str, id: &str, address: &str) -> Self {
        self.related(from, id, "hyperlink", address);
        self
    }

    pub(crate) fn typed_as(mut self, part: &str, kind: &str) -> Self {
        self.typed(part, kind);
        self
    }

    pub(crate) fn packed(&self) -> Vec<Packed> {
        let types = format!(
            "<?xml version=\"1.0\"?><Types>\
             <Default Extension=\"rels\" ContentType=\"application/x.relationships+xml\"/>\
             <Default Extension=\"png\" ContentType=\"image/png\"/>{}</Types>",
            self.types
        );
        let mut packed = vec![Packed::of("[Content_Types].xml", types.as_bytes())];
        for (name, entries) in &self.relations {
            let list = format!("<Relationships>{entries}</Relationships>");
            packed.push(Packed::of(name, list.as_bytes()));
        }
        packed.extend(self.parts.iter().map(|(name, data)| Packed::of(name, data)));
        packed
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        container(&self.packed(), &[])
    }
}

const WORD: &str = "xmlns:w=\"w\" xmlns:r=\"r\" xmlns:a=\"a\" xmlns:wp=\"wp\" xmlns:m=\"m\" \
     xmlns:mc=\"mc\" xmlns:v=\"v\" xmlns:c=\"c\" xmlns:dgm=\"dgm\" xmlns:o=\"o\"";

/// A Word file whose body is `body`.
pub(crate) fn word(body: &str) -> File {
    word_of(
        body,
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
    )
}

pub(crate) fn word_of(body: &str, kind: &str) -> File {
    File::new("word/document.xml", kind).part("word/document.xml", word_part("document", body))
}

/// Another part of a Word file, with `body` in its outer element.
pub(crate) fn word_part(element: &str, body: &str) -> String {
    let (open, close) = if element == "document" {
        ("<w:body>", "</w:body>")
    } else {
        ("", "")
    };
    format!("<?xml version=\"1.0\"?><w:{element} {WORD}>{open}{body}{close}</w:{element}>")
}

/// One paragraph of plain text.
pub(crate) fn p(text: &str) -> String {
    format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>")
}

/// An Excel file of these sheets: a name, its state, and what is in it.
pub(crate) fn excel(sheets: &[(&str, &str, &str)], more: &str) -> File {
    let kind = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
    let mut listed = String::new();
    for (at, (name, state, _)) in sheets.iter().enumerate() {
        listed.push_str(&format!(
            "<sheet name=\"{name}\" sheetId=\"{0}\" state=\"{state}\" r:id=\"s{0}\"/>",
            at + 1
        ));
    }
    let workbook = format!("<workbook xmlns:r=\"r\"><sheets>{listed}</sheets>{more}</workbook>");
    let mut file = File::new("xl/workbook.xml", kind).part("xl/workbook.xml", workbook);
    for (at, (_, _, body)) in sheets.iter().enumerate() {
        file = file.with(
            "xl/workbook.xml",
            &format!("s{}", at + 1),
            "worksheet",
            &format!("xl/worksheets/sheet{}.xml", at + 1),
            format!("<worksheet xmlns:r=\"r\" xmlns:x14=\"x14\">{body}</worksheet>"),
        );
    }
    file
}

/// A PowerPoint file of these slides, each with what is in its tree of shapes.
pub(crate) fn deck(slides: &[&str]) -> File {
    let kind = "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml";
    let listed: String = (1..=slides.len())
        .map(|at| format!("<p:sldId id=\"{}\" r:id=\"s{at}\"/>", 255 + at))
        .collect();
    let main = format!(
        "<p:presentation xmlns:p=\"p\" xmlns:r=\"r\"><p:sldIdLst>{listed}</p:sldIdLst>\
         </p:presentation>"
    );
    let mut file = File::new("ppt/presentation.xml", kind).part("ppt/presentation.xml", main);
    for (at, body) in slides.iter().enumerate() {
        let name = format!("ppt/slides/slide{}.xml", at + 1);
        let id = format!("s{}", at + 1);
        file = file.with("ppt/presentation.xml", &id, "slide", &name, slide(body, ""));
    }
    file
}

/// A part of shapes, such as a slide, with more on its outer element.
pub(crate) fn slide(body: &str, stated: &str) -> String {
    format!(
        "<p:sld xmlns:p=\"p\" xmlns:a=\"a\" xmlns:r=\"r\" xmlns:c=\"c\" xmlns:mc=\"mc\" \
         xmlns:p14=\"p14\" {stated}><p:cSld><p:spTree>{body}</p:spTree></p:cSld></p:sld>"
    )
}

/// A shape that fills the place `place`, of these paragraphs.
pub(crate) fn shape(place: &str, paragraphs: &[&str]) -> String {
    let place = match place {
        "" => String::new(),
        place => format!("<p:nvPr><p:ph type=\"{place}\"/></p:nvPr>"),
    };
    let text: String = paragraphs
        .iter()
        .map(|text| format!("<a:p><a:r><a:t>{text}</a:t></a:r></a:p>"))
        .collect();
    format!("<p:sp>{place}<p:txBody>{text}</p:txBody></p:sp>")
}
