//! The doctor-facing lines of a cloud route: what is missing, and where each
//! credential comes from. Settings and reference labels only, never a value.

use saya_config::{
    CloudRoute, ConfigFile, ConnectionsFile, ResolutionInput, ResolvedCloud, resolve,
};
use saya_types::SecretRef;

fn azure_cloud(toml: &str) -> ResolvedCloud {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(toml).unwrap());
    resolve(input).unwrap().ai.cloud.unwrap()
}

#[test]
fn doctor_names_each_missing_azure_setting_and_never_a_value() {
    let route = CloudRoute::Azure;
    let none = route.problems(None, None);
    assert_eq!(none.len(), 1, "{none:?}");
    assert!(none[0].contains("ai.base_url"), "{none:?}");
    assert!(
        route
            .problems(Some("https://r.openai.azure.com"), None)
            .is_empty()
    );

    let entra = azure_cloud("[ai.cloud]\nauth = 'entra'\n");
    let problems = route.problems(Some("https://r.openai.azure.com"), Some(&entra));
    assert_eq!(problems.len(), 1, "{problems:?}");
    for name in [
        "ai.cloud.credentials",
        "tenant_id",
        "client_id",
        "client_secret",
    ] {
        assert!(problems[0].contains(name), "{problems:?}");
    }
    let partial = azure_cloud("[ai.cloud]\nauth = 'entra'\ntenant_id = 't'\nclient_id = 'c'\n");
    let problems = route.problems(Some("https://r.openai.azure.com"), Some(&partial));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("client_secret") && !problems[0].contains("tenant_id"));

    let ready = azure_cloud("[ai.cloud]\nauth = 'entra'\ncredentials = { env = 'T' }\n");
    assert!(
        route
            .problems(Some("https://r.openai.azure.com"), Some(&ready))
            .is_empty()
    );

    let wrong = azure_cloud("[ai.cloud]\nauth = 'aws'\n");
    let problems = route.problems(Some("https://r.openai.azure.com"), Some(&wrong));
    assert!(
        problems[0].contains("key") && problems[0].contains("entra"),
        "{problems:?}"
    );
}

#[test]
fn doctor_names_where_each_credential_comes_from_without_a_value_or_path() {
    let route = CloudRoute::Azure;
    let key = SecretRef::Env {
        env: "AZURE_OPENAI_API_KEY".into(),
    };
    let lines = route.credential_lines(Some(&key), None);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("env:AZURE_OPENAI_API_KEY") && lines[0].contains("key"));

    let cloud = azure_cloud(
        "[ai.cloud]\nauth = 'entra'\ncredentials = { file = '/home/someone/token.txt' }\n\
         client_secret = { keyring = 'entra-secret' }\n",
    );
    let lines = route.credential_lines(Some(&key), Some(&cloud)).join("\n");
    assert!(lines.contains("entra"), "{lines}");
    assert!(lines.contains("file:[redacted path]"), "{lines}");
    assert!(lines.contains("keyring:entra-secret"), "{lines}");
    assert!(!lines.contains("someone"), "{lines}");
    assert!(
        !lines.contains("AZURE_OPENAI_API_KEY"),
        "entra does not use the key: {lines}"
    );
}
