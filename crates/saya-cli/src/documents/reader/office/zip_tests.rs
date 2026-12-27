//! The container: read only where its list and its parts agree.

use super::super::fixtures::{Packed, container};
use super::*;

fn open(bytes: &[u8]) -> Result<Archive<'_>, Refusal> {
    Archive::open(bytes)
}

fn refused(bytes: &[u8]) -> Refusal {
    open(bytes).map(|_| ()).expect_err("it is refused")
}

fn read(archive: &Archive<'_>, name: &str) -> io::Result<Vec<u8>> {
    let mut held = Vec::new();
    let mut part = archive.read(archive.find(name).unwrap()).unwrap();
    part.read_to_end(&mut held).map(|_| held)
}

#[test]
fn a_part_is_found_however_its_name_is_spelled() {
    let bytes = container(&[Packed::of("Word\\Document.XML", b"text")], &[]);
    let archive = open(&bytes).unwrap();
    assert_eq!(read(&archive, "/word/document.xml").unwrap(), b"text");
}

#[test]
fn a_part_listed_twice_or_sharing_its_bytes_is_refused() {
    let part = Packed::of("a.xml", b"one");
    let other = Packed::of("A.XML", b"two");
    assert_eq!(
        refused(&container(&[part.clone(), other], &[])),
        Refusal::TwoWays
    );
    // The same bytes under two names.
    let bytes = container(&[part, Packed::of("c", b"x")], &[(0, "a.xml")]);
    assert_eq!(refused(&bytes), Refusal::TwoWays);
}

#[test]
fn a_part_inside_another_is_refused() {
    let inner = container(&[Packed::of("in.xml", b"inner")], &[]);
    // Stored as it is, so that its own header lies inside the outer part.
    let mut outer = Packed::of("outer.zip", b"");
    outer.body = inner;
    let mut bytes = container(&[outer, Packed::of("in.xml", b"inner")], &[]);
    let list = bytes.windows(4).rposition(|four| four == LISTED).unwrap();
    let start = u32::try_from(30 + "outer.zip".len()).unwrap();
    bytes[list + 42..list + 46].copy_from_slice(&start.to_le_bytes());
    assert_eq!(refused(&bytes), Refusal::TwoWays);
}

#[test]
fn a_wrong_size_or_sum_is_damage_and_never_a_whole_part() {
    for change in [
        |part: &mut Packed| part.size -= 1,
        |part: &mut Packed| part.size += 1,
        |part: &mut Packed| part.size = u32::MAX - 1,
        |part: &mut Packed| part.crc ^= 1,
        |part: &mut Packed| part.body.truncate(4),
    ] {
        let mut part = Packed::of("a.xml", b"some text that is long enough");
        change(&mut part);
        let bytes = container(&[part], &[]);
        assert!(read(&open(&bytes).unwrap(), "a.xml").is_err());
    }
}

#[test]
fn parts_that_open_to_too_much_stop_all_reading() {
    let parts = [Packed::of("a", &[b' '; 600]), Packed::of("b", &[b' '; 600])];
    let bytes = container(&parts, &[]);
    let mut archive = open(&bytes).unwrap();
    archive.most = 1_000;
    assert!(read(&archive, "a").is_ok() && !archive.swelled());
    assert!(read(&archive, "b").is_err() && archive.swelled());
}

#[test]
fn thousands_of_parts_are_refused_before_they_are_looked_at() {
    let one = Packed::of("a", b"");
    let mut parts = vec![one; MAX_PARTS + 1];
    for (at, part) in parts.iter_mut().enumerate() {
        part.name = at.to_string();
    }
    assert_eq!(refused(&container(&parts, &[])), Refusal::TooManyParts);
    parts.truncate(5_000);
    assert_eq!(
        open(&container(&parts, &[])).unwrap().names().count(),
        5_000
    );
}

#[test]
fn a_name_that_leads_out_of_the_file_leads_nowhere() {
    for odd in ["../a", "a/../b", "C:\\a", "a//b", "//host/a", ".", ""] {
        assert_eq!(plain(odd), None, "{odd}");
        let bytes = container(&[Packed::of(odd, b"x")], &[]);
        let archive = open(&bytes).unwrap();
        assert!(archive.find(odd).is_none());
        assert_eq!(archive.names().count(), 1, "it is still counted: {odd}");
    }
}

#[test]
fn a_locked_part_is_a_password() {
    let mut bytes = container(&[Packed::of("a", b"x")], &[]);
    let list = bytes.windows(4).rposition(|four| four == LISTED).unwrap();
    bytes[list + 8] |= 1;
    assert_eq!(refused(&bytes), Refusal::Password);
}

#[test]
fn a_list_cut_off_or_followed_by_more_is_broken() {
    let whole = container(&[Packed::of("a", b"text")], &[]);
    for end in 0..whole.len() {
        assert_eq!(refused(&whole[..end]), Refusal::Broken, "{end}");
    }
    let mut more = whole;
    more.extend(b"tail");
    assert_eq!(refused(&more), Refusal::Broken);
}
