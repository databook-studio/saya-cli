//! Read the `saya` binary out of a release archive, in memory. Archives are
//! checked against the release manifest before they reach this reader; it
//! still refuses unsafe paths, links and non-regular binaries, and bounds what
//! it inflates.
use super::UpdateError;
use flate2::read::{DeflateDecoder, GzDecoder};
use std::io::Read;

/// Ceiling on any inflated archive or entry.
const MAX_BYTES: u64 = 256 * 1024 * 1024;

fn bad(message: impl Into<String>) -> UpdateError {
    UpdateError::Archive(message.into())
}

/// The `<stage>/saya` (`saya.exe` in a zip) entry of the release archive
/// `name`, whose stage directory is the archive's name without its extension.
pub(crate) fn extract_binary(name: &str, bytes: &[u8]) -> Result<Vec<u8>, UpdateError> {
    if let Some(stage) = name.strip_suffix(".tar.gz") {
        from_tar_gz(&format!("{stage}/saya"), bytes)
    } else if let Some(stage) = name.strip_suffix(".zip") {
        from_zip(&format!("{stage}/saya.exe"), bytes)
    } else {
        Err(bad(format!("{name} is not a .tar.gz or .zip archive")))
    }
}

fn safe_path(path: &str) -> Result<(), UpdateError> {
    let drive = path.as_bytes().get(1) == Some(&b':');
    let escapes = path.split(['/', '\\']).any(|part| part == "..");
    if path.starts_with(['/', '\\']) || drive || escapes {
        return Err(bad(format!("archive contains an unsafe path ({path})")));
    }
    Ok(())
}

fn octal(field: &[u8]) -> Option<u64> {
    let text = std::str::from_utf8(field).ok()?;
    let text = text.trim_matches(|c: char| c == '\0' || c == ' ');
    if text.is_empty() {
        Some(0)
    } else {
        u64::from_str_radix(text, 8).ok()
    }
}

fn text(field: &[u8]) -> String {
    let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

fn from_tar_gz(want: &str, gz: &[u8]) -> Result<Vec<u8>, UpdateError> {
    let mut tar = Vec::new();
    GzDecoder::new(gz)
        .take(MAX_BYTES + 1)
        .read_to_end(&mut tar)
        .map_err(|error| bad(format!("archive is not readable ({error})")))?;
    if tar.len() as u64 > MAX_BYTES {
        return Err(bad("archive is too large"));
    }
    let (mut pos, mut found, mut long_name) = (0usize, None, None::<String>);
    while pos + 512 <= tar.len() && tar[pos..pos + 512].iter().any(|b| *b != 0) {
        let header = &tar[pos..pos + 512];
        let size = octal(&header[124..136])
            .ok_or_else(|| bad("archive has an unreadable entry size"))?
            as usize;
        let data = pos + 512;
        let end = data.checked_add(size).filter(|end| *end <= tar.len());
        let next = end.and_then(|_| data.checked_add(size.div_ceil(512).checked_mul(512)?));
        let (Some(end), Some(next)) = (end, next) else {
            return Err(bad("archive is truncated"));
        };
        let kind = header[156];
        if kind == b'L' {
            long_name = Some(text(&tar[data..end]));
        } else if !matches!(kind, b'x' | b'g') {
            let prefix = text(&header[345..500]);
            let mut path = long_name.take().unwrap_or_else(|| text(&header[..100]));
            if !prefix.is_empty() {
                path = format!("{prefix}/{path}");
            }
            safe_path(&path)?;
            if path == want {
                if !matches!(kind, b'0' | 0) {
                    return Err(bad(format!("{want} is not a regular file")));
                }
                found = Some(tar[data..end].to_vec());
            }
        }
        pos = next;
    }
    found.ok_or_else(|| bad(format!("archive does not contain {want}")))
}

fn le16(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(bytes.get(at..at.checked_add(2)?)?.try_into().ok()?) as usize)
}

fn le32(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}

fn from_zip(want: &str, zip: &[u8]) -> Result<Vec<u8>, UpdateError> {
    let truncated = || bad("zip archive is malformed");
    let eocd = zip
        .windows(4)
        .rposition(|window| window == b"PK\x05\x06")
        .ok_or_else(truncated)?;
    let count = le16(zip, eocd + 10).ok_or_else(truncated)?;
    let mut pos = le32(zip, eocd + 16).ok_or_else(truncated)?;
    let mut found = None;
    for _ in 0..count {
        if zip.get(pos..pos.saturating_add(4)) != Some(b"PK\x01\x02") {
            return Err(truncated());
        }
        let method = le16(zip, pos.saturating_add(10)).ok_or_else(truncated)?;
        let packed = le32(zip, pos.saturating_add(20)).ok_or_else(truncated)?;
        let size = le32(zip, pos.saturating_add(24)).ok_or_else(truncated)?;
        let (name_len, extra, comment) = (
            le16(zip, pos.saturating_add(28)).ok_or_else(truncated)?,
            le16(zip, pos.saturating_add(30)).ok_or_else(truncated)?,
            le16(zip, pos.saturating_add(32)).ok_or_else(truncated)?,
        );
        let attributes = le32(zip, pos.saturating_add(38)).ok_or_else(truncated)?;
        let local = le32(zip, pos.saturating_add(42)).ok_or_else(truncated)?;
        let name = String::from_utf8_lossy(
            zip.get(pos.saturating_add(46)..pos.saturating_add(46 + name_len))
                .ok_or_else(truncated)?,
        )
        .into_owned();
        pos = pos.saturating_add(46 + name_len + extra + comment);
        safe_path(&name)?;
        if name != want {
            continue;
        }
        // A unix mode in the high half of the attributes marks a link.
        if (attributes >> 16) & 0o170000 == 0o120000 || (attributes >> 16) & 0o170000 == 0o040000 {
            return Err(bad(format!("{want} is not a regular file")));
        }
        if size as u64 > MAX_BYTES || packed as u64 > MAX_BYTES {
            return Err(bad("archive entry is too large"));
        }
        let start = local
            + 30
            + le16(zip, local + 26).ok_or_else(truncated)?
            + le16(zip, local + 28).ok_or_else(truncated)?;
        let raw = zip.get(start..start + packed).ok_or_else(truncated)?;
        found = Some(match method {
            0 => raw.to_vec(),
            8 => {
                let mut out = Vec::new();
                DeflateDecoder::new(raw)
                    .take(MAX_BYTES + 1)
                    .read_to_end(&mut out)
                    .map_err(|error| bad(format!("zip entry is not readable ({error})")))?;
                out
            }
            _ => return Err(bad("zip entry uses an unsupported compression method")),
        });
    }
    found.ok_or_else(|| bad(format!("archive does not contain {want}")))
}
