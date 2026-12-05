//! Which hosts the managed Node runtime supports, and the one refusal every
//! adapter shares when the host is not one of them.

use std::fmt;

/// A host the managed Node runtime refuses, named by operating system and CPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsupportedHost {
    os: &'static str,
    arch: &'static str,
}

impl UnsupportedHost {
    /// The operating system the runtime refused, as `std::env::consts::OS`.
    pub const fn os(&self) -> &'static str {
        self.os
    }
    /// The CPU architecture the runtime refused, as `std::env::consts::ARCH`.
    pub const fn arch(&self) -> &'static str {
        self.arch
    }
}

impl fmt::Display for UnsupportedHost {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "the managed Node runtime supports only arm64 macOS and arm64 Linux; this host is {} {}",
            self.arch, self.os
        )
    }
}

impl std::error::Error for UnsupportedHost {}

/// Classifies one host. Pure, so every platform's answer is testable anywhere.
pub(super) fn check(os: &'static str, arch: &'static str) -> Result<(), UnsupportedHost> {
    match (os, arch) {
        ("macos" | "linux", "aarch64") => Ok(()),
        _ => Err(UnsupportedHost { os, arch }),
    }
}

/// Classifies the host this binary is running on.
pub(super) fn current() -> Result<(), UnsupportedHost> {
    check(std::env::consts::OS, std::env::consts::ARCH)
}

#[cfg(test)]
#[path = "platform_tests.rs"]
mod tests;
