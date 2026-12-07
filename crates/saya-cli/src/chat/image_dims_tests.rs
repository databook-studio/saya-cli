use super::dimensions;

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    bytes.extend(w.to_be_bytes());
    bytes.extend(h.to_be_bytes());
    bytes
}

#[test]
fn a_png_header_states_its_size() {
    assert_eq!(dimensions(&png(640, 480)), Some((640, 480)));
}

#[test]
fn a_gif_header_states_its_size() {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend(300u16.to_le_bytes());
    bytes.extend(200u16.to_le_bytes());
    assert_eq!(dimensions(&bytes), Some((300, 200)));
}

#[test]
fn a_jpeg_start_of_frame_states_its_size() {
    // SOI, an APP0 segment to skip, then SOF0 (height 90, width 120).
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00];
    bytes.extend([0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 90, 0x00, 120, 0x01]);
    assert_eq!(dimensions(&bytes), Some((120, 90)));
}

#[test]
fn a_truncated_or_unknown_header_states_nothing() {
    assert_eq!(dimensions(b"\x89PNG\r\n\x1a\n"), None);
    assert_eq!(dimensions(b"RIFFxxxxWEBP"), None);
    assert_eq!(dimensions(b""), None);
}
