//! Doctor names the small model when one is configured, and says nothing when
//! none is, so an unset config reports exactly what it always did.

use super::tests::test_report;

#[test]
fn doctor_names_a_configured_small_model() {
    let report = test_report("[ai]\nmodel = 'big'\nsmall_model = 'tiny'\n");
    let line = report
        .lines
        .iter()
        .find(|line| line.contains("small_model"))
        .unwrap_or_else(|| panic!("no small_model line: {:?}", report.lines));
    assert!(line.contains("tiny"), "{line}");
}

#[test]
fn doctor_is_silent_about_an_unset_small_model() {
    let report = test_report("[ai]\nmodel = 'big'\n");
    assert!(
        report
            .lines
            .iter()
            .all(|line| !line.contains("small_model")),
        "{:?}",
        report.lines
    );
}
