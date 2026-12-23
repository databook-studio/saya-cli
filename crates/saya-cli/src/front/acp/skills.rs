//! `_saya/skills/list` and `_saya/commands/list`: the skills and slash commands
//! of an open session, or of a folder a host shows before any session exists.
//! A folder is read by the loaders a session uses, under the same trust rules;
//! nothing is created, run or fetched. It reads only.

use std::path::Path;

use serde_json::{Value, json};

use super::server::Server;
use super::uri::{Platform, host_path};
use super::wire::{self, INTERNAL_ERROR, INVALID_PARAMS};
use crate::plugins::skills::Skills;
use crate::slash::user_commands::UserCommands;

/// The skills and packages a session over `cwd` loads.
fn load(
    config_home: &Path,
    cwd: &Path,
) -> (Skills, crate::plugins::packages::provided::PackageSet) {
    let packages = crate::plugins::packages::session::quiet(config_home, Some(cwd));
    (
        Skills::load_with(config_home, Some(cwd), &packages),
        packages,
    )
}

fn shown(path: &std::path::Path) -> String {
    host_path(&path.to_string_lossy(), Platform::HOST)
}

/// The `_saya/skills/list` result.
fn skill_rows(skills: &Skills) -> Value {
    let listed: Vec<Value> = skills
        .iter()
        .map(|skill| {
            // Text from a repository is the project's, wherever it sits.
            let scope = if skill.is_untrusted() {
                "project"
            } else {
                "user"
            };
            let mut row = json!({
                "name": skill.name,
                "description": skill.description,
                "scope": scope,
                "path": shown(&skill.dir.join("SKILL.md")),
            });
            if let Some(package) = &skill.package {
                row["package"] = json!(package.origin);
            }
            row
        })
        .collect();
    let skipped: Vec<Value> = skills
        .skipped()
        .map(|note| {
            let mut row = json!({"reason": note.reason});
            if let Some(path) = &note.path {
                row["path"] = json!(shown(path));
            }
            row
        })
        .collect();
    json!({"skills": listed, "skipped": skipped})
}

/// The `_saya/commands/list` result: what `available_commands_update` would
/// carry.
fn command_rows(config_home: &Path, cwd: &Path) -> Value {
    let (skills, packages) = load(config_home, cwd);
    let commands: UserCommands = crate::slash::user_commands::load_with(
        config_home,
        Some(&cwd.join(".saya").join("commands")),
        &packages,
    );
    let mut update = super::content::available_commands(&commands, &skills);
    json!({"availableCommands": update["availableCommands"].take()})
}

impl Server {
    pub(super) fn list_skills(&self, id: &Value, params: &Value) -> Option<String> {
        if params.get("sessionId").is_none() {
            return self.list_folder(id, params, |home, cwd| skill_rows(&load(home, cwd).0));
        }
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let skills = std::sync::Arc::clone(&session.record.borrow().state.skills);
        Some(wire::response(id, skill_rows(&skills)))
    }

    pub(super) fn list_commands(&self, id: &Value, params: &Value) -> Option<String> {
        self.list_folder(id, params, command_rows)
    }

    /// Reads the folder `params.cwd` names beside the read loop.
    fn list_folder(
        &self,
        id: &Value,
        params: &Value,
        read: fn(&Path, &Path) -> Value,
    ) -> Option<String> {
        let cwd = match super::schema::session_folder(params) {
            Ok(cwd) => cwd,
            Err(message) => return Some(wire::error(id, INVALID_PARAMS, &message)),
        };
        let home = self.settings.config_home.clone();
        let id = id.clone();
        self.answering(id.clone(), None, async move |reply| {
            let frame = match tokio::task::spawn_blocking(move || read(&home, &cwd)).await {
                Ok(result) => wire::response(&id, result),
                Err(_) => wire::error(&id, INTERNAL_ERROR, "the folder could not be read"),
            };
            reply.send(frame).await;
        });
        None
    }
}
