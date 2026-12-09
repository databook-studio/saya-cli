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
