use super::{
    bedrock_eventstream::{Decoder, Frame},
    bedrock_frame_fixture::{Header, event, exception, frame},
};
use crate::ProviderError;

fn decode_all(bytes: &[u8]) -> Result<Vec<Frame>, ProviderError> {
    let mut decoder = Decoder::new();
    decoder.push(bytes)?;
    let mut frames = Vec::new();
    while let Some(next) = decoder.next_frame()? {
        frames.push(next);
    }
    Ok(frames)
}

#[test]
fn the_crc32_dependency_is_the_ieee_polynomial() {
    assert_eq!(crc32fast::hash(b"123456789"), 0xCBF4_3926);
}

#[test]
fn one_event_frame_yields_its_routing_headers_and_payload() {
    let frames = decode_all(&event("contentBlockDelta", r#"{"a":1}"#)).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].message_type.as_deref(), Some("event"));
    assert_eq!(frames[0].event_type.as_deref(), Some("contentBlockDelta"));
    assert_eq!(frames[0].exception_type, None);
    assert_eq!(frames[0].payload, br#"{"a":1}"#);
}

#[test]
fn an_exception_frame_names_its_exception_type() {
    let frames = decode_all(&exception("throttlingException", r#"{"message":"slow"}"#)).unwrap();
    assert_eq!(frames[0].message_type.as_deref(), Some("exception"));
    assert_eq!(
        frames[0].exception_type.as_deref(),
        Some("throttlingException")
    );
}

#[test]
fn two_frames_split_at_every_byte_decode_the_same() {
    let mut wire = event("messageStart", r#"{"role":"assistant"}"#);
    wire.extend(event("messageStop", r#"{"stopReason":"end_turn"}"#));
    for split in 0..=wire.len() {
        let mut decoder = Decoder::new();
        let mut seen = Vec::new();
        for part in [&wire[..split], &wire[split..]] {
            decoder.push(part).unwrap();
            while let Some(next) = decoder.next_frame().unwrap() {
                seen.push(next.event_type.unwrap());
            }
        }
        assert_eq!(seen, ["messageStart", "messageStop"], "split at {split}");
        assert!(decoder.is_empty(), "split at {split}");
    }
    let mut decoder = Decoder::new();
    let mut count = 0;
    for byte in &wire {
        decoder.push(&[*byte]).unwrap();
        while decoder.next_frame().unwrap().is_some() {
            count += 1;
        }
    }
    assert_eq!(count, 2);
}

#[test]
fn a_truncated_frame_waits_and_leaves_the_decoder_non_empty() {
    let wire = event("messageStart", "{}");
    for cut in 1..wire.len() {
        let mut decoder = Decoder::new();
        decoder.push(&wire[..cut]).unwrap();
        assert!(decoder.next_frame().unwrap().is_none(), "cut at {cut}");
        assert!(
            !decoder.is_empty(),
            "a partial frame is not a clean end: {cut}"
        );
    }
}

#[test]
fn a_wrong_prelude_crc_fails_before_the_payload_arrives() {
    let mut wire = event("messageStart", "{}");
    wire[8] ^= 0xFF;
    let mut decoder = Decoder::new();
    let error = decoder
        .push(&wire[..12])
        .and_then(|()| decoder.next_frame());
    assert_eq!(error.err(), Some(ProviderError::InvalidResponse));
}

#[test]
fn a_wrong_message_crc_is_refused() {
    let mut wire = event("messageStart", r#"{"role":"assistant"}"#);
    let last = wire.len() - 1;
    wire[last] ^= 0x01;
    assert_eq!(
        decode_all(&wire).err(),
        Some(ProviderError::InvalidResponse)
    );
    let mut flipped = event("messageStart", r#"{"role":"assistant"}"#);
    let payload_byte = flipped.len() - 6;
    flipped[payload_byte] ^= 0x01;
    assert_eq!(
        decode_all(&flipped).err(),
        Some(ProviderError::InvalidResponse)
    );
}

/// A prelude that passes its own CRC but states `total` and `headers`.
fn prelude(total: u32, headers: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(&headers.to_be_bytes());
    out.extend_from_slice(&crc32fast::hash(&out).to_be_bytes());
    out
}

#[test]
fn an_oversized_frame_is_refused_from_the_prelude_alone() {
    let mut decoder = Decoder::new();
    let error = decoder
        .push(&prelude(1024 * 1024 + 1, 0))
        .and_then(|()| decoder.next_frame());
    assert_eq!(error.err(), Some(ProviderError::InvalidResponse));
    let mut decoder = Decoder::new();
    decoder.push(&prelude(1024 * 1024, 0)).unwrap();
    assert!(
        decoder.next_frame().unwrap().is_none(),
        "the limit itself is allowed"
    );
}

#[test]
fn impossible_lengths_are_refused() {
    for (total, headers) in [(15, 0), (16, 1), (100, 200), (u32::MAX, 0), (40, u32::MAX)] {
        let mut decoder = Decoder::new();
        let error = decoder
            .push(&prelude(total, headers))
            .and_then(|()| decoder.next_frame());
        assert_eq!(
            error.err(),
            Some(ProviderError::InvalidResponse),
            "{total}/{headers}"
        );
    }
}

#[test]
fn the_header_count_is_bounded() {
    let names: Vec<String> = (0..33).map(|index| format!("h{index}")).collect();
    let many: Vec<Header<'_>> = names.iter().map(|name| Header::True(name)).collect();
    assert_eq!(
        decode_all(&frame(&many, b"{}")).err(),
        Some(ProviderError::InvalidResponse)
    );
    assert!(decode_all(&frame(&many[..32], b"{}")).is_ok());
}

#[test]
fn every_defined_header_type_is_skipped_and_an_undefined_one_is_refused() {
    let headers = [
        Header::True("a"),
        Header::False("b"),
        Header::Byte("c", 7),
        Header::Short("d", -2),
        Header::Int("e", 70_000),
        Header::Long("f", 1 << 40),
        Header::Bytes("g", b"xyz"),
        Header::Timestamp("h", 1_700_000_000_000),
        Header::Uuid("i", [9; 16]),
        Header::Text(":event-type", "messageStop"),
    ];
    let frames = decode_all(&frame(&headers, b"{}")).unwrap();
    assert_eq!(frames[0].event_type.as_deref(), Some("messageStop"));
    let bad = [Header::Undefined("z", 1), Header::Text(":event-type", "x")];
    assert_eq!(
        decode_all(&frame(&bad, b"{}")).err(),
        Some(ProviderError::InvalidResponse)
    );
}

#[test]
fn a_header_that_overruns_the_header_block_is_refused() {
    let mut wire = frame(&[Header::Text(":event-type", "abcdef")], b"{}");
    // The string length claims more bytes than the block holds; fix the CRC.
    wire[12 + 1 + 11 + 1 + 1] = 0x7F;
    let end = wire.len() - 4;
    let crc = crc32fast::hash(&wire[..end]).to_be_bytes();
    wire[end..].copy_from_slice(&crc);
    assert_eq!(
        decode_all(&wire).err(),
        Some(ProviderError::InvalidResponse)
    );
}

#[test]
fn the_total_stream_size_is_bounded() {
    let one = event("contentBlockDelta", r#"{"delta":{"text":"a"}}"#);
    let mut decoder = Decoder::with_total_limit(one.len() * 3);
    for _ in 0..3 {
        decoder.push(&one).unwrap();
        while decoder.next_frame().unwrap().is_some() {}
    }
    assert_eq!(
        decoder.push(&one).err(),
        Some(ProviderError::Request(
            "provider stream exceeded size limit".into()
        ))
    );
}

#[test]
fn a_frame_without_routing_headers_still_decodes_with_none() {
    let frames = decode_all(&frame(&[], b"{}")).unwrap();
    assert!(frames[0].message_type.is_none() && frames[0].event_type.is_none());
}
