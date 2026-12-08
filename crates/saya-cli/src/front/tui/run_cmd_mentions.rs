//! The port's half of the `@` list: the files the run's workspace offers and the
//! connected database's cached tables, gathered off the loop's thread and handed
//! back as one message. A surface with no workspace still answers with its
//! tables, and one with neither answers with nothing.

use tokio::runtime::Handle;

use super::model_mention::MentionAnswer;
use super::msg::Msg;
use super::run_cmd_port::SessionPort;

impl SessionPort {
    /// Walks for `fragment` (empty: the whole listing, tables included).
    pub(super) fn gather_mentions(&self, fragment: String) {
        let workspace = self.deps.universe.workspace();
        let msgs = self.front.msgs.clone();
        let tables = fragment.is_empty().then(|| {
            (
                self.deps.runtime.current(),
                self.deps.state_db.clone(),
                Handle::try_current().ok(),
            )
        });
        std::thread::spawn(move || {
            let listing = workspace
                .map(|workspace| crate::chat::mentions::candidates(&workspace, &fragment))
                .unwrap_or_default();
            let tables = tables.and_then(|(runtime, store, handle)| {
                let handle = handle?;
                Some(handle.block_on(super::launch_database::table_names(&runtime, &store)))
            });
            let _ = msgs.send(Msg::Mentions(MentionAnswer {
                asked: fragment,
                paths: listing.paths,
                more: listing.more,
                tables,
            }));
        });
    }
}
