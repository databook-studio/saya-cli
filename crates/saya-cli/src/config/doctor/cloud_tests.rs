use super::{cloud_lines, route_lines};
use saya_config::{CloudRoute, ConfigFile, ConnectionsFile, ResolutionInput, ResolvedAi, resolve};

fn ai(config: &str) -> ResolvedAi {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(config).unwrap());
    resolve(input).unwrap().ai
}

#[test]
fn a_plain_api_gets_no_cloud_section() {
    assert!(cloud_lines(&ai("[ai]\nprovider = 'groq'\n")).is_empty());
    assert!(route_lines(None, &ai("[ai]\nprovider = 'groq'\n")).is_empty());
}

#[test]
fn a_cloud_route_reports_its_credential_source_and_what_is_missing() {
    let ai = ai("[ai]\napi_key = { env = 'AZURE_OPENAI_API_KEY' }\n\
         [ai.cloud]\nauth = 'entra'\ntenant_id = 't'\nclient_id = 'c'\n");
    let lines = route_lines(Some(CloudRoute::Azure), &ai);
    let text = lines.join("\n");
    assert!(text.contains("ai cloud: Azure OpenAI auth entra"), "{text}");
    assert!(text.contains("ai.base_url is not set"), "{text}");
    assert!(text.contains("missing ai.cloud.client_secret"), "{text}");
    assert!(
        lines.iter().skip(1).all(|line| line.starts_with("  ")),
        "{text}"
    );
}

#[test]
fn doctor_reports_an_unfinished_azure_config_from_the_real_report() {
    let report = super::super::tests::test_report("[ai]\nprovider = 'azure'\n");
    let text = report.lines.join("\n");
    assert!(
        text.contains("ai cloud: Azure OpenAI auth key, API key from env:AZURE_OPENAI_API_KEY"),
        "{text}"
    );
    assert!(
        text.contains("  ai cloud: ai.base_url is not set"),
        "{text}"
    );
}

fn env_of(pairs: &'static [(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    move |name| {
        pairs
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| (*value).to_owned())
    }
}

#[test]
fn vertex_names_the_credentials_file_path_when_no_ready_token_is_stated() {
    let ai = ai("[ai]\nprovider = 'vertex'\n[ai.cloud]\nproject = 'p'\nlocation = 'l'\n");
    let lines = super::vertex_lines(
        &ai,
        &env_of(&[("GOOGLE_APPLICATION_CREDENTIALS", "/creds/adc.json")]),
    );
    assert_eq!(
        lines,
        vec!["ai cloud: Application Default Credentials file /creds/adc.json".to_owned()]
    );
    let lines = super::vertex_lines(&ai, &env_of(&[("HOME", "/home/u")]));
    assert!(
        lines[0]
            .replace('\\', "/")
            .ends_with(".config/gcloud/application_default_credentials.json"),
        "{lines:?}"
    );
}

#[test]
fn vertex_names_no_file_for_a_ready_token_and_other_routes_have_no_such_line() {
    let ready = ai("[ai]\nprovider = 'vertex'\n[ai.cloud]\ncredentials = { env = 'T' }\n");
    assert!(super::vertex_lines(&ready, &env_of(&[("HOME", "/h")])).is_empty());
    let azure = ai("[ai]\nprovider = 'azure'\n");
    assert!(super::vertex_lines(&azure, &env_of(&[("HOME", "/h")])).is_empty());
}

#[test]
fn doctor_reports_an_unfinished_vertex_config_from_the_real_report() {
    let report = super::super::tests::test_report("[ai]\nprovider = 'vertex'\n");
    let text = report.lines.join("\n");
    assert!(
        text.contains("ai cloud: Google Vertex AI auth adc"),
        "{text}"
    );
    assert!(
        text.contains("  ai cloud: ai.cloud.project is not set"),
        "{text}"
    );
    assert!(
        text.contains("Application Default Credentials file"),
        "{text}"
    );
}

#[test]
fn a_bedrock_provider_gets_its_section_through_the_cloud_lines() {
    let env = |name: &str| (name == "AWS_REGION").then(|| "us-west-2".to_owned());
    let ai = ai("[ai]\nprovider = 'bedrock'\napi_key = { env = 'BEDROCK_KEY' }\n");
    let text = super::cloud_lines_with(&ai, &env).join("\n");
    assert!(
        text.contains("ai cloud: Amazon Bedrock auth aws, region us-west-2 (AWS_REGION)"),
        "{text}"
    );
    assert!(
        text.contains("credentials: Bedrock API key from env:BEDROCK_KEY"),
        "{text}"
    );
}

#[test]
fn doctor_names_the_api_an_azure_route_uses() {
    let chat = super::super::tests::test_report("[ai]\nprovider = 'azure'\n").lines;
    let line = chat
        .iter()
        .find(|line| line.contains("ai api"))
        .expect("api line");
    assert!(
        line.contains("chat completions") && line.contains("Azure"),
        "{line}"
    );
    let responses =
        super::super::tests::test_report("[ai]\nprovider = 'azure'\napi = 'responses'\n").lines;
    let line = responses
        .iter()
        .find(|line| line.contains("ai api"))
        .expect("api line");
    assert!(
        line.contains("responses") && line.contains("Azure"),
        "{line}"
    );
    assert_eq!(
        responses
            .iter()
            .filter(|line| line.contains("ai api"))
            .count(),
        1
    );
}
