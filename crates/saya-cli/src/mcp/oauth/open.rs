//! Opening the authorization URL in the user's browser.
//!
//! Only `https` and loopback `http` URLs are handed to the system opener, and
//! never through a shell: on Windows `cmd /C start` would treat the `&` in a
//! query string as a command separator, so the handler is invoked directly. The
//! URL is always printed as well, so a host with no browser still works.

use std::process::{Command, Stdio};

/// How an authorization URL reaches a browser. A test substitutes its own.
pub(crate) trait Opener: Send + Sync {
    fn open(&self, url: &str) -> Result<(), String>;
}

/// The platform's own URL handler.
pub(crate) struct SystemOpener;

impl Opener for SystemOpener {
    fn open(&self, url: &str) -> Result<(), String> {
        saya_config::check_mcp_url(url).map_err(|_| "refusing to open this URL".to_owned())?;
        #[cfg(target_os = "macos")]
        let mut command = {
            let mut command = Command::new("open");
            command.arg(url);
            command
        };
        #[cfg(all(unix, not(target_os = "macos")))]
        let mut command = {
            let mut command = Command::new("xdg-open");
            command.arg(url);
            command
        };
        #[cfg(windows)]
        let mut command = {
            let mut command = Command::new("rundll32");
            command.arg("url.dll,FileProtocolHandler").arg(url);
            command
        };
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "no browser could be started".to_owned())?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}
