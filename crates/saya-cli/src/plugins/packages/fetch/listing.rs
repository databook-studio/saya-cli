//! Reading `git ls-tree -r -l -z` and `git cat-file --batch` output. Both come
//! from a stranger's repository, so every field is parsed strictly and every
//! size is compared with what the listing promised.

use std::path::Path;

use super::super::tree::{File, Kind, Meta};
use super::FetchError;

/// The listing text is read up to this many bytes; a longer one is a tree far
/// over the file-count cap.
pub(super) const MAX_LISTING_BYTES: u64 = 256 * 1024;

/// One `ls-tree` row.
pub(super) struct Row {
    pub(super) oid: String,
    pub(super) meta: Meta,
}

/// `<mode> SP <type> SP <oid> SP* <size> TAB <path> NUL`, repeated.
pub(super) fn parse_listing(bytes: &[u8]) -> Result<Vec<Row>, FetchError> {
    let bad = || FetchError::Git("the tree listing is malformed".into());
    let mut rows = Vec::new();
    for record in bytes.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let text = std::str::from_utf8(record).map_err(|_| bad())?;
        let (head, path) = text.split_once('\t').ok_or_else(bad)?;
        let mut fields = head.split_whitespace();
        let (mode, kind, oid, size) = (
            fields.next().ok_or_else(bad)?,
            fields.next().ok_or_else(bad)?,
            fields.next().ok_or_else(bad)?,
            fields.next().ok_or_else(bad)?,
        );
        if fields.next().is_some() || !is_oid(oid) {
            return Err(bad());
        }
        let entry_kind = match (mode, kind) {
            ("100644", "blob") => Kind::File,
            ("100755", "blob") => Kind::Executable,
            ("120000", _) => Kind::Symlink,
            ("160000", _) => Kind::Submodule,
            _ => Kind::Other,
        };
        let size = if entry_kind == Kind::File {
            size.parse().map_err(|_| bad())?
        } else {
            0
        };
        rows.push(Row {
            oid: oid.to_owned(),
            meta: Meta {
                path: path.to_owned(),
                kind: entry_kind,
                size,
            },
        });
    }
    Ok(rows)
}

pub(super) fn is_oid(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Reads the `cat-file --batch` output at `path`: `<oid> blob <size> LF
/// <content> LF` per object, in the order the oids were asked for.
pub(super) fn read_blobs(path: &Path, rows: &[Row]) -> Result<Vec<File>, FetchError> {
    let bad = |what: &str| FetchError::Git(format!("a blob could not be read: {what}"));
    let data = std::fs::read(path).map_err(super::git::io)?;
    let mut at = 0usize;
    let mut files = Vec::with_capacity(rows.len());
    for row in rows {
        let line_end = data[at..]
            .iter()
            .position(|b| *b == b'\n')
            .ok_or_else(|| bad("the output ended early"))?;
        let header = std::str::from_utf8(&data[at..at + line_end]).map_err(|_| bad("header"))?;
        let mut parts = header.split(' ');
        let (oid, kind, size) = (parts.next(), parts.next(), parts.next());
        if oid != Some(row.oid.as_str()) || kind != Some("blob") {
            return Err(bad("an object is missing or not a blob"));
        }
        let size: u64 = size
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| bad("size"))?;
        if size != row.meta.size {
            return Err(bad("its size differs from the listing"));
        }
        let start = at + line_end + 1;
        let end = start + size as usize;
        if end >= data.len() || data[end] != b'\n' {
            return Err(bad("the output ended early"));
        }
        files.push(File {
            path: row.meta.path.clone(),
            kind: row.meta.kind,
            bytes: data[start..end].to_vec(),
        });
        at = end + 1;
    }
    Ok(files)
}
