//! PDFs written in memory, byte by byte, so that a test can say exactly what
//! is in one and what is wrong with it.

use std::collections::BTreeMap;
use std::io::Write as _;

pub(crate) const READABLE_FONT: u32 = 3;
pub(crate) const FORM: u32 = 6;
pub(crate) const RESOURCES: u32 = 7;
const FIRST_PAGE: u32 = 10;

/// A document as its numbered objects.
#[derive(Clone)]
pub(crate) struct Made {
    pub objects: BTreeMap<u32, Vec<u8>>,
}

pub(crate) fn page(at: u32) -> u32 {
    FIRST_PAGE + 2 * at
}

pub(crate) fn content(at: u32) -> u32 {
    page(at) + 1
}

/// A stream with its length, as it is.
pub(crate) fn stream(dictionary: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<<{dictionary}/Length {}>>stream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

pub(crate) fn deflated(data: &[u8]) -> Vec<u8> {
    let mut pack = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    pack.write_all(data).expect("memory takes it");
    pack.finish().expect("it packs")
}

pub(crate) fn packed(dictionary: &str, data: &[u8]) -> Vec<u8> {
    stream(&format!("{dictionary}/Filter/FlateDecode"), &deflated(data))
}

/// A document whose pages draw `pages`, with a readable font `F1`, a two-byte
/// font `F2` that has no letter table, an image `Im` and a form `Fm` that draws
/// `form`.
pub(crate) fn build(pages: &[&str], form: &str) -> Made {
    let mut objects: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    let mut put = |number: u32, body: &str| objects.insert(number, body.into());
    put(1, "<</Type/Catalog/Pages 2 0 R>>");
    let kids: String = (0..pages.len() as u32)
        .map(|at| format!("{} 0 R ", page(at)))
        .collect();
    put(
        2,
        &format!("<</Type/Pages/Kids[{kids}]/Count {}>>", pages.len()),
    );
    put(
        READABLE_FONT,
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>",
    );
    put(
        4,
        "<</Type/Font/Subtype/Type0/BaseFont/ABCDEF+Hidden/Encoding/Identity-H\
         /DescendantFonts[8 0 R]>>",
    );
    put(
        RESOURCES,
        "<</Font<</F1 3 0 R/F2 4 0 R>>/XObject<</Im 5 0 R/Fm 6 0 R>>>>",
    );
    put(
        8,
        "<</Type/Font/Subtype/CIDFontType2/BaseFont/ABCDEF+Hidden/DW 1000\
         /CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>>>",
    );
    for at in 0..pages.len() as u32 {
        put(
            page(at),
            &format!(
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents {} 0 R\
                 /Resources 7 0 R>>",
                content(at)
            ),
        );
    }
    let image = "/Type/XObject/Subtype/Image/Width 1/Height 1/ColorSpace/DeviceGray\
                 /BitsPerComponent 8";
    objects.insert(5, stream(image, &[0]));
    let drawn = "/Type/XObject/Subtype/Form/BBox[0 0 612 792]/Resources 7 0 R";
    objects.insert(FORM, stream(drawn, form.as_bytes()));
    for (at, text) in pages.iter().enumerate() {
        objects.insert(content(at as u32), stream("", text.as_bytes()));
    }
    Made { objects }
}

impl Made {
    pub(crate) fn with(mut self, number: u32, body: impl Into<Vec<u8>>) -> Self {
        self.objects.insert(number, body.into());
        self
    }

    /// Replaces words in one object.
    pub(crate) fn changed(mut self, number: u32, from: &str, to: &str) -> Self {
        let body = &self.objects[&number];
        let text = String::from_utf8(body.clone()).expect("an object of words");
        assert!(text.contains(from), "{text}");
        self.objects.insert(number, text.replace(from, to).into());
        self
    }

    pub(crate) fn without(mut self, number: u32) -> Self {
        self.objects.remove(&number);
        self
    }

    /// The file: its objects, a table that says where each starts, a trailer.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut out = b"%PDF-1.5\n".to_vec();
        let mut table = String::from("xref\n0 1\n0000000000 65535 f \n");
        for (number, body) in &self.objects {
            table.push_str(&format!("{number} 1\n{:010} 00000 n \n", out.len()));
            out.extend_from_slice(format!("{number} 0 obj\n").as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let at = out.len();
        let size = self.objects.keys().max().map_or(1, |last| last + 1);
        out.extend_from_slice(table.as_bytes());
        out.extend_from_slice(
            format!("trailer\n<</Size {size}/Root 1 0 R>>\nstartxref\n{at}\n%%EOF\n").as_bytes(),
        );
        out
    }
}

/// A line of text at `(x, y)` in `F1`.
pub(crate) fn line(x: u32, y: u32, text: &str) -> String {
    format!("BT /F1 10 Tf 1 0 0 1 {x} {y} Tm ({text}) Tj ET\n")
}

pub(crate) fn pdf(pages: &[&str]) -> Vec<u8> {
    build(pages, "").bytes()
}

pub(crate) const SENTENCE: &str = "The quarterly report was filed on time.";

/// A page of `lines` lines, each the same sentence.
pub(crate) fn full_page(lines: u32) -> String {
    (0..lines)
        .map(|n| line(72, 760 - n * 14, SENTENCE))
        .collect()
}
