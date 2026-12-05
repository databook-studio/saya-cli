//! Bounded HTTP reads of release files.
use super::{
    UpdateError,
    release::{Asset, base_url_allowed, pick_asset},
};
use std::time::Duration;

/// Where release files live: the latest GitHub release, or the directory in
/// `SAYA_RELEASE_BASE_URL` (a test seam; https or loopback only).
pub(crate) fn base_url() -> Result<String, UpdateError> {
    match std::env::var("SAYA_RELEASE_BASE_URL") {
        Ok(url) if !url.trim().is_empty() => {
            let url = url.trim().trim_end_matches('/').to_owned();
            if base_url_allowed(&url) {
                Ok(url)
            } else {
                Err(UpdateError::Network(
                    "SAYA_RELEASE_BASE_URL must be an https URL".into(),
                ))
            }
        }
        _ => Ok(super::release::DEFAULT_BASE_URL.to_owned()),
    }
}

pub(crate) async fn get(
    url: &str,
    max_bytes: usize,
    timeout: Duration,
) -> Result<Vec<u8>, UpdateError> {
    let net = |error: reqwest::Error| {
        UpdateError::Network(format!("could not download {url}: {}", error.without_url()))
    };
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .user_agent(concat!("saya/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if base_url_allowed(attempt.url().as_str()) && attempt.previous().len() < 5 {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(net)?;
    let mut response = client.get(url).send().await.map_err(net)?;
    if !response.status().is_success() {
        return Err(UpdateError::Network(format!(
            "could not download {url}: HTTP {}",
            response.status().as_u16()
        )));
    }
    let too_big = || UpdateError::Network(format!("{url} is larger than {max_bytes} bytes"));
    if response
        .content_length()
        .is_some_and(|len| len > max_bytes as u64)
    {
        return Err(too_big());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(net)? {
        if body.len() + chunk.len() > max_bytes {
            return Err(too_big());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

const MANIFEST_MAX_BYTES: usize = 256 * 1024;

/// The latest release's asset for `triple`, from its `SHA256SUMS` manifest.
pub(crate) async fn latest_asset(
    base: &str,
    triple: &str,
    timeout: Duration,
) -> Result<Asset, UpdateError> {
    let manifest = get(&format!("{base}/SHA256SUMS"), MANIFEST_MAX_BYTES, timeout).await?;
    let manifest = String::from_utf8_lossy(&manifest);
    pick_asset(&manifest, triple).ok_or_else(|| UpdateError::NoAsset(triple.to_owned()))
}
