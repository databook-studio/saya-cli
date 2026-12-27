//! The documents a `-p` task names, read as a session reads them: the text goes
//! with the message, the record keeps a line, and stderr says what is missing.

use std::path::PathBuf;
use std::sync::Arc;

use crate::chat::document_attach::{carry, line, take_named};
use crate::documents::shelf::Shelf;

/// What the named documents add to the task.
#[derive(Default)]
pub(super) struct Named {
    /// Untrusted blocks that go ahead of the message.
    blocks: String,
    /// One line for each document, after it.
    lines: String,
}

impl Named {
    /// The message as it is sent and the task as it is recorded.
    pub(super) fn around(&self, message: String, task: String) -> (String, String) {
        if self.lines.is_empty() {
            return (message, task);
        }
        let ahead = match self.blocks.as_str() {
            "" => String::new(),
            blocks => format!("{blocks}\n\n"),
        };
        let lines = self.lines.as_str();
        (
            format!("{ahead}{message}\n\n{lines}"),
            format!("{task}\n\n{lines}"),
        )
    }
}

/// Reads the documents `task` names in `folder` onto `shelf`. Ctrl-C ends it,
/// and the run with it.
pub(super) async fn attach(
    task: &str,
    folder: Option<PathBuf>,
    shelf: &Arc<Shelf>,
) -> Result<Named, String> {
    let reading = shelf.reading();
    let taken = {
        let work = take_named(task, folder, &reading.stop);
        tokio::pin!(work);
        tokio::select! {
            biased;
            _ = tokio::signal::ctrl_c() => {
                reading.stop.now();
                work.await
            }
            taken = &mut work => taken,
        }
    }
    .map_err(|_| "reading the document was stopped".to_owned())?;
    let mut named = Named::default();
    let mut read = Vec::new();
    for taken in taken {
        match taken.read {
            Ok(document) => {
                named.lines.push_str(&line(&taken.name, &document));
                read.push((taken.name, document));
            }
            Err(why) => {
                let name = crate::documents::show::clean_name(&taken.name);
                eprintln!("not attached: {name} ({why})");
                named
                    .lines
                    .push_str(&format!("--- {name} (not attached: {why}) ---\n"));
            }
        }
    }
    if read.is_empty() {
        return Ok(named);
    }
    let carried = carry(read, 0, shelf);
    for told in carried.told() {
        eprintln!("{told}");
    }
    named.blocks = carried.blocks;
    Ok(named)
}
