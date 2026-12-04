use super::release::*;
use super::version;

const SUMS: &str = "\
aaaa  saya-0.5.2-aarch64-apple-darwin.tar.gz
bbbb  saya-0.5.3-aarch64-apple-darwin.tar.gz
cccc *saya-0.5.3-x86_64-unknown-linux-gnu.tar.gz
dddd  saya-0.5.3-x86_64-pc-windows-msvc.zip
eeee  saya-0.5.3-x86_64-pc-windows-msvc.zip.sha256
";

#[test]
fn picks_the_highest_version_for_the_triple() {
    let asset = pick_asset(SUMS, "aarch64-apple-darwin").expect("asset");
    assert_eq!(asset.name, "saya-0.5.3-aarch64-apple-darwin.tar.gz");
    assert_eq!(asset.version, "0.5.3");
    assert_eq!(asset.sha256, "bbbb");
}

#[test]
fn reads_binary_mode_manifest_lines_and_zip_assets() {
    assert_eq!(
        pick_asset(SUMS, "x86_64-unknown-linux-gnu").unwrap().sha256,
        "cccc"
    );
    let windows = pick_asset(SUMS, "x86_64-pc-windows-msvc").unwrap();
    assert_eq!(windows.name, "saya-0.5.3-x86_64-pc-windows-msvc.zip");
}

#[test]
fn no_asset_for_an_unlisted_triple() {
    assert!(pick_asset(SUMS, "riscv64-unknown-linux-gnu").is_none());
    assert!(pick_asset("", "aarch64-apple-darwin").is_none());
}

#[test]
fn sha256_matches_the_known_digest() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn this_platform_has_a_triple() {
    assert!(target_triple().is_some());
}

#[test]
fn release_base_must_be_https_or_loopback() {
    assert!(base_url_allowed(
        "https://github.com/o/r/releases/latest/download"
    ));
    assert!(base_url_allowed("http://127.0.0.1:8080"));
    assert!(base_url_allowed("http://localhost:1"));
    assert!(!base_url_allowed("http://example.com/releases"));
    assert!(!base_url_allowed("file:///tmp/release"));
    assert!(!base_url_allowed("http://127.0.0.1.evil.example/x"));
}

#[test]
fn versions_compare_numerically() {
    assert!(version::is_newer("0.5.10", "0.5.9"));
    assert!(version::is_newer("v1.0.0", "0.9.9"));
    assert!(!version::is_newer("0.5.2", "0.5.2"));
    assert!(!version::is_newer("0.4.9", "0.5.2"));
    assert!(!version::is_newer("garbage", "0.5.2"));
    assert!(!version::is_newer("0.6.0-rc1", "0.5.2"));
}

#[test]
fn linux_triple_follows_the_libc_the_binary_was_built_for() {
    assert_eq!(
        triple_for("linux", "x86_64", true),
        Some("x86_64-unknown-linux-musl")
    );
    assert_eq!(
        triple_for("linux", "aarch64", true),
        Some("aarch64-unknown-linux-musl")
    );
    assert_eq!(
        triple_for("linux", "x86_64", false),
        Some("x86_64-unknown-linux-gnu")
    );
    assert_eq!(
        triple_for("linux", "aarch64", false),
        Some("aarch64-unknown-linux-gnu")
    );
}

#[test]
fn musl_flag_does_not_change_other_platforms() {
    assert_eq!(
        triple_for("macos", "aarch64", true),
        Some("aarch64-apple-darwin")
    );
    assert_eq!(
        triple_for("windows", "x86_64", true),
        Some("x86_64-pc-windows-msvc")
    );
    assert_eq!(triple_for("linux", "riscv64", true), None);
}

#[test]
fn musl_and_gnu_assets_are_picked_independently() {
    let sums = "\
aaaa  saya-0.5.3-x86_64-unknown-linux-gnu.tar.gz
bbbb  saya-0.5.3-x86_64-unknown-linux-musl.tar.gz
cccc  saya-0.5.2-x86_64-unknown-linux-musl.tar.gz
";
    assert_eq!(
        pick_asset(sums, "x86_64-unknown-linux-musl")
            .unwrap()
            .sha256,
        "bbbb"
    );
    assert_eq!(
        pick_asset(sums, "x86_64-unknown-linux-gnu").unwrap().sha256,
        "aaaa"
    );
    assert!(pick_asset(sums, "aarch64-unknown-linux-musl").is_none());
}
