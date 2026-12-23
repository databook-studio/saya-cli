use std::time::Duration;

use saya_agent::{AgentEvent, ProviderError, ProviderWaitCause as Cause};

use super::{FAILURES, reason_of, waiting};

/// Hosts parse the wait line: one line, at most 200 characters,
/// `<plain reason>; trying again in <N> s (<x> of <y>)`.
#[test]
fn every_wait_line_has_the_shape_hosts_read() {
    for cause in [
        Cause::RateLimited,
        Cause::ServerError,
        Cause::Network,
        Cause::Interrupted,
    ] {
        let line = waiting(cause, u32::MAX, u8::MAX, u8::MAX);
        let (why, rest) = line.split_once("; trying again in ").expect("a reason");
        assert!(!why.is_empty() && !why.contains([';', '\n']), "{line}");
        assert_eq!(rest, "4294967295 s (255 of 255)");
        assert!(line.chars().count() <= 200, "{line}");
    }
}

#[test]
fn a_wait_is_whole_seconds_rounded_up_and_never_zero() {
    for (millis, expected) in [(0, 1), (1, 1), (1000, 1), (1001, 2), (7200, 8)] {
        let delay = Duration::from_millis(millis);
        let event = AgentEvent::provider_waiting(Cause::Network, delay, 1, 8);
        let AgentEvent::ProviderWaiting { seconds, .. } = event else {
            panic!("a wait");
        };
        assert_eq!(seconds, expected, "{millis} ms");
    }
}

/// A failure sentence survives the way it travels to an editor: redacted and
/// cut to one line. Otherwise its reason code would be lost.
#[test]
fn every_sentence_keeps_its_reason_after_redaction() {
    for (kind, reason, sentence) in FAILURES {
        assert_eq!(saya_types::redact(sentence), sentence, "{kind:?}");
        assert_eq!(reason_of(sentence), Some(reason), "{kind:?}");
        assert!(sentence.chars().count() <= 200, "{kind:?}");
    }
}

#[test]
fn a_status_the_transport_names_maps_to_its_kind() {
    let error = ProviderError::Unavailable("HTTP 503: provider rejected the request".into());
    assert_eq!(error.wait_cause(), Cause::ServerError);
    assert_eq!(
        ProviderError::StreamStalled.wait_cause(),
        Cause::Interrupted
    );
    assert_eq!(ProviderError::StreamStalled.failure_kind(), None);
}
