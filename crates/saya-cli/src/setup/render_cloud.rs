//! The `[ai.cloud]` table of a cloud-route draft. Scalars go through TOML
//! serialization; every credential is composed as an `{ env = "NAME" }`
//! reference, and the name is validated to `[A-Z_][A-Z0-9_]{0,63}` so the
//! interpolation cannot need escaping.

use saya_config::CloudAuth;
use serde::Serialize;

use super::SetupError;
use super::cloud_route::CloudDraft;

#[derive(Serialize)]
struct Scalars<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    region: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    location: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    api_version: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    auth: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tenant_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    client_id: Option<&'a str>,
}

#[derive(Serialize)]
struct Cloud<'a> {
    cloud: Scalars<'a>,
}

#[derive(Serialize)]
struct Ai<'a> {
    ai: Cloud<'a>,
}

/// The table, ending with a newline; it follows the `[ai]` lines it extends.
pub(super) fn cloud_section(cloud: &CloudDraft) -> Result<String, SetupError> {
    let mut section = toml::to_string(&Ai {
        ai: Cloud {
            cloud: Scalars {
                region: cloud.region.as_deref(),
                profile: cloud.profile.as_deref(),
                project: cloud.project.as_deref(),
                location: cloud.location.as_deref(),
                api_version: cloud.api_version.as_deref(),
                auth: cloud.auth.map(CloudAuth::as_str),
                tenant_id: cloud.tenant_id.as_deref(),
                client_id: cloud.client_id.as_deref(),
            },
        },
    })
    .map_err(|error| SetupError::Render(error.to_string()))?;
    for (key, env) in [
        ("credentials", &cloud.credentials_env),
        ("client_secret", &cloud.client_secret_env),
    ] {
        if let Some(env) = env {
            section.push_str(&format!("{key} = {{ env = \"{env}\" }}\n"));
        }
    }
    Ok(section)
}
