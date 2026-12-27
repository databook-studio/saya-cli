//! The container of an Office file. The list of parts at the end of the file is
//! believed only where it agrees with the parts themselves: a part listed
//! twice, or two that share bytes, can be read in more than one way, and then
//! nothing of the file is read. No name in it is ever used as a path.

use std::cell::Cell;
use std::collections::HashMap;
use std::io::{self, BufReader, Read};
use std::ops::Range;

use flate2::Crc;
use flate2::read::DeflateDecoder;

use crate::documents::Refusal;
use crate::documents::limits::{MAX_OPENED_BYTES, MAX_PARTS};

const LOCAL: &[u8] = b"PK\x03\x04";
const LISTED: &[u8] = b"PK\x01\x02";
const END: &[u8] = b"PK\x05\x06";
const END_64: &[u8] = b"PK\x06\x06";
const LOCATOR_64: &[u8] = b"PK\x06\x07";
/// The end record, and the longest comment that can follow it.
const END_BYTES: usize = 22;
const MAX_COMMENT: usize = 65_535;

pub(super) fn is_one(bytes: &[u8]) -> bool {
    bytes.starts_with(LOCAL)
}

/// One part as the list states it, checked against its own header.
#[derive(Debug)]
struct Entry {
    name: String,
    deflated: bool,
    /// Packed in a way that is not known here.
    foreign: bool,
    crc: u32,
    packed: Range<usize>,
    size: u64,
}

pub(super) struct Archive<'a> {
    bytes: &'a [u8],
    entries: Vec<Entry>,
    /// By name in one spelling: names differ in case and slashes by writer.
    by_name: HashMap<String, usize>,
    opened: Cell<usize>,
    /// The most bytes all parts may open to.
    most: usize,
    swelled: Cell<bool>,
}

/// A name in the one spelling parts are found by, or `None` for a name that
/// points outside the file's own tree.
pub(super) fn plain(name: &str) -> Option<String> {
    let name = name.replace('\\', "/").to_lowercase();
    let name = name.strip_prefix('/').unwrap_or(&name);
    let odd = |part: &str| part.is_empty() || part == "." || part == ".." || part.contains(':');
    let whole = name.strip_suffix('/').unwrap_or(name);
    (!whole.split('/').any(odd)).then(|| name.to_owned())
}

impl<'a> Archive<'a> {
    pub(super) fn open(bytes: &'a [u8]) -> Result<Self, Refusal> {
        let list = listed(bytes).ok_or(Refusal::Broken)?;
        if list.count > MAX_PARTS {
            return Err(Refusal::TooManyParts);
        }
        let mut archive = Self {
            bytes,
            entries: Vec::with_capacity(list.count),
            by_name: HashMap::new(),
            opened: Cell::new(0),
            most: MAX_OPENED_BYTES,
            swelled: Cell::new(false),
        };
        let mut taken: Vec<Range<usize>> = Vec::with_capacity(list.count);
        let mut at = list.start;
        for _ in 0..list.count {
            let entry = archive.entry(&mut at, list.start, &mut taken)?;
            if let Some(name) = plain(&entry.name)
                && archive
                    .by_name
                    .insert(name, archive.entries.len())
                    .is_some()
            {
                return Err(Refusal::TwoWays);
            }
            archive.entries.push(entry);
        }
        taken.sort_by_key(|range| range.start);
        if taken.windows(2).any(|two| two[1].start < two[0].end) {
            return Err(Refusal::TwoWays);
        }
        Ok(archive)
    }

    fn entry(
        &self,
        at: &mut usize,
        limit: usize,
        taken: &mut Vec<Range<usize>>,
    ) -> Result<Entry, Refusal> {
        let bytes = self.bytes;
        let read = || -> Option<(Entry, Range<usize>, bool, usize)> {
            let head = bytes.get(*at..*at + 46)?;
            if !head.starts_with(LISTED) {
                return None;
            }
            let (names, extras, comment) = (
                two(head, 28)? as usize,
                two(head, 30)? as usize,
                two(head, 32)? as usize,
            );
            let name = bytes.get(*at + 46..*at + 46 + names)?;
            let extra = bytes.get(*at + 46 + names..*at + 46 + names + extras)?;
            let mut wide = Wide::new(extra);
            let size = wide.or(four(head, 24)?)?;
            let packed = usize::try_from(wide.or(four(head, 20)?)?).ok()?;
            let from = usize::try_from(wide.or(four(head, 42)?)?).ok()?;
            let local = bytes.get(from..from.checked_add(30)?)?;
            let own = two(local, 26)? as usize;
            let same = bytes.get(from + 30..from + 30 + own)? == name;
            if !local.starts_with(LOCAL) || !same {
                return None;
            }
            let start = from + 30 + own + two(local, 28)? as usize;
            let packed = start..start.checked_add(packed)?;
            if packed.end > limit {
                return None;
            }
            let method = two(head, 10)?;
            let entry = Entry {
                name: String::from_utf8_lossy(name).into_owned(),
                deflated: method == 8,
                foreign: !matches!(method, 0 | 8),
                crc: four(head, 16)?,
                packed: packed.clone(),
                size,
            };
            let locked = two(head, 8)? & 1 == 1;
            Some((
                entry,
                from..packed.end,
                locked,
                46 + names + extras + comment,
            ))
        };
        let (entry, range, locked, length) = read().ok_or(Refusal::Broken)?;
        if locked {
            return Err(Refusal::Password);
        }
        taken.push(range);
        *at += length;
        Ok(entry)
    }

    /// The names of all parts, folders apart, with their numbers.
    pub(super) fn names(&self) -> impl Iterator<Item = (usize, &str)> {
        let named = self.entries.iter().enumerate();
        named
            .map(|(number, entry)| (number, entry.name.as_str()))
            .filter(|(_, name)| !name.ends_with(['/', '\\']))
    }

    pub(super) fn find(&self, name: &str) -> Option<usize> {
        self.by_name.get(&plain(name)?).copied()
    }

    pub(super) fn size(&self, number: usize) -> u64 {
        self.entries.get(number).map_or(0, |entry| entry.size)
    }

    /// What a part holds, unpacked as it is read. Reading it to its end checks
    /// its size and its sum.
    pub(super) fn read(&'a self, number: usize) -> Option<BufReader<Part<'a>>> {
        let entry = self.entries.get(number).filter(|entry| !entry.foreign)?;
        let packed = self.bytes.get(entry.packed.clone())?;
        let source: Box<dyn Read + 'a> = if entry.deflated {
            Box::new(DeflateDecoder::new(packed))
        } else {
            Box::new(packed)
        };
        let part = Part {
            archive: self,
            source,
            sum: Crc::new(),
            left: entry.size,
            crc: entry.crc,
        };
        Some(BufReader::with_capacity(32 * 1024, part))
    }

    /// A part that is small by its nature, whole.
    pub(super) fn whole(&'a self, number: usize, most: usize) -> Option<Vec<u8>> {
        let mut held = Vec::new();
        let mut part = self.read(number)?.take(most as u64 + 1);
        part.read_to_end(&mut held).ok()?;
        (held.len() <= most).then_some(held)
    }

    /// Whether the parts opened so far came to more than may be opened.
    pub(super) fn swelled(&self) -> bool {
        self.swelled.get()
    }
}

/// One part while it is unpacked.
pub(super) struct Part<'a> {
    archive: &'a Archive<'a>,
    source: Box<dyn Read + 'a>,
    sum: Crc,
    left: u64,
    crc: u32,
}

impl Read for Part<'_> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let got = self.source.read(into)?;
        if got == 0 && !into.is_empty() {
            let whole = self.left == 0 && self.sum.sum() == self.crc;
            return if whole { Ok(0) } else { Err(wrong()) };
        }
        self.sum.update(&into[..got]);
        self.left = self.left.checked_sub(got as u64).ok_or_else(wrong)?;
        let opened = self.archive.opened.get() + got;
        self.archive.opened.set(opened);
        if opened > self.archive.most {
            self.archive.swelled.set(true);
            return Err(wrong());
        }
        Ok(got)
    }
}

fn wrong() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "the part is damaged")
}

/// Where the list of parts starts and how many it names.
struct List {
    start: usize,
    count: usize,
}

fn listed(bytes: &[u8]) -> Option<List> {
    let first = bytes.len().saturating_sub(END_BYTES + MAX_COMMENT);
    let at = (first..=bytes.len().checked_sub(END_BYTES)?)
        .rev()
        .find(|at| {
            bytes[*at..].starts_with(END)
                && two(bytes, at + 20)
                    .is_some_and(|comment| at + END_BYTES + comment as usize == bytes.len())
        })?;
    let mut count = u64::from(two(bytes, at + 10)?);
    let mut size = u64::from(four(bytes, at + 12)?);
    let mut start = u64::from(four(bytes, at + 16)?);
    let mut end = at;
    if (count == 0xFFFF || size == 0xFFFF_FFFF || start == 0xFFFF_FFFF)
        && let Some(locator) = at.checked_sub(20)
        && bytes[locator..].starts_with(LOCATOR_64)
    {
        end = usize::try_from(eight(bytes, locator + 8)?).ok()?;
        if !bytes.get(end..)?.starts_with(END_64) {
            return None;
        }
        count = eight(bytes, end + 32)?;
        size = eight(bytes, end + 40)?;
        start = eight(bytes, end + 48)?;
    }
    // Bytes between the list and its end would be a second list.
    (start.checked_add(size)? == end as u64).then_some(())?;
    Some(List {
        start: usize::try_from(start).ok()?,
        count: usize::try_from(count).ok()?,
    })
}

/// The numbers too large for their field, in the order the format gives them.
struct Wide<'a>(Option<&'a [u8]>);

impl<'a> Wide<'a> {
    fn new(mut extra: &'a [u8]) -> Self {
        while let (Some(kind), Some(length)) = (two(extra, 0), two(extra, 2)) {
            let Some(body) = extra.get(4..4 + length as usize) else {
                break;
            };
            if kind == 1 {
                return Self(Some(body));
            }
            extra = &extra[4 + length as usize..];
        }
        Self(None)
    }

    fn or(&mut self, stated: u32) -> Option<u64> {
        if stated != u32::MAX {
            return Some(u64::from(stated));
        }
        let body = self.0?;
        let value = eight(body, 0)?;
        self.0 = body.get(8..);
        Some(value)
    }
}

fn two(bytes: &[u8], at: usize) -> Option<u16> {
    let two = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(two.try_into().ok()?))
}

fn four(bytes: &[u8], at: usize) -> Option<u32> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(four.try_into().ok()?))
}

fn eight(bytes: &[u8], at: usize) -> Option<u64> {
    let eight = bytes.get(at..at.checked_add(8)?)?;
    Some(u64::from_le_bytes(eight.try_into().ok()?))
}

#[cfg(test)]
#[path = "zip_tests.rs"]
mod tests;
