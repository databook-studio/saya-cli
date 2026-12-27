//! A resource server and its authorization server on one loopback port, and a
//! scripted browser to sign in with.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;

use crate::mcp::client::remote::tests::fake::{Recorded, Reply};
use crate::mcp::client::remote::tests::harness::FakeMcp;
use crate::mcp::oauth::open::Opener;

/// The tokens an endpoint hands out: access, refresh, `expires_in`.
pub(crate) type Grant = (String, Option<String>, u64);

/// The form fields of each token-endpoint request, in order.
pub(crate) type Forms = Vec<Vec<(String, String)>>;

/// The start of a path, and what answers it.
pub(crate) type Instead = (&'static str, fn() -> Reply);

#[derive(Clone)]
pub(crate) struct FakeAuth {
    pub(crate) mcp: FakeMcp,
    /// `resource` in the protected-resource document, when it should lie.
    pub(crate) prm_resource: Option<String>,
    pub(crate) no_prm: bool,
    pub(crate) issuer: Option<String>,
    pub(crate) token_endpoint: Option<String>,
    pub(crate) authorization_endpoint: Option<String>,
    pub(crate) registration_endpoint: Option<String>,
    /// The authorization server the resource names, when it is not its own.
    pub(crate) authorization_server: Option<String>,
    pub(crate) s256: bool,
    /// `token_endpoint_auth_methods_supported`, when the metadata states it.
    pub(crate) auth_methods: Option<Vec<&'static str>>,
    pub(crate) registration: bool,
    pub(crate) first_grant: Grant,
    pub(crate) refresh_grant: Grant,
    pub(crate) refuse_refresh: bool,
    pub(crate) challenge: Arc<Mutex<Option<String>>>,
    pub(crate) token_forms: Arc<Mutex<Forms>>,
    /// The `Authorization` header of each token-endpoint request, in order.
    pub(crate) token_auth: Arc<Mutex<Vec<Option<String>>>>,
    /// A path (by its start) answered with this instead: a hang, a flood.
    pub(crate) instead: Option<Instead>,
}

impl FakeAuth {
    pub(crate) fn new() -> Self {
        Self {
            mcp: FakeMcp::new(),
            prm_resource: None,
            no_prm: false,
            issuer: None,
            token_endpoint: None,
            authorization_endpoint: None,
            registration_endpoint: None,
            authorization_server: None,
            s256: true,
            auth_methods: None,
            registration: true,
            first_grant: ("at-1".into(), Some("rt-1".into()), 3600),
            refresh_grant: ("at-2".into(), Some("rt-2".into()), 3600),
            refuse_refresh: false,
            challenge: Arc::new(Mutex::new(None)),
            token_forms: Arc::new(Mutex::new(Vec::new())),
            token_auth: Arc::new(Mutex::new(Vec::new())),
            instead: None,
        }
    }

    pub(crate) fn token_calls(&self) -> Forms {
        self.token_forms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub(crate) fn token_authorizations(&self) -> Vec<Option<String>> {
        self.token_auth
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub(crate) fn reply(&self, request: &Recorded) -> Reply {
        if let Some((path, reply)) = self.instead
            && request.path.starts_with(path)
        {
            return reply();
        }
        let origin = format!("http://{}", request.header("host").unwrap_or("127.0.0.1"));
        match (request.method.as_str(), request.path.as_str()) {
            ("GET", path) if path.starts_with("/.well-known/oauth-protected-resource") => {
                if self.no_prm {
                    return Reply::status(404);
                }
                Reply::json(
                    200,
                    &json!({
                        "resource": self.prm_resource.clone().unwrap_or_else(|| format!("{origin}/mcp")),
                        "authorization_servers": [
                            self.authorization_server.clone().unwrap_or_else(|| origin.clone())
                        ],
                    }),
                )
            }
            ("GET", "/.well-known/oauth-authorization-server") => {
                let mut document = json!({
                    "issuer": self.issuer.clone().unwrap_or_else(|| origin.clone()),
                    "authorization_endpoint": self
                        .authorization_endpoint
                        .clone()
                        .unwrap_or_else(|| format!("{origin}/authorize")),
                    "token_endpoint": self.token_endpoint.clone().unwrap_or_else(|| format!("{origin}/token")),
                    "grant_types_supported": ["authorization_code", "refresh_token"],
                });
                if self.registration {
                    document["registration_endpoint"] = json!(
                        self.registration_endpoint
                            .clone()
                            .unwrap_or_else(|| format!("{origin}/register"))
                    );
                }
                if let Some(methods) = &self.auth_methods {
                    document["token_endpoint_auth_methods_supported"] = json!(methods);
                }
                document["code_challenge_methods_supported"] = json!(if self.s256 {
                    vec!["S256"]
                } else {
                    vec!["plain"]
                });
                Reply::json(200, &document)
            }
            ("POST", "/register") => {
                let body = request.json();
                if body["token_endpoint_auth_method"] != "none"
                    || body["redirect_uris"][0]
                        .as_str()
                        .is_none_or(|u| !u.starts_with("http://127.0.0.1:"))
                {
                    return Reply::status(400);
                }
                Reply::json(201, &json!({ "client_id": "client-abc" }))
            }
            ("POST", "/token") => self.token(request),
            _ => {
                let mut reply = self.mcp.reply(request);
                if reply.status == 401 {
                    reply = reply.with(
                        "WWW-Authenticate",
                        &format!(
                            "Bearer resource_metadata=\"{origin}/.well-known/oauth-protected-resource\""
                        ),
                    );
                }
                reply
            }
        }
    }

    fn token(&self, request: &Recorded) -> Reply {
        let form = request.form();
        self.token_auth
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.header("authorization").map(str::to_owned));
        self.token_forms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(form.clone());
        let field = |name: &str| {
            form.iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        let grant = match field("grant_type") {
            Some("authorization_code") => {
                let expected = self
                    .challenge
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .clone();
                let proof = field("code_verifier")
                    .map(|verifier| URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())));
                if field("code") != Some("the-code") || proof != expected || expected.is_none() {
                    return Reply::json(400, &json!({ "error": "invalid_grant" }));
                }
                self.first_grant.clone()
            }
            Some("refresh_token") => {
                if self.refuse_refresh {
                    return Reply::json(400, &json!({ "error": "invalid_grant" }));
                }
                self.refresh_grant.clone()
            }
            _ => return Reply::json(400, &json!({ "error": "unsupported_grant_type" })),
        };
        let mut body = json!({
            "access_token": grant.0,
            "token_type": "Bearer",
            "expires_in": grant.2,
        });
        if let Some(refresh) = grant.1 {
            body["refresh_token"] = Value::String(refresh);
        }
        Reply::json(200, &body)
    }
}

/// What the scripted browser does with the authorization URL.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Browser {
    Approve,
    /// Approves, and the answer names this `iss`.
    ApproveAs(&'static str),
    WrongState,
    Deny,
    Nothing,
}

#[derive(Clone)]
pub(crate) struct ScriptedBrowser {
    pub(crate) behaviour: Browser,
    pub(crate) opened: Arc<Mutex<Option<Url>>>,
    pub(crate) challenge: Arc<Mutex<Option<String>>>,
}

impl ScriptedBrowser {
    pub(crate) fn new(behaviour: Browser, auth: &FakeAuth) -> Self {
        Self {
            behaviour,
            opened: Arc::new(Mutex::new(None)),
            challenge: Arc::clone(&auth.challenge),
        }
    }

    pub(crate) fn url(&self) -> Option<Url> {
        self.opened
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

/// One query value of `url`.
pub(crate) fn param(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

impl Opener for ScriptedBrowser {
    fn open(&self, url: &str) -> Result<(), String> {
        let parsed = Url::parse(url).map_err(|_| "bad url".to_owned())?;
        *self.challenge.lock().unwrap_or_else(|p| p.into_inner()) =
            param(&parsed, "code_challenge");
        *self.opened.lock().unwrap_or_else(|p| p.into_inner()) = Some(parsed.clone());
        let redirect = Url::parse(&param(&parsed, "redirect_uri").ok_or("no redirect")?)
            .map_err(|_| "bad redirect".to_owned())?;
        let state = param(&parsed, "state").unwrap_or_default();
        let query = match self.behaviour {
            Browser::Approve => format!("code=the-code&state={state}"),
            Browser::ApproveAs(issuer) => format!("code=the-code&state={state}&iss={issuer}"),
            Browser::WrongState => "code=the-code&state=forged".to_owned(),
            Browser::Deny => format!("error=access_denied&state={state}"),
            Browser::Nothing => return Ok(()),
        };
        let port = redirect.port().ok_or("no port")?;
        std::thread::spawn(move || {
            get(
                port,
                &format!("/callback?{query}"),
                &format!("127.0.0.1:{port}"),
            );
        });
        Ok(())
    }
}

/// A raw blocking GET; returns the response text.
pub(crate) fn get(port: u16, target: &str, host: &str) -> String {
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) else {
        return String::new();
    };
    let _ = write!(
        stream,
        "GET {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    );
    let mut text = String::new();
    let _ = stream.read_to_string(&mut text);
    text
}
