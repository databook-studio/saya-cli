use super::*;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputFile {
    pub format: Option<OutputFormat>,
    pub color: Option<ColorChoice>,
}

/// The `[ui]` section: presentation settings that affect how the TUI paints,
/// not what it does. `theme` selects the colour palette.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiFile {
    pub theme: Option<ThemeChoice>,
    /// Whether the surface tells the operator a call is waiting or a long turn
    /// ended: the terminal's bell and a desktop notification. Default on.
    pub notifications: Option<bool>,
    /// How long a turn must run before its end is worth a notification.
    /// Default thirty seconds.
    pub notify_after_seconds: Option<u64>,
    /// Whether start-up may look (at most once a day, in the background) for a
    /// newer release and print one quiet line about it. Default on.
    pub update_check: Option<bool>,
    /// Whether the status line shows the session's tokens, window share and
    /// cost. Default on.
    pub status_cost: Option<bool>,
}

/// The `[memory]` section.
///
/// Uses `#[serde(deny_unknown_fields)]` so obsolete multi-axis configurations
/// (such as `recall` or `learning`) fail loudly at parse time instead of silently
/// falling back to defaults.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryFile {
    /// Whether the choices kept in `MEMORY.md` are read and written. User
    /// configuration only.
    pub choices: Option<bool>,
    pub mode: Option<MemoryMode>,
    pub max_contracts: Option<u32>,
    pub max_claims_per_contract: Option<u32>,
    pub max_context_bytes: Option<u32>,
}

/// The `[instructions]` section: which instruction sources load and their
/// byte limits. Enablement and limits are protected settings — the project
/// layer's declaration is reverted (see `layers.rs`) — and every limit is
/// validated at resolve time: lowerable, never raisable above its default.
/// There is deliberately no path key: where the personal file is read from
/// is set in code (`personal_instructions_path`), never config, so no layer
/// can redirect the read.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstructionsFile {
    /// Load project instructions (workspace-root `AGENTS.md`, plus the nested
    /// files on the path to the working directory).
    pub project: Option<bool>,
    /// Load personal instructions (user config directory).
    pub personal: Option<bool>,
    /// Aggregate byte ceiling for the project files: the root and every
    /// nested file share it, root first.
    pub project_max_bytes: Option<usize>,
    /// Per-file byte ceiling for personal instructions.
    pub personal_max_bytes: Option<usize>,
    /// Aggregate byte ceiling across both sources.
    pub total_max_bytes: Option<usize>,
}
