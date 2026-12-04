use flate2::{
    Compression,
    write::{DeflateEncoder, GzEncoder},
};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::Write};

/// The target triple this test binary was built for, as release assets name it.
pub fn host_triple() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", _) => "x86_64-apple-darwin",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("linux", _) => "x86_64-unknown-linux-gnu",
        _ => "x86_64-pc-windows-msvc",
    }
}

/// One entry of a hand-built tar archive.
pub enum Entry<'a> {
    File(&'a str, &'a [u8]),
    Symlink(&'a str, &'a str),
}

fn octal(field: &mut [u8], value: u64) {
    let text = format!("{value:0width$o}\0", width = field.len() - 1);
    field.copy_from_slice(text.as_bytes());
}

pub fn tar_gz(entries: &[Entry]) -> Vec<u8> {
    gzip(&raw_tar(entries))
}

pub fn gzip(raw: &[u8]) -> Vec<u8> {
    let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
    gz.write_all(raw).expect("gzip");
    gz.finish().expect("gzip finish")
}

/// The uncompressed tar bytes, so tests can corrupt header fields.
pub fn raw_tar(entries: &[Entry]) -> Vec<u8> {
    let mut tar = Vec::new();
    for entry in entries {
        let (name, data, kind, link) = match entry {
            Entry::File(name, data) => (*name, *data, b'0', ""),
            Entry::Symlink(name, target) => (*name, &b""[..], b'2', *target),
        };
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        octal(&mut header[100..108], 0o755);
        octal(&mut header[108..116], 0);
        octal(&mut header[116..124], 0);
        octal(&mut header[124..136], data.len() as u64);
        octal(&mut header[136..148], 0);
        header[148..156].fill(b' ');
        header[156] = kind;
        header[157..157 + link.len()].copy_from_slice(link.as_bytes());
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
        header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        tar.extend_from_slice(&header);
        tar.extend_from_slice(data);
        tar.resize(tar.len().div_ceil(512) * 512, 0);
    }
    tar.extend_from_slice(&[0u8; 1024]);
    tar
}

/// A zip archive of deflated entries. CRCs are zero: the readers under test
/// rely on the release manifest's SHA-256, not on per-entry CRCs.
pub fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for (name, data) in entries {
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(data).expect("deflate");
        let packed = enc.finish().expect("deflate finish");
        let offset = out.len() as u32;
        let common = |buf: &mut Vec<u8>| {
            buf.extend_from_slice(&20u16.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&8u16.to_le_bytes());
            buf.extend_from_slice(&[0; 4]);
            buf.extend_from_slice(&0u32.to_le_bytes());
            buf.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
            buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
        };
        out.extend_from_slice(b"PK\x03\x04");
        common(&mut out);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&packed);
        central.extend_from_slice(b"PK\x01\x02");
        central.extend_from_slice(&20u16.to_le_bytes());
        common(&mut central);
        central.extend_from_slice(&[0; 12]);
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let (start, count) = (out.len() as u32, entries.len() as u16);
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A release directory for `version` and the host triple: SHA256SUMS plus the
/// archive holding `binary`. `lie_about_digest` publishes a wrong digest.
pub fn release_files(
    version: &str,
    binary: &[u8],
    lie_about_digest: bool,
) -> HashMap<String, Vec<u8>> {
    let triple = host_triple();
    let stage = format!("saya-{version}-{triple}");
    let (name, archive) = if triple.contains("windows") {
        let entry = format!("{stage}/saya.exe");
        (format!("{stage}.zip"), zip(&[(&entry, binary)]))
    } else {
        let entry = format!("{stage}/saya");
        (
            format!("{stage}.tar.gz"),
            tar_gz(&[Entry::File(&entry, binary)]),
        )
    };
    with_archive(&name, archive, lie_about_digest)
}

/// SHA256SUMS plus one named archive.
pub fn with_archive(
    name: &str,
    archive: Vec<u8>,
    lie_about_digest: bool,
) -> HashMap<String, Vec<u8>> {
    let digest = if lie_about_digest {
        "0".repeat(64)
    } else {
        sha256_hex(&archive)
    };
    let mut files = HashMap::new();
    files.insert(
        "SHA256SUMS".to_owned(),
        format!("{digest}  {name}\n").into_bytes(),
    );
    files.insert(name.to_owned(), archive);
    files
}
