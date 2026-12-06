//! The two sentences a local choice owes the user: whether the model is known
//! to call tools, and whether database values may reach it.

use super::{LocalModel, ToolSupport};

/// Said when a non-Ollama runtime is chosen. A loopback port can be a gateway
/// or a tunnel to a hosted service, so Saya does not decide for the user.
pub(crate) const DATA_SHARING_NOTE: &str = "Database values are not sent to this runtime \
    unless allow_data_sharing = true in your config; that is your call.";

/// The one-line warning for a model, or `None` when it is known to call tools.
pub(crate) fn tool_note(model: &LocalModel) -> Option<String> {
    match model.tools {
        ToolSupport::Yes => None,
        ToolSupport::No => Some(format!(
            "warning: {} reports that it cannot call tools; Saya's agent needs them",
            model.id
        )),
        ToolSupport::Unknown => Some(format!("{}: tool calls not confirmed", model.id)),
    }
}
