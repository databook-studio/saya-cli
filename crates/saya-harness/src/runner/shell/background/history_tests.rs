use std::sync::Arc;

use super::{HISTORY_CAP_BYTES, History};

fn history() -> History {
    History::new(Arc::from(Vec::<String>::new()))
}

#[test]
fn a_line_is_kept_only_once_its_newline_arrives() {
    let history = history();
    history.feed(false, b"par");
    assert_eq!(history.read(0, 64).text, "");
    history.feed(false, b"tial\nrest");
    assert_eq!(history.read(0, 64).text, "partial\n");
    history.flush();
    assert_eq!(history.read(0, 64).text, "partial\nrest\n");
}

#[test]
fn the_two_streams_interleave_by_line_never_mid_line() {
    let history = history();
    history.feed(false, b"out-");
    history.feed(true, b"err line\n");
    history.feed(false, b"line\n");
    assert_eq!(history.read(0, 64).text, "err line\nout-line\n");
}

#[test]
fn a_read_always_makes_progress_even_when_no_character_fits() {
    let history = history();
    history.feed(false, "é\n".as_bytes());
    let first = history.read(0, 1);
    assert!(first.next > first.offset, "{}", first.next);
    let mut at = 0;
    let mut text = String::new();
    for _ in 0..8 {
        let window = history.read(at, 1);
        if window.next == at {
            break;
        }
        text.push_str(&window.text);
        at = window.next;
    }
    assert_eq!(at, 3, "every byte was consumed: {text:?}");
}

#[test]
fn a_stream_without_newlines_is_still_committed_in_bounded_pieces() {
    let history = history();
    history.feed(false, &vec![b'a'; 20_000]);
    let window = history.read(0, 1 << 20);
    assert!(window.end >= 16 * 1024, "{}", window.end);
    assert!(window.text.chars().all(|c| c == 'a'));
}

#[test]
fn past_the_cap_the_oldest_lines_go_and_offsets_stay_absolute() {
    let history = history();
    let line = format!("{}\n", "x".repeat(99));
    let lines = HISTORY_CAP_BYTES / 100 * 2;
    for _ in 0..lines {
        history.feed(false, line.as_bytes());
    }
    let window = history.read(0, 1 << 20);
    assert_eq!(window.end, (lines * 100) as u64);
    assert!(window.dropped > 0);
    assert_eq!(window.offset, window.dropped);
    assert_eq!(window.offset % 100, 0, "the log starts on a whole line");
    assert!(window.end - window.offset <= HISTORY_CAP_BYTES as u64);
    assert_eq!(window.text.len() as u64, window.next - window.offset);
}

#[test]
fn a_value_the_run_was_handed_is_scrubbed_from_what_is_read() {
    let history = History::new(Arc::from(vec!["s3cr3t-value".to_owned()]));
    history.feed(false, b"token is s3cr3t-value here\n");
    let window = history.read(0, 64);
    assert!(!window.text.contains("s3cr3t-value"), "{}", window.text);
    assert!(window.text.contains("here"));
}

#[test]
fn seeded_text_comes_first() {
    let history = history();
    history.seed("before");
    history.feed(false, b"after\n");
    assert_eq!(history.read(0, 64).text, "before\nafter\n");
}
