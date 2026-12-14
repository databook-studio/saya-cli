//! The short code a probe's outcome carries, so a host can offer the right fix
//! (a new key, another model, another address, a retry) without parsing words.
//! It is read from the sentence the probe already produced, which names the
//! provider's HTTP status and never carries its body, so `probe` and `check`
//! share one classification.

/// `ok`, `auth`, `model`, `endpoint`, `rate_limit`, `network` or `other`.
/// `typed_address` is true when the user typed the base URL: a 404 there is
/// more likely a wrong address than a wrong model.
pub(crate) fn code(ok: bool, message: &str, typed_address: bool) -> &'static str {
    if ok {
        return "ok";
    }
    let has = |needle: &str| message.contains(needle);
    if has("HTTP 401") || has("HTTP 403") || has("API key") || has("credentials") {
        "auth"
    } else if has("HTTP 404") {
        if typed_address { "endpoint" } else { "model" }
    } else if has("HTTP 429") {
        "rate_limit"
    } else if has("could not reach")
        || has("connection to the provider")
        || has("timed out")
        || has("establishing a connection")
    {
        "network"
    } else {
        "other"
    }
}

#[cfg(test)]
#[path = "probe_code_tests.rs"]
mod tests;
