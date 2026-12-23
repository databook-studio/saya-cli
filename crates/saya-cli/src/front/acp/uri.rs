//! The file URIs a host sends and the folders it is shown. The platform is a
//! value, so the Windows forms are read the same way on any OS. Nothing here
//! decides containment: that is the canonical path's.

/// Whose path rules apply.
#[derive(Clone, Copy)]
pub(super) enum Platform {
    Unix,
    Windows,
}

impl Platform {
    pub(super) const HOST: Self = if cfg!(windows) {
        Self::Windows
    } else {
        Self::Unix
    };
}

const NOT_ABSOLUTE: &str = "a resource uri must be an absolute file path";
const OUTSIDE: &str = "a resource must be a file inside the session's folder";

/// The path a `file://` URI names. `folder` is the session's: on Windows a
/// network path is taken only on its share, since resolving any other one
/// would contact that server.
pub(super) fn file_uri_path(
    uri: &str,
    platform: Platform,
    folder: &str,
) -> Result<String, &'static str> {
    let Some(raw) = uri.strip_prefix("file://") else {
        return Err("only file:// resources are supported");
    };
    match platform {
        Platform::Unix => Ok(percent_decode(raw.strip_prefix("localhost").unwrap_or(raw))),
        Platform::Windows => windows_path(&percent_decode(raw).replace('/', "\\"), folder),
    }
}

/// `rest` is the decoded URI after `file://`, with backslashes.
fn windows_path(rest: &str, folder: &str) -> Result<String, &'static str> {
    let (authority, path) = rest.split_at(rest.find('\\').unwrap_or(rest.len()));
    // `file://C:/…`, which names the drive where the host belongs.
    if drive(authority) {
        return drive_path(rest);
    }
    let local = authority.is_empty() || authority.eq_ignore_ascii_case("localhost");
    let network = match (local, path.strip_prefix('\\')) {
        (true, Some(path)) => match path.strip_prefix('\\') {
            Some(network) => format!(r"\\{network}"),
            None => return drive_path(path),
        },
        (false, _) => format!(r"\\{rest}"),
        (true, None) => return Err(NOT_ABSOLUTE),
    };
    // The verbatim forms a canonical path carries: a host that kept the folder
    // an older engine showed it still sends them. A drive names no server; a
    // share is judged like any other. Other devices are refused below.
    let verbatim = network.strip_prefix(r"\\?\");
    if let Some(rest) = verbatim
        && drive_path(rest).is_ok()
    {
        return Ok(network);
    }
    let server_path = match verbatim.and_then(|rest| rest.strip_prefix(r"UNC\")) {
        Some(rest) => format!(r"\\{rest}"),
        None => network.clone(),
    };
    match (
        share(&server_path),
        share(&host_path(folder, Platform::Windows)),
    ) {
        (Some(named), Some(ours)) if named == ours => Ok(network),
        _ => Err(OUTSIDE),
    }
}

fn drive(text: &str) -> bool {
    matches!(text.as_bytes(), [letter, b':'] if letter.is_ascii_alphabetic())
}

fn drive_path(path: &str) -> Result<String, &'static str> {
    if path.get(..2).is_some_and(drive) && path[2..].starts_with('\\') {
        Ok(path.to_owned())
    } else {
        Err(NOT_ABSOLUTE)
    }
}

/// The server and share of a `\\server\share\…` path, for comparison. `?` and
/// `.` name devices, not servers.
fn share(path: &str) -> Option<(String, String)> {
    let mut parts = path.strip_prefix(r"\\")?.split('\\');
    let server = parts.next().filter(|s| !matches!(*s, "" | "?" | "."))?;
    let share = parts.next().filter(|s| !s.is_empty())?;
    Some((server.to_lowercase(), share.to_lowercase()))
}

/// A folder as a host is shown it: on Windows without the `\\?\` prefix that
/// canonical paths carry. What is stored keeps it.
pub(super) fn host_path(path: &str, platform: Platform) -> String {
    let Some(rest) = path.strip_prefix(r"\\?\") else {
        return path.to_owned();
    };
    match platform {
        Platform::Windows if rest.starts_with(r"UNC\") => format!(r"\\{}", &rest[4..]),
        Platform::Windows if rest.get(..2).is_some_and(drive) => rest.to_owned(),
        _ => path.to_owned(),
    }
}

/// Where a Windows file that does not exist yet (an unsaved buffer) sits in
/// `folder`: it has no canonical form to carry the folder's prefix, so the two
/// are compared without it.
pub(super) fn unsaved_relative<'a>(stated: &'a str, folder: &str) -> Option<&'a str> {
    let folder = host_path(folder, Platform::Windows);
    let folder = folder.trim_end_matches('\\');
    let (start, rest) = stated.split_at_checked(folder.len())?;
    let relative = rest.strip_prefix('\\')?;
    let inside = start.to_lowercase() == folder.to_lowercase()
        && !relative.is_empty()
        && relative.split('\\').all(|part| part != "..");
    inside.then_some(relative)
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
#[path = "uri_tests.rs"]
mod tests;
