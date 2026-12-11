#[cfg(feature = "databases")]
impl DatabaseTools {
    const MAX_CONCURRENT_FAN_OUT_QUERIES: usize = 4;

    /// The wall-clock ceiling one fan-out query runs under (`fan_out.rs`
    /// wraps every per-database query in it, narrowing the connector's own
    /// configured timeout). `pub(crate)` so the approval prompt states the
    /// same figure the fan-out applies — the prompt's number and the
    /// enforcement are the same constant by construction.
    pub(crate) const FAN_OUT_QUERY_TIMEOUT: Duration = Duration::from_secs(30);

    /// Creates database tools with a single optional primary connection for testing.
    #[cfg(test)]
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
        Self {
            workspace_tasks: Arc::default(),
            read_witnesses: Arc::default(),
            registry: Arc::new(registry),
            max_rows,
            allow_query_data,
            state_db: None,
            max_concurrent_fan_out_queries: Self::MAX_CONCURRENT_FAN_OUT_QUERIES,
            fan_out_query_timeout: Self::FAN_OUT_QUERY_TIMEOUT,
            observations: None,
            metrics: None,
            recall_receipt: Mutex::new(None),
            override_log: None,
            workspace: None,
            capture_hook: Mutex::new(None),
            checkpoints: None,
            spool_dir: None,
            #[cfg(test)]
            before_commit: None,
            context_byte_budget: saya_agent::AgentLimits::default().context_byte_budget,
        }
    }

    /// Creates database tools configured with a connection registry, with no
    /// observation log attached. Used by tests that drive tools without a
    /// learning setup; the production path uses [`Self::with_learning`].
    #[cfg(test)]
    pub(crate) fn with_registry(
        registry: ConnectionRegistry,
        max_rows: usize,
        allow_query_data: bool,
        state_db: Option<SqliteStateStore>,
    ) -> Self {
        Self {
            workspace_tasks: Arc::default(),
            read_witnesses: Arc::default(),
            registry: Arc::new(registry),
            max_rows,
            allow_query_data,
            state_db,
            max_concurrent_fan_out_queries: Self::MAX_CONCURRENT_FAN_OUT_QUERIES,
            fan_out_query_timeout: Self::FAN_OUT_QUERY_TIMEOUT,
            observations: None,
            metrics: None,
            recall_receipt: Mutex::new(None),
            override_log: None,
            workspace: None,
            capture_hook: Mutex::new(None),
            checkpoints: None,
            spool_dir: None,
            #[cfg(test)]
            before_commit: None,
            context_byte_budget: saya_agent::AgentLimits::default().context_byte_budget,
        }
    }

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
        Self {
            workspace_tasks: Arc::default(),
            read_witnesses: Arc::default(),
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
            workspace: None,
            capture_hook: Mutex::new(None),
            checkpoints: None,
            spool_dir: None,
            #[cfg(test)]
            before_commit: None,
            context_byte_budget: saya_agent::AgentLimits::default().context_byte_budget,
        }
    }
}

impl DatabaseTools {
    /// A tool set for one child — or the read-only root — bound to that
    /// surface's workspace root and nothing else; no connection can be
    /// selected.
    pub(in crate::agent::tools) fn for_child_checkout(workspace: Arc<Workspace>) -> Self {
        Self::bare(Some(workspace))
    }

    /// The tool set with no connection and the given workspace, if any: what
    /// every constructor without a database starts from.
    fn bare(workspace: Option<Arc<Workspace>>) -> Self {
        Self {
            workspace_tasks: Arc::default(),
            read_witnesses: Arc::default(),
            #[cfg(feature = "databases")]
            registry: Arc::new(ConnectionRegistry::new("none")),
            #[cfg(feature = "databases")]
            max_rows: 0,
            #[cfg(feature = "databases")]
            allow_query_data: false,
            #[cfg(feature = "databases")]
            state_db: None,
            #[cfg(feature = "databases")]
            max_concurrent_fan_out_queries: Self::MAX_CONCURRENT_FAN_OUT_QUERIES,
            #[cfg(feature = "databases")]
            fan_out_query_timeout: Self::FAN_OUT_QUERY_TIMEOUT,
            #[cfg(feature = "databases")]
            observations: None,
            #[cfg(feature = "databases")]
            metrics: None,
            #[cfg(feature = "databases")]
            recall_receipt: Mutex::new(None),
            #[cfg(feature = "databases")]
            override_log: None,
            workspace,
            #[cfg(feature = "databases")]
            capture_hook: Mutex::new(None),
            checkpoints: None,
            spool_dir: None,
            #[cfg(test)]
            before_commit: None,
            context_byte_budget: saya_agent::AgentLimits::default().context_byte_budget,
        }
    }
}

/// The constructor the workspace-tool tests share: they exercise files, not
/// connections, so without a database there is nothing to hand it.
#[cfg(all(test, not(feature = "databases")))]
impl DatabaseTools {
    pub(crate) fn with_registry(
        _registry: ConnectionRegistry,
        _max_rows: usize,
        _allow_query_data: bool,
        _state_db: Option<SqliteStateStore>,
    ) -> Self {
        Self::bare(None)
    }
}
