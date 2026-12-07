//! Attaching images: bounds, privacy, containment, and the transcript line.

use std::fs;
use std::path::PathBuf;

use super::{MAX_IMAGES, attach, model_refusal};
use crate::agent::tools::workspace::MAX_IMAGE_BYTES;

struct Fixture {
    root: PathBuf,
    outside: tempfile::TempDir,
    _dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("saya-img-")
            .tempdir()
            .expect("dir");
        let root = dir.path().canonicalize().expect("canonical");
        let outside = tempfile::Builder::new()
            .prefix("saya-img-out-")
            .tempdir()
            .expect("dir");
        Self {
            root,
            outside,
            _dir: dir,
        }
    }
    fn write(&self, rel: &str, bytes: &[u8]) {
        let at = self.root.join(rel);
        fs::create_dir_all(at.parent().expect("parent")).expect("mkdir");
        fs::write(at, bytes).expect("write");
    }
}

/// A PNG signature plus an IHDR for a 2x3 image: bytes the read tool accepts.
fn png() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    bytes.extend(2u32.to_be_bytes());
    bytes.extend(3u32.to_be_bytes());
    bytes.extend([0u8; 16]);
    bytes
}

#[test]
fn a_workspace_relative_image_is_attached_with_its_chip() {
    let f = Fixture::new();
    f.write("shots/a.png", &png());
    let got = attach("what is in @shots/a.png?", Some(&f.root));
    assert_eq!(got.images.len(), 1);
    assert_eq!(got.images[0].media_type, "image/png");
    insta::assert_snapshot!(got.lines.join("\n"), @"image attached: a.png (2×3, 40 B)");
}

#[test]
fn bytes_decide_so_a_text_file_named_png_is_refused() {
    let f = Fixture::new();
    f.write("fake.png", b"just text");
    let got = attach("see fake.png", Some(&f.root));
    assert!(got.images.is_empty());
    assert!(
        got.lines[0].starts_with("image not attached: fake.png ("),
        "{:?}",
        got.lines
    );
}

#[test]
fn a_missing_file_is_plain_text_and_says_nothing() {
    let f = Fixture::new();
    let got = attach("compare with gone.png", Some(&f.root));
    assert!(got.images.is_empty() && got.lines.is_empty());
}

#[test]
fn an_image_over_the_read_tools_cap_is_refused() {
    let f = Fixture::new();
    let mut big = png();
    big.resize(MAX_IMAGE_BYTES as usize + 1, 0);
    f.write("big.png", &big);
    let got = attach("@big.png", Some(&f.root));
    assert!(got.images.is_empty());
    assert!(got.lines[0].contains("over the"), "{:?}", got.lines);
}

#[test]
fn an_image_exactly_at_the_cap_is_attached() {
    let f = Fixture::new();
    let mut edge = png();
    edge.resize(MAX_IMAGE_BYTES as usize, 0);
    f.write("edge.png", &edge);
    assert_eq!(attach("@edge.png", Some(&f.root)).images.len(), 1);
}

#[test]
fn a_private_path_is_refused_with_the_read_tools_sentence() {
    let f = Fixture::new();
    f.write(".ssh/id.png", &png());
    let got = attach("@.ssh/id.png", Some(&f.root));
    assert!(got.images.is_empty());
    let sentence = crate::chat::mention_attach::private_sentence(".ssh/id.png");
    assert!(got.lines[0].contains(&sentence), "{:?}", got.lines);
}

#[test]
fn a_relative_path_cannot_leave_the_workspace() {
    let f = Fixture::new();
    fs::write(f.outside.path().join("o.png"), png()).expect("write");
    let name = f
        .outside
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let got = attach(&format!("../{name}/o.png"), Some(&f.root));
    assert!(
        got.images.is_empty(),
        "containment holds for a relative path"
    );
}

#[test]
fn an_absolute_path_the_operator_typed_outside_the_workspace_is_attached() {
    let f = Fixture::new();
    let path = f.outside.path().join("dropped.png");
    fs::write(&path, png()).expect("write");
    let got = attach(&format!("'{}'", path.display()), Some(&f.root));
    assert_eq!(got.images.len(), 1);
}

#[test]
fn an_absolute_path_inside_the_workspace_is_attached() {
    let f = Fixture::new();
    f.write("in.png", &png());
    let got = attach(
        &format!("{}", f.root.join("in.png").display()),
        Some(&f.root),
    );
    assert_eq!(got.images.len(), 1);
}

#[test]
fn at_most_four_images_ride_one_message_and_the_rest_are_named() {
    let f = Fixture::new();
    let mut message = String::new();
    for n in 0..6 {
        f.write(&format!("i{n}.png"), &png());
        message.push_str(&format!("@i{n}.png "));
    }
    let got = attach(&message, Some(&f.root));
    assert_eq!(got.images.len(), MAX_IMAGES);
    assert_eq!(
        got.lines
            .iter()
            .filter(|l| l.starts_with("image attached"))
            .count(),
        MAX_IMAGES
    );
    assert!(
        got.lines
            .iter()
            .any(|l| l.contains("i4.png") && l.contains("not attached")),
        "{:?}",
        got.lines
    );
}

#[test]
fn a_message_that_names_no_image_attaches_nothing() {
    let f = Fixture::new();
    let got = attach("explain @src/main.rs", Some(&f.root));
    assert!(got.images.is_empty() && got.lines.is_empty());
}

#[test]
fn a_known_non_image_model_is_refused_in_one_line() {
    let line = model_refusal("glm-5", Some(false)).expect("refused");
    assert!(
        !line.contains('\n') && line.contains("glm-5") && line.contains("accepts_images"),
        "{line}"
    );
    assert_eq!(model_refusal("gpt-4o", Some(true)), None);
    assert_eq!(model_refusal("unknown", None), None);
}

/// The text mention path leaves an image to the image path: its bytes are never
/// inlined into the message as text.
#[test]
fn an_image_mention_is_never_inlined_as_text() {
    let f = Fixture::new();
    f.write("a.png", &png());
    let workspace = saya_harness::workspace::Workspace::open(&f.root).expect("opens");
    let carried = crate::chat::mention_attach::attach("what is @a.png?", Some(&workspace));
    assert_eq!(carried, "what is @a.png?");
}
