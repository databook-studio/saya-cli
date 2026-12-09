//! AWS Signature Version 4 for one request shape: a request with an optional
//! JSON body, signed over `host`, `x-amz-date`, `content-type`, and (when
//! asked) `x-amz-content-sha256` and `x-amz-security-token`. Not wired to any
//! provider; the caller sets the returned headers on its request.

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::fmt;

type HmacSha256 = Hmac<Sha256>;

const ALGORITHM: &str = "AWS4-HMAC-SHA256";

/// Long-lived or session keys. `Debug` never prints a secret.
pub(crate) struct SigV4Keys<'a> {
    access_key: &'a str,
    secret_key: &'a str,
    session_token: Option<&'a str>,
}

impl<'a> SigV4Keys<'a> {
    pub(crate) fn new(
        access_key: &'a str,
        secret_key: &'a str,
        session_token: Option<&'a str>,
    ) -> Self {
        Self {
            access_key,
            secret_key,
            session_token,
        }
    }
}

impl fmt::Debug for SigV4Keys<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SigV4Keys")
            .field("access_key", &self.access_key)
            .field("secret_key", &"[redacted]")
            .field("session_token", &self.session_token.map(|_| "[redacted]"))
            .finish()
    }
}

/// What is signed. `path` is the path exactly as sent on the wire (already
/// percent-encoded); it is encoded once more for the canonical request, as
/// every service except S3 requires. `query` must already be canonical
/// (sorted, encoded); Bedrock sends none.
pub(crate) struct SigV4Request<'a> {
    pub(crate) method: &'a str,
    pub(crate) path: &'a str,
    pub(crate) query: &'a str,
    pub(crate) host: &'a str,
    pub(crate) content_type: Option<&'a str>,
    pub(crate) body: &'a [u8],
    pub(crate) region: &'a str,
    pub(crate) service: &'a str,
    /// `YYYYMMDDTHHMMSSZ`.
    pub(crate) amz_date: &'a str,
    /// Also sign (and return) `x-amz-content-sha256`.
    pub(crate) sign_content_sha256: bool,
}

/// Headers the caller must add to the request.
pub(crate) struct SignedHeaders {
    pub(crate) authorization: String,
    pub(crate) amz_date: String,
    pub(crate) content_sha256: Option<String>,
    pub(crate) security_token: Option<String>,
}

pub(crate) fn sign(keys: &SigV4Keys<'_>, req: &SigV4Request<'_>) -> SignedHeaders {
    let payload_hash = hex(&Sha256::digest(req.body));
    let mut headers: Vec<(&str, &str)> = vec![("host", req.host), ("x-amz-date", req.amz_date)];
    if let Some(ct) = req.content_type {
        headers.push(("content-type", ct));
    }
    if req.sign_content_sha256 {
        headers.push(("x-amz-content-sha256", &payload_hash));
    }
    if let Some(token) = keys.session_token {
        headers.push(("x-amz-security-token", token));
    }
    headers.sort_by(|a, b| a.0.cmp(b.0));
    let canonical_headers: String = headers
        .iter()
        .map(|(k, v)| format!("{k}:{}\n", v.trim()))
        .collect();
    let signed_headers = headers
        .iter()
        .map(|(k, _)| *k)
        .collect::<Vec<_>>()
        .join(";");
    let canonical = format!(
        "{}\n{}\n{}\n{canonical_headers}\n{signed_headers}\n{payload_hash}",
        req.method,
        canonical_path(req.path),
        req.query
    );
    let date = req.amz_date.get(..8).unwrap_or(req.amz_date);
    let scope = format!("{date}/{}/{}/aws4_request", req.region, req.service);
    let to_sign = format!(
        "{ALGORITHM}\n{}\n{scope}\n{}",
        req.amz_date,
        hex(&Sha256::digest(canonical.as_bytes()))
    );
    let key = derive_signing_key(keys.secret_key, date, req.region, req.service);
    let signature = hex(&hmac(&key, to_sign.as_bytes()));
    SignedHeaders {
        authorization: format!(
            "{ALGORITHM} Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
            keys.access_key
        ),
        amz_date: req.amz_date.to_owned(),
        content_sha256: req.sign_content_sha256.then_some(payload_hash),
        security_token: keys.session_token.map(str::to_owned),
    }
}

/// `HMAC("AWS4"+secret, date) -> region -> service -> "aws4_request"`.
pub(crate) fn derive_signing_key(
    secret: &str,
    date: &str,
    region: &str,
    service: &str,
) -> [u8; 32] {
    let k = hmac(format!("AWS4{secret}").as_bytes(), date.as_bytes());
    let k = hmac(&k, region.as_bytes());
    let k = hmac(&k, service.as_bytes());
    hmac(&k, b"aws4_request")
}

fn hmac(key: &[u8], data: &[u8]) -> [u8; 32] {
    // HMAC accepts keys of any length, so `new_from_slice` cannot fail.
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC takes any key length");
    mac.update(data);
    mac.finalize().into_bytes().into()
}

/// Percent-encode every byte except unreserved characters and `/`.
fn canonical_path(wire_path: &str) -> String {
    let mut out = String::with_capacity(wire_path.len());
    for &b in wire_path.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
