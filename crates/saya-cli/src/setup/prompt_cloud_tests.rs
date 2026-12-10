//! The cloud-route questions: each route asks the fields it needs, writes the
//! answers into a draft, and only ever takes a credential as an environment
//! variable NAME.

use std::io::Cursor;

use saya_config::CloudAuth;

use super::cloud_route::CloudChoice;
use super::draft::ProviderDraft;
use super::prompt::Prompter;
use super::prompt_provider::{ProviderChoice, collect_provider_for};

fn ask(route: CloudChoice, script: &str) -> (Option<ProviderChoice>, String) {
    let mut input = Cursor::new(script.to_owned());
    let mut output = Vec::new();
    let mut prompter = Prompter::new(&mut input, &mut output);
    let choice = collect_provider_for(&mut prompter, None, Some(route))
        .ok()
        .flatten();
    (choice, String::from_utf8(output).unwrap())
}

fn draft(route: CloudChoice, script: &str) -> ProviderDraft {
    let (choice, out) = ask(route, script);
    choice
        .unwrap_or_else(|| panic!("no draft from {script:?}; output:\n{out}"))
        .draft
}

#[test]
fn azure_with_a_key_asks_endpoint_deployment_version_and_a_key_variable() {
    let (choice, out) = ask(CloudChoice::Azure, "my-deploy\nmy-res\n2024-10-21\n1\n\n");
    let draft = choice.expect("collected").draft;
    assert_eq!(draft.provider.as_str(), "azure");
    assert_eq!(draft.model, "my-deploy");
    assert_eq!(
        draft.base_url.as_deref(),
        Some("https://my-res.openai.azure.com")
    );
    assert_eq!(draft.api_key_env.as_deref(), Some("AZURE_OPENAI_API_KEY"));
    let cloud = draft.cloud.expect("an [ai.cloud] draft");
    assert_eq!(cloud.api_version.as_deref(), Some("2024-10-21"));
    assert_eq!(cloud.auth, Some(CloudAuth::Key));
    assert!(
        out.contains("Deployment name") && out.contains("endpoint"),
        "{out}"
    );
}

#[test]
fn azure_entra_with_a_ready_token_names_the_token_variable_and_no_key() {
    let draft = draft(
        CloudChoice::Azure,
        "d\nhttps://r.openai.azure.com\n\n2\nAZ_TOKEN\n",
    );
    assert_eq!(draft.api_key_env, None);
    let cloud = draft.cloud.expect("cloud");
    assert_eq!(cloud.auth, Some(CloudAuth::Entra));
    assert_eq!(cloud.credentials_env.as_deref(), Some("AZ_TOKEN"));
    assert_eq!(
        cloud.api_version, None,
        "blank selects the versionless surface"
    );
}

#[test]
fn azure_entra_client_secret_asks_tenant_client_and_a_secret_variable() {
    let draft = draft(
        CloudChoice::Azure,
        "d\nr\n\n2\n\n00000000-0000-0000-0000-000000000000\nclient-1\nAZ_SECRET\n",
    );
    let cloud = draft.cloud.expect("cloud");
    assert_eq!(cloud.auth, Some(CloudAuth::Entra));
    assert_eq!(cloud.credentials_env, None);
    assert_eq!(
        cloud.tenant_id.as_deref(),
        Some("00000000-0000-0000-0000-000000000000")
    );
    assert_eq!(cloud.client_id.as_deref(), Some("client-1"));
    assert_eq!(cloud.client_secret_env.as_deref(), Some("AZ_SECRET"));
}

#[test]
fn bedrock_with_the_credential_chain_asks_region_and_profile_and_no_key() {
    let (choice, out) = ask(CloudChoice::Bedrock, "\nus-east-1\n1\nwork\n");
    let draft = choice.expect("collected").draft;
    assert_eq!(draft.provider.as_str(), "bedrock");
    assert_eq!(
        draft.model,
        saya_config::default_model(saya_config::AiProvider::Bedrock)
    );
    assert_eq!(draft.api_key_env, None);
    let cloud = draft.cloud.expect("cloud");
    assert_eq!(cloud.region.as_deref(), Some("us-east-1"));
    assert_eq!(cloud.profile.as_deref(), Some("work"));
    assert_eq!(cloud.auth, Some(CloudAuth::Aws));
    assert!(out.contains("AWS_PROFILE"), "{out}");
}

#[test]
fn bedrock_with_an_api_key_names_the_key_variable() {
    let draft = draft(CloudChoice::Bedrock, "\neu-west-1\n2\n\n");
    let cloud = draft.cloud.expect("cloud");
    assert_eq!(cloud.auth, Some(CloudAuth::Key));
    assert_eq!(cloud.profile, None);
    assert_eq!(
        draft.api_key_env.as_deref(),
        Some("AWS_BEARER_TOKEN_BEDROCK")
    );
}

#[test]
fn vertex_with_adc_asks_project_and_location_and_no_credentials() {
    let draft = draft(CloudChoice::Vertex, "\nmy-project\nus-central1\n1\n");
    assert_eq!(draft.provider.as_str(), "vertex");
    assert_eq!(draft.model, "gemini-2.5-flash");
    let cloud = draft.cloud.expect("cloud");
    assert_eq!(cloud.project.as_deref(), Some("my-project"));
    assert_eq!(cloud.location.as_deref(), Some("us-central1"));
    assert_eq!(cloud.auth, Some(CloudAuth::Adc));
    assert_eq!(cloud.credentials_env, None);
    assert_eq!(draft.api_key_env, None);
}

#[test]
fn vertex_with_a_ready_token_names_the_token_variable() {
    let draft = draft(CloudChoice::Vertex, "\np\nglobal\n2\n\n");
    let cloud = draft.cloud.expect("cloud");
    assert_eq!(
        cloud.credentials_env.as_deref(),
        Some("GOOGLE_OAUTH_ACCESS_TOKEN")
    );
    assert_eq!(cloud.location.as_deref(), Some("global"));
}

#[test]
fn a_secret_typed_where_a_variable_name_is_asked_is_refused_and_never_echoed() {
    let secret = "sk-live-0123456789abcdef";
    let script = format!("d\nr\n\n1\n{secret}\n{secret}\n{secret}\n");
    let (choice, out) = ask(CloudChoice::Azure, &script);
    assert!(choice.is_none(), "three refusals cancel the section");
    assert!(!out.contains(secret), "a secret was echoed:\n{out}");
}

#[test]
fn a_blank_required_field_is_asked_again() {
    let draft = draft(CloudChoice::Bedrock, "\n\nap-south-1\n1\n\n");
    assert_eq!(
        draft.cloud.expect("cloud").region.as_deref(),
        Some("ap-south-1")
    );
}

#[test]
fn the_provider_menu_lists_the_three_routes_and_each_can_be_picked_by_name() {
    for (name, expected) in [
        ("azure", "azure"),
        ("bedrock", "bedrock"),
        ("vertex", "vertex"),
    ] {
        let mut input = Cursor::new(format!("{name}\n\n"));
        let mut output = Vec::new();
        let mut prompter = Prompter::new(&mut input, &mut output);
        let _ = collect_provider_for(&mut prompter, None, None);
        let out = String::from_utf8(output).unwrap();
        assert!(
            out.contains(expected),
            "{expected} missing from the menu:\n{out}"
        );
        let asks_for_its_own_fields = match name {
            "azure" => out.contains("Deployment name"),
            "bedrock" => out.contains("region"),
            _ => out.contains("project"),
        };
        assert!(
            asks_for_its_own_fields,
            "{name} did not ask its questions:\n{out}"
        );
    }
}
