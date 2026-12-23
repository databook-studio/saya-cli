use saya_store::MemoryItem;
use saya_types::{MAX_PREFERENCE_RECALL_BYTES, MAX_PROJECT_PREFERENCES};

use super::limits::ChildContextError;

/// The choices a child may be handed: the same count and byte bounds one
/// section of `MEMORY.md` holds.
pub(super) fn validate_preferences(preferences: &[MemoryItem]) -> Result<(), ChildContextError> {
    let bytes: usize = preferences.iter().map(|item| item.text.len()).sum();
    if preferences.len() > MAX_PROJECT_PREFERENCES || bytes > MAX_PREFERENCE_RECALL_BYTES {
        return Err(ChildContextError::TooManyPreferences);
    }
    Ok(())
}
