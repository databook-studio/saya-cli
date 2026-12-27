//! The loopback listener that catches the browser's redirect.
//!
//! It binds `127.0.0.1` on a port the OS picks, so it is unreachable from
//! another machine and unguessable by another local program until the
//! redirect URI is printed. Whatever connects is untrusted input:
//!
//! - one bounded request head is read per connection, under a short deadline,
//!   so a client that stalls or streams cannot hold the login;
//! - the `Host` header must be the listener's own address, which refuses a
//!   DNS-rebinding page that reaches the port under another name;
//! - anything but `GET /callback` gets a `404` and the wait goes on;
//! - on `/callback`, the `state` must match exactly or the login **ends** — an
//!   answer for some other login is never accepted and never retried;
//! - an `iss` (RFC 9207) must be the authorization server this login asked, and
//!   must be there where that server says it always is;
//! - nothing the client sent is echoed back.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use url::Url;

use super::AuthError;

const MAX_HEAD_BYTES: usize = 8 * 1024;
const READ_DEADLINE: Duration = Duration::from_secs(5);
const PATH: &str = "/callback";

/// What the answer to one login has to carry.
pub(super) struct Expected<'a> {
    pub(super) state: &'a str,
    pub(super) issuer: &'a str,
    /// Whether that server says that its answers name it.
    pub(super) names_itself: bool,
}

pub(super) struct Listener {
    listener: TcpListener,
    port: u16,
}

impl Listener {
    pub(super) async fn bind() -> Result<Self, String> {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|_| "could not open a loopback port to receive the sign-in".to_owned())?;
        let port = listener
            .local_addr()
            .map_err(|_| "could not read the loopback port".to_owned())?
            .port();
        Ok(Self { listener, port })
    }

    pub(super) fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}{PATH}", self.port)
    }

    /// Waits for the redirect and returns the authorization code.
    pub(super) async fn wait(
        self,
        expected: &Expected<'_>,
        limit: Duration,
    ) -> Result<String, AuthError> {
        let deadline = tokio::time::Instant::now() + limit;
        loop {
            let accepted = tokio::time::timeout_at(deadline, self.listener.accept())
                .await
                .map_err(|_| AuthError::TimedOut)?;
            let Ok((stream, _)) = accepted else {
                continue;
            };
            match self.serve(stream, expected).await {
                Outcome::Code(code) => return Ok(code),
                Outcome::Fail(reason) => return Err(AuthError::Protocol(reason)),
                Outcome::Ignore => {}
            }
        }
    }

    async fn serve(&self, mut stream: TcpStream, expected: &Expected<'_>) -> Outcome {
        let Ok(Some(head)) = tokio::time::timeout(READ_DEADLINE, read_head(&mut stream))
            .await
            .unwrap_or(Ok(None))
        else {
            return Outcome::Ignore;
        };
        let (outcome, status, message) = self.judge(&head, expected);
        let body = format!("{message}\n");
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\n\
             Content-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes()).await;
        let _ = stream.shutdown().await;
        outcome
    }

    fn judge(&self, head: &str, expected: &Expected<'_>) -> (Outcome, &'static str, &'static str) {
        let mut lines = head.split("\r\n");
        let request = lines.next().unwrap_or_default();
        let mut parts = request.split(' ');
        let (method, target) = (parts.next(), parts.next());
        let host = lines
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("host").then(|| value.trim())
            })
            .unwrap_or_default();
        let own = [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
        ];
        if !own.iter().any(|name| name == host) {
            return (Outcome::Ignore, "400 Bad Request", "Unexpected host.");
        }
        let Some(target) = target.filter(|_| method == Some("GET")) else {
            return (Outcome::Ignore, "405 Method Not Allowed", "Not found.");
        };
        let Ok(url) = Url::parse(&format!("http://127.0.0.1{target}")) else {
            return (Outcome::Ignore, "400 Bad Request", "Not found.");
        };
        if url.path() != PATH {
            return (Outcome::Ignore, "404 Not Found", "Not found.");
        }
        let param = |name: &str| {
            url.query_pairs()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.into_owned())
        };
        if !param("state").is_some_and(|got| same(got.as_bytes(), expected.state.as_bytes())) {
            return (
                Outcome::Fail(
                    "the sign-in answered for a different request (state mismatch)".to_owned(),
                ),
                "400 Bad Request",
                "SAYA refused this sign-in: the request did not match. Run the login again.",
            );
        }
        if !answered_by(&url, expected) {
            return (
                Outcome::Fail(
                    "the sign-in was answered by another authorization server than the one \
                     asked (issuer mismatch)"
                        .to_owned(),
                ),
                "400 Bad Request",
                "SAYA refused this sign-in: another server answered it.",
            );
        }
        if let Some(error) = param("error") {
            let code: String = error
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .take(64)
                .collect();
            return (
                Outcome::Fail(format!(
                    "the authorization server refused the sign-in ({code})"
                )),
                "200 OK",
                "Sign-in was not completed. You can close this tab.",
            );
        }
        match param("code").filter(|code| !code.is_empty() && code.len() <= 4096) {
            Some(code) => (
                Outcome::Code(code),
                "200 OK",
                "SAYA is signed in. You can close this tab.",
            ),
            None => (
                Outcome::Fail("the sign-in answered with no authorization code".to_owned()),
                "400 Bad Request",
                "SAYA got no authorization code.",
            ),
        }
    }
}

/// Whether every `iss` of the answer names the expected issuer, a closing `/`
/// aside as in its metadata.
fn answered_by(answer: &Url, expected: &Expected<'_>) -> bool {
    let mut named = answer.query_pairs().filter(|(key, _)| key == "iss");
    let issuer = expected.issuer.trim_end_matches('/');
    match named.next() {
        None => !expected.names_itself,
        Some(first) => std::iter::once(first)
            .chain(named)
            .all(|(_, value)| value.trim_end_matches('/') == issuer),
    }
}

enum Outcome {
    Code(String),
    Fail(String),
    Ignore,
}

/// The request head, up to the blank line, or `None` where the client closed
/// or overran the bound.
async fn read_head(stream: &mut TcpStream) -> std::io::Result<Option<String>> {
    let mut head = Vec::new();
    let mut chunk = [0u8; 1024];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        let read = stream.read(&mut chunk).await?;
        if read == 0 || head.len() + read > MAX_HEAD_BYTES {
            return Ok(None);
        }
        head.extend_from_slice(&chunk[..read]);
    }
    Ok(String::from_utf8(head).ok())
}

/// Equality that does not stop at the first difference.
fn same(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0u8, |acc, (l, r)| acc | (l ^ r))
            == 0
}
