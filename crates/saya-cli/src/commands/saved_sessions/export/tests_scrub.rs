//! Redaction tests: every string the export writes goes through one scrub.

use super::markdown::render_markdown;
use super::scrub::scrub;
use super::tests_render::{HOME, context, fixture, tool, turn};

#[test]
fn secrets_keys_urls_env_values_and_home_are_removed() {
    let cases = [
        (
            "key is sk-ant-api03-AbCdEfGhIjKlMnOp0123456789 ok",
            "AbCdEfGhIjKlMnOp",
        ),
        ("Authorization: Bearer abc.def.ghi-123456", "abc.def.ghi"),
        (
            "sent Bearer tok_live_0123456789abcdef today",
            "tok_live_0123456789abcdef",
        ),
        (
            "connect postgres://admin:s3cretPass@db.example:5432/app",
            "s3cretPass",
        ),
        (
            "export OPENAI_API_KEY=zzzz-not-shown-1234",
            "zzzz-not-shown",
        ),
        ("password=correct horse", "correct horse"),
        ("see /home/ana/projects/pricing/notes.txt", "/home/ana"),
        (
            "token ghp_0123456789abcdefghijklmnopqrstuvwxyz",
            "0123456789abcdef",
        ),
    ];
    for (input, secret) in cases {
        let out = scrub(input, Some(HOME));
        assert!(
            !out.contains(secret),
            "{secret:?} survived in {out:?} (from {input:?})"
        );
    }
    let windows = scrub(
        "see C:\\Users\\ana\\work and C:/Users/ana/x",
        Some("C:\\Users\\ana"),
    );
    assert_eq!(windows, "see ~\\work and ~/x");
    assert!(scrub("see /home/ana/projects/x", Some(HOME)).contains("~/projects/x"));
}

#[test]
fn every_written_field_is_scrubbed() {
    let mut record = fixture();
    record.turns[0].user = "my key sk-ant-api03-LEAKLEAKLEAKLEAK0123456789".into();
    record.turns[0].assistant = "token=hunter2hunter2 in /home/ana/x".into();
    record.turns[0].tools = vec![tool(
        "sk-ant-api03-TOOLNAMELEAK0123456789",
        "password=pw123456",
    )];
    record.model = "sk-ant-api03-MODELLEAK0123456789".into();
    record.profile = Some("postgres://u:CONNPASS@h/db".into());
    record.workspace_root = Some("/home/ana/token=FOLDERLEAK".into());
    record.turns.push(turn("q", "a", Vec::new()));
    let text = render_markdown(&record, &context()).text;
    for secret in [
        "LEAKLEAK",
        "hunter2hunter2",
        "TOOLNAMELEAK",
        "pw123456",
        "MODELLEAK",
        "CONNPASS",
        "FOLDERLEAK",
        "/home/ana",
    ] {
        assert!(!text.contains(secret), "{secret} leaked:\n{text}");
    }
}

/// Totality: hostile and random input never panics and never leaks the
/// planted secret, whatever surrounds it.
#[test]
fn scrub_is_total_over_hostile_input() {
    const PIECES: &[&str] = &[
        "password=",
        "token=",
        "api_key=",
        "secret=",
        "Authorization:",
        "Bearer ",
        "-----BEGIN PRIVATE KEY-----",
        "-----END",
        "://",
        "@",
        ":",
        "\n",
        "\r\n",
        "\u{0}",
        "é",
        "日本",
        "😀",
        "\u{202e}",
        "%",
        "~",
        "/home/ana",
        "C:\\",
        "sk-",
        "ghp_",
        "=",
        "\"",
        "'",
        " ",
        "export X=",
        "x",
    ];
    const SECRET: &str = "PLANTEDSECRETVALUE9876543210";
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..4000 {
        let mut input = String::new();
        for _ in 0..(next() % 12) {
            input.push_str(PIECES[(next() % PIECES.len() as u64) as usize]);
        }
        scrub(&input, Some(HOME));
        scrub(&input, None);
        let planted = format!("{input} sk-ant-api03-{SECRET}");
        let out = scrub(&planted, Some(HOME));
        assert!(!out.contains(SECRET), "leak from {planted:?} -> {out:?}");
        let bearer = format!("{input} Bearer {SECRET}");
        let out = scrub(&bearer, Some(HOME));
        assert!(
            !out.contains(SECRET),
            "bearer leak from {bearer:?} -> {out:?}"
        );
    }
}

#[test]
fn scrub_survives_a_huge_unterminated_input() {
    let big = format!(
        "{} Bearer {}",
        "password=".repeat(20_000),
        "a".repeat(200_000)
    );
    let out = scrub(&big, Some(HOME));
    assert!(!out.contains(&"a".repeat(64)));
}
