//! What a `_saya/setup/plan` asks for, as the setup's own edit of the user
//! `[ai]` table: the provider (key providers, local runtimes, compatible
//! endpoints and the three cloud routes), the `[ai.cloud]` answers, and the
//! allowlisted advanced settings. Provider and model may be left out when
//! only settings change. One operation: this is `saya setup`'s own draft and
//! planner (`crate::setup`), not a second writer.

use serde_json::Value;

use super::server::Settings;
use super::setup::{BAD_PARAMS, REFUSED, base_url, field};
#[path = "setup_profiles_plan.rs"]
mod profiles;

use super::setup_cloud;
use super::setup_settings::layer_of;
use crate::setup::ai_settings::{self, Kind};
use crate::setup::cloud_route::CloudChoice;
use crate::setup::draft::ProviderDraft;
use crate::setup::prompt_provider::{ProviderAsk, provider_choices};
use crate::setup::user_ai::{UserAiPlan, Wanted, plan_edits, wanted};
use crate::setup::{user_mcp, user_permissions, user_profiles, user_spending, user_web_search};

/// The one setting here that is not an `[ai]` key: whether editors may offer
/// Bypass permissions (`[permissions] allow_bypass_in_editors`).
const BYPASS: &str = "allowBypassInEditors";
/// Likewise `[memory] choices`.
const CHOICES: &str = "memoryChoices";

/// An error code and the words to send with it.
pub(super) type Refusal = (i64, String);

fn bad(message: impl Into<String>) -> Refusal {
    (BAD_PARAMS, message.into())
}

/// The provider draft the request names, if it names a provider.
fn provider_draft(params: &Value) -> Result<Option<ProviderDraft>, Refusal> {
    let text = |name: &str| field(params, name).map_err(bad);
    let Some(provider) = text("provider")? else {
        for name in ["model", "keyName", "baseUrl", "cloud"] {
            if params.get(name).is_some() {
                return Err(bad("provider is required"));
            }
        }
        return Ok(None);
    };
    let route = CloudChoice::named(provider);
    let (name, ask) = match route {
        Some(route) => (route.provider(), None),
        None => provider_choices()
            .into_iter()
            .find(|(name, _)| name.as_str() == provider)
            .map(|(name, ask)| (name, Some(ask)))
            .ok_or_else(|| bad("provider is not one `_saya/setup/providers` offers"))?,
    };
    let model = text("model")?.ok_or_else(|| bad("model is required"))?;
    let key = text("keyName")?;
    let cloud = match (route, params.get("cloud")) {
        (Some(route), Some(cloud)) => Some((route, cloud)),
        (Some(_), None) => return Err(bad("cloud is required for this provider")),
        (None, Some(_)) => return Err(bad("cloud is only for azure, bedrock and vertex")),
        (None, None) => None,
    };
    // Azure's endpoint is a cloud question that is stored as `base_url`: it
    // may travel in `cloud.baseUrl` as well as in the top-level `baseUrl`.
    let alias = match cloud {
        Some((_, cloud)) => field(cloud, "baseUrl").map_err(bad)?,
        None => None,
    };
    let base = match (text("baseUrl")?, alias, &ask) {
        (Some(top), Some(other), _) if top != other => {
            return Err(bad("baseUrl and cloud.baseUrl differ"));
        }
        (Some(url), ..) | (None, Some(url), _) => Some(url.to_owned()),
        (None, None, Some(ProviderAsk::Compatible)) => {
            return Err(bad("baseUrl is required for this provider"));
        }
        (None, None, Some(ProviderAsk::Local(url))) => Some((*url).to_owned()),
        (None, None, _) => None,
    };
    if let Some(url) = &base {
        base_url(url).map_err(bad)?;
    }
    if key.is_some_and(|name| saya_config::validate_new_key_name(name).is_err()) {
        return Err(bad(
            "keyName must be 1 to 64 characters of letters, digits, '_', '.' or '-'",
        ));
    }
    let cloud = match cloud {
        Some((route, cloud)) => {
            let mut answers = cloud.clone();
            if let Some(map) = answers.as_object_mut() {
                map.remove("baseUrl");
            }
            Some(setup_cloud::draft(route, &answers).map_err(bad)?)
        }
        None => None,
    };
    // A key held only in the environment is named by that variable; a cloud
    // route reads its own variable by default, so nothing is written for it.
    let env = match (key, ask) {
        (None, Some(ProviderAsk::Cloud(var))) => Some(var.to_owned()),
        _ => None,
    };
    Ok(Some(ProviderDraft {
        provider: name,
        model: model.to_owned(),
        base_url: base,
        api_key_env: env,
        api_key_keyring: key.map(str::to_owned),
        cloud,
    }))
}

/// The advanced settings the request names, as edits. Which layer decides
/// each one is read from the configuration, so a value a stronger layer
/// would override is refused instead of written in vain.
fn settings_edits(settings: &Settings, params: &Value) -> Result<Vec<Wanted>, Refusal> {
    let Some(given) = params.get("settings") else {
        return Ok(Vec::new());
    };
    let map = given
        .as_object()
        .filter(|map| !map.is_empty())
        .ok_or_else(|| bad("settings must be an object with at least one setting"))?;
    let mut edits = Vec::new();
    for (path, value) in map
        .iter()
        .filter(|(path, _)| *path != BYPASS && *path != CHOICES)
    {
        let Some((key, kind)) = ai_settings::lookup(path) else {
            let shown: String = path.chars().take(64).collect();
            return Err(bad(format!("{shown} is not a setting a host may change")));
        };
        if kind == Kind::Text && !value.is_null() {
            field(given, path).map_err(bad)?;
        }
        edits.push(ai_settings::wanted(key, kind, value).map_err(bad)?);
    }
    let runtime = (settings.runtime)(&settings.config_home).map_err(|error| {
        (
            super::wire::BUSY,
            format!("the configuration could not be read: {error}"),
        )
    })?;
    for (key, ..) in &edits {
        let layer = layer_of(&runtime, key);
        if !matches!(layer, "default" | "user") {
            let words = format!("ai.{key} is set by the {layer} layer; change it there");
            return Err((REFUSED, words));
        }
    }
    Ok(edits)
}

/// The plan for `params`, or the code and words it is refused with.
pub(super) fn plan(settings: &Settings, params: &Value) -> Result<(UserAiPlan, Planned), Refusal> {
    let draft = provider_draft(params)?;
    let mut edits = Vec::new();
    if let Some(draft) = &draft {
        edits.extend(wanted(draft));
    }
    edits.extend(settings_edits(settings, params)?);
    let profiles = profiles::edits(params)?;
    let bypass = flag_edit(params, BYPASS)?;
    let choices = flag_edit(params, CHOICES)?;
    let search = super::setup_web_search::change(settings, params)?;
    let servers = super::mcp_config::changes(settings, params)?;
    let spending = super::spending::changes(settings, params)?;
    if edits.is_empty()
        && profiles.is_empty()
        && bypass.is_none()
        && choices.is_none()
        && search.is_none()
        && servers.is_empty()
        && spending.is_empty()
    {
        return Err(bad(
            "provider and model, settings, profiles, roles, webSearch, mcp or spending are required",
        ));
    }
    let mut planned = plan_edits(&settings.config_home, draft.as_ref(), edits)
        .map_err(|error| super::setup::refusal(&error))?;
    if !profiles.is_empty() {
        user_profiles::apply(&settings.config_home, &mut planned, &profiles)
            .map_err(|error| super::setup::refusal(&error))?;
    }
    for (flag, value) in [
        (&user_permissions::BYPASS, bypass),
        (&user_permissions::CHOICES, choices),
    ] {
        if let Some(value) = value {
            user_permissions::apply(&settings.config_home, &mut planned, flag, value)
                .map_err(|error| super::setup::refusal(&error))?;
        }
    }
    if let Some((change, chosen)) = &search {
        user_web_search::apply(&settings.config_home, &mut planned, change)
            .map_err(|error| super::setup::refusal(&error))?;
        super::setup_web_search::permitted(&planned.content, *chosen)?;
    }
    if !spending.is_empty() {
        user_spending::apply(&settings.config_home, &mut planned, &spending)
            .map_err(|error| super::setup::refusal(&error))?;
    }
    let mut mcp = None;
    if !servers.is_empty() {
        let dir = &settings.config_home;
        let unused = user_mcp::apply(dir, &mut planned, &servers)
            .map_err(|error| super::setup::refusal(&error))?;
        let set = servers.iter().filter(|change| change.reach.is_some());
        mcp = Some(McpPlanned {
            set: set.map(|change| change.name.clone()).collect(),
            unused,
        });
    }
    let search = search.is_some();
    Ok((planned, Planned { mcp, search }))
}

/// What a plan asked about beyond its change rows.
pub(super) struct Planned {
    pub(super) mcp: Option<McpPlanned>,
    /// Whether it states web search settings.
    pub(super) search: bool,
}

/// What a plan's answer says about MCP servers beyond its change rows.
pub(super) struct McpPlanned {
    /// The servers the plan sets, whose statements the answer carries.
    pub(super) set: Vec<String>,
    /// Stored keys of changed servers that nothing names any more.
    pub(super) unused: Vec<String>,
}

/// The requested `name` flag, when the request states one.
fn flag_edit(params: &Value, name: &str) -> Result<Option<bool>, Refusal> {
    match params.get("settings").and_then(|given| given.get(name)) {
        None => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(bad(format!("{name} must be true or false"))),
    }
}
