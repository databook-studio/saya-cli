//! The state the SQL tools read and write, and how a `DatabaseTools` is built
//! over it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use saya_store::SqliteStateStore;

use super::{CaptureHook, ObservationLog, OverrideLog};
use crate::agent::tools::database_tools::DatabaseTools;
use crate::connection::ConnectionRegistry;
use crate::contracts::RecallReceipt;
use crate::local_metrics::LocalMetrics;

/// What the SQL tools need that the workspace tools do not.
pub(in crate::agent::tools) struct SqlParts {
    // `pub(in crate::agent::tools)` so the sibling `knowledge` module (also a
    // child of `agent::tools`) can resolve a connection and read the
    // privacy/store flags without re-deriving provider policy. Shared (`Arc`)
    // so a run's recall source reads the same connections the tools query:
    // recall selects against the profile identities of the registry the run
    // actually runs on.
    pub(in crate::agent::tools) registry: Arc<ConnectionRegistry>,
    pub(in crate::agent::tools) max_rows: usize,
    pub(in crate::agent::tools) allow_query_data: bool,
    pub(in crate::agent::tools) state_db: Option<SqliteStateStore>,
    pub(in crate::agent::tools) max_concurrent_fan_out_queries: usize,
    pub(in crate::agent::tools) fan_out_query_timeout: Duration,
    /// Request-scoped observation collector. `None` leaves behaviour identical
    /// to before Phase 3b-2; recording is a no-op when absent (spec §4). An
    /// `Arc` lets the application operation that creates the log keep a handle
    /// to drain it after the turn while the tools hold their own reference.
    pub(in crate::agent::tools) observations: Option<Arc<ObservationLog>>,
    /// Request-scoped local metrics collector for the turn's question scope.
    /// `None` — every construction that has not called [`Self::with_metrics`]
    /// — leaves behaviour identical: the operation owner records no phase
    /// samples.
    pub(in crate::agent::tools) metrics: Option<Arc<LocalMetrics>>,
    /// The turn's recall receipt, shared with the override detector. `None` in
    /// tests that drive the executor without a receipt; an absent receipt means
    /// no detection — never a guess. A cell because the plugin holds its chat
    /// toolset behind an `Arc` and installs the turn's receipt on exactly those
    /// tools once recall has run.
    pub(in crate::agent::tools) recall_receipt: Mutex<Option<Arc<RecallReceipt>>>,
    /// Request-scoped log of override findings, drained by the runtime to emit
    /// one `KnowledgeOverridden` event. `None` in tests; an absent log
    /// means no event, never a side effect.
    pub(in crate::agent::tools) override_log: Option<Arc<OverrideLog>>,
    /// The TUI's capture hook: after one successful single-connection
    /// `bounded_sql_query` it receives the typed result the model saw (or the
    /// over-budget refusal), before the tool's result returns to the loop.
    /// Empty — every headless path — leaves behaviour identical: no hook, no
    /// capture, no message. A cell rather than a plain field because the
    /// plugin holds its chat toolset behind an `Arc` and installs the run's
    /// hook on exactly those tools.
    pub(in crate::agent::tools) capture_hook: Mutex<Option<CaptureHook>>,
    /// A host's hook for structured SQL events (`saya acp`'s `sqlEvents`):
    /// told when a `bounded_sql_query` starts and how it ends. Empty — every
    /// surface but a host that opted in — builds no event and sends nothing.
    /// A cell for the same reason as the capture hook.
    pub(in crate::agent::tools) sql_events: Mutex<Option<super::SqlEventHook>>,
}

impl SqlParts {
    const MAX_CONCURRENT_FAN_OUT_QUERIES: usize = 4;

    /// The wall-clock ceiling one fan-out query runs under (`fan_out.rs`
    /// wraps every per-database query in it, narrowing the connector's own
    /// configured timeout). `pub(crate)` so the approval prompt states the
    /// same figure the fan-out applies — the prompt's number and the
    /// enforcement are the same constant by construction.
    const FAN_OUT_QUERY_TIMEOUT: Duration = Duration::from_secs(30);

    /// What every constructor without a database starts from: no connection.
    pub(in crate::agent::tools) fn bare() -> Self {
        Self::with_registry(ConnectionRegistry::new("none"), 0, false, None, None)
    }

    /// The parts over a registry, with the observation log the learning setup
    /// derived (`None` for `learning = off`).
    pub(super) fn with_registry(
        registry: ConnectionRegistry,
        max_rows: usize,
        allow_query_data: bool,
        state_db: Option<SqliteStateStore>,
        observations: Option<Arc<ObservationLog>>,
    ) -> Self {
        Self {
            registry: Arc::new(registry),
            max_rows,
            allow_query_data,
            state_db,
            max_concurrent_fan_out_queries: Self::MAX_CONCURRENT_FAN_OUT_QUERIES,
            fan_out_query_timeout: Self::FAN_OUT_QUERY_TIMEOUT,
            observations,
            metrics: None,
            recall_receipt: Mutex::new(None),
            override_log: None,
            capture_hook: Mutex::new(None),
            sql_events: Mutex::new(None),
        }
    }
}

impl DatabaseTools {
    /// Production construction with a learning-derived observation log attached.
    /// `observations` is `None` for `learning = off` (no collector exists); `Some`
    /// for `assisted`, so the runtime can drain it after the turn for extraction.
    pub(crate) fn with_learning(
        registry: ConnectionRegistry,
        max_rows: usize,
        allow_query_data: bool,
        state_db: Option<SqliteStateStore>,
        observations: Option<Arc<ObservationLog>>,
    ) -> Self {
        Self::assemble(
            SqlParts::with_registry(registry, max_rows, allow_query_data, state_db, observations),
            None,
        )
    }

    /// Returns a reference to the active connection registry.
    pub(crate) fn registry(&self) -> &ConnectionRegistry {
        &self.sql.registry
    }

    /// The same registry as a shared handle: what a run's recall source holds so
    /// it selects against the connections the tools query.
    pub(crate) fn registry_handle(&self) -> Arc<ConnectionRegistry> {
        Arc::clone(&self.sql.registry)
    }

    /// Returns a reference to the optional state database.
    pub(crate) fn state_db(&self) -> Option<&SqliteStateStore> {
        self.sql.state_db.as_ref()
    }

    /// Installs the run's capture hook on a toolset that is already shared.
    /// The plugin owns the chat surface's tools behind an `Arc`, so it cannot
    /// rebuild them to attach a hook; this cell is that attachment point.
    /// Nothing else on the tools changes, so a plugin given no hook leaves
    /// them exactly as built.
    pub(crate) fn set_capture_hook(&self, capture_hook: CaptureHook) {
        let mut slot = match self.sql.capture_hook.lock() {
            Ok(slot) => slot,
            // A poisoned lock still holds the slot: the hook is a plain value,
            // so write it rather than lose it to an unrelated panic.
            Err(poisoned) => poisoned.into_inner(),
        };
        *slot = Some(capture_hook);
    }
}

#[cfg(test)]
impl DatabaseTools {
    /// Creates database tools with a single optional primary connection for testing.
    pub(crate) fn new(
        connector: Option<Box<dyn saya_connectors::DatabaseConnector>>,
        max_rows: usize,
        allow_query_data: bool,
    ) -> Self {
        use crate::connection::ConnectionEntry;

        let mut registry = ConnectionRegistry::new("primary");
        if let Some(c) = connector {
            let dialect = c.dialect();
            registry.insert(
                "primary",
                ConnectionEntry {
                    connector: c,
                    dialect,
                    profile_id: None,
                },
            );
        }
        Self::with_registry(registry, max_rows, allow_query_data, None)
    }

    /// Creates database tools configured with a connection registry, with no
    /// observation log attached. Used by tests that drive tools without a
    /// learning setup; the production path uses [`Self::with_learning`].
    pub(crate) fn with_registry(
        registry: ConnectionRegistry,
        max_rows: usize,
        allow_query_data: bool,
        state_db: Option<SqliteStateStore>,
    ) -> Self {
        Self::with_learning(registry, max_rows, allow_query_data, state_db, None)
    }

    /// Test-only construction with a shared observation log attached.
    pub(in crate::agent::tools) fn with_registry_and_observations(
        registry: ConnectionRegistry,
        max_rows: usize,
        allow_query_data: bool,
        state_db: Option<SqliteStateStore>,
        observations: Arc<ObservationLog>,
    ) -> Self {
        Self::with_learning(
            registry,
            max_rows,
            allow_query_data,
            state_db,
            Some(observations),
        )
    }

    pub(in crate::agent::tools) fn with_registry_and_fan_out_limits(
        registry: ConnectionRegistry,
        max_rows: usize,
        allow_query_data: bool,
        max_concurrent_fan_out_queries: usize,
        fan_out_query_timeout: Duration,
    ) -> Self {
        let mut tools = Self::with_registry(registry, max_rows, allow_query_data, None);
        tools.sql.max_concurrent_fan_out_queries = max_concurrent_fan_out_queries.max(1);
        tools.sql.fan_out_query_timeout = fan_out_query_timeout;
        tools
    }

    /// Attaches the turn's question-scope metrics collector. `None` — the
    /// default in every constructor — records nothing; behavior is otherwise
    /// identical with and without a collector.
    pub(crate) fn with_metrics(mut self, metrics: Option<Arc<LocalMetrics>>) -> Self {
        self.sql.metrics = metrics;
        self
    }

    /// Attaches the TUI's capture hook together with the turn's context
    /// byte budget for direct executor calls. The agent loop overrides it with
    /// its exact per-call result share. Only the `bounded_sql_query` arm
    /// consults it, only on success; every headless path passes `None` and
    /// nothing captures.
    pub(crate) fn with_capture(
        mut self,
        capture_hook: Option<CaptureHook>,
        context_byte_budget: usize,
    ) -> Self {
        self.sql.capture_hook = Mutex::new(capture_hook);
        self.context_byte_budget = context_byte_budget;
        self
    }
}
