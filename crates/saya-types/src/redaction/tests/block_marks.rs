use crate::{CONTEXT_CLOSE, CONTEXT_OPEN, redact};

/// Whatever a pass takes away, the marks around a block stay, and only they.
#[test]
fn the_marks_of_a_block_outlive_every_pass() {
    let ends = [
        "Cookie: k1=v1",
        "AUTHORIZATION: Bearer v1",
        "token=v1",
        "MY_KEY=v1",
        "password='v1 and on",
        "-----BEGIN RSA PRIVATE KEY-----v1",
        "https://v1",
    ];
    for end in ends {
        // One line, as a tool result is.
        let text = format!(
            "{{\"a\":\"{CONTEXT_OPEN}\\nx {end}{CONTEXT_CLOSE}v1@h\",\"b\":\"{CONTEXT_OPEN}y{CONTEXT_CLOSE}\"}}"
        );
        let told = redact(&text);
        assert!(!told.contains("v1") || end.starts_with("https"), "{told}");
        let marks: Vec<&str> = told
            .match_indices("<<<CONTEXT_BLOCK_")
            .map(|(at, _)| {
                if told[at..].starts_with(CONTEXT_OPEN) {
                    "open"
                } else {
                    "close"
                }
            })
            .collect();
        assert_eq!(marks, ["open", "close", "open", "close"], "{told}");
        assert_eq!(redact(&told), told, "it changes nothing the second time");
    }
}
