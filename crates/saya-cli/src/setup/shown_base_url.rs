//! How a profile's address is shown: no credential-bearing parts.

/// The address a profile is shown at: scheme, host, port and path. Userinfo,
/// query and fragment never leave (they may carry a credential). A bare host
/// has no trailing slash, so the shown form and a typed one compare equal.
pub(crate) fn shown_base_url(base_url: &str) -> Option<String> {
    let url = url::Url::parse(base_url).ok()?;
    let host = url.host_str()?;
    let port = url
        .port()
        .map_or_else(String::new, |port| format!(":{port}"));
    let path = url.path().trim_end_matches('/');
    Some(format!("{}://{host}{port}{path}", url.scheme()))
}
