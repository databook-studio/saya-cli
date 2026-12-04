use super::install_kind::{InstallKind::*, classify, upgrade_command};
use std::path::Path;

#[test]
fn homebrew_prefixes_are_package_managed() {
    for path in [
        "/opt/homebrew/Cellar/saya/0.5.2/bin/saya",
        "/usr/local/Cellar/saya/0.5.2/bin/saya",
        "/home/linuxbrew/.linuxbrew/Cellar/saya/0.5.2/bin/saya",
        "/opt/homebrew/bin/saya",
    ] {
        assert_eq!(classify(Path::new(path)), Homebrew, "{path}");
    }
    assert_eq!(upgrade_command(Homebrew), Some("brew upgrade saya"));
}

#[test]
fn cargo_bin_is_package_managed() {
    assert_eq!(classify(Path::new("/home/me/.cargo/bin/saya")), Cargo);
    assert_eq!(
        classify(Path::new("C:\\Users\\me\\.cargo\\bin\\saya.exe")),
        Cargo
    );
    assert_eq!(
        upgrade_command(Cargo),
        Some("cargo install saya-cli --locked --force")
    );
}

#[test]
fn other_locations_are_standalone() {
    assert_eq!(classify(Path::new("/home/me/.local/bin/saya")), Standalone);
    assert_eq!(classify(Path::new("/usr/local/bin/saya")), Standalone);
    assert_eq!(upgrade_command(Standalone), None);
}
