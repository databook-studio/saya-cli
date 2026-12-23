//! A session's run handles and modes: re-reading the run after a rollover,
//! stating the editor's mode on it, and the grants it holds.

use std::sync::Arc;

use serde_json::{Value, json};

use super::modes;
use super::session::Session;
use crate::chat::OpsContext;

impl Session {
    /// Re-reads the run's handles: a compaction replaces the run, and the mode
    /// the editor asked for is stated on its successor.
    pub(super) fn refresh(&self) {
        self.rebind();
        let line = self.line.borrow();
        if let Some(chat) = line.chat() {
            *self.chat.borrow_mut() = chat;
        }
        if let Some(cell) = line.mode_cell() {
            *self.mode.borrow_mut() = cell;
            if let Some(mode) = modes::parse(self.want.get(), self.allow_bypass) {
                let _ = self.ops().state_mode(mode);
            }
        }
    }

    /// Shares the run the session is on now, and states on it what belongs to
    /// the session, not to one run: the observer of its helpers and the MCP
    /// servers switched off. A compaction replaces the run, so this is done
    /// again after each turn.
    pub(super) fn rebind(&self) {
        self.share_run();
        let Some(handles) = self.handles() else {
            return;
        };
        let observer: Arc<dyn crate::commands::coding::HelperObserver> =
            Arc::clone(&self.children) as _;
        handles.set_observer(observer);
        self.children.bind_team(handles.team());
        if let Some(mcp) = handles.mcp() {
            for name in self.mcp_off.borrow().iter() {
                mcp.set_enabled(name, false);
            }
        }
    }

    /// Puts the access on an opening's result, and remembers it was told.
    pub(super) fn state_access(&self, result: &mut Value) {
        if let Some(access) = self.workspace_access() {
            result["_meta"]["saya"]["workspace"] = access.clone();
            *self.told.borrow_mut() = Some(access);
        }
    }

    /// Tells the editor the access when it is no longer what it was told.
    pub(super) async fn announce_access(&self) {
        let access = self.workspace_access();
        if access.is_none() || *self.told.borrow() == access {
            return;
        }
        self.told.borrow_mut().clone_from(&access);
        let update = json!({
            "sessionUpdate": "session_info_update",
            "_meta": {"saya": {"workspace": access}},
        });
        self.chunks().send(update).await;
    }

    /// The turns a loaded session replays to the editor.
    pub(super) fn replay(&self) -> Vec<saya_store::RedactedTurn> {
        self.record.borrow().replay()
    }

    /// States a mode on the run: the id the run now reads as. A switch never
    /// widens a run that is already narrower, so the answer is what is in force.
    pub(super) fn set_mode(&self, id: &str) -> Result<&'static str, String> {
        let mode = modes::parse(id, self.allow_bypass)
            .ok_or_else(|| format!("mode `{id}` is not offered"))?;
        self.state_mode(mode)?;
        Ok(self.mode_id())
    }

    /// States `mode` on the run and keeps the session's own record of it:
    /// `plan` is the run read-only plus the handoff, so the session notes which
    /// mode it leaves for. The words the switch answers with.
    pub(super) fn state_mode(&self, mode: saya_agent::PermissionMode) -> Result<String, String> {
        let leaving = self.mode_id();
        let words = self.ops().state_mode(mode)?;
        self.want.set(modes::id_of(self.mode.borrow().get()));
        self.want_phase(mode);
        if mode == saya_agent::PermissionMode::Plan {
            if self.planning.get().is_none() {
                self.planning.set(Some(leaving));
            }
        } else {
            self.planning.set(None);
        }
        Ok(words)
    }

    /// The mode operation over the run's cell, with `bypass` allowed only
    /// where the user's own config allows it for editors.
    pub(super) fn ops(&self) -> OpsContext {
        OpsContext::new(self.mode.borrow().clone(), self.allow_bypass)
    }

    pub(super) fn mode_id(&self) -> &'static str {
        if self.planning.get().is_some() {
            modes::PLAN
        } else {
            modes::id_of(self.mode.borrow().get())
        }
    }
}
