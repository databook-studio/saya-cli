//! The job's one web egress: the wire every coding surface's web tools run
//! over, and the search backend they may ask.
//!
//! Built once per job and shared by the root and every helper, for the same
//! reason `web_fetch` has always been: a fetch is the same read whoever makes
//! it, and a search is the same query. What differs per surface is the
//! *consent line* — who is asking — and that is the prompt, composed at the
//! surface, not the egress.
//!
//! The search backend is optional and stays optional: [`WebEgress::search`] is
//! `None` for the ordinary case — no `[web_search]` was configured — and
//! [`super::WebTools::compose`] then composes no `web_search` tool at all.
//! Saya runs no search service of its own, so "unconfigured" is not a degraded
//! mode; it is the default.

use std::sync::Arc;

use saya_config::{ResolvedWebSearch, SecretResolver, WebSearchBackend};
use saya_harness::fetch::{
    FetchDestination, FetchLimits, FetchPolicy, FetchTransport, HttpFetchTool, ReqwestTransport,
};

/// The production egress: the session's own policy shape over the real wire,
/// with the configured search backend when the user stated one. `None` when
/// the wire cannot be built at all, in which case no surface advertises a web
/// tool.
pub(crate) fn egress(
    resolved: &ResolvedWebSearch,
    resolver: Arc<dyn SecretResolver>,
) -> Option<Arc<WebEgress>> {
    let transport = ReqwestTransport::new().ok()?;
    Some(Arc::new(WebEgress::new(
        Arc::new(transport),
        WebEgress::search_from(resolved, resolver),
    )))
}

/// A configured search backend, with the resolver its credential reference is
/// read from. The reference is resolved at call time
/// ([`super::search::WebSearchTool::call`]), so this holds a resolver rather
/// than a value: nothing here holds a secret, and nothing here logs one.
pub(crate) struct SearchBackend {
    pub(crate) backend: WebSearchBackend,
    pub(crate) resolver: Arc<dyn SecretResolver>,
}

/// The job's one web egress. Cheap to clone — the wire is shared, not copied.
#[derive(Clone)]
pub(crate) struct WebEgress {
    transport: Arc<dyn FetchTransport>,
    search: Option<Arc<SearchBackend>>,
    /// The destinations a page fetch is limited to, when the job stated any.
    /// Empty is the session shape: any https host, each put to the operator.
    fetch_scope: Arc<[FetchDestination]>,
}

impl WebEgress {
    /// The egress over `transport`, with `search` when a backend was
    /// configured. The transport is the caller's: the job passes the
    /// production wire, a test passes its own.
    pub(crate) fn new(transport: Arc<dyn FetchTransport>, search: Option<SearchBackend>) -> Self {
        Self {
            transport,
            search: search.map(Arc::new),
            fetch_scope: Arc::from([]),
        }
    }

    /// This egress with its page fetches limited to `destinations`. An empty
    /// list leaves the egress as it was; the search lane is never narrowed,
    /// because its one destination is the configured backend.
    pub(crate) fn with_fetch_scope(mut self, destinations: Vec<FetchDestination>) -> Self {
        self.fetch_scope = destinations.into();
        self
    }

    /// Whether page fetches are limited to stated destinations. The statement
    /// is the approval for those hosts, so no per-call ask follows it.
    pub(crate) fn fetch_scoped(&self) -> bool {
        !self.fetch_scope.is_empty()
    }

    /// The configured search backend, or `None` where the user configured
    /// none — which is what leaves `web_search` unadvertised everywhere.
    pub(crate) fn search(&self) -> Option<Arc<SearchBackend>> {
        self.search.clone()
    }

    /// The configured search backend read from resolved configuration and the
    /// run's own secrets, or `None` where the user configured none. The one
    /// place the two are joined, so every surface sees the same backend.
    pub(crate) fn search_from(
        resolved: &ResolvedWebSearch,
        resolver: Arc<dyn SecretResolver>,
    ) -> Option<SearchBackend> {
        let backend = resolved.backend.clone()?;
        Some(SearchBackend { backend, resolver })
    }

    /// The page reader's client: [`Self::client`] over the stated
    /// destinations, which the policy enforces on the first hop and on every
    /// redirect. Without a stated scope it is the session shape.
    pub(crate) fn fetch_client(&self, limits: FetchLimits) -> Arc<HttpFetchTool> {
        if self.fetch_scope.is_empty() {
            return self.client(limits);
        }
        Arc::new(HttpFetchTool::new(
            FetchPolicy::new(self.fetch_scope.iter().cloned()),
            Arc::clone(&self.transport),
            limits,
        ))
    }

    /// A fetch client over this egress's wire, under `limits`. The session's
    /// own policy shape (HTTPS only, the refused ranges still refused), so
    /// every client built here — the page reader's and the search lane's —
    /// judges a URL the same way.
    pub(crate) fn client(&self, limits: FetchLimits) -> Arc<HttpFetchTool> {
        Arc::new(HttpFetchTool::new(
            FetchPolicy::session(),
            Arc::clone(&self.transport),
            limits,
        ))
    }
}
