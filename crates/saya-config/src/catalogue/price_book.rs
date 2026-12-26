//! Which price holds for which model: the user's own for a model they named,
//! the one stated beside `[ai] model`, else the bundled list price.

use std::collections::BTreeMap;

use super::{CostUsage, Estimate, PriceOverrides, cost, routed_base};

/// The user's own prices, each bound to the model it was stated for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PriceBook {
    /// `[ai.prices."<model>"]` in `spending.toml`: the model, on whatever
    /// endpoint.
    pub(crate) named: BTreeMap<String, PriceOverrides>,
    /// `[ai] price_*_per_mtok`, and the model stated beside it.
    pub(crate) stated: Option<(String, PriceOverrides)>,
}

impl PriceBook {
    /// The user's own prices for `model`. The one stated in `[ai]` holds only
    /// `on_ai_route`: another endpoint may charge something else.
    fn own(&self, model: &str, on_ai_route: bool) -> PriceOverrides {
        let base = routed_base(model);
        let named = self.named.get(model).or_else(|| self.named.get(base));
        if let Some(prices) = named {
            return *prices;
        }
        match &self.stated {
            Some((stated, prices)) if on_ai_route && routed_base(stated) == base => *prices,
            _ => PriceOverrides::default(),
        }
    }

    /// The cost of `usage` on `model`, or `None` when no price is known: a
    /// model is never priced as another one, and never as free.
    pub fn cost(&self, model: &str, usage: &CostUsage, on_ai_route: bool) -> Option<Estimate> {
        let own = self.own(model, on_ai_route);
        cost(model, usage, &own).or_else(|| cost(routed_base(model), usage, &own))
    }

    /// The same book with `named` as the prices for named models.
    pub fn with_named(&self, named: &BTreeMap<String, PriceOverrides>) -> Self {
        Self {
            named: named.clone(),
            stated: self.stated.clone(),
        }
    }

    /// Whether `model` can be priced at all.
    pub fn knows(&self, model: &str, on_ai_route: bool) -> bool {
        let one = CostUsage {
            input_tokens: 1,
            output_tokens: 1,
            ..CostUsage::default()
        };
        self.cost(model, &one, on_ai_route).is_some()
    }

    /// The models the user stated a price for, with it.
    pub fn named(&self) -> impl Iterator<Item = (&str, &PriceOverrides)> {
        self.named
            .iter()
            .map(|(model, prices)| (model.as_str(), prices))
    }
}
