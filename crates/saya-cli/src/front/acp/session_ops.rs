//! The operations a session states on its live run between turns: restating
//! it on another model, compacting it, clearing it. Each is the line session's
//! own operation (the one the line front and the full-screen surface perform),
//! and each runs only while no prompt does (`busy` is held by the caller).

#[path = "phase_models.rs"]
pub(super) mod phase_models;

use super::record::Save;
use super::session::Session;
use super::updates::one_line;
use crate::agent::turn_config::PromptOverrides;
use crate::interactive::session::line_chat::Said;
use crate::slash::SlashCommand;

// The line is held across these awaits on purpose: the caller holds `busy`, so
// no prompt, and no other operation, can borrow it. Requests read `run` instead.
#[allow(clippy::await_holding_refcell_ref)]
impl Session {
    /// The run, restated on the facts a command changed: the same operation
    /// `Line::restate` performs for the other fronts.
    pub(super) async fn restate(&self, overrides: PromptOverrides) -> Result<(), String> {
        let said = {
            let mut line = self.line.borrow_mut();
            self.hold_line().await;
            line.restate(overrides).await
        };
        self.settle_boundary().await;
        match said {
            Said::Error(words) => Err(words),
            Said::Nothing | Said::Message(_) => Ok(()),
        }
    }

    /// `/compact`: one compaction now, through the line session's own.
    pub(super) async fn compact(&self) -> Said {
        let said = {
            let mut line = self.line.borrow_mut();
            self.hold_line().await;
            line.compact().await
        };
        self.settle_boundary().await;
        said
    }

    /// `/clear`: the state forgets the conversation, and the run rolls away.
    pub(super) async fn clear(&self) -> Said {
        let _ = self
            .record
            .borrow_mut()
            .state
            .apply(SlashCommand::Clear, &[]);
        self.tasks.replace(Default::default());
        let said = {
            let mut line = self.line.borrow_mut();
            self.hold_line().await;
            line.clear().await
        };
        self.settle_boundary().await;
        said
    }

    /// After an operation that may have replaced the run: its handles are
    /// re-read, the compaction it stated is applied, and the record kept
    /// current when one exists.
    async fn settle_boundary(&self) {
        self.refresh();
        self.announce_access().await;
        let link = self.line.borrow().run_link();
        let save = {
            let mut record = self.record.borrow_mut();
            record.state.run.clone_from(&link);
            record.persist(link)
        };
        self.write(save).await;
    }

    /// After a built-in answered in words: the session is written, so a
    /// session that only ever ran commands still appears in `session/list`.
    pub(super) async fn keep_record(&self) {
        let link = self.line.borrow().run_link();
        let save = self.record.borrow_mut().keep(link);
        self.write(save).await;
    }

    pub(super) async fn write(&self, save: Option<Save>) {
        let Some(save) = save else {
            return;
        };
        self.hold_save().await;
        if let Err(error) = save.write().await {
            eprintln!(
                "saya acp: the session record was not saved: {}",
                one_line(&error)
            );
        }
    }
}
