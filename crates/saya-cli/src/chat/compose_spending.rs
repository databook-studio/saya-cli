//! The chat a run belongs to, told what there is to say about its spending.

use std::sync::Arc;

use super::{ChatEvent, ChatFront};
use crate::commands::coding::NativeCodingJob;
use crate::spending::{PaidBy, SpendingNotice};

/// Opens the run's chat in the spending record, with `front` as its voice. The
/// front is held weakly: a session that closed is told nothing.
pub(super) fn open_chat(job: &NativeCodingJob, front: &Arc<dyn ChatFront>) {
    let PaidBy::Chat(chat) = job.paid_by() else {
        return;
    };
    let front = Arc::downgrade(front);
    let voice = Arc::new(move |notice: &SpendingNotice| match front.upgrade() {
        Some(front) => front.emit(ChatEvent::Spending(notice.clone())),
        None => eprintln!("warning: {}", crate::spending::words::notice(notice)),
    });
    let spending = &job.runtime_config().spending;
    spending.chat_opened(&chat, Some(voice));
}
