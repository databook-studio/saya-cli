use super::*;

const MOST: usize = 1_000_000;

fn flat(data: &[u8]) -> Vec<u8> {
    super::super::fixtures::deflated(data)
}

/// The example of the format's own description.
#[test]
fn a_dictionary_of_codes_opens() {
    let packed = [0x80, 0x0b, 0x60, 0x50, 0x22, 0x0c, 0x0c, 0x85, 0x01];
    assert_eq!(lzw(&packed, MOST).unwrap(), b"-----A---B");
}

/// Codes of one letter only, each naming all that was written before it: the
/// tightest such stream can be.
fn all_the_same(codes: usize) -> Vec<u8> {
    let (mut out, mut bits, mut held) = (Vec::new(), 0u64, 0u32);
    let mut put = |code: u64, width: u32| {
        bits = (bits << width) | code;
        held += width;
        while held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
            bits &= (1 << held) - 1;
        }
    };
    put(256, 9);
    put(65, 9);
    for next in 0..codes as u64 {
        let code = 258 + next;
        let width = match code + 1 {
            0..=511 => 9,
            512..=1023 => 10,
            1024..=2047 => 11,
            _ => 12,
        };
        put(code, width);
    }
    put(0, 7);
    out
}

#[test]
fn codes_grow_wider_as_the_dictionary_fills() {
    let opened = lzw(&all_the_same(2_000), 4_000_000).unwrap();
    assert!(opened.iter().all(|byte| *byte == 65));
    // 1 + 2 + ... + 2001.
    assert!(opened.len() >= 2_001 * 2_002 / 2, "{}", opened.len());
}

#[test]
fn each_filter_stops_at_the_bound() {
    let zeros = vec![0u8; MOST + 1];
    for (data, filter) in [
        (flat(&zeros), Filter::FlateDecode),
        (all_the_same(2_000), Filter::LzwDecode),
        ([129u8, 7].repeat(8_000), Filter::RunLengthDecode),
        (vec![b'z'; MOST], Filter::Ascii85Decode),
        (vec![b'0'; 2 * MOST + 2], Filter::AsciiHexDecode),
    ] {
        assert_eq!(
            opened(&data, &[filter], MOST),
            Err(Trouble::TooLarge),
            "{filter:?}"
        );
    }
}

#[test]
fn a_chain_is_opened_to_its_end_and_a_picture_is_not() {
    let inner = flat(&vec![0u8; 5_000]);
    let hex: String = inner.iter().map(|byte| format!("{byte:02x}")).collect();
    let chain = [Filter::AsciiHexDecode, Filter::FlateDecode];
    assert_eq!(opened(hex.as_bytes(), &chain, MOST), Ok(5_000));
    assert_eq!(opened(b"any", &[Filter::DctDecode], MOST), Ok(3));
}

#[test]
fn damage_is_told_from_size() {
    let mut data = flat(b"some words that are packed");
    let last = data.len() - 1;
    data[last] ^= 1;
    assert_eq!(
        opened(&data, &[Filter::FlateDecode], MOST),
        Err(Trouble::Damaged)
    );
    assert_eq!(
        opened(&data[..last / 2], &[Filter::FlateDecode], MOST),
        Err(Trouble::Damaged)
    );
}
