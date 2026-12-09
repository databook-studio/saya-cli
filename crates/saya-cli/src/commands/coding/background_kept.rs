//! What the session's end says about each writing helper's changes: applied
//! ones are marked so, and the rest wait in the helper's checkout with how to
//! bring them in. A writer's checkout is never deleted with the session.

use super::NativeCodingJob;
use super::background::writer_state::file_count;
use saya_types::{CheckoutOperationState, JobId, RepositoryMutationAction};

/// The most checkouts and operations read to learn whether a job was applied.
const READ_LIMIT: usize = 16;

impl NativeCodingJob {
    /// Lists each checkout that still holds changes nobody was told about, once.
    pub(super) async fn note_kept_changes(&self) {
        for kept in self.background.take_kept() {
            let checkout = kept.changes.checkout.as_deref().unwrap_or("its checkout");
            let files = file_count(kept.changes.files);
            let agent = kept.agent.as_str();
            let line = if self.changes_applied(&kept.job).await {
                format!(
                    "{agent}'s changes were applied ({files}); its checkout stays at {checkout}"
                )
            } else {
                format!(
                    "{agent}'s changes are kept at {checkout} ({files}), waiting to be applied; \
                     review with {}, then apply with \
                     `/job apply {job} {job}-review --source-sha256 <digest> --approve`",
                    super::background_writer::review_command(&kept.job),
                    job = kept.job,
                )
            };
            self.background.notify(line);
        }
    }

    /// Whether the writer's job brought its changes into the folder: a
    /// completed apply-back is recorded against its checkout.
    async fn changes_applied(&self, job: &JobId) -> bool {
        let store = &self.application.store;
        let Ok(checkouts) = store.list_managed_checkouts(job, None, READ_LIMIT).await else {
            return false;
        };
        for checkout in checkouts.items {
            let id = checkout.ownership.managed_checkout_id();
            let Ok(page) = store
                .list_checkout_operations(job, id, None, READ_LIMIT)
                .await
            else {
                continue;
            };
            if page.items.iter().any(|operation| {
                operation.action() == RepositoryMutationAction::ApplyBack
                    && operation.state() == CheckoutOperationState::Completed
            }) {
                return true;
            }
        }
        false
    }
}
