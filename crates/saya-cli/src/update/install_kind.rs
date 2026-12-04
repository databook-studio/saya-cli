//! How this binary was installed, from where it lives.
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstallKind {
    Homebrew,
    Cargo,
    Standalone,
}

/// Homebrew keeps files under a `Cellar` (and links them from its prefix);
/// cargo installs into `<cargo home>/bin`. Either owns its own upgrades.
pub(crate) fn classify(exe: &Path) -> InstallKind {
    let path = exe.to_string_lossy().replace('\\', "/");
    if path.contains("/Cellar/")
        || path.starts_with("/opt/homebrew/")
        || path.contains("/.linuxbrew/")
        || path.contains("/linuxbrew/")
    {
        InstallKind::Homebrew
    } else if path.contains("/.cargo/bin/") {
        InstallKind::Cargo
    } else {
        InstallKind::Standalone
    }
}

/// The package manager's own upgrade command, when one owns the install.
pub(crate) fn upgrade_command(kind: InstallKind) -> Option<&'static str> {
    match kind {
        InstallKind::Homebrew => Some("brew upgrade saya"),
        InstallKind::Cargo => Some("cargo install saya-cli --locked --force"),
        InstallKind::Standalone => None,
    }
}
