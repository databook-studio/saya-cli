// --- a cloud route written by the guided setup: the swapped runtime builds the
// provider from its preset and `[ai.cloud]` for the next turn, so both are live,
// and the report says so ---

const AZURE: &str = "[ai]\nprovider = \"azure\"\nmodel = \"d\"\n\
                     base_url = \"https://r.openai.azure.com\"\n\
                     [ai.cloud]\napi_version = \"2024-10-21\"\n";

#[test]
fn a_route_the_setup_wrote_is_applied_from_the_next_turn_not_pending_for_a_new_session() {
    let old = runtime_from("", "");
    let new = runtime_from(AZURE, "");
    let plan = plan_reload(&old, &new, &state_with("m"));
    let applied: Vec<&str> = plan.applied.iter().map(|line| line.key.as_str()).collect();
    for key in ["preset", "cloud"] {
        assert!(applied.contains(&key), "{key} is live: {applied:?}");
    }
    let pending: Vec<&str> = plan.pending.iter().map(|line| line.key.as_str()).collect();
    assert!(!pending.contains(&"preset") && !pending.contains(&"cloud"), "{pending:?}");
    assert!(
        plan.pending.iter().all(|line| !line.note.as_deref().unwrap_or_default().contains("unrecognised")),
        "{:?}",
        plan.pending
    );
}

#[test]
fn a_changed_cloud_table_is_reported_with_credential_labels_not_values() {
    let before = format!("{AZURE}auth = \"entra\"\ncredentials = {{ env = \"AZ_TOKEN\" }}\n");
    let after = before.replace("2024-10-21", "2025-01-01");
    let plan = plan_reload(&runtime_from(&before, ""), &runtime_from(&after, ""), &state_with("d"));
    let line = plan.applied.iter().find(|line| line.key == "cloud").expect("a cloud change");
    let shown = format!("{line:?}");
    assert!(shown.contains("2025-01-01") && shown.contains("env:AZ_TOKEN"), "{shown}");
}
