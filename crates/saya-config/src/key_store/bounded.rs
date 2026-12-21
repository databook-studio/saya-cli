//! A time bound for one OS key store call. A locked keychain or a pending
//! access prompt can leave a read waiting on a person; a session launch must
//! not wait with it.

use std::sync::mpsc;
use std::time::Duration;

use super::KeyStoreError;

/// How long a key read may wait on the OS store before it is given up.
pub(super) const READ_LIMIT: Duration = Duration::from_secs(30);

/// Runs `call` on its own thread and waits at most `limit` for its answer.
/// A call still waiting afterwards is left to finish on its detached thread;
/// its answer is dropped.
pub(super) fn within<T: Send + 'static>(
    limit: Duration,
    call: impl FnOnce() -> Result<T, KeyStoreError> + Send + 'static,
) -> Result<T, KeyStoreError> {
    let (sender, receiver) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("saya-key-store".into())
        .spawn(move || {
            let _ = sender.send(call());
        });
    if spawned.is_err() {
        return Err(KeyStoreError::Failed("the OS key store could not be asked"));
    }
    receiver
        .recv_timeout(limit)
        .unwrap_or(Err(KeyStoreError::Failed(
            "the OS key store did not answer in time",
        )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_that_answers_in_time_returns_its_answer() {
        let answer = within(Duration::from_secs(5), || Ok("key".to_string()));
        assert_eq!(answer.unwrap(), "key");
    }

    #[test]
    fn a_call_that_never_answers_is_given_up_at_the_limit() {
        let answer: Result<String, _> = within(Duration::from_millis(50), || {
            std::thread::sleep(Duration::from_secs(5));
            Ok("late".into())
        });
        assert!(matches!(answer, Err(KeyStoreError::Failed(reason)) if reason.contains("in time")));
    }
}
