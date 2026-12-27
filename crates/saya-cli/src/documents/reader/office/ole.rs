//! The older container: a small file system in one file. A password-protected
//! new document, an old document and the macros of a new one are all packed in
//! it. Only its list of names is read, never what they hold.

const MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
/// The size of one entry of the list.
const ENTRY: usize = 128;
/// No list read here is longer.
const MAX_SECTORS: usize = 4_096;
/// The first number that is no sector.
const NO_SECTOR: u32 = 0xFFFF_FFFA;

pub(super) fn is_one(bytes: &[u8]) -> bool {
    bytes.starts_with(&MAGIC)
}

/// The names in the container, folders and streams alike, in the order they
/// are stored.
pub(super) fn names(bytes: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    let Some(shift) = two(bytes, 30).filter(|shift| matches!(shift, 9 | 12)) else {
        return names;
    };
    let size = 1usize << shift;
    let sector = |number: u32| {
        let start = (number as usize).checked_add(1)?.checked_mul(size)?;
        bytes.get(start..start.checked_add(size)?)
    };
    // The first 109 sectors of the table are named in the header, which covers
    // seven megabytes: enough for the list of any file read here.
    let following = |number: u32| {
        let per = size / 4;
        let table = four(bytes, 76 + 4 * (number as usize / per))
            .filter(|_| number as usize / per < 109)?;
        four(sector(table)?, 4 * (number as usize % per))
    };
    let mut at = four(bytes, 48);
    for _ in 0..MAX_SECTORS {
        let Some(number) = at.filter(|number| *number < NO_SECTOR) else {
            break;
        };
        let Some(entries) = sector(number) else { break };
        names.extend(
            entries
                .as_chunks::<ENTRY>()
                .0
                .iter()
                .filter_map(|entry| name(entry)),
        );
        at = following(number);
    }
    names
}

fn name(entry: &[u8]) -> Option<String> {
    let kind = *entry.get(66)?;
    let bytes = usize::from(two(entry, 64)?).checked_sub(2)?;
    if !matches!(kind, 1 | 2 | 5) || bytes > 62 {
        return None;
    }
    let units = entry[..bytes].as_chunks().0.iter();
    let units = units.map(|two| u16::from_le_bytes(*two));
    Some(
        char::decode_utf16(units)
            .map(|c| c.unwrap_or('\u{FFFD}'))
            .collect(),
    )
}

/// The names of the macro modules in a macro part.
pub(super) fn modules(bytes: &[u8]) -> Vec<String> {
    let own = |name: &String| {
        let lower = name.to_lowercase();
        let kept = [
            "root entry",
            "vba",
            "dir",
            "_vba_project",
            "project",
            "projectwm",
            "projectlk",
        ];
        // Streams that start with an odd letter are the editor's own.
        let odd = name.starts_with(|c: char| c.is_control());
        let form = matches!(lower.as_str(), "f" | "o" | "compobj" | "vbframe");
        !kept.contains(&lower.as_str()) && !lower.starts_with("__srp_") && !odd && !form
    };
    let mut names: Vec<String> = names(bytes).into_iter().filter(own).collect();
    names.sort_unstable();
    names.dedup();
    names
}

fn two(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn four(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}
