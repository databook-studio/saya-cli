//! Documents a message names: read, held, shown ahead of it, and one line of
//! each in what is recorded.

use std::fs;

use saya_harness::workspace::Workspace;

use super::*;
use crate::chat::mention_attach::attach_noting;
use crate::documents::reader::pdf::fixtures::{SENTENCE, full_page, line as words, pdf};

struct Folder(tempfile::TempDir);

impl Folder {
    fn with(files: &[(&str, &[u8])]) -> Self {
        let dir = tempfile::Builder::new()
            .prefix("saya-documents-")
            .tempdir()
            .expect("a folder");
        for (name, bytes) in files {
            fs::write(dir.path().join(name), bytes).expect("the file writes");
        }
        Self(dir)
    }

    /// What `message` becomes: its recorded text, what rides ahead of it, and
    /// what the person is told.
    async fn send(&self, message: &str, shelf: &Shelf) -> (String, Carried, Vec<String>) {
        let path = self.0.path().to_path_buf();
        let taken = take_named(message, Some(path.clone()), &Stop::default())
            .await
            .expect("not stopped");
        let folder = Workspace::open(&path).expect("the workspace opens");
        let mut left_out = Vec::new();
        let (said, spent) = attach_noting(message, Some(&folder), &taken, &mut left_out);
        let read = taken
            .into_iter()
            .filter_map(|taken| Some((taken.name, taken.read.ok()?)))
            .collect();
        (said, carry(read, spent, shelf), left_out)
    }
}

/// What `read` answers when a stop is asked after it ended and before whoever
/// waits for it goes on. The runtime has one thread for reads, which take turns
/// on it: held first, so that the read cannot end before it is waited for, then
/// free again, so that what is queued behind the read runs once it ended.
async fn stopped_as_it_ends<T>(read: impl Future<Output = T>, stop: &Stop) -> T {
    let (go_on, held) = std::sync::mpsc::channel::<()>();
    let before = tokio::task::spawn_blocking(move || held.recv());
    tokio::pin!(read);
    assert!(futures_util::poll!(&mut read).is_pending());
    drop(go_on);
    assert!(before.await.is_ok());
    let behind = tokio::task::spawn_blocking(|| ());
    assert!(behind.await.is_ok());
    stop.now();
    read.await
}

/// A stop can be asked after the last page was read and before whoever waits
/// for it goes on. It is still a stop, and the message is not sent.
#[test]
fn a_stop_asked_as_the_read_ends_is_not_lost() {
    let one = pdf(&[&words(72, 700, SENTENCE)]);
    let folder = Folder::with(&[("report.pdf", &one)]);
    let path = Some(folder.0.path().to_path_buf());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        let stop = Stop::default();
        let named = take_named("read @report.pdf", path, &stop);
        assert_eq!(stopped_as_it_ends(named, &stop).await.unwrap_err(), Stopped);

        let stop = Stop::default();
        let attached = read(one, &stop);
        assert_eq!(
            stopped_as_it_ends(attached, &stop).await.unwrap_err(),
            Refusal::Stopped
        );
        // Nothing is named, and what was attached was read before.
        assert_eq!(
            take_named("read it", None, &stop).await.unwrap_err(),
            Stopped
        );
    });
}

#[tokio::test]
async fn a_named_document_rides_as_text_and_is_recorded_as_a_line() {
    let folder = Folder::with(&[("report.pdf", &pdf(&[&words(72, 700, SENTENCE)]))]);
    let shelf = Shelf::default();
    let (said, carried, left_out) = folder.send("read @report.pdf", &shelf).await;
    assert_eq!(
        said,
        "read @report.pdf\n\n--- mentioned files ---\n\
         --- report.pdf (attached document, 1 page) ---\n"
    );
    assert!(carried.blocks.contains(SENTENCE), "{}", carried.blocks);
    assert!(carried.blocks.contains("<<<CONTEXT_BLOCK_BEGIN>>>"));
    assert!(!carried.blocks.contains("%PDF"));
    assert_eq!(left_out, Vec::<String>::new());
    assert_eq!(carried.told(), Vec::<String>::new());
    assert_eq!(shelf.all().len(), 1);
}

#[tokio::test]
async fn one_that_cannot_be_read_is_named_with_the_reason_and_the_rest_goes_on() {
    let locked = include_bytes!("../documents/reader/pdf/corpus/l1-password.pdf");
    let folder = Folder::with(&[("locked.PDF", locked), ("note.txt", b"plain words")]);
    let shelf = Shelf::default();
    let message = "see @locked.PDF @missing.pdf and @note.txt";
    let (said, carried, left_out) = folder.send(message, &shelf).await;
    assert!(said.contains("locked.PDF (not attached: this document is password protected)"));
    assert!(said.contains("plain words"), "{said}");
    assert_eq!(left_out.len(), 2, "{left_out:?}");
    assert!(left_out[0].starts_with("not attached: locked.PDF"));
    assert_eq!(carried.blocks, "");
    assert!(shelf.is_empty());
}

/// An Office file goes the same way, and its pieces are called what they are.
#[tokio::test]
async fn office_files_are_read_and_older_ones_say_what_to_do() {
    use crate::documents::reader::office::fixtures::{deck, p, shape, word};
    let long = word(&p(&"quite long words ".repeat(60)).repeat(80)).bytes();
    let slides = deck(&[&shape("title", &["Plan"])]).bytes();
    let folder = Folder::with(&[
        ("text.docx", &long),
        ("talk.PPTX", &slides),
        ("old.doc", b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 old"),
        ("not.xlsx", b"plain words"),
    ]);
    let shelf = Shelf::default();
    let message = "@text.docx @talk.PPTX @old.doc @not.xlsx";
    let (said, carried, left_out) = folder.send(message, &shelf).await;
    assert!(
        said.contains("talk.PPTX (attached document, 1 slide)"),
        "{said}"
    );
    assert!(carried.blocks.contains("# Plan"), "{}", carried.blocks);
    assert_eq!(left_out.len(), 2, "{left_out:?}");
    assert!(
        left_out[1].contains("(these are: PDF, Word, Excel, PowerPoint)"),
        "{left_out:?}"
    );
    let told = carried.told();
    assert!(told[0].starts_with("text.docx: parts 1-"), "{told:?}");
    assert!(
        told[0].contains("(a part is about a page of text"),
        "{told:?}"
    );
}

#[tokio::test]
async fn a_message_without_a_document_is_what_it_was() {
    let folder = Folder::with(&[("note.txt", b"plain words")]);
    let shelf = Shelf::default();
    for message in ["hello", "see @note.txt", "mail a@b.pdf.example"] {
        let (said, carried, _) = folder.send(message, &shelf).await;
        assert_eq!(carried.blocks, "");
        assert!(!said.contains("attached document"), "{said}");
    }
}

#[tokio::test]
async fn several_share_the_room_and_a_fifth_is_left_out() {
    let page = full_page(50);
    let long = pdf(&vec![page.as_str(); 60]);
    let names = ["a.pdf", "b.pdf", "c.pdf", "d.pdf", "e.pdf"];
    let folder = Folder::with(&names.map(|name| (name, &long[..])));
    let shelf = Shelf::default();
    let message = names.map(|name| format!("@{name}")).join(" ");
    let (_, carried, left_out) = folder.send(&message, &shelf).await;
    assert_eq!(carried.sent.len(), MAX_DOCUMENTS);
    assert!(carried.blocks.len() <= FIRST_LOOKS_BYTES + 8);
    assert!(carried.sent.iter().all(|sent| sent.last_page >= 5));
    assert_eq!(left_out.len(), 1, "{left_out:?}");
    assert!(left_out[0].contains("only 4 documents"), "{left_out:?}");
    let told = carried.told();
    assert_eq!(told.len(), MAX_DOCUMENTS, "{told:?}");
    assert!(told[0].starts_with("a.pdf: pages 1-"), "{told:?}");
}

#[tokio::test]
async fn a_later_message_names_what_is_still_held() {
    let folder = Folder::with(&[("report.pdf", &pdf(&[&words(72, 700, SENTENCE)]))]);
    let shelf = Shelf::default();
    folder.send("read @report.pdf", &shelf).await;
    let (said, carried, _) = folder.send("and then?", &shelf).await;
    assert_eq!(said, "and then?");
    assert!(carried.blocks.contains("document 1: report.pdf, 1 page"));
    assert!(!carried.blocks.contains(SENTENCE));
    assert!(carried.blocks.len() < 400, "{}", carried.blocks);
}

/// Where no document was read, its bytes are not carried as text either.
#[test]
fn a_document_nobody_read_is_named_and_not_carried() {
    let folder = Folder::with(&[("a.pdf", b"%PDF-1.4 raw bytes")]);
    let workspace = Workspace::open(folder.0.path()).expect("the workspace opens");
    let mut left_out = Vec::new();
    let (said, _) = attach_noting("see @a.pdf", Some(&workspace), &[], &mut left_out);
    assert!(!said.contains("raw bytes"), "{said}");
    assert_eq!(left_out.len(), 1);
}

#[tokio::test]
async fn a_private_path_is_not_read() {
    let folder = Folder::with(&[("x.pdf", b"%PDF-")]);
    fs::create_dir(folder.0.path().join(".ssh")).unwrap();
    fs::write(folder.0.path().join(".ssh/a.pdf"), pdf(&["x"])).unwrap();
    let (said, carried, left_out) = folder.send("@.ssh/a.pdf", &Shelf::default()).await;
    assert_eq!(carried.blocks, "", "{said}");
    assert_eq!(left_out.len(), 1);
}

/// The lines the engine adds to a message are told apart from what was typed.
#[tokio::test]
async fn a_recorded_message_gives_back_what_was_typed_and_its_documents() {
    let folder = Folder::with(&[
        ("report.pdf", &pdf(&[&words(72, 700, SENTENCE)])),
        ("note.txt", b"plain words"),
    ]);
    let shelf = Shelf::default();
    let (said, ..) = folder.send("read @report.pdf", &shelf).await;
    let (typed, documents) = apart(&said);
    assert_eq!(typed, "read @report.pdf");
    let report = Named {
        name: "report.pdf".into(),
        unit: "page",
        pages: 1,
    };
    assert_eq!(documents, [report]);
    // What else a message names stays with it.
    let (said, ..) = folder.send("@report.pdf and @note.txt", &shelf).await;
    let (typed, documents) = apart(&said);
    assert!(
        typed.contains("plain words") && !typed.contains("attached document"),
        "{typed}"
    );
    assert_eq!(documents.len(), 1);
    let slides = Document {
        unit: crate::documents::Unit::Slide,
        pages: vec![String::new(); 12],
        notes: Vec::new(),
    };
    let said = format!("two\nlines\n{}", line("my (old) talk.pptx", &slides));
    let (typed, documents) = apart(&said);
    assert_eq!(typed, "two\nlines");
    let named = (
        documents[0].name.as_str(),
        documents[0].unit,
        documents[0].pages,
    );
    assert_eq!(named, ("my (old) talk.pptx", "slide", 12));
    for plain in [
        "",
        "hello\n",
        "--- a rule ---",
        "--- x (attached document, many pages) ---",
    ] {
        assert_eq!(apart(plain), (plain.to_owned(), Vec::new()));
    }
}
