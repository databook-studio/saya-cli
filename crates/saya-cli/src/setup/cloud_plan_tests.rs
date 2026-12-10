//! What a cloud-route draft writes: the same `[ai]` and `[ai.cloud]` tables
//! `docs/reference/config-providers.md` describes, parsed back with the real
//! config parser, with every credential a reference.

use std::fs;

use saya_config::{
    CloudAuth, ConfigFile, ConnectionsFile, ResolutionInput, ResolvedAi, SecretRef, resolve,
};

use super::cloud_route::{CloudChoice, CloudDraft};
use super::draft::ProviderDraft;
use super::{SetupDraft, SetupError, plan};

fn written(provider: ProviderDraft) -> Result<String, SetupError> {
    let dir = std::env::temp_dir().join(format!(
        "saya-cloud-plan-{}-{}",
        std::process::id(),
        provider.provider.as_str()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let planned = plan(
        &dir,
        &SetupDraft {
            provider: Some(provider),
            profile: None,
        },
    );
    let _ = fs::remove_dir_all(&dir);
    let planned = planned?;
    Ok(planned
        .writes
        .into_iter()
        .next()
        .expect("a config.toml write")
        .content)
}

fn resolved(text: &str) -> ResolvedAi {
    let file = ConfigFile::from_toml(text).expect("the written config parses");
    resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(file))
        .expect("the written config resolves")
        .ai
}

fn azure(cloud: CloudDraft, key: Option<&str>) -> ProviderDraft {
    ProviderDraft {
        provider: CloudChoice::Azure.provider(),
        model: "my-deploy".into(),
        base_url: Some("https://my-res.openai.azure.com".into()),
        api_key_env: key.map(str::to_owned),
        api_key_keyring: None,
        cloud: Some(cloud),
    }
}

#[test]
fn azure_with_a_key_writes_the_documented_tables() {
    let text = written(azure(
        CloudDraft {
            api_version: Some("2024-10-21".into()),
            auth: Some(CloudAuth::Key),
            ..CloudDraft::default()
        },
        Some("AZURE_OPENAI_API_KEY"),
    ))
    .expect("plans");
    assert!(
        text.contains("[ai]") && text.contains("[ai.cloud]"),
        "{text}"
    );
    let ai = resolved(&text);
    assert_eq!(ai.preset, Some("azure"));
    assert_eq!(ai.model, "my-deploy");
    assert_eq!(
        ai.base_url.as_deref(),
        Some("https://my-res.openai.azure.com")
    );
    assert_eq!(
        ai.api_key,
        Some(SecretRef::Env {
            env: "AZURE_OPENAI_API_KEY".into()
        })
    );
    let cloud = ai.cloud.expect("cloud");
    assert_eq!(cloud.api_version.as_deref(), Some("2024-10-21"));
    assert_eq!(cloud.auth, Some(CloudAuth::Key));
}

#[test]
fn azure_entra_writes_every_credential_as_a_reference() {
    let text = written(azure(
        CloudDraft {
            auth: Some(CloudAuth::Entra),
            tenant_id: Some("tenant-1".into()),
            client_id: Some("client-1".into()),
            client_secret_env: Some("AZ_SECRET".into()),
            credentials_env: Some("AZ_TOKEN".into()),
            ..CloudDraft::default()
        },
        None,
    ))
    .expect("plans");
    assert!(
        text.contains("credentials = { env = \"AZ_TOKEN\" }"),
        "{text}"
    );
    assert!(
        text.contains("client_secret = { env = \"AZ_SECRET\" }"),
        "{text}"
    );
    let cloud = resolved(&text).cloud.expect("cloud");
    assert_eq!(cloud.auth, Some(CloudAuth::Entra));
    assert_eq!(
        cloud.credentials,
        Some(SecretRef::Env {
            env: "AZ_TOKEN".into()
        })
    );
    assert_eq!(
        cloud.client_secret,
        Some(SecretRef::Env {
            env: "AZ_SECRET".into()
        })
    );
    assert_eq!(cloud.tenant_id.as_deref(), Some("tenant-1"));
}

#[test]
fn bedrock_writes_the_provider_region_and_profile_and_no_key_for_the_chain() {
    let text = written(ProviderDraft {
        provider: CloudChoice::Bedrock.provider(),
        model: "amazon.nova-lite-v1:0".into(),
        base_url: None,
        api_key_env: None,
        api_key_keyring: None,
        cloud: Some(CloudDraft {
            region: Some("us-east-1".into()),
            profile: Some("work".into()),
            auth: Some(CloudAuth::Aws),
            ..CloudDraft::default()
        }),
    })
    .expect("plans");
    assert!(!text.contains("api_key"), "{text}");
    let ai = resolved(&text);
    assert_eq!(ai.provider, saya_config::AiProvider::Bedrock);
    let cloud = ai.cloud.expect("cloud");
    assert_eq!(cloud.region.as_deref(), Some("us-east-1"));
    assert_eq!(cloud.profile.as_deref(), Some("work"));
    assert_eq!(cloud.auth, Some(CloudAuth::Aws));
}

#[test]
fn bedrock_with_an_api_key_writes_a_reference() {
    let text = written(ProviderDraft {
        provider: CloudChoice::Bedrock.provider(),
        model: "amazon.nova-lite-v1:0".into(),
        base_url: None,
        api_key_env: Some("AWS_BEARER_TOKEN_BEDROCK".into()),
        api_key_keyring: None,
        cloud: Some(CloudDraft {
            region: Some("eu-west-1".into()),
            auth: Some(CloudAuth::Key),
            ..CloudDraft::default()
        }),
    })
    .expect("plans");
    let ai = resolved(&text);
    assert_eq!(
        ai.api_key,
        Some(SecretRef::Env {
            env: "AWS_BEARER_TOKEN_BEDROCK".into()
        })
    );
    assert_eq!(ai.cloud.expect("cloud").auth, Some(CloudAuth::Key));
}

#[test]
fn vertex_writes_project_location_and_a_ready_token_reference() {
    let text = written(ProviderDraft {
        provider: CloudChoice::Vertex.provider(),
        model: "gemini-2.5-flash".into(),
        base_url: None,
        api_key_env: None,
        api_key_keyring: None,
        cloud: Some(CloudDraft {
            project: Some("my-project".into()),
            location: Some("us-central1".into()),
            auth: Some(CloudAuth::Adc),
            credentials_env: Some("GOOGLE_OAUTH_ACCESS_TOKEN".into()),
            ..CloudDraft::default()
        }),
    })
    .expect("plans");
    let ai = resolved(&text);
    assert_eq!(ai.preset, Some("vertex"));
    let cloud = ai.cloud.expect("cloud");
    assert_eq!(cloud.project.as_deref(), Some("my-project"));
    assert_eq!(cloud.location.as_deref(), Some("us-central1"));
    assert_eq!(
        cloud.credentials,
        Some(SecretRef::Env {
            env: "GOOGLE_OAUTH_ACCESS_TOKEN".into()
        })
    );
}

#[test]
fn a_keyring_entry_is_written_as_a_keyring_reference_for_an_azure_key() {
    let mut draft = azure(
        CloudDraft {
            auth: Some(CloudAuth::Key),
            ..CloudDraft::default()
        },
        None,
    );
    draft.api_key_keyring = Some("azure".into());
    let text = written(draft).expect("plans");
    assert_eq!(
        resolved(&text).api_key,
        Some(SecretRef::Keyring {
            keyring: "azure".into()
        })
    );
}

#[test]
fn a_secret_where_a_credential_name_belongs_is_refused_without_echoing_it() {
    let secret = "sk-live-0123456789abcdef";
    let error = written(azure(
        CloudDraft {
            auth: Some(CloudAuth::Entra),
            credentials_env: Some(secret.into()),
            ..CloudDraft::default()
        },
        None,
    ))
    .expect_err("a value is not a variable name");
    assert!(!error.to_string().contains(secret), "{error}");
}

#[test]
fn a_route_missing_what_it_needs_is_refused_by_name_before_anything_is_written() {
    let mut no_endpoint = azure(CloudDraft::default(), Some("AZURE_OPENAI_API_KEY"));
    no_endpoint.base_url = None;
    let error = written(no_endpoint).expect_err("no endpoint").to_string();
    assert!(error.contains("ai.base_url"), "{error}");
    let vertex = ProviderDraft {
        provider: CloudChoice::Vertex.provider(),
        model: "gemini-2.5-flash".into(),
        base_url: None,
        api_key_env: None,
        api_key_keyring: None,
        cloud: Some(CloudDraft {
            project: Some("p".into()),
            ..CloudDraft::default()
        }),
    };
    let error = written(vertex).expect_err("no location").to_string();
    assert!(error.contains("ai.cloud.location"), "{error}");
    let bedrock = ProviderDraft {
        provider: CloudChoice::Bedrock.provider(),
        model: "amazon.nova-lite-v1:0".into(),
        base_url: None,
        api_key_env: None,
        api_key_keyring: None,
        cloud: Some(CloudDraft::default()),
    };
    let error = written(bedrock).expect_err("no region").to_string();
    assert!(error.contains("ai.cloud.region"), "{error}");
}
