//! The three cloud routes the guided setup and the `/provider` picker offer
//! (Azure OpenAI, Amazon Bedrock, Google Vertex AI), the fields each needs,
//! and the draft of the `[ai.cloud]` table those fields become.
//!
//! One catalogue serves every surface: the picker lists [`CloudChoice::ALL`],
//! the TUI and `saya setup <route>` both preselect a [`CloudChoice`], and the
//! prompts and the renderer read the same draft. A credential is only ever a
//! *name*: an environment variable's, never a value.

use saya_config::{AiProvider, CloudAuth, ProviderName};

use super::SetupError;
use super::draft::validate_env_name;

/// The rule for the name a credential is given by, said without the answer.
pub(crate) const CREDENTIAL_NAME_RULE: &str = "a credential is named by an environment variable \
    (upper case letters, digits and _, for example AZURE_OPENAI_API_KEY), never given as a value";

/// A cloud route the setup can write the configuration for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum CloudChoice {
    Azure,
    Bedrock,
    Vertex,
}

impl CloudChoice {
    /// The order the picker and the menu list them in.
    pub(crate) const ALL: [CloudChoice; 3] = [Self::Azure, Self::Bedrock, Self::Vertex];

    /// The `[ai] provider` value, which is also what `/provider` takes.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Azure => "azure",
            Self::Bedrock => "bedrock",
            Self::Vertex => "vertex",
        }
    }

    /// The route by its provider name; `None` for every other provider.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|route| route.name() == name)
    }

    pub(crate) const fn display(self) -> &'static str {
        match self {
            Self::Azure => "Azure OpenAI",
            Self::Bedrock => "Amazon Bedrock",
            Self::Vertex => "Google Vertex AI",
        }
    }

    /// One line for a list: what the route needs, in words.
    pub(crate) const fn detail(self) -> &'static str {
        match self {
            Self::Azure => {
                "Azure OpenAI · endpoint, deployment, key or Entra ID · saya setup azure"
            }
            Self::Bedrock => {
                "Amazon Bedrock · region, AWS credentials or API key · saya setup bedrock"
            }
            Self::Vertex => {
                "Google Vertex AI · project, location, ADC or token · saya setup vertex"
            }
        }
    }

    pub(crate) fn provider(self) -> ProviderName {
        ProviderName::parse(self.name()).expect("a cloud route is an accepted provider name")
    }

    /// The model the route offers by default.
    pub(crate) fn default_model(self) -> &'static str {
        match self {
            Self::Bedrock => saya_config::default_model(AiProvider::Bedrock),
            Self::Azure | Self::Vertex => self.provider().preset().map_or("", |row| row.model),
        }
    }

    /// Where the guidance for a session that cannot hand the terminal over
    /// points: the line flow that asks the same questions.
    pub(crate) fn command(self) -> String {
        format!("saya setup {}", self.name())
    }
}

/// The `[ai.cloud]` table a draft wants. Scalars are plain; every credential
/// is the NAME of an environment variable (the type holds no value).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CloudDraft {
    pub region: Option<String>,
    pub profile: Option<String>,
    pub project: Option<String>,
    pub location: Option<String>,
    pub api_version: Option<String>,
    pub auth: Option<CloudAuth>,
    /// A ready access token, by environment variable name.
    pub credentials_env: Option<String>,
    pub tenant_id: Option<String>,
    pub client_id: Option<String>,
    /// The Entra client secret, by environment variable name.
    pub client_secret_env: Option<String>,
}

impl CloudDraft {
    /// Checks the names before anything is planned; the planner then parses
    /// the rendered table with the real config parser as well.
    pub(crate) fn validate(&self) -> Result<(), SetupError> {
        for env in [&self.credentials_env, &self.client_secret_env]
            .into_iter()
            .flatten()
        {
            // The refusal never repeats what was given: it may be a secret.
            if validate_env_name(env).is_err() {
                return Err(SetupError::Draft(CREDENTIAL_NAME_RULE.into()));
            }
        }
        Ok(())
    }
}

/// Every `[ai.cloud]` key the draft owns, as the plan sets it, or removes it
/// when the draft leaves it out: the draft is the whole answer, so a field of
/// another route does not outlive a switch of route. `authority_host` and
/// `scope` are not asked, so they are never touched.
pub(crate) fn wanted(cloud: &CloudDraft) -> Vec<super::user_ai::Wanted> {
    let text = |value: &Option<String>| {
        value.as_deref().map(|text| {
            let raw = toml::Value::String(text.to_owned()).to_string();
            (raw, text.to_owned())
        })
    };
    let env = |value: &Option<String>| {
        value
            .as_deref()
            .map(|name| format!("{{ env = \"{name}\" }}"))
            .map(|reference| (reference.clone(), reference))
    };
    let auth = cloud.auth.map(|auth| {
        let name = auth.as_str();
        (
            toml::Value::String(name.to_owned()).to_string(),
            name.to_owned(),
        )
    });
    let rows = [
        ("cloud.region", text(&cloud.region)),
        ("cloud.profile", text(&cloud.profile)),
        ("cloud.project", text(&cloud.project)),
        ("cloud.location", text(&cloud.location)),
        ("cloud.api_version", text(&cloud.api_version)),
        ("cloud.auth", auth),
        ("cloud.credentials", env(&cloud.credentials_env)),
        ("cloud.tenant_id", text(&cloud.tenant_id)),
        ("cloud.client_id", text(&cloud.client_id)),
        ("cloud.client_secret", env(&cloud.client_secret_env)),
    ];
    rows.into_iter()
        .map(|(key, value)| match value {
            Some((raw, shown)) => (key, Some(raw), Some(shown)),
            None => (key, None, None),
        })
        .collect()
}

/// A plain `[ai.cloud]` scalar: the characters the config accepts.
pub(crate) fn identifier_field(line: &str, what: &str) -> Result<String, String> {
    let value = line.trim();
    let valid = !value.is_empty()
        && value.len() <= 256
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-'));
    if valid {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "{what}: use letters, digits and . _ : - only (no spaces)"
        ))
    }
}

/// An Azure endpoint answer: a full `https://` root, or a bare resource name
/// that becomes `https://<resource>.openai.azure.com`.
pub(crate) fn azure_endpoint_field(line: &str) -> Result<String, String> {
    let value = line.trim().trim_end_matches('/');
    if value.is_empty() {
        return Err("this field is required".to_owned());
    }
    if let Some(rest) = value.strip_prefix("https://") {
        return if rest.is_empty() || rest.contains(char::is_whitespace) {
            Err("enter https://<resource>.openai.azure.com or the resource name".to_owned())
        } else {
            Ok(value.to_owned())
        };
    }
    if value.contains("://") || !value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("enter https://<resource>.openai.azure.com or the resource name".to_owned());
    }
    Ok(format!("https://{value}.openai.azure.com"))
}

/// An AWS region answer: lowercase letters, digits and hyphens.
pub(crate) fn region_field(line: &str) -> Result<String, String> {
    let value = line.trim();
    let valid = !value.is_empty()
        && value.len() <= 32
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if valid {
        Ok(value.to_owned())
    } else {
        Err("a region is lowercase letters, digits and hyphens, for example us-east-1".to_owned())
    }
}

/// What a resolved cloud route still lacks, by setting name (never a value).
pub(crate) fn first_problem(ai: &saya_config::ResolvedAi) -> Option<String> {
    if ai.provider == AiProvider::Bedrock {
        let region = ai.cloud.as_ref().and_then(|cloud| cloud.region.as_ref());
        return region.is_none().then(|| {
            "ai.cloud.region is not set: Bedrock needs an AWS region, for example us-east-1".into()
        });
    }
    let route = ai.preset.and_then(saya_config::preset)?.cloud?;
    route
        .problems(ai.base_url.as_deref(), ai.cloud.as_ref())
        .into_iter()
        .next()
}
