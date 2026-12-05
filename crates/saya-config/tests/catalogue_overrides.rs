//! `[ai]` price overrides: a gateway user states their own prices per million
//! tokens in US dollars; resolution turns them into micro-USD.

use saya_config::{ConfigError, ConfigFile, ConnectionsFile, ResolutionInput, resolve};

fn resolve_ai(toml: &str) -> Result<saya_config::ResolvedConfig, ConfigError> {
    resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(ConfigFile::from_toml(toml).expect("known keys must parse")),
    )
}

#[test]
fn declared_prices_resolve_to_micro_usd() {
    let resolved = resolve_ai(
        "[ai]\nmodel = 'gateway-only-model'\nprice_input_per_mtok = 1.4\n\
         price_output_per_mtok = 4.4\nprice_cached_input_per_mtok = 0.26\n",
    )
    .expect("resolves");
    let prices = resolved.ai.prices;
    assert_eq!(prices.input_micros_per_mtok, Some(1_400_000));
    assert_eq!(prices.output_micros_per_mtok, Some(4_400_000));
    assert_eq!(prices.cached_input_micros_per_mtok, Some(260_000));
}

#[test]
fn undeclared_prices_stay_absent() {
    let resolved = resolve_ai("[ai]\nmodel = 'gpt-4o'\n").expect("resolves");
    assert_eq!(resolved.ai.prices, saya_config::PriceOverrides::default());
}

#[test]
fn a_declared_price_overrides_the_catalogue_in_cost() {
    let resolved = resolve_ai(
        "[ai]\nmodel = 'gpt-4o'\nprice_input_per_mtok = 1.0\nprice_output_per_mtok = 1.0\n",
    )
    .expect("resolves");
    let usage = saya_config::CostUsage {
        input_tokens: 1_000_000,
        ..Default::default()
    };
    let estimate = saya_config::cost("gpt-4o", &usage, &resolved.ai.prices).expect("priced");
    assert_eq!(estimate.micros, 1_000_000);
}

#[test]
fn negative_and_non_finite_prices_are_refused() {
    for bad in ["-1.0", "nan", "inf"] {
        let toml = format!("[ai]\nprice_input_per_mtok = {bad}\n");
        assert!(
            matches!(resolve_ai(&toml), Err(ConfigError::InvalidPrice { .. })),
            "{bad} must be refused"
        );
    }
}

#[test]
fn a_zero_price_is_a_stated_free_model() {
    let resolved = resolve_ai("[ai]\nprice_input_per_mtok = 0\nprice_output_per_mtok = 0\n")
        .expect("a free local gateway is legitimate");
    assert_eq!(resolved.ai.prices.input_micros_per_mtok, Some(0));
}
