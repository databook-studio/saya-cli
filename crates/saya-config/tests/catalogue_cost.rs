//! Cost arithmetic: pure, integer, and honest about what it does not know.

use saya_config::{CostBasis, CostUsage, PriceOverrides, cost};

fn usage(input: u64, output: u64, cached: Option<u64>) -> CostUsage {
    CostUsage {
        input_tokens: input,
        output_tokens: output,
        cached_input_tokens: cached,
        ..CostUsage::default()
    }
}

#[test]
fn input_and_output_are_priced_per_million() {
    // gpt-4o: $2.50 in, $10.00 out per million.
    let estimate = cost(
        "gpt-4o",
        &usage(1_000_000, 500_000, None),
        &PriceOverrides::default(),
    )
    .expect("priced model");
    assert_eq!(estimate.micros, 2_500_000 + 5_000_000);
    assert_eq!(
        estimate.basis,
        CostBasis::ListPrice {
            read_on: "2026-12-05"
        }
    );
}

#[test]
fn cached_tokens_are_a_subset_billed_at_the_cached_rate() {
    // 1M input of which 400k cached: 600k at $2.50 + 400k at $1.25.
    let estimate = cost(
        "gpt-4o",
        &usage(1_000_000, 0, Some(400_000)),
        &PriceOverrides::default(),
    )
    .expect("priced model");
    assert_eq!(estimate.micros, 1_500_000 + 500_000);
}

#[test]
fn unknown_price_is_none_never_zero() {
    let none = PriceOverrides::default();
    assert_eq!(
        cost("gateway-only-model", &usage(10, 10, None), &none),
        None
    );
    assert_eq!(cost("gpt-4.1-nano", &usage(10, 10, None), &none), None);
    // A priced model with an unpriced cached rate cannot price cached tokens.
    let only_in_out = PriceOverrides {
        input_micros_per_mtok: Some(1_000_000),
        output_micros_per_mtok: Some(1_000_000),
        cached_input_micros_per_mtok: None,
    };
    assert_eq!(
        cost("gateway-only-model", &usage(10, 10, Some(5)), &only_in_out),
        None
    );
}

#[test]
fn override_wins_over_the_list_price() {
    let overrides = PriceOverrides {
        input_micros_per_mtok: Some(1_000_000),
        output_micros_per_mtok: Some(2_000_000),
        cached_input_micros_per_mtok: None,
    };
    let estimate = cost("gpt-4o", &usage(1_000_000, 1_000_000, None), &overrides).expect("priced");
    assert_eq!(estimate.micros, 3_000_000);
    assert_eq!(estimate.basis, CostBasis::Configured);
}

#[test]
fn override_prices_a_model_the_catalogue_does_not_know() {
    let overrides = PriceOverrides {
        input_micros_per_mtok: Some(1_000_000),
        output_micros_per_mtok: Some(1_000_000),
        cached_input_micros_per_mtok: Some(100_000),
    };
    let estimate = cost(
        "gateway-only-model",
        &usage(2_000_000, 0, Some(1_000_000)),
        &overrides,
    )
    .expect("priced by the user");
    assert_eq!(estimate.micros, 1_000_000 + 100_000);
}

#[test]
fn a_provider_reported_cost_beats_any_estimate() {
    let reported = CostUsage {
        reported_cost_micros: Some(1234),
        ..usage(1_000_000, 1_000_000, None)
    };
    let estimate = cost("gpt-4o", &reported, &PriceOverrides::default()).expect("reported");
    assert_eq!(estimate.micros, 1234);
    assert_eq!(estimate.basis, CostBasis::Reported);
    let unknown = cost("gateway-only-model", &reported, &PriceOverrides::default());
    assert_eq!(unknown.expect("reported needs no price").micros, 1234);
}

#[test]
fn labels_distinguish_estimated_from_reported() {
    let none = PriceOverrides::default();
    let listed = cost("gpt-4o", &usage(1, 1, None), &none).expect("priced");
    assert_eq!(listed.label(), "estimated (list price, 2026-12-05)");
    let reported = CostUsage {
        reported_cost_micros: Some(1),
        ..usage(1, 1, None)
    };
    assert_eq!(
        cost("gpt-4o", &reported, &none).expect("r").label(),
        "reported by the provider"
    );
    let configured = PriceOverrides {
        input_micros_per_mtok: Some(1),
        output_micros_per_mtok: Some(1),
        cached_input_micros_per_mtok: None,
    };
    assert_eq!(
        cost("gpt-4o", &usage(1, 1, None), &configured)
            .expect("c")
            .label(),
        "estimated (configured price)"
    );
}

#[test]
fn huge_usage_saturates_instead_of_wrapping() {
    let estimate = cost(
        "gpt-4o",
        &usage(u64::MAX, u64::MAX, None),
        &PriceOverrides::default(),
    )
    .expect("priced");
    assert!(estimate.micros > 1_000_000_000_000);
}

#[test]
fn a_half_stated_price_is_none_not_free_output() {
    let input_only = PriceOverrides {
        input_micros_per_mtok: Some(1_000_000),
        ..PriceOverrides::default()
    };
    assert_eq!(
        cost("gateway-only-model", &usage(10, 10, None), &input_only),
        None
    );
}
