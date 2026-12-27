//! One login in two steps: looking up where to sign in ([`look_up`]), and the
//! sign-in there ([`run_login`]): registration, the browser, the code exchange,
//! and the store. Between them the person is told where it goes; the second
//! uses what the first found and asks no one again. The loopback port is bound
//! before the client is registered (the registration names the exact redirect),
//! and nothing is stored until the exchange has produced a token.

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use saya_config::{KeyStore, McpTransport, RemoteMcpServer, ResolvedMcpServer, SecretResolver};
use url::Url;

use super::addresses::Places;
use super::attempt::Attempt;
use super::callback::{Expected, Listener};
use super::discovery::{self, AuthServer};
use super::open::Opener;
use super::pkce::{METHOD, Pkce};
use super::store::{Registration, TokenAuth, TokenStore};
use super::{AuthError, http, random, register, token};

/// What a login is handed: where tokens go, how a browser is opened, how long
/// the user has, and what may end it.
pub(crate) struct LoginContext<'a> {
    pub(crate) resolver: &'a dyn SecretResolver,
    pub(crate) opener: &'a dyn Opener,
    pub(crate) wait: Duration,
    pub(crate) attempt: &'a Attempt,
    /// Whether the configuration, read again, still has this very server.
    pub(crate) still: &'a dyn Fn(&ResolvedMcpServer) -> bool,
}

/// Where one server signs people in, as it was found once.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    server: ResolvedMcpServer,
    auth: AuthServer,
    token_auth: TokenAuth,
    places: Places,
}

impl Found {
    /// The server this was found for, as configured then.
    pub(crate) fn server(&self) -> &ResolvedMcpServer {
        &self.server
    }

    pub(crate) fn places(&self) -> &Places {
        &self.places
    }
}

/// What `server` states of a remote one.
pub(super) fn remote(server: &ResolvedMcpServer) -> Result<&RemoteMcpServer, AuthError> {
    match server.transport() {
        McpTransport::Remote(remote) => Ok(remote),
        McpTransport::Stdio(_) => Err(AuthError::Protocol(
            "the server runs a local program".to_owned(),
        )),
    }
}

/// The client for a server's sign-in requests.
fn client_for(resource: &str) -> Result<reqwest::Client, AuthError> {
    http::client(Url::parse(resource).is_ok_and(|url| http::is_loopback(&url)))
}

/// Finds out where `server` signs people in, and whether SAYA can. Nothing is
/// registered or opened.
pub(super) async fn look_up(server: &ResolvedMcpServer) -> Result<Found, AuthError> {
    let stated = remote(server)?;
    let resource = stated.url();
    refuse_query(resource)?;
    let auth = discovery::discover(&client_for(resource)?, resource).await?;
    let has_secret = stated.oauth_client_secret().is_some();
    let token_auth = choose_token_auth(auth.auth_methods.as_deref(), has_secret)?;
    if stated.oauth_client_id().is_none() && auth.registration_endpoint.is_none() {
        return Err(AuthError::NoClient);
    }
    let (page, answer) = (&auth.authorization_endpoint, &auth.token_endpoint);
    let places = Places::of(resource, page, answer)
        .ok_or_else(|| AuthError::Protocol("an address names no host".to_owned()))?;
    Ok(Found {
        server: server.clone(),
        auth,
        token_auth,
        places,
    })
}

/// Signs in where `found` says and stores the tokens. Progress goes to `out`;
/// no token, code, verifier or `state` ever does, but in the address itself.
pub(super) async fn run_login(
    found: Found,
    client_secret: Option<String>,
    context: &LoginContext<'_>,
    out: &mut dyn Write,
) -> Result<(), AuthError> {
    let server = remote(&found.server)?;
    let (name, resource, auth) = (found.server.name(), server.url(), &found.auth);
    let client = client_for(resource)?;
    let listener = Listener::bind().await.map_err(AuthError::Network)?;
    let redirect_uri = listener.redirect_uri();
    let client_id = match server.oauth_client_id() {
        Some(id) => id.to_owned(),
        None => {
            let endpoint = auth.registration_endpoint.as_deref();
            let endpoint = endpoint.ok_or(AuthError::NoClient)?;
            register::register(&client, endpoint, &redirect_uri).await?
        }
    };

    let pkce = Pkce::generate().map_err(AuthError::Protocol)?;
    let state = random::token(24).map_err(AuthError::Protocol)?;
    let url = authorization_url(auth, &client_id, &redirect_uri, &pkce, &state, resource)?;

    if !context.attempt.opens(&url) {
        return Err(AuthError::Stopped);
    }
    let _ = writeln!(out, "Sign in to {name} in your browser:\n{url}");
    if context.opener.open(&url).is_err() {
        let _ = writeln!(
            out,
            "(SAYA could not open a browser; open the address above.)"
        );
    }
    let _ = out.flush();

    let expected = Expected {
        state: &state,
        issuer: &auth.issuer,
        names_itself: auth.names_itself,
    };
    let code = listener.wait(&expected, context.wait).await?;
    let registration = Registration {
        resource: resource.to_owned(),
        client_id,
        token_endpoint: auth.token_endpoint.clone(),
        token_auth: found.token_auth,
    };
    let tokens = token::exchange_code(
        &client,
        &registration,
        client_secret.as_deref(),
        &code,
        pkce.verifier(),
        &redirect_uri,
    )
    .await?;
    if !context.attempt.keeps() {
        return Err(AuthError::Stopped);
    }
    // Read again in the store's turn: whoever removes a server writes the
    // configuration first and forgets its sign-in after, in a turn of its own.
    let wanted = || (context.still)(&found.server);
    TokenStore::new(context.resolver.key_store(), name).save(&registration, &tokens, &wanted)?;
    let _ = writeln!(out, "Signed in to {name}.");
    Ok(())
}

/// How the client authenticates at the token endpoint, from the methods the
/// server's metadata lists (RFC 8414). No secret means a public client and
/// nothing is sent. With one, HTTP Basic wins when it is listed or when the
/// metadata says nothing (the RFC default); the request body is used when only
/// that is listed; anything else cannot be done with a client secret, so
/// sign-in stops before the browser opens.
fn choose_token_auth(methods: Option<&[String]>, has_secret: bool) -> Result<TokenAuth, AuthError> {
    if !has_secret {
        return Ok(TokenAuth::None);
    }
    let Some(methods) = methods else {
        return Ok(TokenAuth::Basic);
    };
    let lists = |wanted: &str| methods.iter().any(|method| method == wanted);
    if lists("client_secret_basic") {
        Ok(TokenAuth::Basic)
    } else if lists("client_secret_post") {
        Ok(TokenAuth::Post)
    } else {
        Err(AuthError::Protocol(
            "the authorization server accepts neither client_secret_basic nor \
             client_secret_post, the only ways SAYA can send a client secret"
                .to_owned(),
        ))
    }
}

/// The configured client secret's value, resolved now and held in memory only.
/// The message names the setting, never the reference or a value.
pub(crate) fn resolve_client_secret(
    name: &str,
    server: &RemoteMcpServer,
    resolver: &dyn SecretResolver,
) -> Result<Option<String>, AuthError> {
    let Some(reference) = server.oauth_client_secret() else {
        return Ok(None);
    };
    resolver
        .resolve(reference)
        .map(|secret| Some(secret.expose().to_owned()))
        .map_err(|_| {
            AuthError::Protocol(format!(
                "mcp_servers.{name}.oauth_client_secret could not be resolved"
            ))
        })
}

/// The URL becomes the OAuth `resource` and goes to the authorization server,
/// which may be another origin: a query (possibly a credential) never does.
/// Config validation refuses this first; this is the second line. The message
/// never repeats the query.
pub(super) fn refuse_query(resource: &str) -> Result<(), AuthError> {
    if Url::parse(resource).is_ok_and(|url| url.query().is_some()) {
        return Err(AuthError::Protocol(
            "the server URL carries a query; sign-in needs a URL without one: put secrets in \
             `headers`"
                .to_owned(),
        ));
    }
    Ok(())
}

/// Removes `name`'s stored sign-in. Returns whether there was one.
pub(crate) fn logout(name: &str, keys: Arc<dyn KeyStore>) -> Result<bool, AuthError> {
    TokenStore::new(keys, name).delete()
}

fn authorization_url(
    auth: &AuthServer,
    client_id: &str,
    redirect_uri: &str,
    pkce: &Pkce,
    state: &str,
    resource: &str,
) -> Result<String, AuthError> {
    let mut url = Url::parse(&auth.authorization_endpoint)
        .map_err(|_| AuthError::Protocol("the authorization endpoint is not a URL".to_owned()))?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("code_challenge", pkce.challenge())
        .append_pair("code_challenge_method", METHOD)
        .append_pair("state", state)
        .append_pair("resource", resource);
    Ok(url.into())
}
