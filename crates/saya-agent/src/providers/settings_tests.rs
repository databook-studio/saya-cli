use super::*;

#[test]
fn with_retry_delays_carries_the_configured_schedule() {
    let settings = ProviderSettings::new("m", None)
        .with_retry_delays(vec![Duration::from_millis(100), Duration::from_millis(200)]);
    assert_eq!(
        settings.retry_delays,
        vec![Duration::from_millis(100), Duration::from_millis(200),]
    );
}

/// A caller with no opinion gets the operator's effort; with none
/// configured either, nothing is sent.
#[test]
fn an_unstated_effort_falls_back_to_the_configured_one_or_to_nothing() {
    let unconfigured = ProviderSettings::new("m", None);
    assert_eq!(
        unconfigured.effective_reasoning_effort(ReasoningEffort::Default),
        ReasoningEffort::Default
    );

    let configured =
        ProviderSettings::new("m", None).with_reasoning_effort(Some(ReasoningEffort::High));
    assert_eq!(
        configured.effective_reasoning_effort(ReasoningEffort::Default),
        ReasoningEffort::High
    );
}

/// A caller that states an effort is stating something about *this* call:
/// the extraction call's `Minimal` must survive a configured `High`, or the
/// setting would re-inflate every turn's second request.
#[test]
fn a_stated_effort_is_never_overridden_by_the_configured_one() {
    let configured =
        ProviderSettings::new("m", None).with_reasoning_effort(Some(ReasoningEffort::High));
    assert_eq!(
        configured.effective_reasoning_effort(ReasoningEffort::Minimal),
        ReasoningEffort::Minimal
    );
    assert_eq!(
        configured.effective_reasoning_effort(ReasoningEffort::Low),
        ReasoningEffort::Low
    );
}

#[test]
fn a_request_has_a_total_deadline_of_three_minutes_by_default() {
    assert_eq!(
        ProviderSettings::new("m", None).request_timeout,
        Duration::from_secs(180)
    );
}

/// The progress-stall window defaults to two minutes and its setter keeps
/// a configured value inside the documented 30..=600 s bound.
#[test]
fn the_stall_window_defaults_to_two_minutes_and_is_bounded() {
    assert_eq!(
        ProviderSettings::new("m", None).stall_timeout,
        Duration::from_secs(120)
    );
    assert!(
        ProviderSettings::new("m", None)
            .with_stall_timeout(Duration::from_secs(29))
            .is_err(),
        "below the floor a stream can be cut before a model can answer"
    );
    assert!(
        ProviderSettings::new("m", None)
            .with_stall_timeout(Duration::from_secs(601))
            .is_err(),
        "above the ceiling the bound no longer bounds a request"
    );
    let at_floor = ProviderSettings::new("m", None)
        .with_stall_timeout(Duration::from_secs(30))
        .expect("the floor is accepted");
    assert_eq!(at_floor.stall_timeout, Duration::from_secs(30));
    let at_ceiling = ProviderSettings::new("m", None)
        .with_stall_timeout(Duration::from_secs(600))
        .expect("the ceiling is accepted");
    assert_eq!(at_ceiling.stall_timeout, Duration::from_secs(600));
}

#[test]
fn with_request_timeout_carries_the_configured_deadline() {
    let settings =
        ProviderSettings::new("m", None).with_request_timeout(Duration::from_millis(250));
    assert_eq!(settings.request_timeout, Duration::from_millis(250));
}

#[test]
fn new_defaults_to_the_eight_entry_exponential_backoff() {
    let settings = ProviderSettings::new("m", None);
    assert_eq!(settings.retry_delays, DEFAULT_RETRY_DELAYS.to_vec());
    assert_eq!(
        settings.retry_delays,
        vec![
            Duration::from_millis(500),
            Duration::from_millis(1000),
            Duration::from_millis(2000),
            Duration::from_millis(4000),
            Duration::from_millis(8000),
            Duration::from_millis(16000),
            Duration::from_millis(30000),
            Duration::from_millis(30000),
        ]
    );
}
