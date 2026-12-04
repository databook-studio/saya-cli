//! Which release asset is this machine's, and what its manifest says.
use super::version;
use sha2::{Digest, Sha256};

pub(crate) const DEFAULT_BASE_URL: &str =
    "https://github.com/databook-studio/saya-cli/releases/latest/download";

/// One archive named by a release's `SHA256SUMS`.
pub(crate) struct Asset {
    pub name: String,
    pub version: String,
    pub sha256: String,
}

/// The release target this binary was built for, spelled as asset names do.
/// A musl build keeps updating to musl archives, a glibc build to glibc ones.
pub(crate) fn target_triple() -> Option<&'static str> {
    triple_for(
        std::env::consts::OS,
        std::env::consts::ARCH,
        cfg!(target_env = "musl"),
    )
}

pub(crate) fn triple_for(os: &str, arch: &str, musl: bool) -> Option<&'static str> {
    Some(match (os, arch) {
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("linux", "aarch64") if musl => "aarch64-unknown-linux-musl",
        ("linux", "x86_64") if musl => "x86_64-unknown-linux-musl",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        _ => return None,
    })
}

/// The highest-versioned `saya-<version>-<triple>.(tar.gz|zip)` line.
pub(crate) fn pick_asset(manifest: &str, triple: &str) -> Option<Asset> {
    manifest
        .lines()
        .filter_map(|line| {
            let (digest, name) = line.split_once(char::is_whitespace)?;
            let name = name.trim().trim_start_matches('*');
            let stem = name
                .strip_suffix(".tar.gz")
                .or_else(|| name.strip_suffix(".zip"))?;
            let version = stem
                .strip_prefix("saya-")?
                .strip_suffix(triple)?
                .strip_suffix('-')?;
            Some(Asset {
                name: name.to_owned(),
                version: version.to_owned(),
                sha256: digest.to_ascii_lowercase(),
            })
            .filter(|asset| version::parse(&asset.version).is_some())
        })
        .max_by_key(|asset| version::parse(&asset.version))
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A release directory is trusted over https, or over plain http only to this
/// machine (the test seam), and never through a look-alike host.
pub(crate) fn base_url_allowed(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    match parsed.scheme() {
        "https" => true,
        "http" => matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")),
        _ => false,
    }
}
