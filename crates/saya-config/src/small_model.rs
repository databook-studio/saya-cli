//! How `[ai] small_model` reaches a request: one place decides which model a
//! side request or a helper sends, so the choice cannot drift between callers.

use crate::ResolvedAi;

/// The value a helper type writes as its `model` to mean `[ai] small_model`.
pub const SMALL_MODEL_ALIAS: &str = "small";

impl ResolvedAi {
    /// The model for a side request that summarises or extracts: the
    /// configured `small_model`, else the main `model`, which is the request
    /// such a call always sent. Never for the main turn or SQL generation.
    pub fn side_model(&self) -> &str {
        self.small_model.as_deref().unwrap_or(&self.model)
    }

    /// The model a helper type asks for. `small` is the configured
    /// `small_model`; with none configured, and for a type that names no
    /// model, the answer is `None` — the job's own model. Any other name is
    /// the type's own choice. It selects what answers on the job's endpoint
    /// and changes no permission.
    pub fn helper_model(&self, declared: Option<&str>) -> Option<String> {
        match declared {
            Some(SMALL_MODEL_ALIAS) => self.small_model.clone(),
            other => other.map(str::to_owned),
        }
    }
}
