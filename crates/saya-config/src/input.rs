use std::collections::BTreeMap;

use crate::{
    AgentsFile, ColorChoice, ConfigFile, ConnectionsFile, JobLimitsFile, ProviderName, ThemeChoice,
    ToolsFile,
};

/// Command-line values which have the highest configuration precedence.
#[derive(Debug, Clone, Default)]
pub struct CliOverrides {
    /// The `--coding-max-*` flags, which state `[limits.job]` keys. Kept
    /// under `job` because that is the surface they bound; they preserve
    /// normal precedence and provenance.
    pub job: JobLimitsFile,
    /// Explicit `[agents]` overrides, on the same terms.
    pub agents: AgentsFile,
    /// The `--tools` allow list, stated whole. It overrides every config
    /// layer's `[tools] allow` — the flag is the operator's own word at
    /// launch, and it only ever narrows.
    pub tools: ToolsFile,
    /// `--allow-command`/`--deny-command` rules. They add to the trusted
    /// layers' `[permissions] allow`/`deny` lists rather than replacing them:
    /// a flag is one more statement from the same operator, not a different
    /// layer.
    pub permissions: crate::PermissionsFile,
    pub profile: Option<String>,
    pub provider: Option<ProviderName>,
    /// The environment key an interactive prompt paired with the provider.
    /// Set only by the loader after the operator answers — never by a flag —
    /// so its provenance names the prompt rather than `--provider`.
    pub prompted_provider: Option<&'static crate::ProviderKey>,
    pub model: Option<String>,
    pub allow_data_sharing: Option<bool>,
    pub max_rows: Option<usize>,
    pub candidates: Option<usize>,
    pub show_thinking: Option<bool>,
    pub theme: Option<ThemeChoice>,
    /// Explicit colour override for this invocation: `Never` when the
    /// `--no-color` flag is passed, `None` when absent so the config layers
    /// and the built-in default keep their ordinary precedence. Resolved in
    /// the layer chain like every other CLI override, so the provenance names
    /// the flag instead of the resolved value being mutated after the fact.
    pub color: Option<ColorChoice>,
    /// Explicitly trust security-critical settings from the project layer's
    /// `.saya/config.toml` (`ai.base_url`, `ai.api_key`,
    /// `ai.allow_data_sharing`, `run.read_only`, and the endpoint pool's
    /// additions, `base_url`s and `api_key`s under `[[ai.endpoints]]`). Off
    /// by default because a cloned repository is untrusted input.
    pub trust_project_config: bool,
}

/// Explicit configuration inputs. It never reads a `.env` file implicitly.
#[derive(Debug, Clone)]
pub struct ResolutionInput {
    pub(crate) connections: ConnectionsFile,
    pub(crate) user: Option<ConfigFile>,
    pub(crate) project: Option<ConfigFile>,
    pub(crate) spending: crate::SpendingSettings,
    pub(crate) env_file: BTreeMap<String, String>,
    pub(crate) process_env: BTreeMap<String, String>,
    pub(crate) cli: CliOverrides,
    /// The project layer is a file the user named, kept outside the folder.
    pub(crate) named_by_user: bool,
}

impl ResolutionInput {
    pub fn new(connections: ConnectionsFile) -> Self {
        Self {
            connections,
            user: None,
            project: None,
            spending: crate::SpendingSettings::default(),
            env_file: BTreeMap::new(),
            process_env: BTreeMap::new(),
            cli: CliOverrides::default(),
            named_by_user: false,
        }
    }

    pub fn with_user(mut self, value: ConfigFile) -> Self {
        self.user = Some(value);
        self
    }

    pub fn with_project(mut self, value: ConfigFile) -> Self {
        self.project = Some(value);
        self
    }

    /// What the user's own `spending.toml` states.
    pub fn with_spending(mut self, value: crate::SpendingSettings) -> Self {
        self.spending = value;
        self
    }

    pub fn with_env_file<I, K, V>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.env_file = values
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        self
    }

    pub fn with_process_env<I, K, V>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.process_env = values
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        self
    }

    /// The project layer came from a file the user named and no folder chose,
    /// so it may say which provider answers. Its keys and addresses are still
    /// not taken.
    pub fn with_named_project_file(mut self, named_by_user: bool) -> Self {
        self.named_by_user = named_by_user;
        self
    }

    pub fn with_cli(mut self, value: CliOverrides) -> Self {
        self.cli = value;
        self
    }
}
