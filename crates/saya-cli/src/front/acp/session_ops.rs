//! The operations a session states on its live run between turns: restating
//! it on another model, compacting it, clearing it. Each is the line session's
//! own operation (the one the line front and the full-screen surface perform),
//! and each runs only while no prompt does (`busy` is held by the caller).

#[path = "phase_models.rs"]
pub(super) mod phase_models;

use super::session::Session;
use super::updates::one_line;
use crate::agent::turn_config::PromptOverrides;
use crate::interactive::session::line_chat::Said;
use crate::slash::SlashCommand;

// The line is held across these awaits on purpose: the caller holds `busy`, so
// no prompt, and no other operation, can borrow it.
#[allow(clippy::await_holding_refcell_ref)]
impl Session {
    /// The run, restated on the facts a command changed: the same operation
    /// `Line::restate` performs for the other fronts.
    pub(super) async fn restate(&self, overrides: PromptOverrides) -> Result<(), String> {
        let said = self.line.borrow_mut().restate(overrides).await;
        self.settle_boundary().await;
        match said {
            Said::Error(words) => Err(words),
            Said::Nothing | Said::Message(_) => Ok(()),
        }
    }

    /// `/compact`: one compaction now, through the line session's own.
    pub(super) async fn compact(&self) -> Said {
        let said = self.line.borrow_mut().compact().await;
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
        let said = self.line.borrow_mut().clear().await;
        self.settle_boundary().await;
        said
    }

    /// After an operation that may have replaced the run: its handles are
    /// re-read, the compaction it stated is applied, and the record kept
    /// current when one exists.
    async fn settle_boundary(&self) {
        self.refresh();
        self.note_run();
        let link = self.line.borrow().run_link();
        let mut record = self.record.borrow_mut();
        record.state.run.clone_from(&link);
        if let Err(error) = record.persist(link).await {
            eprintln!(
                "saya acp: the session record was not saved: {}",
                one_line(&error)
            );
        }
    }

    /// After a built-in answered in words: the session is written, so a
    /// session that only ever ran commands still appears in `session/list`.
    pub(super) async fn keep_record(&self) {
        let link = self.line.borrow().run_link();
        let kept = self.record.borrow_mut().keep(link).await;
        if let Err(error) = kept {
            eprintln!(
                "saya acp: the session record was not saved: {}",
                one_line(&error)
            );
        }
    }
}
