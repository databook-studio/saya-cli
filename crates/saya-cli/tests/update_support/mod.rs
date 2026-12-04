//! Test-only fake release endpoint and archive builders for the update tests.
//! Shared by the in-crate unit tests and `tests/update_cli.rs`; nothing here
//! reaches beyond 127.0.0.1.
#![allow(dead_code)]

pub mod archives;
pub mod server;

/// A self-cleaning scratch directory under the workspace `target/`.
pub fn temp_dir(label: &str) -> tempfile::TempDir {
    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    std::fs::create_dir_all(&target).expect("target dir");
    tempfile::Builder::new()
        .prefix(&format!("tmp-update-{label}-"))
        .tempdir_in(target)
        .expect("temp dir")
}
