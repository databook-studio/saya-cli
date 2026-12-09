//! The `azure` preset: a cloud route whose resource root is the user's, so the
//! row carries no base URL and resolution leaves it unset for doctor to name.

use saya_config::{
    AiProvider, CloudRoute, ConfigFile, ConnectionsFile, PRESETS, ResolutionInput, preset, resolve,
};
use saya_types::SecretRef;

fn ai(toml: &str) -> saya_config::ResolvedAi {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(toml).unwrap());
    resolve(input).unwrap().ai
}

#[test]
fn only_the_cloud_rows_name_a_cloud_route() {
    for row in PRESETS {
        let expected = match row.name {
            "azure" => Some(CloudRoute::Azure),
            "vertex" => Some(CloudRoute::Vertex),
            _ => None,
        };
        assert_eq!(row.cloud, expected, "{}", row.name);
    }
}

#[test]
fn the_azure_preset_fills_the_key_and_model_but_never_a_base_url() {
    let ai = ai("[ai]\nprovider = 'azure'\n");
    assert_eq!(ai.provider, AiProvider::OpenaiCompatible);
    assert_eq!(ai.preset, Some("azure"));
    assert_eq!(ai.base_url, None);
    assert_eq!(
        ai.api_key,
        Some(SecretRef::Env {
            env: "AZURE_OPENAI_API_KEY".into()
        })
    );
    assert_eq!(ai.model, preset("azure").unwrap().model);
    assert_eq!(ai.cloud, None);
}

#[test]
fn a_stated_resource_root_deployment_and_key_win() {
    let ai = ai("[ai]\nprovider = 'azure'\nmodel = 'my-deployment'\n\
         base_url = 'https://res.openai.azure.com'\napi_key = { env = 'MY_AZURE_KEY' }\n\
         [ai.cloud]\napi_version = '2024-10-21'\n");
    assert_eq!(ai.base_url.as_deref(), Some("https://res.openai.azure.com"));
    assert_eq!(ai.model, "my-deployment");
    assert_eq!(
        ai.api_key,
        Some(SecretRef::Env {
            env: "MY_AZURE_KEY".into()
        })
    );
    assert_eq!(ai.cloud.unwrap().api_version.as_deref(), Some("2024-10-21"));
}

#[test]
fn an_endpoint_naming_azure_does_not_inherit_another_providers_base_url() {
    let input = ResolutionInput::new(ConnectionsFile::default()).with_user(
        ConfigFile::from_toml(
            "[ai]\nprovider = 'groq'\n[[ai.endpoints]]\nname = 'cloud'\nprovider = 'azure'\n",
        )
        .unwrap(),
    );
    let endpoints = resolve(input).unwrap().endpoints;
    let endpoint = &endpoints["cloud"];
    assert_eq!(endpoint.preset, Some("azure"));
    assert_eq!(
        endpoint.base_url, None,
        "a resource root is never borrowed from [ai]"
    );
}
