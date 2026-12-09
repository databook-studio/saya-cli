//! Doctor names the OpenAI request protocol only when it is the Responses API,
//! so a default chat config reports exactly what it always did.

use super::tests::test_report;

#[test]
fn doctor_names_the_responses_api_when_it_is_in_use() {
    let report = test_report("[ai]\nprovider = 'openai'\napi = 'responses'\n");
    let line = report
        .lines
        .iter()
        .find(|line| line.contains("ai api"))
        .unwrap_or_else(|| panic!("no api line: {:?}", report.lines));
    assert!(line.contains("responses"), "{line}");
}

#[test]
fn doctor_is_silent_about_the_default_chat_api() {
    let report = test_report("[ai]\nprovider = 'openai'\n");
    assert!(
        report.lines.iter().all(|line| !line.contains("ai api")),
        "{:?}",
        report.lines
    );
}
