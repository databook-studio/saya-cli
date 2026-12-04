use super::check;
use crate::runtime::{NodeInstallError, NpmRuntimeError};

#[test]
fn only_arm64_macos_and_arm64_linux_are_supported() {
    assert_eq!(check("macos", "aarch64"), Ok(()));
    assert_eq!(check("linux", "aarch64"), Ok(()));
}

#[test]
fn every_other_host_is_refused_and_named() {
    for (os, arch) in [
        ("linux", "x86_64"),
        ("macos", "x86_64"),
        ("windows", "x86_64"),
        ("windows", "aarch64"),
        ("freebsd", "aarch64"),
    ] {
        let refusal = check(os, arch).expect_err("host must be refused");
        assert_eq!((refusal.os(), refusal.arch()), (os, arch));
        let message = refusal.to_string();
        assert!(message.contains(os), "{message}");
        assert!(message.contains(arch), "{message}");
        assert!(
            message.contains("arm64 macOS and arm64 Linux"),
            "the refusal states what is supported: {message}"
        );
    }
}

#[test]
fn install_and_npm_adapters_share_one_message() {
    let host = check("windows", "x86_64").expect_err("refused");
    let install = NodeInstallError::UnsupportedPlatform(host).to_string();
    let npm = NpmRuntimeError::UnsupportedPlatform(host).to_string();
    assert_eq!(install, host.to_string());
    assert_eq!(npm, host.to_string());
}
