//! The session's cost estimate is the sum of what each model's tokens cost at
//! that model's own price, never the whole session at the model of the moment.

use saya_agent::TokenUsage;
use saya_config::{CostUsage, PriceBook};

use super::SessionUsage;
use super::per_model::MAX_MODELS;

/// No price of the user's own: the list prices.
fn none() -> PriceBook {
    PriceBook::default()
}

fn alone(model: &str, input: u64, output: u64) -> u64 {
    let usage = CostUsage {
        input_tokens: input,
        output_tokens: output,
        ..CostUsage::default()
    };
    none()
        .cost(model, &usage, true)
        .unwrap_or_else(|| panic!("{model} has a list price"))
        .micros
}

#[test]
fn two_turns_on_two_models_are_priced_each_at_its_own_model() {
    let mut usage = SessionUsage::default();
    usage.record("gpt-4o-mini", &TokenUsage::new(1_000_000, 100_000));
    usage.record("gpt-4o", &TokenUsage::new(2_000_000, 300_000));

    let estimate = usage
        .estimated_cost(&none())
        .expect("both models are priced");

    let expected = alone("gpt-4o-mini", 1_000_000, 100_000) + alone("gpt-4o", 2_000_000, 300_000);
    assert_eq!(estimate.micros, expected);
    assert_ne!(
        estimate.micros,
        alone("gpt-4o", 3_000_000, 400_000),
        "the earlier turn is not repriced at the later model"
    );
}

#[test]
fn turns_on_the_same_model_add_up_as_one_model() {
    let mut usage = SessionUsage::default();
    usage.record("gpt-4o", &TokenUsage::new(1_000_000, 100_000));
    usage.record("gpt-4o", &TokenUsage::new(1_000_000, 200_000));

    let estimate = usage.estimated_cost(&none()).expect("priced");

    assert_eq!(estimate.micros, alone("gpt-4o", 2_000_000, 300_000));
}

#[test]
fn one_unpriced_model_leaves_no_estimate() {
    let mut usage = SessionUsage::default();
    usage.record("gpt-4o", &TokenUsage::new(1_000_000, 100_000));
    usage.record("gateway-only-model", &TokenUsage::new(1_000, 100));

    assert_eq!(usage.estimated_cost(&none()), None);
}

#[test]
fn a_failed_call_is_priced_on_the_model_it_ran_on() {
    let mut usage = SessionUsage::default();
    usage.record("gpt-4o-mini", &TokenUsage::new(1_000_000, 100_000));
    usage.record_call("gpt-4o", &TokenUsage::new(1_000_000, 100_000));

    let expected = alone("gpt-4o-mini", 1_000_000, 100_000) + alone("gpt-4o", 1_000_000, 100_000);
    assert_eq!(
        usage.estimated_cost(&none()).map(|e| e.micros),
        Some(expected)
    );
}

#[test]
fn past_the_cap_there_is_no_estimate_rather_than_a_partial_one() {
    let mut usage = SessionUsage::default();
    for n in 0..=MAX_MODELS {
        usage.record(&format!("m{n}"), &TokenUsage::new(10, 10));
    }
    let config: String = (0..=MAX_MODELS)
        .map(|n| format!("[ai.prices.m{n}]\ninput_per_mtok = 1\noutput_per_mtok = 1\n"))
        .collect();
    let prices = crate::spending::test_support::resolved(&config).prices;

    assert_eq!(usage.estimated_cost(&prices), None);
    // The cap holds for a model already kept: only a new one overflows.
    let mut within = SessionUsage::default();
    for n in 0..MAX_MODELS {
        within.record(&format!("m{n}"), &TokenUsage::new(10, 10));
    }
    within.record("m0", &TokenUsage::new(10, 10));
    assert!(within.estimated_cost(&prices).is_some());
}

#[test]
fn a_reported_cost_or_no_usage_states_no_estimate() {
    let mut usage = SessionUsage::default();
    assert_eq!(usage.estimated_cost(&none()), None);
    usage.record("gpt-4o", &TokenUsage::new(1_000_000, 100_000));
    usage.note_request(Some(1), Some(5));
    assert_eq!(usage.estimated_cost(&none()), None);
}

/// The settle folds each turn on the model it ran on, so a `/model` between
/// two turns splits the estimate there.
#[test]
fn settled_turns_are_folded_on_their_own_model() {
    use crate::chat::ChatOutcome;
    use crate::front::TurnTotals;

    let turn = TurnTotals {
        answering: Some(TokenUsage::new(1_000_000, 100_000)),
        ..TurnTotals::default()
    };
    let mut usage = SessionUsage::default();
    turn.fold_into(&mut usage, "gpt-4o-mini", &ChatOutcome::Answered);
    turn.fold_into(&mut usage, "gpt-4o", &ChatOutcome::Answered);

    let expected = alone("gpt-4o-mini", 1_000_000, 100_000) + alone("gpt-4o", 1_000_000, 100_000);
    assert_eq!(
        usage.estimated_cost(&none()).map(|e| e.micros),
        Some(expected)
    );
}
