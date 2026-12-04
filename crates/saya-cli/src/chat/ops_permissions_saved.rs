//! `/permissions saved` and `/permissions forget <prefix>`: the project's saved
//! "always allow" rules, listed with their provenance and removable.
//!
//! One renderer for every surface, beside the five-fact view it extends:
//! [`answer_with_saved`] is what both the line and the TUI adapters call.

use saya_agent::{ApprovalPolicy, SessionGrants};
use saya_config::SavedRulesStore;

use super::ops_permissions::answer;
use crate::interactive::session::state::SessionState;
use crate::slash::{PermissionsRequest, SavedRulesRequest};

const UNAVAILABLE: &str = "saved rules are unavailable: the launch directory could not be read";

/// `/permissions` in every shape: the saved-rules listing or removal when the
/// request asks for one, the five-fact view otherwise. `saved` is the launch
/// project's store, `None` when the launch directory could not be read.
pub(crate) fn answer_with_saved(
    state: &mut SessionState,
    request: PermissionsRequest,
    mode: ApprovalPolicy,
    store: &SessionGrants,
    denied: &[String],
    saved: Option<&SavedRulesStore>,
) -> String {
    let Some(saved_request) = request.saved.clone() else {
        return answer(state, request, mode, store, denied);
    };
    let Some(saved) = saved else {
        return UNAVAILABLE.to_owned();
    };
    match saved_request {
        SavedRulesRequest::List => listing(saved),
        SavedRulesRequest::Forget(prefix) => forget(saved, &prefix),
    }
}

/// The rules, each with when and in which session the user saved it.
fn listing(saved: &SavedRulesStore) -> String {
    let loaded = saved.load();
    let mut text = if loaded.rules.is_empty() {
        "No saved rules for this project. Choose [p] at an approval prompt to save one.".to_owned()
    } else {
        let mut text = format!("Saved rules for this project ({}):", loaded.rules.len());
        for rule in &loaded.rules {
            text.push_str(&format!(
                "\n  {} (saved {} in session {})",
                rule.prefix, rule.saved_at, rule.session
            ));
        }
        text.push_str("\nRemove one with /permissions forget <prefix>.");
        text
    };
    for diagnostic in loaded.diagnostics {
        text.push_str(&format!("\nwarning: {diagnostic}"));
    }
    text
}

/// Removes the rule stating exactly `prefix`. A session already running keeps
/// the rule it loaded at launch, and says so.
fn forget(saved: &SavedRulesStore, prefix: &str) -> String {
    match saved.forget(prefix) {
        Ok(true) => format!(
            "Forgot saved rule `{prefix}`. New sessions will ask again; a session already \
             running keeps the rule it loaded."
        ),
        Ok(false) => format!("No saved rule `{prefix}`. List them with /permissions saved."),
        Err(error) => format!("Could not update the saved rules: {error}"),
    }
}

#[cfg(test)]
#[path = "ops_permissions_saved_tests.rs"]
mod tests;
