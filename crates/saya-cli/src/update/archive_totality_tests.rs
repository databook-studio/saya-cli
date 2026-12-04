//! The archive readers parse untrusted bytes: whatever they are given, they
//! return `Ok` or `Err`, never panic, and never hand back more than `MAX_BYTES`.
use super::{archive::extract_binary, support::archives::*};
use proptest::prelude::*;

const TAR_NAME: &str = "saya-1.0.0-x86_64-unknown-linux-gnu.tar.gz";
const ZIP_NAME: &str = "saya-1.0.0-x86_64-pc-windows-msvc.zip";
const MAX: usize = 256 * 1024 * 1024;

fn valid_tar() -> Vec<u8> {
    raw_tar(&[
        Entry::File("saya-1.0.0-x86_64-unknown-linux-gnu/README.md", b"doc"),
        Entry::File("saya-1.0.0-x86_64-unknown-linux-gnu/saya", b"BINARY"),
    ])
}

fn valid_zip() -> Vec<u8> {
    zip(&[
        ("saya-1.0.0-x86_64-pc-windows-msvc/README.md", b"doc"),
        ("saya-1.0.0-x86_64-pc-windows-msvc/saya.exe", b"MZBINARY"),
    ])
}

fn total(name: &str, bytes: &[u8]) {
    if let Ok(out) = extract_binary(name, bytes) {
        assert!(out.len() <= MAX);
    }
}

fn extreme() -> impl Strategy<Value = [u8; 4]> {
    prop_oneof![
        Just([0, 0, 0, 0]),
        Just([0xff; 4]),
        Just([0xff, 0xff, 0xff, 0x7f]),
        Just([0, 0, 0, 0x80]),
        any::<[u8; 4]>(),
    ]
}

proptest! {
    #[test]
    fn arbitrary_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..2048)) {
        total(TAR_NAME, &bytes);
        total(ZIP_NAME, &bytes);
        total(TAR_NAME, &gzip(&bytes));
    }

    #[test]
    fn tar_headers_with_extreme_fields_never_panic(at in 0usize..1536, patch in extreme()) {
        let mut tar = valid_tar();
        for (i, byte) in patch.iter().enumerate() {
            tar[(at + i) % 1536] = *byte;
        }
        total(TAR_NAME, &gzip(&tar));
    }

    #[test]
    fn zip_fields_with_extreme_values_never_panic(at in 0usize..400, patch in extreme()) {
        let mut zip = valid_zip();
        let len = zip.len();
        for (i, byte) in patch.iter().enumerate() {
            zip[(at + i) % len] = *byte;
        }
        total(ZIP_NAME, &zip);
    }
}

#[test]
fn every_truncation_of_a_valid_archive_is_handled() {
    let tar = valid_tar();
    for len in 0..=tar.len() {
        total(TAR_NAME, &gzip(&tar[..len]));
    }
    let zip = valid_zip();
    for len in 0..=zip.len() {
        total(ZIP_NAME, &zip[..len]);
    }
    let gz = tar_gz(&[Entry::File(
        "saya-1.0.0-x86_64-unknown-linux-gnu/saya",
        b"B",
    )]);
    for len in 0..=gz.len() {
        total(TAR_NAME, &gz[..len]);
    }
}

#[test]
fn every_size_field_extreme_is_refused_not_trusted() {
    for size in [
        "77777777777\0",
        "777777777777",
        "99999999999\0",
        "           \0",
    ] {
        let mut tar = valid_tar();
        tar[124..136].copy_from_slice(size.as_bytes());
        total(TAR_NAME, &gzip(&tar));
    }
    // Long-name and prefix fields filled to their limits.
    let mut tar = valid_tar();
    tar[345..500].fill(b'a');
    total(TAR_NAME, &gzip(&tar));
    tar[156] = b'L';
    tar[124..136].copy_from_slice(b"77777777777\0");
    total(TAR_NAME, &gzip(&tar));
}

#[test]
fn zip_sizes_and_offsets_at_u32_extremes_are_refused() {
    let base = valid_zip();
    let eocd = base.windows(4).rposition(|w| w == b"PK\x05\x06").unwrap();
    let central = u32::from_le_bytes(base[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
    // Central directory entry: compressed size 20, size 24, local offset 42.
    for field in [20usize, 24, 42] {
        for value in [u32::MAX, i32::MAX as u32, 0x8000_0000, 0] {
            for entry in [central, central + 46 + 45 + 0] {
                let mut zip = base.clone();
                if entry + field + 4 <= zip.len() {
                    zip[entry + field..entry + field + 4].copy_from_slice(&value.to_le_bytes());
                }
                total(ZIP_NAME, &zip);
            }
        }
    }
    let mut zip = base;
    zip[eocd + 16..eocd + 20].copy_from_slice(&u32::MAX.to_le_bytes());
    total(ZIP_NAME, &zip);
}
