use super::bedrock_url::{stream_url, validate_region};

#[test]
fn the_default_host_is_the_regional_runtime_endpoint() {
    assert_eq!(
        stream_url(None, "us-east-1", "amazon.nova-lite-v1:0").unwrap(),
        "https://bedrock-runtime.us-east-1.amazonaws.com/model/amazon.nova-lite-v1%3A0/converse-stream"
    );
}

#[test]
fn model_ids_with_colons_and_arns_are_one_encoded_segment() {
    let url = stream_url(
        None,
        "eu-west-1",
        "anthropic.claude-sonnet-4-5-20250929-v1:0",
    )
    .unwrap();
    assert!(url.ends_with("/model/anthropic.claude-sonnet-4-5-20250929-v1%3A0/converse-stream"));
    let arn = "arn:aws:bedrock:us-east-1:123456789012:inference-profile/us.amazon.nova-lite-v1:0";
    let url = stream_url(None, "us-east-1", arn).unwrap();
    assert!(
        url.ends_with("/model/arn%3Aaws%3Abedrock%3Aus-east-1%3A123456789012%3Ainference-profile%2Fus.amazon.nova-lite-v1%3A0/converse-stream"),
        "{url}"
    );
}

#[test]
fn a_stated_base_url_replaces_the_host_and_keeps_its_prefix() {
    let url = stream_url(Some("http://127.0.0.1:9/"), "us-east-1", "m").unwrap();
    assert_eq!(url, "http://127.0.0.1:9/model/m/converse-stream");
    let url = stream_url(Some("https://vpce.example/prefix"), "us-east-1", "m").unwrap();
    assert_eq!(url, "https://vpce.example/prefix/model/m/converse-stream");
}

#[test]
fn a_region_is_lowercase_letters_digits_and_hyphens_only() {
    for ok in [
        "us-east-1",
        "eu-central-2",
        "us-gov-west-1",
        "ap-southeast-4",
    ] {
        assert!(validate_region(ok).is_ok(), "{ok}");
    }
    for bad in [
        "",
        "US-EAST-1",
        "us east",
        "a.evil.example",
        "x:80",
        "a/b",
        "a@b",
        &"a".repeat(33),
    ] {
        assert!(validate_region(bad).is_err(), "{bad:?}");
    }
}
