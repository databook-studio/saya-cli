//! Opening a compressed stream inside a bound, before the library opens it
//! whole. What comes out is thrown away, or read for its size only: the point
//! is to know that it opens, that it opens undamaged, and to how much.

use std::io::Read as _;

use hayro_interpret::hayro_syntax::Filter;

/// More filters than this on one stream is not a document.
const MOST_FILTERS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Trouble {
    /// It opens to more than the bound.
    TooLarge,
    /// It stops early, or fails its own checksum.
    Damaged,
}

/// How many bytes `data` opens to, at most `most`. A picture's own compression
/// is not opened: what stands before it is.
pub(super) fn opened(data: &[u8], filters: &[Filter], most: usize) -> Result<usize, Trouble> {
    if filters.len() > MOST_FILTERS {
        return Err(Trouble::TooLarge);
    }
    let mut now: Option<Vec<u8>> = None;
    for filter in filters {
        let input = now.as_deref().unwrap_or(data);
        let next = match filter {
            Filter::FlateDecode => flate(input, most)?,
            Filter::LzwDecode => lzw(input, most)?,
            Filter::RunLengthDecode => run_length(input, most)?,
            Filter::Ascii85Decode => ascii_85(input),
            Filter::AsciiHexDecode => hexadecimal(input),
            Filter::Crypt => continue,
            _ => break,
        };
        now = Some(next);
    }
    let size = now.map_or(data.len(), |now| now.len());
    if size > most {
        return Err(Trouble::TooLarge);
    }
    Ok(size)
}

fn flate(data: &[u8], most: usize) -> Result<Vec<u8>, Trouble> {
    let mut out = Vec::new();
    let mut open = flate2::read::ZlibDecoder::new(data).take(most as u64 + 1);
    let ended = open.read_to_end(&mut out);
    if out.len() > most {
        return Err(Trouble::TooLarge);
    }
    ended.map(|_| out).map_err(|_| Trouble::Damaged)
}

const CLEAR: usize = 256;
const END: usize = 257;
const LARGEST_TABLE: usize = 4096;

/// The codes widen one entry early, as nearly every file is written. A file
/// that says otherwise may come out as damaged, never as smaller than it is.
fn lzw(data: &[u8], most: usize) -> Result<Vec<u8>, Trouble> {
    // Each entry is a slice of what was written: where it starts, how long.
    let mut table: Vec<(usize, usize)> = Vec::new();
    let mut out: Vec<u8> = Vec::new();
    let mut before: Option<(usize, usize)> = None;
    let (mut bits, mut held) = (0u32, 0u32);
    let mut bytes = data.iter();
    loop {
        let width = match table.len() + END + 2 {
            0..=511 => 9,
            512..=1023 => 10,
            1024..=2047 => 11,
            _ => 12,
        };
        while held < width {
            // Many writers leave the end mark out.
            let Some(byte) = bytes.next() else {
                return Ok(out);
            };
            bits = (bits << 8) | u32::from(*byte);
            held += 8;
        }
        held -= width;
        let code = ((bits >> held) & ((1 << width) - 1)) as usize;
        bits &= (1 << held) - 1;
        if code == END {
            return Ok(out);
        }
        if code == CLEAR {
            table.clear();
            before = None;
            continue;
        }
        let start = out.len();
        match (code, before) {
            (0..=255, _) => out.push(code as u8),
            (_, None) => return Err(Trouble::Damaged),
            (_, Some(before)) => {
                // The entry being made now is the last one with its own first
                // byte after it, so it may be copied while it is written.
                let (from, length) = match table.get(code - END - 1) {
                    Some(entry) => *entry,
                    None if code - END - 1 == table.len() => (before.0, before.1 + 1),
                    None => return Err(Trouble::Damaged),
                };
                for at in from..from + length {
                    out.push(out[at]);
                }
            }
        }
        if out.len() > most {
            return Err(Trouble::TooLarge);
        }
        if let Some(before) = before
            && table.len() + END + 1 < LARGEST_TABLE
        {
            table.push((before.0, before.1 + 1));
        }
        before = Some((start, out.len() - start));
    }
}

fn run_length(data: &[u8], most: usize) -> Result<Vec<u8>, Trouble> {
    let mut out = Vec::new();
    let mut rest = data;
    while let [length, tail @ ..] = rest {
        match *length {
            128 => return Ok(out),
            0..=127 => {
                let count = usize::from(*length) + 1;
                let Some((run, tail)) = tail.split_at_checked(count) else {
                    return Err(Trouble::Damaged);
                };
                out.extend_from_slice(run);
                rest = tail;
            }
            _ => {
                let Some((byte, tail)) = tail.split_first() else {
                    return Err(Trouble::Damaged);
                };
                out.extend(std::iter::repeat_n(*byte, 257 - usize::from(*length)));
                rest = tail;
            }
        }
        if out.len() > most {
            return Err(Trouble::TooLarge);
        }
    }
    Ok(out)
}

/// Never larger than four times what it is given.
fn ascii_85(data: &[u8]) -> Vec<u8> {
    let (mut out, mut group, mut held) = (Vec::new(), 0u32, 0usize);
    for &byte in data {
        match byte {
            b'~' => break,
            b'z' if held == 0 => out.extend([0; 4]),
            b'!'..=b'u' => {
                group = group.wrapping_mul(85).wrapping_add(u32::from(byte - b'!'));
                held += 1;
                if held == 5 {
                    out.extend(group.to_be_bytes());
                    (group, held) = (0, 0);
                }
            }
            _ => {}
        }
    }
    if held > 1 {
        for _ in held..5 {
            group = group.wrapping_mul(85).wrapping_add(84);
        }
        out.extend(&group.to_be_bytes()[..held - 1]);
    }
    out
}

fn hexadecimal(data: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = data
        .iter()
        .take_while(|byte| **byte != b'>')
        .filter_map(|byte| char::from(*byte).to_digit(16))
        .map(|digit| digit as u8)
        .collect();
    digits
        .chunks(2)
        .map(|pair| (pair[0] << 4) | pair.get(1).copied().unwrap_or(0))
        .collect()
}

#[cfg(test)]
#[path = "filters_tests.rs"]
mod tests;
