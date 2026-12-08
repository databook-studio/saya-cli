use super::super::pkce::Pkce;
use super::super::random;

/// RFC 7636, appendix B: the published verifier and its challenge.
#[test]
fn the_challenge_is_the_rfc_s256_transform() {
    let pkce = Pkce::from_verifier("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk".to_owned());
    assert_eq!(
        pkce.challenge(),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
}

#[test]
fn a_generated_verifier_is_long_urlsafe_and_never_repeats() {
    let first = Pkce::generate().expect("random source");
    let second = Pkce::generate().expect("random source");
    assert_eq!(first.verifier().len(), 43);
    assert!(
        first
            .verifier()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "{}",
        first.verifier()
    );
    assert_ne!(first.verifier(), second.verifier());
    assert_ne!(
        first.challenge(),
        first.verifier(),
        "the plain method is never used"
    );
}

#[test]
fn random_tokens_are_not_zero_and_differ() {
    let a = random::token(16).expect("random");
    let b = random::token(16).expect("random");
    assert_ne!(a, b);
    assert_ne!(
        a,
        "A".repeat(22),
        "an all-zero buffer means the source did not fill it"
    );
}
