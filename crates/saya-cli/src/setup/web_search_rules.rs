//! The rules for setting up web search: what may be asked, whose key may go to
//! which address, what is said before it is saved, and the one test query.
//! Typed in and out; a surface only reads words and shows answers.

use std::sync::Arc;
use std::time::Duration;

use saya_agent::CancellationToken;
use saya_config::{
    ConfigFile, ConnectionsFile, KeyStore, MapSecretResolver, ResolutionInput, ResolvedWebSearch,
    SecretResolver, WebSearchBackend,
};
use saya_types::SecretRef;
use serde_json::{Value, json};

use super::user_web_search::{BRAVE_ENDPOINT, WebSearchChange, shown_endpoint};
use crate::config::layer_name::layer;
use crate::config::runtime::RuntimeConfig;

/// What a surface asks for, before any rule.
pub(crate) enum Wanted {
    Remove,
    Set {
        /// `searxng` or `brave`.
        provider: String,
        endpoint: Option<String>,
        key_name: Option<String>,
    },
}

/// What the person said yes to beyond the ordinary.
#[derive(Clone, Copy, Default)]
pub(crate) struct Chosen {
    /// A key that is not stored for web search.
    pub(crate) key: bool,
    /// Another address than the fixed-address service's own.
    pub(crate) endpoint: bool,
}

pub(crate) enum Refusal {
    /// The request itself cannot work.
    Invalid(&'static str),
    KeyNotOwn,
    EndpointNotFixed,
}

/// An address that can be stated whole: https with a host, and no user, query
/// or fragment, any of which may carry a credential.
fn endpoint(text: &str) -> Result<(), Refusal> {
    let https = Refusal::Invalid("endpoint must be an https URL");
    let Ok(url) = url::Url::parse(text) else {
        return Err(https);
    };
    if url.scheme() != "https" || url.host_str().is_none_or(str::is_empty) {
        return Err(https);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Refusal::Invalid("endpoint must not carry credentials"));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(Refusal::Invalid(
            "endpoint must not carry a query or fragment",
        ));
    }
    Ok(())
}

/// The change to write, if what was asked can work at all.
pub(crate) fn validated(wanted: Wanted) -> Result<WebSearchChange, Refusal> {
    let Wanted::Set {
        provider,
        endpoint: address,
        key_name,
    } = wanted
    else {
        return Ok(WebSearchChange::Remove);
    };
    let brave = match provider.as_str() {
        "brave" => true,
        "searxng" => false,
        _ => return Err(Refusal::Invalid("provider must be searxng or brave")),
    };
    if key_name.is_some() && !brave {
        return Err(Refusal::Invalid("searxng takes no key"));
    }
    if key_name
        .as_deref()
        .is_some_and(|name| saya_config::validate_new_key_name(name).is_err())
    {
        return Err(Refusal::Invalid(
            "keyName must be 1 to 64 characters of letters, digits, '_', '.' or '-'",
        ));
    }
    address.as_deref().map(endpoint).transpose()?;
    Ok(WebSearchChange::Set {
        brave,
        endpoint: address,
        key_name,
    })
}

/// The layer that decides the table, and whether it may be changed here: only
/// what the user's file (or nothing) states.
pub(crate) fn decided_by(runtime: &RuntimeConfig) -> (&'static str, bool) {
    let layers: Vec<&str> = ["provider", "endpoint", "api_key"]
        .iter()
        .filter_map(|key| {
            let origin = runtime
                .resolved
                .provenance
                .get(&format!("web_search.{key}"));
            origin.map(|origin| layer(&origin.source))
        })
        .collect();
    let stronger = layers
        .iter()
        .find(|layer| !matches!(**layer, "default" | "user"));
    let first = layers.first().copied().unwrap_or("default");
    (stronger.copied().unwrap_or(first), stronger.is_none())
}

/// The backend a planned file would configure.
pub(crate) fn planned(content: &str) -> Result<ResolvedWebSearch, String> {
    let file = ConfigFile::from_toml(content).map_err(|error| error.to_string())?;
    saya_config::resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(file))
        .map(|resolved| resolved.web_search)
        .map_err(|error| error.to_string())
}

fn own_key(reference: &SecretRef) -> bool {
    matches!(reference, SecretRef::Keyring { keyring }
        if keyring.strip_prefix("web_search.").is_some_and(|rest| !rest.is_empty()))
}

fn fixed_address(address: &str) -> bool {
    url::Url::parse(address).ok() == url::Url::parse(BRAVE_ENDPOINT).ok()
}

/// Whether the settings as they would end up send a key only where the person
/// chose. Judged on the result, so a saved key or address counts too.
pub(crate) fn permitted(after: &ResolvedWebSearch, chosen: Chosen) -> Result<(), Refusal> {
    let Some(backend @ WebSearchBackend::Brave { api_key, .. }) = &after.backend else {
        return Ok(());
    };
    if !own_key(api_key) && !chosen.key {
        return Err(Refusal::KeyNotOwn);
    }
    if !fixed_address(backend.endpoint()) && !chosen.endpoint {
        return Err(Refusal::EndpointNotFixed);
    }
    Ok(())
}

/// What is said about a backend: where the query goes, how far that reaches,
/// and which key goes with it. The key is named; its value goes nowhere.
pub(crate) fn stated(search: &ResolvedWebSearch, resolver: &dyn SecretResolver) -> Option<Value> {
    let backend = search.backend.as_ref()?;
    let url = url::Url::parse(backend.endpoint()).ok();
    let host = url.as_ref().and_then(|url| {
        let host = url.host_str()?;
        Some(
            url.port()
                .map_or_else(|| host.to_owned(), |port| format!("{host}:{port}")),
        )
    });
    let mut row = json!({
        "provider": backend.name(),
        "endpoint": shown_endpoint(backend.endpoint()),
        "host": host,
        "reach": url.as_ref().map(crate::mcp::statement::reach),
    });
    if let Some(reference) = backend.credential() {
        let (kind, name) = match reference {
            SecretRef::Env { env } => ("env", Some(env)),
            SecretRef::Keyring { keyring } => ("keyring", Some(keyring)),
            SecretRef::File { .. } => ("file", None),
        };
        row["key"] = json!({
            "kind": kind,
            "ownKey": own_key(reference),
            "resolves": resolver.resolve(reference).is_ok(),
        });
        if let Some(name) = name {
            row["key"]["name"] = json!(crate::render::one_line(name));
        }
    }
    Some(row)
}

/// One query of the planned backend, or of the configured one. May block on the
/// key store: run it off a session's thread.
pub(crate) async fn test(
    runtime: Result<RuntimeConfig, String>,
    content: Option<String>,
    keys: Arc<dyn KeyStore>,
    limit: Duration,
) -> Result<u64, String> {
    let runtime = runtime?;
    let resolved = match content {
        Some(content) => planned(&content)?,
        None => runtime.resolved.web_search.clone(),
    };
    let resolver = MapSecretResolver::new(runtime.secret_values.clone()).with_key_store(keys);
    let egress = crate::agent::tools::web::egress(&resolved, Arc::new(resolver))
        .ok_or("the network client could not be started")?;
    let asked = crate::agent::tools::web::probe(&egress, CancellationToken::new());
    tokio::time::timeout(limit, asked)
        .await
        .map_err(|_| "the search service did not answer in time".to_owned())?
}
