use super::code;

#[test]
fn a_status_maps_to_the_code_a_host_acts_on() {
    let cases = [
        (
            "provider probe failed: HTTP 401: authentication failed",
            "auth",
        ),
        (
            "provider probe failed: HTTP 403: authentication failed",
            "auth",
        ),
        (
            "provider probe failed: HTTP 404: endpoint or model not found",
            "model",
        ),
        (
            "provider probe failed: HTTP 429: provider rejected the request",
            "rate_limit",
        ),
        (
            "provider probe failed: HTTP 500: provider rejected the request",
            "other",
        ),
        (
            "provider probe failed: could not reach the provider at http://x",
            "network",
        ),
        (
            "provider probe failed: the connection to the provider at http://x was lost",
            "network",
        ),
        ("provider probe timed out after 20.0s", "network"),
        (
            "provider probe failed: provider unavailable: API key unavailable",
            "auth",
        ),
        (
            "provider probe failed: provider returned an invalid response",
            "other",
        ),
    ];
    for (message, expected) in cases {
        assert_eq!(code(false, message, false), expected, "{message}");
    }
}

#[test]
fn a_missing_page_on_an_address_the_user_typed_is_the_endpoint() {
    let message = "provider probe failed: HTTP 404: endpoint or model not found";
    assert_eq!(code(false, message, true), "endpoint");
}

#[test]
fn success_is_ok_whatever_the_words() {
    assert_eq!(code(true, "provider answered", false), "ok");
}
