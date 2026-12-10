// --- ai: the cloud routes whose credentials are not a plain key. Vertex
// authenticates with Application Default Credentials unless a token is stated,
// and Entra ID with a token or a client secret; the line names what is missing,
// never a value, and the environment is an injected lookup ---

fn cloud_readiness(config: &str, secrets: &[(&str, &str)], env: &[(&str, &str)]) -> TaskReadiness {
    let map: BTreeMap<String, String> = env
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    let lookup = move |name: &str| map.get(name).cloned();
    let runtime = runtime_from(config, "", BTreeMap::new());
    let resolver = saya_config::MapSecretResolver::new(
        secrets.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())),
    );
    super::ai_readiness_env(&runtime, &resolver, &lookup)
}

const VERTEX: &str =
    "[ai]\nprovider = \"vertex\"\n[ai.cloud]\nproject = \"p\"\nlocation = \"us-central1\"\n";

#[test]
fn vertex_without_a_token_or_an_adc_file_names_the_two_ways_forward() {
    let readiness = cloud_readiness(VERTEX, &[], &[("HOME", "/nonexistent-home")]);
    let credentials = check_named(&readiness, "credentials");
    assert_eq!(credentials.status, CheckStatus::Fail, "{credentials:?}");
    assert!(
        credentials.detail.contains("gcloud auth application-default login"),
        "{credentials:?}"
    );
    assert!(!credentials.detail.contains("does not resolve"), "{credentials:?}");
}

#[test]
fn vertex_with_an_adc_file_is_ready_without_the_token_variable() {
    let dir = std::env::temp_dir().join(format!("saya-doctor-adc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("adc.json");
    std::fs::write(&file, "{}").unwrap();
    let path = file.to_string_lossy().into_owned();
    let readiness = cloud_readiness(VERTEX, &[], &[("GOOGLE_APPLICATION_CREDENTIALS", &path)]);
    let _ = std::fs::remove_dir_all(&dir);
    let credentials = check_named(&readiness, "credentials");
    assert_eq!(credentials.status, CheckStatus::Ok, "{credentials:?}");
}

#[test]
fn vertex_without_a_project_names_the_setting() {
    let readiness = cloud_readiness("[ai]\nprovider = \"vertex\"\n", &[], &[]);
    let credentials = check_named(&readiness, "credentials");
    assert_eq!(credentials.status, CheckStatus::Fail);
    assert!(credentials.detail.contains("ai.cloud.project"), "{credentials:?}");
}

#[test]
fn azure_entra_with_an_unset_token_names_the_reference_not_the_value() {
    let config = "[ai]\nprovider = \"azure\"\nbase_url = \"https://r.openai.azure.com\"\n\
                  [ai.cloud]\nauth = \"entra\"\ncredentials = { env = \"AZ_TOKEN\" }\n";
    let readiness = cloud_readiness(config, &[], &[]);
    let credentials = check_named(&readiness, "credentials");
    assert_eq!(credentials.status, CheckStatus::Fail);
    assert!(credentials.detail.contains("AZ_TOKEN"), "{credentials:?}");
    let ready = cloud_readiness(config, &[("AZ_TOKEN", "token-sentinel-99")], &[]);
    assert_eq!(check_named(&ready, "credentials").status, CheckStatus::Ok);
    assert!(!format!("{ready:?}").contains("token-sentinel-99"));
}

#[test]
fn azure_with_a_key_keeps_the_ordinary_key_check() {
    let config = "[ai]\nprovider = \"azure\"\nbase_url = \"https://r.openai.azure.com\"\n";
    let readiness = cloud_readiness(config, &[], &[]);
    let credentials = check_named(&readiness, "credentials");
    assert_eq!(credentials.status, CheckStatus::Fail);
    assert!(credentials.detail.contains("AZURE_OPENAI_API_KEY"), "{credentials:?}");
}

// --- ai: the endpoint line names the host the Vertex route really uses ---

fn endpoint_detail(config: &str) -> (CheckStatus, String) {
    let readiness = cloud_readiness(config, &[], &[]);
    let endpoint = check_named(&readiness, "endpoint");
    (endpoint.status, endpoint.detail.clone())
}

#[test]
fn vertex_endpoint_follows_the_location() {
    let (status, detail) = endpoint_detail(VERTEX);
    assert_eq!(status, CheckStatus::Ok);
    assert_eq!(detail, "configured endpoint: us-central1-aiplatform.googleapis.com:443");
    let global = VERTEX.replace("us-central1", "global");
    assert_eq!(
        endpoint_detail(&global).1,
        "configured endpoint: aiplatform.googleapis.com:443"
    );
}

#[test]
fn a_stated_base_url_replaces_the_vertex_host_and_a_missing_location_is_named() {
    let stated = VERTEX.replace(
        "[ai.cloud]",
        "base_url = \"https://vertex.internal.example:8443\"\n[ai.cloud]",
    );
    assert_eq!(
        endpoint_detail(&stated).1,
        "configured endpoint: vertex.internal.example:8443"
    );
    let (status, detail) = endpoint_detail("[ai]\nprovider = \"vertex\"\n[ai.cloud]\nproject = \"p\"\n");
    assert_eq!(status, CheckStatus::Warn);
    assert!(detail.contains("ai.cloud.location"), "{detail}");
}

fn provider_detail(config: &str) -> String {
    let readiness = cloud_readiness(config, &[], &[("HOME", "/nonexistent-home")]);
    check_named(&readiness, "provider").detail.clone()
}

#[test]
fn a_claude_model_on_vertex_is_labelled_with_the_anthropic_wire() {
    let config = "[ai]\nprovider = \"vertex\"\nmodel = \"claude-sonnet-4@20250514\"\n\
                  [ai.cloud]\nproject = \"p\"\nlocation = \"europe-west4\"\n";
    assert_eq!(
        provider_detail(config),
        "vertex (anthropic), model claude-sonnet-4@20250514"
    );
}

#[test]
fn a_gemini_model_on_vertex_keeps_the_gemini_label() {
    let config = "[ai]\nprovider = \"vertex\"\nmodel = \"gemini-2.5-flash\"\n\
                  [ai.cloud]\nproject = \"p\"\nlocation = \"europe-west4\"\n";
    assert_eq!(provider_detail(config), "vertex (gemini), model gemini-2.5-flash");
}
