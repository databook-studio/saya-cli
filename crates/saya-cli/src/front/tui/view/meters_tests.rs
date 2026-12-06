//! The meter segment: what it says when it knows, and what it shows when it does
//! not — nothing at all.
//!
//! Both absences are the contract. A window the launch may have resolved or not
//! is not a reason to invent one, and a provider that reported no cost is not a
//! reason to show `$0`.

use super::Meters;
use super::{cost_text, tiers, tokens_text};

/// Both figures, as the row writes them.
#[test]
fn a_known_window_and_a_reported_cost_are_one_segment() {
    let meters = Meters {
        input_tokens: Some(51_200),
        window_tokens: Some(128_000),
        cost_micros: Some(31_200),
        ..Meters::default()
    };
    assert_eq!(meters.context_percent(), Some(40));
    assert_eq!(meters.segment().as_deref(), Some("40% ctx · $0.0312"));
}

/// The context meter alone when the provider reports no cost.
#[test]
fn no_reported_cost_shows_no_money() {
    let meters = Meters {
        input_tokens: Some(64_000),
        window_tokens: Some(128_000),
        ..Meters::default()
    };
    assert_eq!(meters.segment().as_deref(), Some("50% ctx"));
}

/// The cost alone when the window is unknown: an unknown window hides the
/// meter, it never guesses one.
#[test]
fn an_unknown_window_hides_the_meter_and_keeps_the_cost() {
    let meters = Meters {
        input_tokens: Some(51_200),
        cost_micros: Some(3_000),
        ..Meters::default()
    };
    assert_eq!(meters.context_percent(), None);
    assert_eq!(meters.segment().as_deref(), Some("$0.003"));
}

/// Nothing known is nothing shown.
#[test]
fn nothing_known_shows_nothing() {
    assert_eq!(Meters::default().segment(), None);
    assert_eq!(
        Meters {
            window_tokens: Some(128_000),
            ..Meters::default()
        }
        .segment(),
        None,
        "a window with no request against it is not a use"
    );
}

/// A reported zero cost is a reported zero: it reads `$0`, not nothing.
#[test]
fn a_reported_zero_cost_shows_zero() {
    let meters = Meters {
        cost_micros: Some(0),
        ..Meters::default()
    };
    assert_eq!(meters.segment().as_deref(), Some("$0"));
}

/// Money reads in dollars: whole ones, cents, and a fraction of a cent.
#[test]
fn cost_text_reads_as_money() {
    assert_eq!(cost_text(0), "$0");
    assert_eq!(cost_text(30_000), "$0.03");
    assert_eq!(cost_text(12_500), "$0.0125");
    assert_eq!(cost_text(1_000_000), "$1");
    assert_eq!(cost_text(1_500_000), "$1.5");
}

/// Counts read short: raw under a thousand, `k` and `M` above, one decimal only
/// while it is worth a digit, and a rounding that carries into the next unit.
#[test]
fn token_counts_round_to_k_and_m() {
    let cases = [
        (0, "0"),
        (999, "999"),
        (1_000, "1k"),
        (1_500, "1.5k"),
        (9_960, "10k"),
        (41_200, "41k"),
        (999_499, "999k"),
        (999_500, "1M"),
        (1_250_000, "1.3M"),
        (12_400_000, "12M"),
    ];
    for (tokens, text) in cases {
        assert_eq!(tokens_text(tokens), text, "{tokens}");
    }
}

/// All three parts, in the order tokens, window share, cost; an estimate wears
/// the `~` that says it is not a bill.
#[test]
fn tokens_share_and_an_estimate_are_one_segment() {
    let meters = Meters {
        input_tokens: Some(29_440),
        window_tokens: Some(128_000),
        session_tokens: Some(41_200),
        estimated_micros: Some(120_000),
        ..Meters::default()
    };
    assert_eq!(
        meters.segment().as_deref(),
        Some("41k tok · 23% ctx · ~$0.12")
    );
}

/// A reported cost has no `~`, and wins over an estimate nobody should hold.
#[test]
fn a_reported_cost_has_no_tilde() {
    let meters = Meters {
        session_tokens: Some(41_200),
        cost_micros: Some(120_000),
        estimated_micros: Some(999_000),
        ..Meters::default()
    };
    assert_eq!(meters.segment().as_deref(), Some("41k tok · $0.12"));
}

/// An unknown price or window leaves its part out; it is never a zero.
#[test]
fn unknown_parts_are_omitted_never_zero() {
    let meters = Meters {
        session_tokens: Some(41_200),
        ..Meters::default()
    };
    assert_eq!(meters.segment().as_deref(), Some("41k tok"));
    let text = meters.segment().unwrap();
    assert!(!text.contains('$') && !text.contains("ctx"), "{text}");
}

/// A narrow row drops the token count first, then the window share; the cost
/// is the last part standing.
#[test]
fn the_tiers_drop_tokens_then_share_and_keep_cost() {
    let meters = Meters {
        input_tokens: Some(29_440),
        window_tokens: Some(128_000),
        session_tokens: Some(41_200),
        estimated_micros: Some(120_000),
        ..Meters::default()
    };
    assert_eq!(tiers(meters), ["23% ctx · ~$0.12", "~$0.12"]);
    let no_cost = Meters {
        estimated_micros: None,
        ..meters
    };
    assert_eq!(tiers(no_cost), ["23% ctx"]);
}
