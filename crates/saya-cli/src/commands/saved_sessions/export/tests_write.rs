//! File-writing tests: refusal to overwrite, privacy, no escape from the
//! named path, and CLI/slash parity through the shared operation.

use super::tests_render::{fixture, tool, turn};
use super::{ExportError, ExportRequest, export_record, export_saved};
use saya_store::{FsSessionStore, SessionStore};
use std::path::PathBuf;

fn dir(label: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!(
        "saya-export-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(base.join("sessions")).unwrap();
    base
}

fn block_on<T>(future: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(future)
}

#[test]
fn an_existing_file_is_refused_without_overwrite_and_left_alone() {
    let base = dir("refuse");
    let target = base.join("out.md");
    std::fs::write(&target, "keep me").unwrap();
    let request = ExportRequest {
        path: Some(&target),
        overwrite: false,
    };
    let error = export_record(&fixture(), &base.join("sessions"), &request).unwrap_err();
    assert!(matches!(error, ExportError::Exists(_)), "{error:?}");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep me");
    let request = ExportRequest {
        path: Some(&target),
        overwrite: true,
    };
    export_record(&fixture(), &base.join("sessions"), &request).unwrap();
    let written = std::fs::read_to_string(&target).unwrap();
    assert!(written.starts_with("# Saya session"), "{written}");
}

#[cfg(unix)]
#[test]
fn the_file_is_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let base = dir("mode");
    let target = base.join("out.md");
    let request = ExportRequest {
        path: Some(&target),
        overwrite: false,
    };
    export_record(&fixture(), &base.join("sessions"), &request).unwrap();
    let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let request = ExportRequest {
        path: Some(&target),
        overwrite: true,
    };
    export_record(&fixture(), &base.join("sessions"), &request).unwrap();
    assert_eq!(
        std::fs::metadata(&target).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[cfg(unix)]
#[test]
fn a_symlink_or_directory_target_is_refused_even_with_overwrite() {
    let base = dir("link");
    let secret = base.join("elsewhere.txt");
    std::fs::write(&secret, "untouched").unwrap();
    let link = base.join("link.md");
    std::os::unix::fs::symlink(&secret, &link).unwrap();
    let request = ExportRequest {
        path: Some(&link),
        overwrite: true,
    };
    assert!(export_record(&fixture(), &base.join("sessions"), &request).is_err());
    assert_eq!(std::fs::read_to_string(&secret).unwrap(), "untouched");
    let request = ExportRequest {
        path: Some(&base),
        overwrite: true,
    };
    assert!(matches!(
        export_record(&fixture(), &base.join("sessions"), &request),
        Err(ExportError::NotAFile(_))
    ));
}

#[test]
fn a_missing_parent_directory_is_a_plain_error_and_creates_nothing() {
    let base = dir("noparent");
    let target = base.join("absent").join("out.md");
    let request = ExportRequest {
        path: Some(&target),
        overwrite: false,
    };
    assert!(export_record(&fixture(), &base.join("sessions"), &request).is_err());
    assert!(!base.join("absent").exists());
}

#[test]
fn the_default_path_is_the_short_id_in_the_working_directory() {
    let path = super::default_path("20260826-143210-9f3a");
    assert_eq!(path, PathBuf::from("saya-session-20260826-143210-9f3a.md"));
    let hostile = super::default_path("../../etc/x y");
    assert_eq!(hostile.parent(), Some(std::path::Path::new("")));
    assert!(hostile.to_string_lossy().starts_with("saya-session-"));
}

#[test]
fn cli_and_slash_write_identical_files() {
    let base = dir("parity");
    let sessions = base.join("sessions");
    let store = FsSessionStore::new(&sessions);
    let mut record = fixture();
    record
        .turns
        .push(turn("last", "done", vec![tool("shell", "ok")]));
    block_on(store.save(record.clone())).unwrap();
    // The CLI loads the saved record by id; the slash form hands over the
    // live session's own record. One operation, one document.
    let cli_path = base.join("cli.md");
    let cli = ExportRequest {
        path: Some(&cli_path),
        overwrite: false,
    };
    block_on(export_saved(&store, &sessions, &record.id, &cli)).unwrap();
    let slash_path = base.join("slash.md");
    let slash = ExportRequest {
        path: Some(&slash_path),
        overwrite: false,
    };
    export_record(&record, &sessions, &slash).unwrap();
    assert_eq!(
        std::fs::read(&cli_path).unwrap(),
        std::fs::read(&slash_path).unwrap()
    );
}

#[test]
fn an_unknown_or_unsafe_id_is_refused_and_writes_nothing() {
    let base = dir("ids");
    let sessions = base.join("sessions");
    let store = FsSessionStore::new(&sessions);
    let target = base.join("never.md");
    let request = ExportRequest {
        path: Some(&target),
        overwrite: false,
    };
    assert!(matches!(
        block_on(export_saved(&store, &sessions, "nope", &request)),
        Err(ExportError::NoSuchSession)
    ));
    assert!(matches!(
        block_on(export_saved(&store, &sessions, "../x", &request)),
        Err(ExportError::InvalidId)
    ));
    assert!(!target.exists());
}
