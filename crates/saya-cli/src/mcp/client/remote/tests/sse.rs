use proptest::prelude::*;

use super::super::sse::{SseError, SseParser};

fn parse_whole(input: &[u8], cap: usize) -> Result<Vec<Vec<u8>>, SseError> {
    let mut parser = SseParser::new(cap);
    let mut events = parser.push(input)?;
    events.extend(parser.finish()?);
    Ok(events)
}

#[test]
fn reads_message_events_with_every_line_ending() {
    let input = b"data: {\"a\":1}\n\ndata: {\"b\":2}\r\n\r\ndata: {\"c\":3}\r\rdata: x\n";
    let events = parse_whole(input, 1024).expect("parses");
    assert_eq!(
        events,
        vec![
            b"{\"a\":1}".to_vec(),
            b"{\"b\":2}".to_vec(),
            b"{\"c\":3}".to_vec(),
            b"x".to_vec()
        ]
    );
}

#[test]
fn joins_data_lines_and_skips_comments_ids_and_other_event_types() {
    let input = b": keepalive\nid: 7\nretry: 100\ndata: one\ndata: two\n\nevent: other\ndata: nope\n\nevent: message\ndata: yes\n\n";
    let events = parse_whole(input, 1024).expect("parses");
    assert_eq!(events, vec![b"one\ntwo".to_vec(), b"yes".to_vec()]);
}

#[test]
fn a_line_that_never_ends_is_refused_at_the_cap() {
    let mut parser = SseParser::new(64);
    let flood = vec![b'a'; 10_000];
    assert_eq!(parser.push(&flood), Err(SseError::Oversized));
}

#[test]
fn an_event_whose_data_never_ends_is_refused_at_the_cap() {
    let mut parser = SseParser::new(64);
    let mut refused = false;
    for _ in 0..100 {
        if parser.push(b"data: 0123456789\n").is_err() {
            refused = true;
            break;
        }
    }
    assert!(refused, "data lines add up against the same cap");
}

proptest! {
    /// However the network cuts the bytes, the events are the same.
    #[test]
    fn chunking_never_changes_the_result(
        input in proptest::collection::vec(
            prop_oneof![Just(b'\n'), Just(b'\r'), Just(b':'), Just(b' '), any::<u8>()],
            0..400,
        ),
        cuts in proptest::collection::vec(0usize..400, 0..8),
    ) {
        let whole = parse_whole(&input, 128);
        let mut points: Vec<usize> = cuts.into_iter().map(|c| c.min(input.len())).collect();
        points.sort_unstable();
        let mut parser = SseParser::new(128);
        let mut events = Vec::new();
        let mut failed = false;
        let mut last = 0;
        for point in points.into_iter().chain([input.len()]) {
            match parser.push(&input[last..point]) {
                Ok(mut more) => events.append(&mut more),
                Err(_) => { failed = true; break; }
            }
            last = point;
        }
        if !failed {
            match parser.finish() {
                Ok(mut more) => events.append(&mut more),
                Err(_) => failed = true,
            }
        }
        match whole {
            Ok(expected) => { prop_assert!(!failed); prop_assert_eq!(events, expected); }
            Err(_) => prop_assert!(failed),
        }
    }
}
