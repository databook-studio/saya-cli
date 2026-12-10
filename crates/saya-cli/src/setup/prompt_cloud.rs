//! The cloud-route questions: what each of Azure OpenAI, Amazon Bedrock and
//! Google Vertex AI needs beyond a model, asked one field at a time.
//!
//! A credential is only ever asked for as an environment-variable NAME (or, for
//! a key, the answer `keyring`, which reads the value hidden and keeps it only
//! until the write is confirmed). A refusal never repeats what was typed,
//! because a person may have typed the secret itself.

use saya_config::CloudAuth;

use super::cloud_route::{
    CREDENTIAL_NAME_RULE, CloudChoice, CloudDraft, azure_endpoint_field, identifier_field,
    region_field,
};
use super::draft::{ProviderDraft, validate_env_name};
use super::pending_key::PendingKey;
use super::prompt::{Cancel, Prompter, Step, text_field};
use super::prompt_provider::{KEYRING_TIP, ProviderChoice, collect_keyring_key};

/// Where a key comes from: a variable's name, or the OS keyring.
enum KeyAnswer {
    Env(String),
    Keyring,
}

/// A blank answer is `None` (or the default when one is offered); anything else
/// must be a variable name, and the refusal does not repeat it.
fn env_name(line: &str, default: Option<&str>) -> Result<Option<String>, String> {
    let line = line.trim();
    if line.is_empty() {
        return Ok(default.map(str::to_owned));
    }
    validate_env_name(line)
        .map(|()| Some(line.to_owned()))
        .map_err(|_| CREDENTIAL_NAME_RULE.to_owned())
}

fn optional(line: &str, what: &str) -> Result<Option<String>, String> {
    if line.trim().is_empty() {
        return Ok(None);
    }
    identifier_field(line, what).map(Some)
}

fn ask_key(prompter: &mut Prompter<'_>, suggested: &str, what: &str) -> Step<KeyAnswer> {
    prompter.say(KEYRING_TIP).map_err(|_| Cancel)?;
    let prompt = format!("{what} environment variable name [{suggested}] (never the key itself): ");
    prompter.ask(&prompt, |line| {
        if line.trim().eq_ignore_ascii_case("keyring") {
            return Ok(KeyAnswer::Keyring);
        }
        env_name(line, Some(suggested)).map(|name| KeyAnswer::Env(name.unwrap_or_default()))
    })
}

/// The route's questions, answered into a draft (and a key for the keyring when
/// that was chosen).
pub(super) fn collect_cloud(
    prompter: &mut Prompter<'_>,
    route: CloudChoice,
) -> Step<ProviderChoice> {
    let default = route.default_model();
    let label = match route {
        CloudChoice::Azure => "Deployment name",
        CloudChoice::Bedrock => "Model id",
        CloudChoice::Vertex => "Model",
    };
    let model = prompter.ask(&format!("{label} [{default}]: "), |line| {
        text_field(line, Some(default))
    })?;
    let mut draft = ProviderDraft {
        provider: route.provider(),
        model,
        base_url: None,
        api_key_env: None,
        api_key_keyring: None,
        cloud: None,
    };
    let mut key = None;
    let cloud = match route {
        CloudChoice::Azure => azure(prompter, &mut draft, &mut key)?,
        CloudChoice::Bedrock => bedrock(prompter, &mut draft, &mut key)?,
        CloudChoice::Vertex => vertex(prompter, route)?,
    };
    draft.cloud = Some(cloud);
    Ok(ProviderChoice { draft, key })
}

fn azure(
    prompter: &mut Prompter<'_>,
    draft: &mut ProviderDraft,
    key: &mut Option<PendingKey>,
) -> Step<CloudDraft> {
    let endpoint = "Azure OpenAI endpoint (https://<resource>.openai.azure.com) or resource name: ";
    draft.base_url = Some(prompter.ask(endpoint, azure_endpoint_field)?);
    let version = "API version, for example 2024-10-21 (blank for the versionless surface): ";
    let mut cloud = CloudDraft {
        api_version: prompter.ask(version, |line| optional(line, "api version"))?,
        ..CloudDraft::default()
    };
    let auth = prompter.menu(
        "Authentication:",
        &["API key", "Microsoft Entra ID"],
        Some(0),
    )?;
    if auth == 0 {
        cloud.auth = Some(CloudAuth::Key);
        take_key(prompter, draft, key, "AZURE_OPENAI_API_KEY", "API key")?;
        return Ok(cloud);
    }
    cloud.auth = Some(CloudAuth::Entra);
    let token = "Ready access token: environment variable name \
                 (blank to sign in with a client secret; never the token itself): ";
    cloud.credentials_env = prompter.ask(token, |line| env_name(line, None))?;
    if cloud.credentials_env.is_none() {
        cloud.tenant_id =
            Some(prompter.ask("Tenant id: ", |line| identifier_field(line, "tenant id"))?);
        cloud.client_id =
            Some(prompter.ask("Client id: ", |line| identifier_field(line, "client id"))?);
        let secret = "Client secret: environment variable name (never the secret itself): ";
        cloud.client_secret_env = prompter.ask(secret, |line| {
            env_name(line, None)
                .and_then(|name| name.ok_or_else(|| "this field is required".to_owned()))
                .map(Some)
        })?;
    }
    Ok(cloud)
}

fn bedrock(
    prompter: &mut Prompter<'_>,
    draft: &mut ProviderDraft,
    key: &mut Option<PendingKey>,
) -> Step<CloudDraft> {
    let region = prompter.ask("AWS region (for example us-east-1): ", region_field)?;
    let mut cloud = CloudDraft {
        region: Some(region),
        ..CloudDraft::default()
    };
    let auth = prompter.menu(
        "Credentials:",
        &["AWS credential chain (SigV4)", "Bedrock API key"],
        Some(0),
    )?;
    if auth == 0 {
        cloud.auth = Some(CloudAuth::Aws);
        let profile = "Shared-credentials profile (blank for AWS_PROFILE, else default): ";
        cloud.profile = prompter.ask(profile, |line| optional(line, "profile"))?;
    } else {
        cloud.auth = Some(CloudAuth::Key);
        take_key(
            prompter,
            draft,
            key,
            "AWS_BEARER_TOKEN_BEDROCK",
            "Bedrock API key",
        )?;
    }
    Ok(cloud)
}

fn vertex(prompter: &mut Prompter<'_>, _route: CloudChoice) -> Step<CloudDraft> {
    let project = prompter.ask("Google Cloud project: ", |line| {
        identifier_field(line, "project")
    })?;
    let location = "Location (for example us-central1; global is allowed): ";
    let location = prompter.ask(location, |line| identifier_field(line, "location"))?;
    let mut cloud = CloudDraft {
        project: Some(project),
        location: Some(location),
        auth: Some(CloudAuth::Adc),
        ..CloudDraft::default()
    };
    let credentials = prompter.menu(
        "Credentials:",
        &[
            "Application Default Credentials (gcloud auth application-default login)",
            "A ready access token",
        ],
        Some(0),
    )?;
    if credentials == 1 {
        let suggested = "GOOGLE_OAUTH_ACCESS_TOKEN";
        let prompt = format!(
            "Access token environment variable name [{suggested}] (never the token itself): "
        );
        cloud.credentials_env = prompter.ask(&prompt, |line| env_name(line, Some(suggested)))?;
    }
    Ok(cloud)
}

/// The API key: a variable's name, or the OS keyring (typed hidden, kept only
/// until the write is confirmed).
fn take_key(
    prompter: &mut Prompter<'_>,
    draft: &mut ProviderDraft,
    key: &mut Option<PendingKey>,
    suggested: &str,
    what: &str,
) -> Step<()> {
    match ask_key(prompter, suggested, what)? {
        KeyAnswer::Env(name) => {
            let state = if std::env::var_os(&name).is_some() {
                "is currently set"
            } else {
                "is not set"
            };
            prompter
                .say(&format!("{name} {state}."))
                .map_err(|_| Cancel)?;
            draft.api_key_env = Some(name);
        }
        KeyAnswer::Keyring => {
            let pending = collect_keyring_key(prompter, draft.provider.as_str())?;
            draft.api_key_keyring = Some(pending.name().to_owned());
            *key = Some(pending);
        }
    }
    Ok(())
}
