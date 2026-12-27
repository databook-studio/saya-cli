//! The addresses of a sign-in: which ones a server may name, and how they are
//! told to the person before the browser opens.
//!
//! A server elsewhere may not name this computer: only a server that runs here
//! can mean something that runs here. An address in the local network is taken,
//! because inside a company the server often has a public name and the sign-in
//! host a private one. As everywhere off this computer it has to be `https`,
//! so a device that merely listens there, without a certificate that is valid
//! for the name, is sent nothing; and the person is told the host.

use saya_config::check_mcp_url;
use url::Url;

use crate::mcp::statement::reach;

fn here(url: &Url) -> bool {
    reach(url) == "this-computer"
}

/// Whether the server at `server` may name `named` as a place to sign in.
pub(super) fn may_name(server: &str, named: &str) -> bool {
    check_mcp_url(named).is_ok()
        && Url::parse(named).is_ok_and(|named| {
            !here(&named) || Url::parse(server).is_ok_and(|server| here(&server))
        })
}

/// A longer name is shown by its end, which says whose it is.
const MAX_HOST_CHARS: usize = 60;

/// One host as people read it. `url` writes a host in ASCII, so letters outside
/// a to z show as `xn--` and nothing in it can be invisible or change the
/// direction of the text.
#[derive(Debug, Clone)]
struct Host {
    name: String,
    port: Option<u16>,
    here: bool,
}

impl Host {
    fn of(url: &str) -> Option<Self> {
        let url = Url::parse(url).ok()?;
        Some(Self {
            name: url.host_str()?.trim_end_matches('.').to_owned(),
            port: url.port(),
            here: here(&url),
        })
    }

    /// This computer has several names.
    fn is(&self, other: &Self) -> bool {
        self.name == other.name || (self.here && other.here)
    }

    fn shown(&self) -> String {
        let port = self.port.map_or(String::new(), |port| format!(":{port}"));
        let length = self.name.chars().count();
        let mut shown = if length > MAX_HOST_CHARS {
            let end: String = self.name.chars().skip(length - MAX_HOST_CHARS).collect();
            format!("...{end}{port} (the end of a long name)")
        } else {
            format!("{}{port}", self.name)
        };
        if self.name.split('.').any(|label| label.starts_with("xn--")) {
            shown.push_str(" (written with letters that can look like others)");
        }
        shown
    }
}

/// The hosts one sign-in goes to.
#[derive(Debug, Clone)]
pub(crate) struct Places {
    server: Host,
    page: Host,
    answer: Host,
}

impl Places {
    /// Of the MCP server at `server`, whose sign-in page is `page`, where the
    /// person's sign-in is handed to `answer`.
    pub(super) fn of(server: &str, page: &str, answer: &str) -> Option<Self> {
        Some(Self {
            server: Host::of(server)?,
            page: Host::of(page)?,
            answer: Host::of(answer)?,
        })
    }

    /// Whether all of it stays at the server's own host.
    pub(crate) fn one_host(&self) -> bool {
        self.page.is(&self.server) && self.answer.is(&self.server)
    }

    /// The host of the page the browser opens.
    pub(crate) fn page(&self) -> String {
        self.page.shown()
    }

    /// The host the finished sign-in is handed to.
    pub(crate) fn answer(&self) -> String {
        self.answer.shown()
    }

    /// What the person is told, a line each, wherever they are asked.
    pub(crate) fn words(&self) -> Vec<String> {
        let shown = |host: &Host| {
            let own = if host.is(&self.server) {
                ", this server's own host"
            } else {
                ""
            };
            format!("{}{own}", host.shown())
        };
        let mut words = vec![format!("You sign in at: {}", shown(&self.page))];
        if !self.one_host() {
            words.push(format!(
                "Your sign-in is then handed to: {}",
                shown(&self.answer)
            ));
            words.push(
                "Many servers use another host for signing in. Go on if you expect these names."
                    .to_owned(),
            );
        }
        words
    }
}
