//! `<git-url>[@<ref>]`: what a user may name as a package source. Only `https`
//! and `ssh` forms are accepted; everything else (`http`, `file`, `ext::`,
//! `fd::`, a bare path, a URL password, anything starting with `-`) is refused
//! before a process starts. Credentials stay with the user's ssh agent.

use super::super::limits::{MAX_REF_BYTES, MAX_URL_BYTES};

/// Why a source spelling is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum SourceError {
    #[error("the repository URL is not allowed: {0}")]
    Url(&'static str),
    #[error("the ref is not allowed: {0}")]
    Ref(&'static str),
}

/// A repository and the ref to pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Source {
    pub(crate) url: String,
    /// What the user typed after `@`, if anything.
    pub(crate) reference: Option<String>,
}

impl Source {
    /// The ref to fetch: the typed one, or the remote's `HEAD`.
    pub(crate) fn fetch_ref(&self) -> &str {
        self.reference.as_deref().unwrap_or("HEAD")
    }

    pub(crate) fn parse(spec: &str) -> Result<Self, SourceError> {
        let (url, reference) = split(spec)?;
        check_url(url)?;
        if let Some(reference) = reference {
            check_ref(reference)?;
        }
        Ok(Self {
            url: url.to_owned(),
            reference: reference.map(str::to_owned),
        })
    }
}

/// Where the path begins: after the authority of `scheme://host`, or after the
/// first `:` of `user@host:path`. The first `@` after that starts the ref, so a
/// user name before the host is never mistaken for one.
fn split(spec: &str) -> Result<(&str, Option<&str>), SourceError> {
    if spec.len() > MAX_URL_BYTES + MAX_REF_BYTES + 1 {
        return Err(SourceError::Url("too long"));
    }
    let path_start = match spec.find("://") {
        Some(scheme_end) => spec[scheme_end + 3..]
            .find('/')
            .map(|at| scheme_end + 3 + at),
        None => spec.find(':'),
    };
    let Some(start) = path_start else {
        return Ok((spec, None));
    };
    match spec[start..].find('@') {
        Some(at) => Ok((&spec[..start + at], Some(&spec[start + at + 1..]))),
        None => Ok((spec, None)),
    }
}

/// Checks a bare URL (also used again by the fetcher, so a hand-built
/// [`Source`] cannot skip it).
pub(crate) fn check_url(url: &str) -> Result<(), SourceError> {
    let bad = SourceError::Url;
    if url.is_empty() || url.len() > MAX_URL_BYTES {
        return Err(bad("empty or too long"));
    }
    if url.starts_with('-') {
        return Err(bad("it starts with `-`"));
    }
    if !url
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._~/%-:@[]".contains(&b))
    {
        return Err(bad("it holds a character a repository URL does not need"));
    }
    if url.contains("..") {
        return Err(bad("it holds `..`"));
    }
    if let Some((scheme, rest)) = url.split_once("://") {
        if scheme != "https" && scheme != "ssh" {
            return Err(bad("only https and ssh are allowed"));
        }
        return check_authority(rest);
    }
    // scp-style `user@host:path`.
    let Some((user_host, path)) = url.split_once(':') else {
        return Err(bad("only https and ssh are allowed"));
    };
    let Some((user, host)) = user_host.split_once('@') else {
        return Err(bad("an ssh address is `user@host:path`"));
    };
    check_user(user)?;
    if host.is_empty() || host.starts_with('-') || host.contains('@') {
        return Err(bad("the host is malformed"));
    }
    if path.is_empty() || path.starts_with(':') {
        return Err(bad("the repository path is malformed"));
    }
    check_host(host)
}

fn check_authority(rest: &str) -> Result<(), SourceError> {
    let bad = SourceError::Url;
    let (authority, path) = rest
        .split_once('/')
        .ok_or(bad("it has no repository path"))?;
    if path.is_empty() {
        return Err(bad("it has no repository path"));
    }
    let host_port = match authority.rsplit_once('@') {
        Some((userinfo, host)) => {
            if userinfo.contains(':') {
                return Err(bad("it carries a password"));
            }
            check_user(userinfo)?;
            host
        }
        None => authority,
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (host_port, None),
    };
    if port.is_some_and(|p| p.is_empty() || p.len() > 5 || !p.bytes().all(|b| b.is_ascii_digit())) {
        return Err(bad("the port is malformed"));
    }
    check_host(host)
}

/// A login name: the characters one needs, never a leading `-` (which ssh
/// would read as an option) and never a separator.
fn check_user(user: &str) -> Result<(), SourceError> {
    let ok = !user.is_empty()
        && !user.starts_with(['-', '.'])
        && user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    ok.then_some(())
        .ok_or(SourceError::Url("the user is malformed"))
}

fn check_host(host: &str) -> Result<(), SourceError> {
    let ok = !host.is_empty()
        && !host.starts_with(['-', '.'])
        && !host.ends_with('.')
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    ok.then_some(())
        .ok_or(SourceError::Url("the host is malformed"))
}

/// A ref name: a tag, a branch or a commit id, in the characters Git allows
/// without the ones that act as syntax.
pub(crate) fn check_ref(reference: &str) -> Result<(), SourceError> {
    let bad = SourceError::Ref;
    if reference.is_empty() || reference.len() > MAX_REF_BYTES {
        return Err(bad("empty or too long"));
    }
    if reference.starts_with(['-', '/', '.']) || reference.ends_with(['/', '.']) {
        return Err(bad("it starts or ends with a separator"));
    }
    if reference.contains("..")
        || reference.contains("//")
        || reference.contains("@{")
        || reference.ends_with(".lock")
    {
        return Err(bad("it holds a sequence Git reserves"));
    }
    if !reference
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b))
    {
        return Err(bad("use letters, digits, `.`, `_`, `-` and `/`"));
    }
    Ok(())
}
