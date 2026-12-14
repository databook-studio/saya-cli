//! Doctor names each configured role and says, in one line, why a role's
//! endpoint cannot serve it; a config with no roles reports nothing new.

use super::tests::test_report;

const POOL: &str = "[ai]\nprovider = 'ollama'\nmodel = 'main'\n\n\
[[ai.endpoints]]\nname = 'planner'\nprovider = 'anthropic'\nmodel = 'deep'\n\
api_key = { env = 'SAYA_DOCTOR_TEST_PLAN_KEY' }\ndescription = 'deep planning'\n\n\
[[ai.endpoints]]\nname = 'fast'\nprovider = 'ollama'\nmodel = 'qwen'\n";

fn lines(extra: &str) -> Vec<String> {
    test_report(&format!("{POOL}{extra}")).lines
}

#[test]
fn doctor_is_silent_without_roles() {
    assert!(lines("").iter().all(|line| !line.contains("ai role")));
}

#[test]
fn doctor_names_each_role_with_its_endpoint_model_and_description() {
    let report = lines("\n[ai.roles]\nside = 'fast'\nplan = 'planner'\n");
    let plan = report
        .iter()
        .find(|line| line.starts_with("ai role plan:"))
        .unwrap_or_else(|| panic!("no plan line: {report:?}"));
    assert!(plan.contains("planner") && plan.contains("deep"), "{plan}");
    assert!(plan.contains("deep planning"), "{plan}");
    let side = report
        .iter()
        .find(|line| line.starts_with("ai role side:"))
        .expect("a side line");
    assert!(side.contains("fast") && side.contains("qwen"), "{side}");
    assert!(report.iter().all(|line| !line.starts_with("ai role build")));
}

#[test]
fn doctor_says_why_a_role_endpoint_cannot_serve_without_naming_a_key() {
    let report = lines("\n[ai.roles]\nplan = 'planner'\nside = 'fast'\n");
    let plan = report
        .iter()
        .find(|line| line.starts_with("ai role plan:"))
        .expect("a plan line");
    assert!(plan.contains("problem:"), "{plan}");
    assert!(plan.contains("SAYA_DOCTOR_TEST_PLAN_KEY"), "{plan}");
    let side = report
        .iter()
        .find(|line| line.starts_with("ai role side:"))
        .expect("a side line");
    assert!(!side.contains("problem:"), "{side}");
}
