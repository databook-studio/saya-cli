//! The row type: what the catalogue can say about one model.

/// A vendor's list price, in micro-USD per million tokens (so `$1.40` is
/// `1_400_000`), with the date it was read from the vendor's own pricing page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListPrice {
    pub input_micros_per_mtok: u64,
    pub output_micros_per_mtok: u64,
    /// `None` when the page states no cached-input price.
    pub cached_input_micros_per_mtok: Option<u64>,
    /// The date (`YYYY-MM-DD`) the vendor page was read.
    pub read_on: &'static str,
}

/// Everything the catalogue knows about one model. Every field but the id is
/// optional: unknown is `None`, never a guess.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelInfo {
    /// The vendor's own identifier, matched exactly.
    pub id: &'static str,
    pub context_window_tokens: Option<u64>,
    pub max_output_tokens: Option<u64>,
    pub accepts_images: Option<bool>,
    pub tool_calls: Option<bool>,
    /// Whether the model exposes a reasoning-effort control.
    pub reasoning_effort: Option<bool>,
    pub price: Option<ListPrice>,
}

impl ModelInfo {
    /// A row naming a model and nothing else: every fact unknown.
    pub(crate) const fn unknown(id: &'static str) -> Self {
        Self {
            id,
            context_window_tokens: None,
            max_output_tokens: None,
            accepts_images: None,
            tool_calls: None,
            reasoning_effort: None,
            price: None,
        }
    }

    /// A row stating only the context window; every other fact unknown.
    pub(crate) const fn window(id: &'static str, tokens: u64) -> Self {
        Self {
            id,
            context_window_tokens: Some(tokens),
            max_output_tokens: None,
            accepts_images: None,
            tool_calls: None,
            reasoning_effort: None,
            price: None,
        }
    }

    /// The same row with the vendor's statement on image input.
    pub(crate) const fn images(mut self, accepts: bool) -> Self {
        self.accepts_images = Some(accepts);
        self
    }

    /// The same row with the vendor's statement on a reasoning-effort control.
    pub(crate) const fn effort(mut self, exposes: bool) -> Self {
        self.reasoning_effort = Some(exposes);
        self
    }

    /// The same row with a list price read from the vendor's pricing page.
    pub(crate) const fn priced(
        mut self,
        input: u64,
        cached: Option<u64>,
        output: u64,
        read_on: &'static str,
    ) -> Self {
        self.price = Some(ListPrice {
            input_micros_per_mtok: input,
            output_micros_per_mtok: output,
            cached_input_micros_per_mtok: cached,
            read_on,
        });
        self
    }
}
