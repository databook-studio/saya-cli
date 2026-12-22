#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlashParseError(pub String);

impl fmt::Display for SlashParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for SlashParseError {}

/// The parsed arguments of one `/permissions`, and which spelling stated it.
///
/// `/grants` is this command's one-release alias, so it produces **this**
/// request with [`Self::via_grants_alias`] set: one view, two spellings, and
/// the note rides the view.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PermissionsRequest {
    /// The deprecated `/grants` spelling stated it (one release only).
    pub via_grants_alias: bool,
    /// The saved-rules sub-view or removal this request asks for, when it is
    /// not the five-fact view.
    pub saved: Option<SavedRulesRequest>,
}

/// What `/permissions` does with the project's saved "always allow" rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavedRulesRequest {
    /// `/permissions saved` — list the rules and when each was saved.
    List,
    /// `/permissions forget <prefix>` — remove the rule stating exactly this
    /// prefix, words joined by single spaces.
    Forget(String),
}

impl PermissionsRequest {
    /// `/permissions`, the one read-only view.
    pub(crate) const fn permissions() -> Self {
        Self {
            via_grants_alias: false,
            saved: None,
        }
    }

    /// `/grants`, the one-release alias of `/permissions`.
    pub(crate) const fn grants() -> Self {
        Self {
            via_grants_alias: true,
            saved: None,
        }
    }

    /// `/permissions saved` or `/permissions forget <prefix>`.
    pub(crate) const fn saved(request: SavedRulesRequest) -> Self {
        Self {
            via_grants_alias: false,
            saved: Some(request),
        }
    }
}

/// One `/compact` request: whether the compaction rolls into a new session
/// afterwards, and which spelling stated it.
///
/// `/rotate` is this command's one-release alias, so it produces **this**
/// request with [`Self::via_rotate_alias`] set: one operation, two spellings,
/// and the note is the operation's own answer rather than a second command's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CompactRequest {
    /// Compact, then continue in a new session that keeps the summary.
    pub new_session: bool,
    /// The deprecated `/rotate` spelling stated it (one release only).
    pub via_rotate_alias: bool,
}

impl CompactRequest {
    /// Bare `/compact`: the compaction of this session, and nothing else.
    pub(crate) const fn compact() -> Self {
        Self {
            new_session: false,
            via_rotate_alias: false,
        }
    }

    /// `/compact --new-session`.
    pub(crate) const fn new_session() -> Self {
        Self {
            new_session: true,
            via_rotate_alias: false,
        }
    }

    /// `/rotate`, the one-release alias of `/compact --new-session`.
    pub(crate) const fn rotate() -> Self {
        Self {
            new_session: true,
            via_rotate_alias: true,
        }
    }
}

/// One `/sessions` request: the bare listing, and which spelling stated it.
///
/// `/history` is this command's one-release alias, so it produces this request
/// with [`Self::via_history_alias`] set: one listing, two spellings, and the
/// note rides the listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SessionsRequest {
    /// The deprecated `/history` spelling stated it (one release only).
    pub via_history_alias: bool,
}

impl SessionsRequest {
    /// `/history`, the one-release alias of `/sessions`.
    pub(crate) const fn history() -> Self {
        Self {
            via_history_alias: true,
        }
    }
}

/// The parsed `/rewind` tail: bare is the run's checkpoint listing, one id is
/// that checkpoint restored. The id is carried as stated — resolving it
/// against the listing is the operation's job, so an id this run never
/// checkpointed is refused by name rather than read as a different turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RewindRequest {
    /// List the run's checkpoints, newest first.
    List,
    /// Restore the checkpoint `id` names.
    Restore(String),
}

/// One `/usage` request: bare shows the session's usage panel, and
/// `--limit <usd>` also states this session's provider-reported cost ceiling.
/// The ceiling is the session's alone — it is never written to config — and a
/// later `/usage --limit` replaces it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UsageRequest {
    /// The ceiling the session's reported spend must stay below, in
    /// micro-USD. `None` shows the panel without changing the ceiling.
    pub limit_micros: Option<u64>,
}

impl UsageRequest {
    /// Bare `/usage`: the panel, and no change to the ceiling.
    pub(crate) const fn show() -> Self {
        Self { limit_micros: None }
    }

    /// `/usage --limit <usd>`: the panel, with this session's ceiling stated.
    pub(crate) const fn limit(micros: u64) -> Self {
        Self {
            limit_micros: Some(micros),
        }
    }
}

/// What `/stop` names: one background helper by id, or every running one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopTarget {
    /// Every background helper that still runs.
    All,
    /// The background helper this id names, carried as stated.
    Helper(String),
}
