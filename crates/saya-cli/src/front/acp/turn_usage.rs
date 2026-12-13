//! What one prompt's answering calls reported, summed: the `turnUsage` of the
//! `session/prompt` result. Only provider-reported figures are counted; a turn
//! whose provider reported nothing has none, and a cost nobody reported is
//! never invented.

use saya_agent::TokenUsage;
use serde_json::{Value, json};

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct TurnUsage {
    input: u64,
    output: u64,
    cost_micros: Option<u64>,
    reported: bool,
}

impl TurnUsage {
    /// Folds one answering call's report in.
    pub(super) fn add(&mut self, usage: &TokenUsage) {
        self.reported = true;
        self.input = self.input.saturating_add(usage.input_tokens);
        self.output = self.output.saturating_add(usage.output_tokens);
        if let Some(cost) = usage.cost_micros {
            self.cost_micros = Some(self.cost_micros.unwrap_or(0).saturating_add(cost));
        }
    }

    /// The `_meta` of the prompt result, or `None` when nothing was reported.
    /// The cost is in US dollars, present only when a call reported one.
    pub(super) fn meta(&self) -> Option<Value> {
        if !self.reported {
            return None;
        }
        let mut usage = json!({"inputTokens": self.input, "outputTokens": self.output});
        if let Some(micros) = self.cost_micros {
            usage["cost"] = json!({"amount": micros as f64 / 1_000_000.0, "currency": "USD"});
        }
        Some(json!({"saya": {"turnUsage": usage}}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_sum_and_an_unreported_cost_stays_absent() {
        let mut usage = TurnUsage::default();
        assert_eq!(usage.meta(), None);
        usage.add(&TokenUsage::new(10, 5));
        usage.add(&TokenUsage::new(20, 7));
        let meta = usage.meta().unwrap();
        assert_eq!(meta["saya"]["turnUsage"]["inputTokens"], 30);
        assert_eq!(meta["saya"]["turnUsage"]["outputTokens"], 12);
        assert!(meta["saya"]["turnUsage"].get("cost").is_none());
    }

    #[test]
    fn a_reported_cost_is_summed_in_dollars() {
        let mut first = TokenUsage::new(1, 1);
        first.cost_micros = Some(1_500);
        let mut second = TokenUsage::new(1, 1);
        second.cost_micros = Some(500);
        let mut usage = TurnUsage::default();
        usage.add(&first);
        usage.add(&second);
        let cost = &usage.meta().unwrap()["saya"]["turnUsage"]["cost"];
        assert_eq!(cost["amount"], 0.002);
        assert_eq!(cost["currency"], "USD");
    }
}
