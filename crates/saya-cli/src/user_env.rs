//! The environment variables that place the user's own folders. Every state,
//! config, session and runs path is resolved from [`var_os`], so that a test
//! build cannot reach a real one: there it answers only with a value inside the
//! temp directory, and `HOME` is a scratch folder of the test process's own.

use std::ffi::OsString;

#[cfg(not(test))]
pub(crate) fn var_os(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

#[cfg(test)]
pub(crate) fn var_os(name: &str) -> Option<OsString> {
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    static HOME: OnceLock<PathBuf> = OnceLock::new();
    let temp = std::env::temp_dir();
    let temporary = |value: &OsString| {
        let real = std::fs::canonicalize(&temp).unwrap_or_else(|_| temp.clone());
        Path::new(value).starts_with(&temp) || Path::new(value).starts_with(real)
    };
    if name != "HOME" {
        // A child test binary states scratch folders of its own: those stand.
        return std::env::var_os(name).filter(temporary);
    }
    // The inherited `HOME` is never followed. A test that gives a child test
    // binary a home names it in `SAYA_TEST_HOME`.
    let given = std::env::var_os("SAYA_TEST_HOME").filter(temporary);
    given.or_else(|| {
        let scratch = HOME.get_or_init(|| {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_nanos());
            temp.join(format!("saya-test-home-{}-{stamp}", std::process::id()))
        });
        Some(scratch.clone().into_os_string())
    })
}
