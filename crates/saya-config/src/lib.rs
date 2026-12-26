//! Configuration contracts and resolution for SAYA CLI.

mod agents;
mod bounds;
mod catalogue;
mod cloud;
mod coding;
mod diagnostics;
mod endpoints;
mod env_file;
mod error;
mod hooks;
mod input;
mod instructions;
mod jobs;
mod key_shadow;
mod key_store;
mod layers;
mod limits;
mod mcp;
mod memory;
mod model;
mod openai_api;
mod permissions;
mod postgres_env;
mod presets;
mod profile_env;
mod provenance;
mod provider_auto;
mod provider_name;
mod resolve;
mod roles;
mod secret;
mod sensitive;
mod small_model;
mod spending;
mod tools;
mod values;
mod web_search;

pub use agents::{
    AgentFileSource, AgentMarkdown, EXPLORE_AGENT, GENERAL_AGENT, HelperAgent, HelperAgents,
    MAX_AGENT_DESCRIPTION_CHARS, MAX_AGENT_FILE_BYTES, MAX_AGENT_INSTRUCTION_BYTES, ResolvedAgents,
    parse_agent_markdown,
};
pub use catalogue::{
    CostBasis, CostUsage, Estimate, ListPrice, ModelInfo, PriceBook, PriceOverrides,
    accepts_images, all_models, context_window_tokens, cost, default_model, model_info, models_for,
    routed_base,
};
pub use cloud::{CloudAuth, CloudFile, CloudRoute, ResolvedCloud};
pub use coding::{
    CheckFile, ExtensionProfile, ExtensionProtocol, ExtensionToolEffect, ResolvedCheck,
    ResolvedCoding,
};
pub use diagnostics::{EndpointDiagnostics, RedactedDiagnostics, ResolvedDiagnostics};
pub use endpoints::{
    MAX_ENDPOINT_DESCRIPTION_CHARS, MAX_ENDPOINT_STRING_CHARS, ORCHESTRATOR_ROLE, ResolvedEndpoint,
};
pub use env_file::parse_explicit_env_file;
pub use error::ConfigError;
pub use hooks::{
    DEFAULT_HOOK_TIMEOUT_MS, HookCommandFile, HookEntryFile, HookEvent, HooksFile,
    MAX_HOOK_ARG_BYTES, MAX_HOOK_ARGV, MAX_HOOK_COMMAND_BYTES, MAX_HOOK_TIMEOUT_MS,
    MAX_HOOKS_PER_EVENT, ResolvedHook, ResolvedHookCommand, ResolvedHooks,
};
pub use input::{CliOverrides, ResolutionInput};
pub use instructions::{
    DEFAULT_PERSONAL_INSTRUCTION_BYTES, DEFAULT_PROJECT_INSTRUCTION_BYTES,
    DEFAULT_TOTAL_INSTRUCTION_BYTES, MIN_INSTRUCTION_BYTES, PERSONAL_INSTRUCTIONS_FILE,
    PROJECT_INSTRUCTIONS_FILE, ResolvedInstructions, personal_instructions_path,
};
pub use jobs::{ResolvedFetchJobs, ResolvedHostCommands, ResolvedJobs, ResolvedSessionDeny};
pub use key_shadow::shadowed_preset_key;
pub use key_store::{
    BackendKeyStore, KEY_NAME_MAX, KEYRING_SERVICE, KeyStore, KeyStoreError, MemoryKeyStore, Turn,
    os_key_store, validate_key_name, validate_new_key_name,
};
pub use limits::{
    BudgetLimit, ResolvedAnsweringLimits, ResolvedJobLimits, ResolvedLimits, ResolvedRunLimits,
};
pub use mcp::{
    DEFAULT_MCP_CALL_TIMEOUT_MS, DEFAULT_MCP_FIRST_WAIT, DEFAULT_MCP_SEARCH_THRESHOLD,
    DEFAULT_MCP_STARTUP_TIMEOUT_MS, MAX_MCP_ARG_BYTES, MAX_MCP_ARGS, MAX_MCP_CALL_TIMEOUT_MS,
    MAX_MCP_COMMAND_BYTES, MAX_MCP_ENV_NAME_CHARS, MAX_MCP_ENV_VARS, MAX_MCP_HEADERS,
    MAX_MCP_SEARCH_THRESHOLD, MAX_MCP_SERVER_NAME_CHARS, MAX_MCP_SERVERS,
    MAX_MCP_STARTUP_TIMEOUT_MS, MAX_MCP_URL_BYTES, McpAuthFile, McpServerFile, McpServersFile,
    McpTransport, RemoteMcpServer, ResolvedMcpServer, ResolvedMcpServers, StdioMcpServer,
    check_mcp_env_name, check_mcp_header_name, check_mcp_url, is_valid_server_name,
};
pub use memory::ResolvedMemory;
pub use model::{
    AgentFile, AgentRole, AgentsFile, ConfigFile, ConnectionsFile, EndpointFile, FetchJobsFile,
    HostCommandsFile, JobFile, JobLimitsFile, JobRootMode, JobsFile, MAX_CONFIG_FILE_BYTES,
    SessionCommandsFile, ToolsFile,
};
pub use openai_api::api_after_override;
pub use permissions::saved::{
    AlwaysRefusal, LoadedRules, MAX_COMMANDS, MAX_SAVED_RULES, SavedRule, SavedRulesError,
    SavedRulesStore, always_allow_prefixes, is_offerable_prefix,
};
pub use permissions::{
    CommandDecision, CommandRule, CommandRules, MAX_COMMAND_RULE_BYTES, MAX_COMMAND_RULES,
    PermissionsFile, ReadOnlySet, ResolvedPermissions, ShellPlace, decide, decide_at, named_paths,
    why_asks,
};
pub use presets::{PRESETS, ProviderPreset, preset};
pub use provenance::{SettingOrigin, SettingProvenance, SettingSource, user_facing_keys};
pub use provider_auto::{KEYS, ProviderKey, key_for_env, provider_keys_in_env};
pub use provider_name::{ProviderName, accepted_names};
pub use resolve::{ResolvedAi, ResolvedConfig, resolve};
pub use roles::{
    EscalationFile, EscalationWhen, MAX_FALLBACK_CHAIN, ROLE_NAMES, ResolvedRoles, ReviewAuto,
    ReviewFile, RolesFile,
};
pub use saya_types::{CodingBudgetMode, SecretRef};
pub use secret::{MapSecretResolver, ResolvedSecret, SecretResolver};
pub use sensitive::sensitive_path;
pub use spending::{ModelPriceFile, SPENDING_FILE, SpendingSettings};
pub use tools::{
    DATABASE_TOOLS, DEPRECATED_TOOL_ALIASES, GOVERNED_TOOLS, MAX_MCP_TOOL_NAME_CHARS,
    MCP_TOOL_PREFIX, ResolvedTools, ToolsAllow, ToolsAllowError, allow_list_name,
    canonical_tool_name, database_tool_names, deprecation_note, governed_tool_names,
    is_database_tool, is_governed_tool, is_mcp_allow_name, is_mcp_tool_call_name,
    is_valid_mcp_tool_segment, mcp_server_of, tool_successor,
};
pub use values::{
    AiProvider, ColorChoice, CompactionMode, MemoryMode, OpenAiApi, OutputFormat, ReasoningEffort,
    ThemeChoice,
};
pub use web_search::{MAX_ENDPOINT_BYTES, ResolvedWebSearch, WebSearchBackend, WebSearchFile};
