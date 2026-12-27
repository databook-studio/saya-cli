use proptest::prelude::*;

use crate::redact;

/// An address without a password in it is no reason to take anything out, even
/// where an `@` follows later.
#[test]
fn text_before_an_address_stays_when_an_at_sign_follows() {
    for text in [
        "hello https://a.example/b and mail me@b.example end",
        "one https://a.example two http://b.example three me@c.example",
        "import x  # see https://a.example/b\n@decorator\ndef f(): pass",
        "{\"content\":\"see https://a.example/\\nwrite to me@b.example\"}",
    ] {
        assert_eq!(redact(text), text);
    }
    assert_eq!(
        redact("see https://a.example/b then https://me:pw@b.example/c"),
        "see https://a.example/b then https://[redacted]@b.example/c"
    );
}

/// One piece of a text without a credential in it.
fn piece() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-z0-9.,()\\\\\"'<>{}|#$ \u{e9}]{0,12}",
        "https?://[a-z]{1,8}\\.example(/[a-z0-9/._~+-]{0,12})?[ \n/?#]",
        "[a-z.]{1,8}@[a-z]{1,8}\\.example",
        Just("@".to_owned()),
        Just("\n".to_owned()),
        Just("\n@decorator\n".to_owned()),
        Just("git@host.example:me/it.git ".to_owned()),
    ]
}

proptest! {
    /// Where nothing is a credential, nothing changes; where something is, all
    /// that stands before it stays.
    #[test]
    fn only_credentials_are_taken_out(
        parts in prop::collection::vec(piece(), 0..12),
        after in prop::collection::vec(piece(), 0..4),
    ) {
        let text = parts.concat();
        // An address that runs into an `@` reads as one with a password in it.
        prop_assume!(!text.contains("://@"));
        prop_assert_eq!(redact(&text), text.clone());
        let more = format!("{text}\npassword=s3cret {}", after.concat());
        let told = redact(&more);
        let kept = format!("{text}\npassword=[redacted]");
        prop_assert!(told.starts_with(&kept), "{}", told);
        prop_assert!(!told.contains("s3cret"));
    }
}
