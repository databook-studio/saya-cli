//! The parts of a new file, their types and what they are related to.

use super::zip::Container;

const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
/// How the types of relations start.
const RELATED: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
/// How the types of parts start.
const TYPED: &str = "application/vnd.openxmlformats-officedocument.";

#[derive(Default)]
pub(super) struct Package {
    parts: Container,
    types: String,
    /// A part could not be written.
    failed: bool,
}

/// What one part is related to, in the order it was stated.
#[derive(Default)]
pub(super) struct Relations {
    listed: String,
    count: usize,
}

impl Relations {
    /// States a relation to a part, by its place beside this one, and gives
    /// the name to use for it.
    pub(super) fn to(&mut self, kind: &str, target: &str) -> String {
        self.push(kind, target, "")
    }

    /// States an address outside the file.
    pub(super) fn link(&mut self, address: &str) -> String {
        self.push("hyperlink", address, " TargetMode=\"External\"")
    }

    fn push(&mut self, kind: &str, target: &str, mode: &str) -> String {
        self.count += 1;
        let id = format!("rId{}", self.count);
        self.listed.push_str(&format!(
            "<Relationship Id=\"{id}\" Type=\"{RELATED}{kind}\" Target=\"{}\"{mode}/>",
            escaped(target)
        ));
        id
    }
}

impl Package {
    /// Adds a part of XML, with its type past the words all types start with.
    pub(super) fn add(&mut self, name: &str, kind: &str, body: &str) {
        self.types.push_str(&format!(
            "<Override PartName=\"/{name}\" ContentType=\"{TYPED}{kind}+xml\"/>"
        ));
        self.write(name, body);
    }

    /// States what the part `name` is related to; `""` is the file itself.
    pub(super) fn relate(&mut self, name: &str, relations: &Relations) {
        if relations.count == 0 {
            return;
        }
        let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
        let slash = if folder.is_empty() { "" } else { "/" };
        let body = format!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
             {}</Relationships>",
            relations.listed
        );
        self.write(&format!("{folder}{slash}_rels/{file}.rels"), &body);
    }

    fn write(&mut self, name: &str, body: &str) {
        let written = self.parts.add(name, format!("{HEAD}{body}").as_bytes());
        self.failed |= written.is_none();
    }

    /// The whole file, whose main part is `main`.
    pub(super) fn finish(mut self, main: &str) -> Option<Vec<u8>> {
        let mut relations = Relations::default();
        relations.to("officeDocument", main);
        self.relate("", &relations);
        let types = format!(
            "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
             <Default Extension=\"rels\" ContentType=\
             \"application/vnd.openxmlformats-package.relationships+xml\"/>\
             <Default Extension=\"xml\" ContentType=\"application/xml\"/>{}</Types>",
            self.types
        );
        self.write("[Content_Types].xml", &types);
        if self.failed {
            return None;
        }
        self.parts.finish()
    }
}

/// Text as it stands in XML. A character XML cannot hold is left out: it was
/// counted when the content was taken.
pub(super) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            '\t' => out.push_str("&#9;"),
            letter if unwritable(letter) => {}
            letter => out.push(letter),
        }
    }
    out
}

/// A character no XML can hold.
pub(super) fn unwritable(letter: char) -> bool {
    matches!(letter, '\0'..='\u{8}' | '\u{B}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}')
}

/// Whether text is read from right to left: its first letter of either kind
/// says so.
pub(super) fn right_to_left(text: &str) -> bool {
    for letter in text.chars() {
        if from_right(letter) {
            return true;
        }
        if letter.is_alphabetic() {
            return false;
        }
    }
    false
}

/// A letter of a script written from right to left.
pub(super) fn from_right(letter: char) -> bool {
    matches!(letter, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}'
        | '\u{10800}'..='\u{10FFF}' | '\u{1E800}'..='\u{1EFFF}')
}
