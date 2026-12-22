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

#[test]
fn doctor_names_review_and_escalate_like_the_phase_roles() {
    let report = lines("\n[ai.roles]\nreview = 'fast'\nescalate = 'planner'\n");
    let review = report
        .iter()
        .find(|line| line.starts_with("ai role review:"))
        .unwrap_or_else(|| panic!("no review line: {report:?}"));
    assert!(
        review.contains("fast") && review.contains("qwen"),
        "{review}"
    );
    let escalate = report
        .iter()
        .find(|line| line.starts_with("ai role escalate:"))
        .expect("an escalate line");
    assert!(escalate.contains("problem:"), "{escalate}");
}

#[test]
fn doctor_lists_the_fallback_chain_and_skips_an_unusable_entry_with_a_warning() {
    let report = lines("\n[ai.roles]\nfallback = ['planner', 'fast']\n");
    let chain = report
        .iter()
        .find(|line| line.starts_with("ai role fallback:"))
        .unwrap_or_else(|| panic!("no fallback line: {report:?}"));
    assert!(
        chain.contains("planner") && chain.contains("fast"),
        "{chain}"
    );
    let warning = report
        .iter()
        .find(|line| line.starts_with("ai role fallback skipped:"))
        .unwrap_or_else(|| panic!("no skip warning: {report:?}"));
    assert!(
        warning.contains("planner") && warning.contains("SAYA_DOCTOR_TEST_PLAN_KEY"),
        "{warning}"
    );
    assert!(!warning.contains("fast"), "{warning}");
}

#[test]
fn doctor_says_when_review_and_escalation_run() {
    let report = lines("\n[ai.roles]\nescalate = 'fast'\n[ai.review]\nauto = 'after_changes'\n");
    assert!(
        report
            .iter()
            .any(|line| line == "ai review auto: after_changes"),
        "{report:?}"
    );
    assert!(
        report.iter().any(|line| line == "ai escalation: ask"),
        "{report:?}"
    );
    let quiet = lines("\n[ai.roles]\nreview = 'fast'\n");
    assert!(
        quiet.iter().all(|line| !line.starts_with("ai escalation")),
        "{quiet:?}"
    );
    assert!(
        quiet.iter().all(|line| !line.starts_with("ai review auto")),
        "{quiet:?}"
    );
}
