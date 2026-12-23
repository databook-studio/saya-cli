//! Whether a person turned a call down. The surface that puts the question says
//! so while the call is being decided, and the agent loop words the refusal the
//! model reads from it: a person's no is not a policy's.

use std::cell::Cell;
use std::future::Future;

tokio::task_local! {
    static SAID_NO: Cell<Option<bool>>;
}

/// What the model is told when a person turned the call down.
pub(crate) const REJECTED: &str = "the user rejected this call. \
    Do not make the same change another way unless the user asks for it.";

/// A person was asked about the call being decided and said no. Does nothing
/// outside a decision, and after [`nobody_answered`].
pub fn person_said_no() {
    record(true);
}

/// The question about the call being decided ended without anyone's answer.
pub fn nobody_answered() {
    record(false);
}

fn record(said_no: bool) {
    let _ = SAID_NO.try_with(|cell| cell.set(cell.get().or(Some(said_no))));
}

/// Runs one approval decision, and reports whether a person said no to it.
pub async fn hearing_the_person<F: Future>(decision: F) -> (F::Output, bool) {
    SAID_NO
        .scope(Cell::new(None), async {
            let output = decision.await;
            (output, SAID_NO.with(Cell::get) == Some(true))
        })
        .await
}
