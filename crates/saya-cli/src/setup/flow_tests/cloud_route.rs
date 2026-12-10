// ------------------------------------------------- cloud routes end to end ----

/// A flow with a route already chosen: the provider menu is not shown.
fn route_flow(dir: &Path, route: super::cloud_route::CloudChoice, script: &str) -> (i32, String) {
    let mut opts = options(dir);
    opts.route = Some(route);
    let mut input = Cursor::new(script.to_string());
    let mut output = Vec::new();
    let code = run_with(&mut opts, &mut input, &mut output).unwrap();
    (code, String::from_utf8(output).unwrap())
}

#[test]
fn a_preselected_azure_route_writes_a_config_that_parses_back() {
    use super::cloud_route::CloudChoice;
    let dir = temp_dir("route-azure");
    // deployment, resource, version, key auth, default variable; skip the
    // database; the provider is never probed for a cloud route; confirm.
    let (code, out) = route_flow(
        &dir,
        CloudChoice::Azure,
        "my-deploy\nmy-res\n2024-10-21\n1\n\n7\ny\n",
    );
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("Choose an AI provider"), "the menu was skipped:\n{out}");
    let text = written_config(&dir, &out);
    let file = saya_config::ConfigFile::from_toml(&text).expect("parses");
    let ai = saya_config::resolve(
        saya_config::ResolutionInput::new(ConnectionsFile::default()).with_user(file),
    )
    .expect("resolves")
    .ai;
    assert_eq!(ai.preset, Some("azure"));
    assert_eq!(ai.base_url.as_deref(), Some("https://my-res.openai.azure.com"));
    assert_eq!(
        ai.api_key,
        Some(SecretRef::Env { env: "AZURE_OPENAI_API_KEY".into() })
    );
    assert_eq!(ai.cloud.expect("cloud").api_version.as_deref(), Some("2024-10-21"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_cloud_route_is_not_sent_a_test_request_and_the_review_says_how_to_check_it() {
    use super::cloud_route::CloudChoice;
    let dir = temp_dir("route-no-probe");
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut opts = options(&dir);
    opts.probes = instant_probes(&calls, true, true);
    opts.route = Some(CloudChoice::Vertex);
    let mut input = Cursor::new("\np\nglobal\n1\n7\ny\n".to_string());
    let mut output = Vec::new();
    let code = run_with(&mut opts, &mut input, &mut output).unwrap();
    let out = String::from_utf8(output).unwrap();
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("Send one test request"), "{out}");
    assert!(out.contains("saya config doctor"), "{out}");
    assert!(calls.lock().unwrap().is_empty(), "no probe ran: {:?}", calls.lock().unwrap());
    let _ = fs::remove_dir_all(dir);
}
