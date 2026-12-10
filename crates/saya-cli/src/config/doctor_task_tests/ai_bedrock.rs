// --- ai: Amazon Bedrock reads its region and credential chain through an
// injected lookup, so no test touches the process environment ---

fn bedrock_readiness(config: &str, env: &[(&str, &str)]) -> TaskReadiness {
    let map: BTreeMap<String, String> = env
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    let lookup = move |name: &str| map.get(name).cloned();
    let runtime = runtime_from(config, "", BTreeMap::new());
    super::ai_readiness_env(
        &runtime,
        &saya_config::MapSecretResolver::new(Vec::new()),
        &lookup,
    )
}

const BEDROCK: &str = "[ai]\nprovider = \"bedrock\"\n[ai.cloud]\nregion = \"us-east-1\"\n";

#[test]
fn bedrock_credentials_name_the_chain_source_without_a_value() {
    let readiness = bedrock_readiness(
        BEDROCK,
        &[
            ("AWS_ACCESS_KEY_ID", "AKTASKSENTINEL"),
            ("AWS_SECRET_ACCESS_KEY", "secret-task-sentinel"),
        ],
    );
    let credentials = check_named(&readiness, "credentials");
    assert_eq!(credentials.status, CheckStatus::Ok);
    assert!(credentials.detail.contains("AWS_ACCESS_KEY_ID"), "{credentials:?}");
    let shown = format!("{readiness:?}");
    assert!(!shown.contains("AKTASKSENTINEL") && !shown.contains("secret-task-sentinel"));
    let endpoint = check_named(&readiness, "endpoint");
    assert_eq!(endpoint.status, CheckStatus::Ok);
    assert_eq!(
        endpoint.detail,
        "configured endpoint: bedrock-runtime.us-east-1.amazonaws.com:443"
    );
}

#[test]
fn bedrock_without_credentials_fails_with_a_hint_and_without_an_api_key_complaint() {
    let readiness = bedrock_readiness(
        BEDROCK,
        &[
            ("HOME", "/nonexistent-home"),
            ("AWS_EC2_METADATA_DISABLED", "true"),
        ],
    );
    let credentials = check_named(&readiness, "credentials");
    assert_eq!(credentials.status, CheckStatus::Fail);
    assert!(credentials.detail.contains("no AWS credentials found"), "{credentials:?}");
    assert!(credentials.hint.is_some(), "{credentials:?}");
    assert!(!credentials.detail.contains("no credentials required"));
    assert!(!readiness.ready);
}

#[test]
fn bedrock_without_a_region_warns_on_the_endpoint() {
    let readiness = bedrock_readiness("[ai]\nprovider = \"bedrock\"\n", &[]);
    let endpoint = check_named(&readiness, "endpoint");
    assert_eq!(endpoint.status, CheckStatus::Warn);
    assert!(endpoint.hint.as_deref().unwrap_or_default().contains("ai.cloud"), "{endpoint:?}");
}

#[test]
fn bedrock_with_a_stated_base_url_keeps_the_generic_endpoint_line() {
    let readiness = bedrock_readiness(
        "[ai]\nprovider = \"bedrock\"\nbase_url = \"https://vpce.example:8443\"\n",
        &[("AWS_ACCESS_KEY_ID", "AK"), ("AWS_SECRET_ACCESS_KEY", "S")],
    );
    assert_eq!(
        check_named(&readiness, "endpoint").detail,
        "configured endpoint: vpce.example:8443"
    );
}

#[test]
fn bedrock_with_an_api_key_reference_resolves_it_like_any_other_key() {
    let map = BTreeMap::from([("BK".to_owned(), "absk-value".to_owned())]);
    let runtime = runtime_from(
        "[ai]\nprovider = \"bedrock\"\napi_key = { env = \"BK\" }\n[ai.cloud]\nregion = \"us-east-1\"\n",
        "",
        map,
    );
    let readiness = readiness(&runtime, DoctorTask::Ai, Path::new("/"));
    let credentials = check_named(&readiness, "credentials");
    assert_eq!(credentials.status, CheckStatus::Ok);
    assert!(credentials.detail.contains("env:BK"), "{credentials:?}");
}

#[test]
fn bedrock_on_a_container_names_the_endpoint_without_contacting_it() {
    let readiness = bedrock_readiness(
        BEDROCK,
        &[
            ("HOME", "/nonexistent-home"),
            ("AWS_CONTAINER_CREDENTIALS_RELATIVE_URI", "/v2/credentials/abc"),
        ],
    );
    let credentials = check_named(&readiness, "credentials");
    assert_eq!(credentials.status, CheckStatus::Ok, "{credentials:?}");
    assert!(credentials.detail.contains("container endpoint"), "{credentials:?}");
    assert!(!credentials.detail.contains("v2/credentials"), "{credentials:?}");
}
