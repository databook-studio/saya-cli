//! Office files read by the built program, as `saya document-text`: what only
//! its own limits can stop, and that it says nothing of a file as it ends.

use std::io::Write as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};

const RELATED: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A part of a file: its name, and its packed bytes with their sum and size.
#[derive(Clone)]
struct Part(String, Vec<u8>, u32, u32);

fn part(name: &str, data: &[u8]) -> Part {
    let mut deflate = DeflateEncoder::new(Vec::new(), Compression::default());
    deflate.write_all(data).unwrap();
    let mut sum = Crc::new();
    sum.update(data);
    let size = u32::try_from(data.len()).unwrap();
    Part(name.to_owned(), deflate.finish().unwrap(), sum.sum(), size)
}

fn container(parts: &[Part]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for Part(name, packed, sum, size) in parts {
        let at = u32::try_from(out.len()).unwrap();
        let mut facts = b"\x14\0\0\0\x08\0\0\0\0\0".to_vec();
        for number in [*sum, u32::try_from(packed.len()).unwrap(), *size] {
            facts.extend(number.to_le_bytes());
        }
        facts.extend(u16::try_from(name.len()).unwrap().to_le_bytes());
        facts.extend([0, 0]);
        out.extend(b"PK\x03\x04");
        out.extend(&facts);
        out.extend(name.as_bytes());
        out.extend(packed);
        list.extend(b"PK\x01\x02\x14\0");
        list.extend(&facts);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let (start, count) = (out.len(), u16::try_from(parts.len()).unwrap());
    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(u32::try_from(list.len()).unwrap().to_le_bytes());
    out.extend(u32::try_from(start).unwrap().to_le_bytes());
    out.extend([0, 0]);
    out
}

/// A workbook whose sheets all hold the packed bytes of one.
fn workbook(sheets: usize, sheet: &[u8], strings: &[u8]) -> Vec<u8> {
    let main = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
    let types =
        format!("<Types><Override PartName=\"/xl/workbook.xml\" ContentType=\"{main}\"/></Types>");
    let relation = |id: &str, kind: &str, target: &str| {
        format!("<Relationship Id=\"{id}\" Type=\"{RELATED}/{kind}\" Target=\"{target}\"/>")
    };
    let first = relation("r", "officeDocument", "xl/workbook.xml");
    let mut listed = String::new();
    let mut related = relation("t", "sharedStrings", "strings.xml");
    let packed = part("", sheet);
    let mut parts = vec![part("xl/strings.xml", strings)];
    for at in 0..sheets {
        listed.push_str(&format!("<sheet name=\"S{at}\" r:id=\"s{at}\"/>"));
        related.push_str(&relation(
            &format!("s{at}"),
            "worksheet",
            &format!("s{at}.xml"),
        ));
        parts.push(Part(
            format!("xl/s{at}.xml"),
            packed.1.clone(),
            packed.2,
            packed.3,
        ));
    }
    let relations = |inside: &str| format!("<Relationships>{inside}</Relationships>");
    parts.extend([
        part("[Content_Types].xml", types.as_bytes()),
        part("_rels/.rels", relations(&first).as_bytes()),
        part("xl/_rels/workbook.xml.rels", relations(&related).as_bytes()),
        part(
            "xl/workbook.xml",
            format!("<workbook xmlns:r=\"r\"><sheets>{listed}</sheets></workbook>").as_bytes(),
        ),
    ]);
    container(&parts)
}

fn read(input: &[u8]) -> serde_json::Value {
    let started = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_saya"))
        .arg("document-text")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program starts");
    let _ = child.stdin.take().expect("a pipe").write_all(input);
    let out = child.wait_with_output().expect("the program ends");
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    // Generous: a build without optimisation, on a busy machine.
    assert!(
        started.elapsed() < Duration::from_secs(90),
        "{:?}",
        started.elapsed()
    );
    serde_json::from_slice(&out.stdout).expect("JSON")
}

#[test]
fn the_program_reads_a_workbook() {
    let sheet = b"<worksheet><sheetData><row r=\"2\"><c r=\"B2\" t=\"s\"><v>0</v></c></row></sheetData></worksheet>";
    let answer = read(&workbook(1, sheet, b"<sst><si><t>word</t></si></sst>"));
    assert_eq!(answer["read"]["unit"], "rows");
    assert_eq!(
        answer["read"]["pages"][0],
        "Sheet \"S0\", rows 2 to 2 of 2\nB2: word"
    );
}

/// Forty sheets of eight megabytes of nothing, in a file of a few hundred
/// kilobytes.
#[test]
fn a_file_that_swells_is_refused() {
    let nothing = " ".repeat(8 << 20);
    let file = workbook(
        40,
        format!("<worksheet>{nothing}</worksheet>").as_bytes(),
        b"<sst/>",
    );
    assert!(file.len() < 1 << 20, "{}", file.len());
    assert_eq!(read(&file)["refused"], "swells");
}

#[test]
fn texts_and_cells_by_the_hundred_thousand_are_read_within_the_limits() {
    let strings = format!("<sst>{}</sst>", "<si><t>w</t></si>".repeat(200_000));
    let cells = "<c r=\"A1\" s=\"9\"/>".repeat(200_000);
    let sheet = format!(
        "<worksheet><sheetData><row r=\"1048576\">{cells}<c r=\"XFD1048576\" t=\"s\"><v>199999</v></c></row></sheetData></worksheet>"
    );
    let answer = read(&workbook(1, sheet.as_bytes(), strings.as_bytes()));
    let page = answer["read"]["pages"][0].as_str().unwrap();
    assert!(page.ends_with("XFD1048576: w"), "{page}");
}
