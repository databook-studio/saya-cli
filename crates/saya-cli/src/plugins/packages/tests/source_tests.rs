//! P2: what may be named as a package source.

use super::super::fetch::Source;
use super::super::fetch::source::SourceError;

fn parse(spec: &str) -> Result<Source, SourceError> {
    Source::parse(spec)
}

#[test]
fn https_and_ssh_forms_are_accepted() {
    let cases = [
        (
            "https://example.com/team/prompts.git",
            "https://example.com/team/prompts.git",
            None,
        ),
        (
            "https://example.com/team/prompts@v1.2",
            "https://example.com/team/prompts",
            Some("v1.2"),
        ),
        (
            "https://user@example.com/t/p.git@main",
            "https://user@example.com/t/p.git",
            Some("main"),
        ),
        (
            "ssh://git@example.com:2222/t/p.git@feature/x",
            "ssh://git@example.com:2222/t/p.git",
            Some("feature/x"),
        ),
        (
            "git@example.com:team/prompts.git",
            "git@example.com:team/prompts.git",
            None,
        ),
        (
            "git@example.com:team/prompts.git@0123456789abcdef0123456789abcdef01234567",
            "git@example.com:team/prompts.git",
            Some("0123456789abcdef0123456789abcdef01234567"),
        ),
    ];
    for (spec, url, reference) in cases {
        let source = parse(spec).unwrap_or_else(|error| panic!("{spec}: {error}"));
        assert_eq!(source.url, url, "{spec}");
        assert_eq!(source.reference.as_deref(), reference, "{spec}");
    }
    assert_eq!(
        parse("https://example.com/a/b").unwrap().fetch_ref(),
        "HEAD"
    );
}

#[test]
fn other_transports_and_odd_spellings_are_refused() {
    let cases = [
        "http://example.com/a/b",
        "file:///etc/passwd",
        "file://localhost/tmp/x",
        "git://example.com/a/b",
        "ftp://example.com/a/b",
        "ext::sh -c touch% /tmp/x",
        "ext::sh",
        "fd::3",
        "/tmp/local/repo",
        "../relative/repo",
        "example.com:team/repo",
        "https://user:secret@example.com/a/b",
        "ssh://git:pw@example.com/a/b",
        "--upload-pack=touch /tmp/x",
        "-oProxyCommand=x",
        "git@-oProxyCommand=x:path",
        "ssh://-oProxyCommand=x/path",
        "ssh://git@-bad.example.com/path",
        "https://example.com",
        "https:///path",
        "https://exa mple.com/a/b",
        "https://example.com/a\nb",
        "https://example.com/a/../b",
        "https://example.com:port/a/b",
        "git@example.com::team/x",
        "",
    ];
    for spec in cases {
        assert!(
            matches!(parse(spec), Err(SourceError::Url(_))),
            "{spec:?} -> {:?}",
            parse(spec)
        );
    }
}

#[test]
fn a_hostile_ref_is_refused() {
    let base = "https://example.com/a/b@";
    let huge = "r".repeat(129);
    let cases = [
        "-x",
        "--upload-pack=x",
        "/abs",
        "a..b",
        "a//b",
        "x.lock",
        "a@{1}",
        "has space",
        "semi;colon",
        "new\nline",
        "tilde~1",
        "caret^",
        "colon:x",
        "star*",
        "question?",
        "back\\slash",
        "\u{e9}",
        "trail/",
        "trail.",
        &huge,
    ];
    for reference in cases {
        let spec = format!("{base}{reference}");
        assert!(
            matches!(parse(&spec), Err(SourceError::Ref(_))),
            "{reference:?}"
        );
    }
    let longest = "r".repeat(128);
    assert!(parse(&format!("{base}{longest}")).is_ok());
}

#[test]
fn a_huge_url_is_refused() {
    let spec = format!("https://example.com/{}", "a".repeat(600));
    assert!(parse(&spec).is_err());
    let spec = format!("https://example.com/a@{}", "r".repeat(100_000));
    assert!(parse(&spec).is_err());
}

#[test]
fn a_user_that_could_act_as_an_option_is_refused() {
    for spec in [
        "ssh://-F@example.com/x",
        "ssh://-oProxyCommand=x@example.com/x",
        "-F@example.com:path",
        "git@example.com:path@v1".replace("git", "-g").as_str(),
        "a/b@example.com:path",
        "a b@example.com:path",
        "ssh://a%2fb@example.com/x",
        "ssh://@example.com/x",
    ] {
        assert!(
            matches!(parse(spec), Err(SourceError::Url(_))),
            "{spec:?} -> {:?}",
            parse(spec)
        );
    }
    for spec in [
        "ssh://git@example.com/x",
        "ssh://a.b-c_d@example.com:22/x",
        "a.b_c-d@example.com:path",
    ] {
        assert!(parse(spec).is_ok(), "{spec}");
    }
}
