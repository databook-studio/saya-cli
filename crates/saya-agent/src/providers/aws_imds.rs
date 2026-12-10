//! EC2 instance metadata, IMDSv2 only: a session token is required before any
//! read, and a refused token request is an error, never a reason to read
//! without one (IMDSv1 is not implemented).

use super::aws_remote::{Fetched, get_capped, parse_credentials};
use crate::ProviderError;
use reqwest::header::HeaderValue;

const TOKEN_TTL_SECS: &str = "21600";
const TOKEN_TTL_HEADER: &str = "x-aws-ec2-metadata-token-ttl-seconds";
const TOKEN_HEADER: &str = "x-aws-ec2-metadata-token";
const ROLES_PATH: &str = "/latest/meta-data/iam/security-credentials/";

pub(super) async fn fetch(
    client: &reqwest::Client,
    endpoint: &str,
    source: &str,
) -> Result<Fetched, ProviderError> {
    let bad =
        |what: &str| ProviderError::Request(format!("AWS credentials from the {source}: {what}"));
    let request = client
        .put(format!("{endpoint}/latest/api/token"))
        .header(TOKEN_TTL_HEADER, TOKEN_TTL_SECS);
    let body = get_capped(
        request,
        source,
        " (IMDSv2 session token refused; IMDSv1 is never used)",
    )
    .await?;
    let token = String::from_utf8(body).map_err(|_| bad("the session token is unusable"))?;
    let mut token = HeaderValue::from_str(token.trim())
        .ok()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| bad("the session token is unusable"))?;
    token.set_sensitive(true);

    let listing = get_capped(
        client
            .get(format!("{endpoint}{ROLES_PATH}"))
            .header(TOKEN_HEADER, token.clone()),
        source,
        "",
    )
    .await?;
    let role = role_name(&listing).ok_or_else(|| bad("no usable instance role name"))?;
    let body = get_capped(
        client
            .get(format!("{endpoint}{ROLES_PATH}{role}"))
            .header(TOKEN_HEADER, token),
        source,
        "",
    )
    .await?;
    parse_credentials(&body, source)
}

/// The first listed role, if it is a plain IAM name: it becomes a URL segment.
fn role_name(listing: &[u8]) -> Option<&str> {
    let first = std::str::from_utf8(listing).ok()?.lines().next()?.trim();
    let plain = first
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"+=,.@_-".contains(&b));
    (plain && !first.is_empty() && first.bytes().any(|b| b != b'.')).then_some(first)
}
