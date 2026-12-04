use super::{UpdateError, archive::extract_binary, support::archives::*};

const STAGE: &str = "saya-0.9.9-x86_64-unknown-linux-gnu";

fn tgz(entries: &[Entry]) -> Vec<u8> {
    tar_gz(entries)
}

#[test]
fn reads_the_binary_from_a_tar_gz() {
    let entry = format!("{STAGE}/saya");
    let doc = format!("{STAGE}/README.md");
    let bytes = tgz(&[Entry::File(&doc, b"doc"), Entry::File(&entry, b"BINARY")]);
    let name = format!("{STAGE}.tar.gz");
    assert_eq!(extract_binary(&name, &bytes).unwrap(), b"BINARY");
}

#[test]
fn reads_the_binary_from_a_zip() {
    let entry = "saya-0.9.9-x86_64-pc-windows-msvc/saya.exe";
    let bytes = zip(&[
        ("saya-0.9.9-x86_64-pc-windows-msvc/README.md", b"doc"),
        (entry, b"MZ-EXE"),
    ]);
    assert_eq!(
        extract_binary("saya-0.9.9-x86_64-pc-windows-msvc.zip", &bytes).unwrap(),
        b"MZ-EXE"
    );
}

#[test]
fn refuses_a_symlinked_binary() {
    let entry = format!("{STAGE}/saya");
    let bytes = tgz(&[Entry::Symlink(&entry, "/bin/sh")]);
    let error = extract_binary(&format!("{STAGE}.tar.gz"), &bytes).unwrap_err();
    assert!(matches!(error, UpdateError::Archive(_)));
    assert!(error.to_string().contains("not a regular file"), "{error}");
}

#[test]
fn refuses_unsafe_paths_anywhere_in_the_archive() {
    let entry = format!("{STAGE}/saya");
    let bytes = tgz(&[Entry::File(&entry, b"BIN"), Entry::File("../escape", b"x")]);
    let error = extract_binary(&format!("{STAGE}.tar.gz"), &bytes).unwrap_err();
    assert!(error.to_string().contains("unsafe path"), "{error}");
    let bytes = tgz(&[Entry::File("/abs", b"x"), Entry::File(&entry, b"BIN")]);
    assert!(extract_binary(&format!("{STAGE}.tar.gz"), &bytes).is_err());
}

#[test]
fn refuses_an_archive_without_the_binary() {
    let doc = format!("{STAGE}/README.md");
    let bytes = tgz(&[Entry::File(&doc, b"doc")]);
    let error = extract_binary(&format!("{STAGE}.tar.gz"), &bytes).unwrap_err();
    assert!(error.to_string().contains("does not contain"), "{error}");
}

#[test]
fn refuses_garbage_and_unknown_formats() {
    assert!(extract_binary(&format!("{STAGE}.tar.gz"), b"not gzip").is_err());
    assert!(extract_binary("saya-1.0.0-x.rar", b"x").is_err());
}
