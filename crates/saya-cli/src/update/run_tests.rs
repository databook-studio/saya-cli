use super::{
    run::{Context, Outcome, perform},
    support::{archives::*, server::FakeRelease, temp_dir},
};
use std::{fs, path::PathBuf, time::Duration};

const CURRENT: &str = "0.5.2";

fn ctx(server: &FakeRelease, exe: PathBuf) -> Context {
    Context {
        base: server.url(),
        triple: host_triple(),
        current: CURRENT.to_owned(),
        exe,
        timeout: Duration::from_secs(5),
    }
}

fn installed(dir: &std::path::Path) -> PathBuf {
    let exe = dir.join("bin").join("saya");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, b"OLD").unwrap();
    exe
}

#[tokio::test]
async fn a_newer_release_replaces_the_binary() {
    let dir = temp_dir("newer");
    let exe = installed(dir.path());
    let server = FakeRelease::start(release_files("0.9.9", b"NEW", false));
    let outcome = perform(&ctx(&server, exe.clone()), false).await.unwrap();
    assert_eq!(
        outcome,
        Outcome::Updated {
            from: CURRENT.into(),
            to: "0.9.9".into()
        }
    );
    assert_eq!(fs::read(&exe).unwrap(), b"NEW");
}

#[tokio::test]
async fn the_same_release_changes_nothing() {
    let dir = temp_dir("same");
    let exe = installed(dir.path());
    let server = FakeRelease::start(release_files(CURRENT, b"NEW", false));
    let outcome = perform(&ctx(&server, exe.clone()), false).await.unwrap();
    assert_eq!(
        outcome,
        Outcome::UpToDate {
            version: CURRENT.into()
        }
    );
    assert_eq!(fs::read(&exe).unwrap(), b"OLD");
    assert_eq!(
        server.hits(),
        vec!["/SHA256SUMS".to_owned()],
        "no archive was downloaded"
    );
}

#[tokio::test]
async fn an_older_release_never_downgrades() {
    let dir = temp_dir("older");
    let exe = installed(dir.path());
    let server = FakeRelease::start(release_files("0.1.0", b"NEW", false));
    let outcome = perform(&ctx(&server, exe.clone()), false).await.unwrap();
    assert!(matches!(outcome, Outcome::UpToDate { .. }));
    assert_eq!(fs::read(&exe).unwrap(), b"OLD");
}

#[tokio::test]
async fn a_bad_checksum_refuses_and_leaves_the_binary_untouched() {
    let dir = temp_dir("badsum");
    let exe = installed(dir.path());
    let server = FakeRelease::start(release_files("0.9.9", b"NEW", true));
    let error = perform(&ctx(&server, exe.clone()), false)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("checksum mismatch"), "{error}");
    assert_eq!(fs::read(&exe).unwrap(), b"OLD");
    assert_eq!(
        fs::read_dir(exe.parent().unwrap()).unwrap().count(),
        1,
        "no temp files"
    );
}

#[tokio::test]
async fn check_only_reports_without_downloading_or_replacing() {
    let dir = temp_dir("check");
    let exe = installed(dir.path());
    let server = FakeRelease::start(release_files("0.9.9", b"NEW", false));
    let outcome = perform(&ctx(&server, exe.clone()), true).await.unwrap();
    assert_eq!(
        outcome,
        Outcome::Available {
            version: "0.9.9".into(),
            command: None
        }
    );
    assert_eq!(fs::read(&exe).unwrap(), b"OLD");
    assert_eq!(server.hits().len(), 1);
}

#[tokio::test]
async fn a_package_managed_install_prints_the_command_and_makes_no_request() {
    let dir = temp_dir("brew");
    let exe = dir.path().join("Cellar/saya/0.5.2/bin/saya");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, b"OLD").unwrap();
    let server = FakeRelease::start(release_files("0.9.9", b"NEW", false));
    let outcome = perform(&ctx(&server, exe.clone()), false).await.unwrap();
    assert_eq!(
        outcome,
        Outcome::PackageManaged {
            command: "brew upgrade saya"
        }
    );
    assert_eq!(fs::read(&exe).unwrap(), b"OLD");
    assert!(server.hits().is_empty());
}

#[tokio::test]
async fn a_symlinked_binary_in_the_archive_is_refused() {
    let dir = temp_dir("symlink");
    let exe = installed(dir.path());
    let stage = format!("saya-0.9.9-{}", host_triple());
    let entry = format!("{stage}/saya");
    let archive = tar_gz(&[Entry::Symlink(&entry, "/bin/sh")]);
    let server = FakeRelease::start(with_archive(&format!("{stage}.tar.gz"), archive, false));
    if host_triple().contains("windows") {
        return;
    }
    let error = perform(&ctx(&server, exe.clone()), false)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("not a regular file"), "{error}");
    assert_eq!(fs::read(&exe).unwrap(), b"OLD");
}

#[tokio::test]
async fn an_unreachable_release_endpoint_is_a_network_error() {
    let dir = temp_dir("down");
    let exe = installed(dir.path());
    let server = FakeRelease::start(Default::default());
    let error = perform(&ctx(&server, exe.clone()), false)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("404"), "{error}");
    assert_eq!(fs::read(&exe).unwrap(), b"OLD");
}
