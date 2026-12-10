//! The container credentials endpoint: which URL the environment may name
//! (the fixed container host, or a full URI that is https or loopback or a
//! container host) and the authorization token sent with the request.

use super::auth::Secret;
use crate::ProviderError;
use reqwest::header::HeaderValue;
use std::{
    io::Read,
    net::{Ipv4Addr, Ipv6Addr},
    path::PathBuf,
};

const MAX_TOKEN_FILE_BYTES: u64 = 16 * 1024;
const ECS_HOST: &str = "http://169.254.170.2";
const FULL_URI_VAR: &str = "AWS_CONTAINER_CREDENTIALS_FULL_URI";
const RELATIVE_URI_VAR: &str = "AWS_CONTAINER_CREDENTIALS_RELATIVE_URI";

type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

pub(super) enum AuthToken {
    None,
    Inline(Secret),
    File(PathBuf),
}

/// The token source the environment states: the file wins over the inline one.
pub(super) fn token_from_env(env: Env<'_>) -> AuthToken {
    let get = |key: &str| env(key).filter(|value| !value.trim().is_empty());
    if let Some(path) = get("AWS_CONTAINER_AUTHORIZATION_TOKEN_FILE") {
        AuthToken::File(PathBuf::from(path))
    } else if let Some(token) = get("AWS_CONTAINER_AUTHORIZATION_TOKEN") {
        AuthToken::Inline(Secret::new(token))
    } else {
        AuthToken::None
    }
}

/// The container endpoint URL the environment names, if any. The relative URI
/// wins; a full URI must be https, or http to loopback or a container host.
pub(super) fn container_url(env: Env<'_>) -> Result<Option<String>, ProviderError> {
    let get = |key: &str| env(key).filter(|value| !value.trim().is_empty());
    if let Some(relative) = get(RELATIVE_URI_VAR) {
        let url = format!("{ECS_HOST}{}", relative.trim());
        let ok = relative.trim().starts_with('/')
            && reqwest::Url::parse(&url)
                .is_ok_and(|parsed| parsed.host_str() == Some("169.254.170.2"));
        return if ok {
            Ok(Some(url))
        } else {
            Err(ProviderError::configuration(format!(
                "{RELATIVE_URI_VAR} must be a path starting with /"
            )))
        };
    }
    let Some(full) = get(FULL_URI_VAR) else {
        return Ok(None);
    };
    let full = full.trim().to_owned();
    if reqwest::Url::parse(&full).is_ok_and(|url| full_uri_allowed(&url)) {
        Ok(Some(full))
    } else {
        Err(ProviderError::configuration(format!(
            "{FULL_URI_VAR} must be https, or http to a loopback or container host"
        )))
    }
}

fn full_uri_allowed(url: &reqwest::Url) -> bool {
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    if url.scheme() == "https" {
        return true;
    }
    if url.scheme() != "http" {
        return false;
    }
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<Ipv4Addr>() {
        return ip.is_loopback()
            || ip == Ipv4Addr::new(169, 254, 170, 2)
            || ip == Ipv4Addr::new(169, 254, 170, 23);
    }
    if let Ok(ip) = bare.parse::<Ipv6Addr>() {
        return ip.is_loopback() || ip == Ipv6Addr::new(0xfd00, 0xec2, 0, 0, 0, 0, 0, 0x23);
    }
    host.eq_ignore_ascii_case("localhost")
}

pub(super) fn authorization(
    token: &AuthToken,
    source: &str,
) -> Result<Option<HeaderValue>, ProviderError> {
    let bad =
        || ProviderError::configuration(format!("the {source} authorization token is unusable"));
    let text = match token {
        AuthToken::None => return Ok(None),
        AuthToken::Inline(secret) => secret.expose().trim().to_owned(),
        // Read on every fetch: the file is rotated by the platform.
        AuthToken::File(path) => {
            let mut bytes = Vec::new();
            std::fs::File::open(path)
                .and_then(|file| file.take(MAX_TOKEN_FILE_BYTES + 1).read_to_end(&mut bytes))
                .map_err(|_| bad())?;
            if bytes.len() as u64 > MAX_TOKEN_FILE_BYTES {
                return Err(bad());
            }
            String::from_utf8(bytes)
                .map_err(|_| bad())?
                .trim()
                .to_owned()
        }
    };
    let mut value = HeaderValue::from_str(&text).map_err(|_| bad())?;
    value.set_sensitive(true);
    Ok(Some(value))
}
