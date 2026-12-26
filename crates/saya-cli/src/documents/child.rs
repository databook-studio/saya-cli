//! The reader process, `saya document-text`: a document on stdin, its text on
//! stdout. It runs before anything else of the program: no configuration, no
//! state, no environment, and once its limits are lowered, no way to open a
//! file or a socket or to start a process (see [`super::confine`]).

use std::io::{Read as _, Write as _};

use serde::{Deserialize, Serialize};

use super::limits::MAX_FILE_BYTES;
use super::{Document, Refusal};

/// The first argument that makes the program a reader.
pub(crate) const SUBCOMMAND: &str = "document-text";

/// The room for a document nested deeper than usual: the first thread has too
/// little on Windows.
const STACK_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Answer {
    Read(Document),
    Refused(Refusal),
}

/// Answers one document. With `--limits` it reads nothing and says what it can
/// still reach, so that the confinement is checked and not assumed.
pub(crate) fn run(report_limits: bool) -> i32 {
    // Started before the limits, which leave no room for another thread.
    let reader = std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(move || {
            super::confine::this_process();
            if report_limits {
                serde_json::to_vec(&super::confine::report())
            } else {
                serde_json::to_vec(&answer())
            }
        });
    let written = reader.map(std::thread::JoinHandle::join);
    let Ok(Ok(Ok(written))) = written else {
        return 1;
    };
    let mut out = std::io::stdout().lock();
    i32::from(out.write_all(&written).and_then(|()| out.flush()).is_err())
}

fn answer() -> Answer {
    // A panic is one more way for a file to be unreadable. Its message may
    // quote the file, so it is not printed.
    std::panic::set_hook(Box::new(|_| {}));
    let mut bytes = Vec::new();
    let most = MAX_FILE_BYTES as u64 + 1;
    if std::io::stdin().take(most).read_to_end(&mut bytes).is_err() {
        return Answer::Refused(Refusal::Broken);
    }
    match std::panic::catch_unwind(|| super::reader::read(bytes)) {
        Ok(Ok(document)) => Answer::Read(document),
        Ok(Err(refusal)) => Answer::Refused(refusal),
        Err(_) => Answer::Refused(Refusal::Broken),
    }
}
