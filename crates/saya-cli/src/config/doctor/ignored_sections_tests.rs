//! `[limits.run]` and `[jobs.fetch]` still parse so no config breaks, but
//! nothing reads them since `saya run` became a job. Doctor is where a user
//! learns that, once per section, and what to write instead.

use super::tests::test_report;

fn count(report: &super::DoctorReport, needle: &str) -> usize {
    report
        .lines
        .iter()
        .filter(|line| line.contains(needle))
        .count()
}

/// A stated `[limits.run]` earns exactly one line: ignored since 0.5.6, with
/// `[limits.job]` as the replacement, however many keys it states.
#[test]
fn doctor_says_a_stated_limits_run_is_ignored_once() {
    let report = test_report("[limits.run]\nturns = 3\ntool_calls = 9\n");
    assert_eq!(count(&report, "[limits.run]"), 1, "{:?}", report.lines);
    let line = report
        .lines
        .iter()
        .find(|line| line.contains("[limits.run]"))
        .unwrap();
    assert!(line.contains("ignored") && line.contains("0.5.6"), "{line}");
    assert!(line.contains("[limits.job]"), "{line}");
}

/// A stated `[jobs.fetch]` earns one line naming `saya start --fetch`.
#[test]
fn doctor_says_a_stated_jobs_fetch_is_ignored_once() {
    let report = test_report("[jobs.fetch]\nmax_file_bytes = 1000\ntimeout_seconds = 5\n");
    assert_eq!(count(&report, "[jobs.fetch]"), 1, "{:?}", report.lines);
    let line = report
        .lines
        .iter()
        .find(|line| line.contains("[jobs.fetch]"))
        .unwrap();
    assert!(line.contains("ignored") && line.contains("0.5.6"), "{line}");
    assert!(line.contains("saya start --fetch"), "{line}");
}

/// Nothing stated, nothing said: doctor stays silent about both, and no
/// `limits.run` line reports a value nothing reads.
#[test]
fn doctor_is_silent_when_neither_section_is_stated() {
    let report = test_report("");
    assert_eq!(count(&report, "[limits.run]"), 0, "{:?}", report.lines);
    assert_eq!(count(&report, "[jobs.fetch]"), 0, "{:?}", report.lines);
    assert!(
        !report.lines.iter().any(|l| l.starts_with("limits.run.")),
        "{:?}",
        report.lines
    );
}

/// An empty `[limits.run]` table states no key, so there is nothing to ignore.
#[test]
fn doctor_is_silent_for_an_empty_limits_run_table() {
    let report = test_report("[limits.run]\n");
    assert_eq!(count(&report, "[limits.run]"), 0, "{:?}", report.lines);
}
