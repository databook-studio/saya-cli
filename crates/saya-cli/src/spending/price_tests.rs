use super::*;
use crate::spending::test_support::resolved;

fn endpoint(config: &str) -> Endpoint {
    Endpoint::of(&resolved(config).ai)
}

fn cloud() -> Endpoint {
    endpoint("[ai]\nprovider = 'openai'\n")
}

fn of(usage: Option<TokenUsage>, model: &str, endpoint: &Endpoint, prices: &str) -> Priced {
    priced(
        usage.as_ref(),
        model,
        endpoint,
        (&resolved(prices).prices, true),
    )
}

#[test]
fn a_reported_cost_wins_over_any_price() {
    let usage = TokenUsage::new(1_000_000, 0).with_cost_micros(Some(42));
    let found = of(Some(usage), "gpt-4o", &cloud(), "");
    assert_eq!((found.basis, found.micros), (SpendingBasis::Reported, 42));
    let free = TokenUsage::new(10, 10).with_cost_micros(Some(0));
    let found = of(Some(free), "gpt-4o", &cloud(), "");
    assert_eq!((found.basis, found.micros), (SpendingBasis::Reported, 0));
}

#[test]
fn an_unreported_cost_is_estimated_and_says_from_which_price() {
    let usage = Some(TokenUsage::new(1_000_000, 0));
    let list = of(usage, "gpt-4o", &cloud(), "");
    assert_eq!(
        (list.basis, list.micros),
        (SpendingBasis::ListPrice, 2_500_000)
    );
    let own = "[ai.prices.'gpt-4o']\ninput_per_mtok = 1\noutput_per_mtok = 1\n";
    let own = of(usage, "gpt-4o", &cloud(), own);
    assert_eq!(
        (own.basis, own.micros),
        (SpendingBasis::OwnPrice, 1_000_000)
    );
}

#[test]
fn no_usage_or_no_price_is_unknown_and_never_zero() {
    let silent = of(None, "gpt-4o", &cloud(), "");
    assert_eq!(silent.basis, SpendingBasis::Unknown);
    let zeros = of(Some(TokenUsage::default()), "gpt-4o", &cloud(), "");
    assert_eq!(zeros.basis, SpendingBasis::Unknown);
    let unlisted = of(Some(TokenUsage::new(5, 5)), "a-new-model", &cloud(), "");
    assert_eq!(unlisted.basis, SpendingBasis::Unknown);
}

#[test]
fn only_a_model_known_to_run_here_is_free() {
    let local = endpoint("[ai]\nprovider = 'ollama'\n");
    let usage = Some(TokenUsage::new(5, 5));
    assert_eq!(of(usage, "llama3", &local, "").basis, SpendingBasis::Local);
    for passed_on in ["big:cloud", "big:120b-cloud"] {
        assert_eq!(
            of(usage, passed_on, &local, "").basis,
            SpendingBasis::Unknown
        );
    }
    let elsewhere = endpoint("[ai]\nprovider = 'ollama'\nbase_url = 'https://ollama.example'\n");
    assert_eq!(
        of(usage, "llama3", &elsewhere, "").basis,
        SpendingBasis::Unknown
    );
    // An OpenAI-shaped server on this computer may well be a paid gateway.
    let gateway =
        endpoint("[ai]\nprovider = 'openai_compatible'\nbase_url = 'http://127.0.0.1:4000/v1'\n");
    assert_eq!(
        of(usage, "llama3", &gateway, "").basis,
        SpendingBasis::Unknown
    );
}

#[test]
fn a_figure_nobody_can_mean_is_not_counted() {
    let dear = TokenUsage::new(1_000, 0).with_cost_micros(Some(u64::MAX));
    let found = of(Some(dear), "gpt-4o", &cloud(), "");
    assert_eq!(
        (found.basis, found.micros),
        (SpendingBasis::ListPrice, 2_500)
    );
    let many = TokenUsage::new(u64::MAX, u64::MAX);
    let found = of(Some(many), "gpt-4o", &cloud(), "");
    assert_eq!((found.basis, found.micros), (SpendingBasis::Unknown, 0));
}
