//! The built-in slash commands over the protocol.
//!
//! A line that names no command of the user's is parsed by the one slash
//! parser the other fronts use, and the commands that need no terminal run the
//! operations those fronts run: the session-command layer on the session's
//! state, the compaction and clear the line session states, the mode switch,
//! the usage panel. A command that needs a terminal is refused in words. None
//! of them is ever sent to the model as text.

use std::rc::Rc;

use serde_json::{Value, json};

use super::content::Prompt;
use super::modes;
use super::server::Server;
use super::session::Session;
use super::updates::one_line;
use super::wire::{self, INVALID_PARAMS};
use crate::const_join::join;
use crate::interactive::session::commands::SessionAction;
use crate::interactive::session::line_chat::Said;
use crate::slash::{self, SlashCommand};

/// The built-ins that run here, in the order they are announced. `init` and
/// `review` state a turn; the rest answer in words.
pub(super) const RUNNING: [&str; 10 + slash::db::ANNOUNCED.len()] = join(&[
    &[
        "help", "model", "compact", "clear", "mode", "usage", "tasks", "skills",
    ],
    slash::db::ANNOUNCED,
    &["init", "review"],
]);

/// What a built-in did.
pub(super) enum Ran {
    /// It answered in words; no turn ran.
    Said(String),
    /// It states a turn: the prompt, run as an ordinary one (`review` held
    /// read-only until it settles).
    Turn { prompt: String, review: bool },
}

/// What a built-in says first when the prompt carried attachments: they ride
/// only a turn, and a built-in is not one.
const DROPPED: &str = "Note: the attachments sent with this command were not used: \
    a built-in command takes no attachments. Send them with a message instead.";

fn said(text: impl Into<String>) -> Ran {
    Ran::Said(text.into())
}

fn terminal(name: &str) -> Ran {
    said(format!(
        "/{name} is not available over the editor protocol: it needs a terminal. \
         Run `saya` in one to use it; /help lists what runs here."
    ))
}

/// The one `available_commands_update` entry for a built-in that runs here.
pub(super) fn announced(name: &str) -> Value {
    // The shared descriptions of these two name what only a terminal offers.
    let description = match name {
        "mode" => "Set the session's mode: ask, accept-edits, read-only or plan",
        "compact" => "Summarise older turns to shrink working memory",
        _ => slash::catalog::all()
            .find(|spec| spec.name == name)
            .map_or("", |spec| spec.description),
    };
    let mut entry = json!({"name": name, "description": description});
    // What the command cannot run without, so a client can offer it only there.
    let needs = match name {
        "review" => Some("git"),
        "init" => Some("folder"),
        _ => None,
    };
    if let Some(needs) = needs {
        entry["_meta"] = json!({"saya": {"needs": needs}});
    }
    entry
}

/// Runs the slash `line` on `session`.
pub(super) async fn run(session: &Session, line: &str) -> Ran {
    let name = line
        .trim()
        .trim_start_matches('/')
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    let command = match slash::parse_slash_command_where(line, |name| RUNNING.contains(&name)) {
        Ok(Some(command)) => command,
        Ok(None) => return said("that is not a command; /help lists them."),
        Err(error) => return said(format!("{error}. /help lists the commands that run here.")),
    };
    match command {
        SlashCommand::Help(topic) => said(format!(
            "{}\n\nOver the editor protocol these run: {}. The rest need a terminal.",
            slash::help_for(topic.as_deref(), &session.commands),
            RUNNING.map(|name| format!("/{name}")).join(" ")
        )),
        SlashCommand::Model(Some(value)) => match session.set_model(&value).await {
            Ok(words) | Err(words) => said(words),
        },
        SlashCommand::Compact(request) if request.new_session => said(
            "Compacting into a new chat needs a terminal: compact here, \
             or open a new chat.",
        ),
        SlashCommand::Compact(_) => said(describe(session.compact().await, "Compacted.")),
        SlashCommand::Clear => said(describe(session.clear().await, "Conversation cleared.")),
        SlashCommand::Mode(request) => said(session.mode_words(request)),
        SlashCommand::Usage(request) => {
            let mut record = session.record.borrow_mut();
            said(crate::chat::usage_answer(
                &mut record.state,
                &session.runtime,
                request,
            ))
        }
        SlashCommand::Init(extra) => {
            match crate::slash::init::request(Some(&session.cwd), &extra) {
                Ok(prompt) => Ran::Turn {
                    prompt,
                    review: false,
                },
                Err(refusal) => said(refusal),
            }
        }
        SlashCommand::Escalate => said(match session.escalate_now().await {
            Ok(()) => "escalated: this phase now runs on the escalate model".to_owned(),
            Err((_, words)) => words,
        }),
        SlashCommand::Review(extra) => {
            match crate::slash::review::request(Some(&session.cwd), &extra) {
                Ok(prompt) => Ran::Turn {
                    prompt,
                    review: true,
                },
                Err(refusal) => said(refusal),
            }
        }
        // The reads and the list forms the session-command layer answers.
        command @ (SlashCommand::Model(None)
        | SlashCommand::Skills
        | SlashCommand::Provider(None)
        | SlashCommand::Privacy(None)) => said(session.apply(command)),
        SlashCommand::Db(command) if slash::db::answered_here(&command) => {
            said(session.apply(SlashCommand::Db(command)))
        }
        SlashCommand::Tasks(tail) => said(session.tasks_words(tail)),
        SlashCommand::Exit => said("close the session from the editor instead."),
        _ => terminal(&name),
    }
}

/// What a line-session operation said, or `default` when it said nothing.
fn describe(said: Said, default: &str) -> String {
    match said {
        Said::Nothing => default.to_owned(),
        Said::Message(words) | Said::Error(words) => words,
    }
}

impl Server {
    /// Runs a built-in slash line on `session`, which the caller holds busy.
    /// What it says arrives as a message and the prompt ends its turn; a
    /// built-in that states a turn (`/init`, `/review`) runs it as any prompt.
    pub(super) fn builtin(
        self: &Rc<Self>,
        id: &Value,
        session: Rc<Session>,
        line: String,
        dropped: bool,
    ) {
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), Some(Rc::clone(&session)), async move |reply| {
            let (mode, model) = (
                session.mode_id(),
                session.record.borrow().state.model.clone(),
            );
            match run(&session, &line).await {
                Ran::Said(mut words) => {
                    if dropped {
                        words = format!("{DROPPED}\n\n{words}");
                    }
                    let update = json!({
                        "sessionUpdate": "agent_message_chunk",
                        "content": {"type": "text", "text": words},
                    });
                    session.chunks().send(update).await;
                    session.chunks().flush().await;
                    session.announce_changes(mode, &model).await;
                    session.keep_record().await;
                    session.busy.set(false);
                    reply
                        .send(wire::response(&id, json!({"stopReason": "end_turn"})))
                        .await;
                }
                Ran::Turn { prompt, review } => {
                    match session.compose(
                        Prompt {
                            text: prompt,
                            said: String::new(),
                            images: Vec::new(),
                            documents: Vec::new(),
                            context: String::new(),
                            slash: None,
                            left_out: Vec::new(),
                            attachments_dropped: false,
                        },
                        Default::default(),
                    ) {
                        Ok(composed) => server.turn(&id, session, composed, review),
                        Err(message) => {
                            session.busy.set(false);
                            let frame = wire::error(&id, INVALID_PARAMS, &one_line(&message));
                            reply.send(frame).await;
                        }
                    }
                }
            }
        });
    }
}

impl Session {
    /// Tells the editor what a command changed: the mode, and the options.
    async fn announce_changes(&self, mode: &str, model: &str) {
        let moved = mode != self.mode_id() || model != self.record.borrow().state.model;
        if mode != self.mode_id() {
            let update =
                json!({"sessionUpdate": "current_mode_update", "currentModeId": self.mode_id()});
            self.chunks().send(update).await;
        }
        if moved {
            let options = super::options::config_options(self);
            let update = json!({"sessionUpdate": "config_option_update", "configOptions": options});
            self.chunks().send(update).await;
        }
    }

    /// The session-command layer's own answer to a read command, on the
    /// session's state: the words the line front prints.
    fn apply(&self, command: SlashCommand) -> String {
        let available: Vec<String> = self.runtime.connections.profiles.keys().cloned().collect();
        match self.record.borrow_mut().state.apply(command, &available) {
            SessionAction::Message(words) | SessionAction::Error(words) => words,
            other => format!("that command cannot run over the editor protocol ({other:?})"),
        }
    }

    /// `/tasks`: the live list is read first, and a clear is stated back to it.
    fn tasks_words(&self, tail: Option<String>) -> String {
        self.record.borrow_mut().state.task_list = self.tasks.current();
        let words = self.apply(SlashCommand::Tasks(tail));
        let list = self.record.borrow().state.task_list.clone();
        self.tasks.replace(list);
        words
    }

    /// `/mode`: bare reads the posture back; a value goes through the one
    /// switch `session/set_mode` uses, and only the three offered modes.
    fn mode_words(&self, request: slash::ModeRequest) -> String {
        let Some(next) = request.value else {
            return format!("Mode: {}.", self.mode_id());
        };
        if !modes::offered(next, self.allow_bypass) {
            return format!(
                "mode {} is not offered over the editor protocol: ask, accept-edits, read-only or plan{}.",
                crate::interactive::session::permissions::mode::name(next),
                if self.allow_bypass {
                    ""
                } else {
                    " (bypass needs allow_bypass_in_editors in your user config)"
                }
            );
        }
        let stated = self.state_mode(next);
        match crate::interactive::session::permissions::mode::with_alias_note(stated, request) {
            Ok(_) => format!("Mode: {}.", self.mode_id()),
            Err(words) => words,
        }
    }
}
