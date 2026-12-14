//! The `[ai.cloud]` questions `saya setup` asks for Azure OpenAI, Amazon
//! Bedrock and Google Vertex AI, as the wire names them: the field list a host
//! renders, and the parse of the answers back into the setup's own draft. A
//! credential is only ever the NAME of an environment variable.

use saya_config::CloudAuth;
use serde_json::{Value, json};

use super::setup::field;
use crate::setup::cloud_route::{CloudChoice, CloudDraft};

/// `(key, label, required, placeholder)` per route, in the order setup asks.
type Fields = &'static [(&'static str, &'static str, bool, Option<&'static str>)];

const AUTH_LABEL: &str = "Authentication (key, entra, aws or adc)";

fn spec(route: CloudChoice) -> Fields {
    match route {
        CloudChoice::Azure => &[
            (
                "baseUrl",
                "Endpoint",
                true,
                Some("https://<resource>.openai.azure.com"),
            ),
            ("api_version", "API version", false, Some("2024-10-21")),
            ("auth", AUTH_LABEL, false, Some("key")),
            ("credentials_env", "Access token variable name", false, None),
            ("tenant_id", "Tenant id", false, None),
            ("client_id", "Client id", false, None),
            (
                "client_secret_env",
                "Client secret variable name",
                false,
                None,
            ),
        ],
        CloudChoice::Bedrock => &[
            ("region", "AWS region", true, Some("us-east-1")),
            ("auth", AUTH_LABEL, false, Some("aws")),
            ("profile", "Shared-credentials profile", false, None),
        ],
        CloudChoice::Vertex => &[
            ("project", "Google Cloud project", true, None),
            ("location", "Location", true, Some("us-central1")),
            ("auth", AUTH_LABEL, false, Some("adc")),
            ("credentials_env", "Access token variable name", false, None),
        ],
    }
}

/// The `cloud.fields` a provider row carries.
pub(super) fn fields(route: CloudChoice) -> Value {
    let rows: Vec<Value> = spec(route)
        .iter()
        .map(|(key, label, required, placeholder)| {
            let mut row = json!({"key": key, "label": label, "required": required});
            if let Some(text) = placeholder {
                row["placeholder"] = json!(text);
            }
            row
        })
        .collect();
    json!({"fields": rows})
}

/// The draft a `cloud` object names; a field the route does not ask, an
/// unknown mode or a value that is not a name is refused.
pub(super) fn draft(route: CloudChoice, cloud: &Value) -> Result<CloudDraft, String> {
    let Some(map) = cloud.as_object() else {
        return Err("cloud must be an object".into());
    };
    for key in map.keys() {
        if key == "baseUrl" || !spec(route).iter().any(|(name, ..)| name == key) {
            return Err(format!("cloud.{key} is not a field of this provider"));
        }
    }
    let get = |key: &str| field(cloud, key).map(|text| text.map(str::to_owned));
    let auth = match get("auth")?.as_deref() {
        None => None,
        Some("key") => Some(CloudAuth::Key),
        Some("entra") => Some(CloudAuth::Entra),
        Some("aws") => Some(CloudAuth::Aws),
        Some("adc") => Some(CloudAuth::Adc),
        Some(_) => return Err("cloud.auth must be key, entra, aws or adc".into()),
    };
    let draft = CloudDraft {
        region: get("region")?,
        profile: get("profile")?,
        project: get("project")?,
        location: get("location")?,
        api_version: get("api_version")?,
        auth,
        credentials_env: get("credentials_env")?,
        tenant_id: get("tenant_id")?,
        client_id: get("client_id")?,
        client_secret_env: get("client_secret_env")?,
    };
    draft.validate().map_err(|error| error.to_string())?;
    Ok(draft)
}
