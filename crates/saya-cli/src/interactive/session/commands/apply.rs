impl SessionState {
    #[cfg_attr(not(feature = "databases"), allow(unused_variables))]
    pub fn apply(&mut self, command: SlashCommand, available: &[String]) -> SessionAction {
        use crate::chat::ops_status::{Note, Section};
        match command {
            // The alias's note is owed once per session (`chat::ops_job`).
            SlashCommand::Coding(mut request) => {
                self.claim_job_note(&mut request);
                SessionAction::Coding(request)
            }
            // This engine's turns never pause, so the continuation turn has
            // nothing to continue: the one sentence is the answer.
            SlashCommand::ContinueTurn => {
                SessionAction::Message(crate::chat::NOTHING_TO_CONTINUE.into())
            }
            #[cfg(feature = "databases")]
            SlashCommand::Connect(name) => {
                if !available.iter().any(|profile| profile == &name) {
                    return SessionAction::Error(format!("Unknown configured profile: {name}"));
                }
                self.profile = Some(name.clone());
                SessionAction::Message(format!("Selected profile: {name}"))
            }
            #[cfg(feature = "databases")]
            SlashCommand::Connections => SessionAction::Message(if available.is_empty() {
                "No configured connection profiles. Add one to .saya/connections.toml \
                 (see `saya config init`) or pass --connections."
                    .into()
            } else {
                format!("Profiles: {}", available.join(", "))
            }),
            #[cfg(feature = "databases")]
            SlashCommand::Include(name) => {
                if !available.iter().any(|profile| profile == &name) {
                    return SessionAction::Error(format!("Unknown configured profile: {name}"));
                }
                if !self.included_profiles.contains(&name) {
                    self.included_profiles.push(name.clone());
                }
                SessionAction::Message(format!("Included profile: {name}"))
            }
            #[cfg(feature = "databases")]
            SlashCommand::Exclude(name) => {
                self.included_profiles.retain(|item| item != &name);
                SessionAction::Message(format!("Excluded profile: {name}"))
            }
            SlashCommand::Provider(Some(value)) => pick_apply::set_provider(self, value),
            SlashCommand::Provider(None) => pick_apply::provider_list(self),
            SlashCommand::Model(Some(value)) => {
                self.model = value;
                SessionAction::Message(format!("Model: {}", self.model))
            }
            SlashCommand::Model(None) => pick_apply::model_list(self),
            SlashCommand::Privacy(value) => {
                if let Some(value) = value {
                    self.allow_data_sharing = value;
                }
                // Mirrors the status bar's `sharing:` segment so the two
                // surfaces cannot tell a reader opposite things about the
                // same state: `sharing:on` means row values are sent to the
                // provider, `sharing:off` means they are not.
                SessionAction::Message(format!(
                    "Cloud data sharing: {}",
                    if self.allow_data_sharing { "on" } else { "off" }
                ))
            }
            SlashCommand::Mode(request) => match request.value {
                // A switch needs the session's one policy, the journal and the
                // launch's gate, none of which this pure state layer holds: it
                // hands the request to the loops, which run the one
                // `permissions::mode::switch` the key cycle runs too. The
                // request keeps the spelling, so the alias's note is said by
                // that one switch.
                Some(_) => SessionAction::Mode(request),
                None => SessionAction::Message(mode_report(self)),
            },
            #[cfg(feature = "databases")]
            SlashCommand::Schema(refresh) => SessionAction::Schema(refresh),
            #[cfg(feature = "databases")]
            SlashCommand::Sql(query) => SessionAction::Sql(query),
            #[cfg(feature = "databases")]
            SlashCommand::Export(request) => SessionAction::Export(request),
            #[cfg(feature = "databases")]
            SlashCommand::Chart(args) => SessionAction::Chart(args),
            #[cfg(feature = "databases")]
            SlashCommand::Explain(sql) => SessionAction::Explain(sql),
            SlashCommand::Compact(request) => {
                if request.new_session {
                    SessionAction::Rotate(request)
                } else {
                    SessionAction::Compact
                }
            }
            SlashCommand::Clear => {
                self.messages.clear();
                self.turns.clear();
                self.task_list = Default::default();
                self.compaction_summary = None;
                self.compacted_turns = 0;
                self.observations = Default::default();
                self.usage = Default::default();
                self.context_warned = false;
                self.auto_compact_failed = false;
                // A typed continuation described the cleared conversation: it
                // goes with it. An `Unsupported` one is a newer binary's data
                // and survives; the parent link is lineage, not conversation,
                // and survives too.
                if matches!(
                    self.continuation,
                    Some(saya_store::StoredContinuation::Current(_))
                ) {
                    self.continuation = None;
                }
                // The transcript keeps what was said; the model's working
                // memory does not. Say so, since there is no undo.
                SessionAction::Message(
                    "Conversation context cleared — the model will not remember earlier turns.                      This cannot be undone; use /export first if you need a copy."
                        .into(),
                )
            }
            SlashCommand::Doctor => SessionAction::Doctor,
            // `/usage` reads the runtime's window and the session's books, so
            // the loop performs it; this arm only carries the request.
            SlashCommand::Usage(request) => SessionAction::Usage(request),
            SlashCommand::Workspace => section_answer(self, Note::Workspace, Section::Workspace),
            SlashCommand::Thinking(value) => {
                if let Some(value) = value {
                    self.show_thinking = value;
                } else {
                    self.show_thinking = !self.show_thinking;
                }
                // The toggle applies to subsequent turns only: reasoning from
                // earlier turns was not retained (it lives on the per-call
                // ChatResponse and the in-memory ReasoningText event, neither
                // stored on the session), so there is nothing to re-render.
                SessionAction::Message(format!(
                    "Thinking display: {}",
                    if self.show_thinking { "on" } else { "off" }
                ))
            }
            SlashCommand::Sessions(request) => SessionAction::History(request.via_history_alias),
            SlashCommand::Resume(id) => SessionAction::Resume(id),
            SlashCommand::Tasks(subcommand) => match subcommand.as_deref() {
                // `/tasks clear` empties the stored list, so the next turn
                // injects no task block. Nothing else edits from here: the
                // model owns the content, the user owns whether it exists.
                Some("clear") => {
                    self.task_list = Default::default();
                    SessionAction::Message("Task list cleared.".into())
                }
                _ => SessionAction::Message(crate::interactive::session::tasks::view::render_tasks_view(
                    &self.task_list,
                )),
            },
            SlashCommand::Skills => {
                SessionAction::Message(crate::plugins::skills::list_text(&self.skills))
            }
            SlashCommand::Notes(command) => {
                // `/notes …` — the user's own notes on the session's typed
                // continuation record, through the one shared `run_notes`
                // operation both surfaces run. The `/tasks clear` shape:
                // `apply` owns the state, so the change happens here and the
                // loops' normal Message/Error paths emit it and save the
                // session on their normal paths. No loop intercept is owed.
                let (ok, message) = crate::interactive::session::lifecycle::notes::run_notes(self, command);
                if ok {
                    SessionAction::Message(message)
                } else {
                    SessionAction::Error(message)
                }
            }
            #[cfg(feature = "databases")]
            SlashCommand::Columns(_) => {
                SessionAction::Message("Column selection applies in the interactive TUI.".into())
            }
            SlashCommand::Help(topic) => SessionAction::Message(crate::slash::help_for(
                topic.as_deref(),
                &self.user_commands,
            )),
            #[cfg(feature = "databases")]
            SlashCommand::Contracts(request) => SessionAction::Contracts(request),
            #[cfg(feature = "databases")]
            SlashCommand::Investigation(command) => SessionAction::Investigation(command),
            SlashCommand::Run(args) => {
                // Plan's escape hatch stays shut here: a run writes through
                // its own declared capabilities rather than the session's
                // mode, so a Plan session that spawned one would step around
                // the posture it just set. The refusal names both facts — the
                // session is in Plan mode, and the run would carry its own
                // capabilities — and the remedy (`/mode build`), in the voice
                // of the run-boundary precedent (`RunMode::admit`): never a
                // silently narrowed run, never a silent allow. Cancelling a
                // run and listing runs are read-shaped and pass through.
                if self.agent_mode_parsed() == saya_agent::AgentMode::Plan {
                    return SessionAction::Error(
                        "this session is in Plan mode, and a run writes through its \
                         own declared capabilities rather than the session's mode — \
                         switch to Build with `/mode build` if the run is intended"
                            .into(),
                    );
                }
                SessionAction::Run(args)
            }
            SlashCommand::RunCancel(run_id) => SessionAction::RunCancel(run_id),
            SlashCommand::Runs(run_id) => SessionAction::Runs(run_id),
            SlashCommand::Allow(tokens) => SessionAction::Allow(tokens),
            SlashCommand::Permissions(request) => SessionAction::Permissions(request),
            SlashCommand::Status => SessionAction::Status,
            SlashCommand::Context => SessionAction::Context,
            SlashCommand::SessionsList => SessionAction::SessionsList,
            SlashCommand::SessionsDelete(id) => SessionAction::SessionsDelete(id),
            SlashCommand::SessionsExport(request) => SessionAction::SessionsExport(request),
            SlashCommand::Preferences(command) => SessionAction::Preferences(command),
            SlashCommand::Recovery(command) => SessionAction::Recovery(command),
            SlashCommand::Setup => SessionAction::Setup,
            SlashCommand::Reload => SessionAction::Reload,
            // Running work belongs to the run, which this state layer does
            // not hold: the surface that owns the run performs the three.
            SlashCommand::Work => SessionAction::Work,
            SlashCommand::Bg(task) => SessionAction::Bg(task),
            SlashCommand::Stop(target) => SessionAction::Stop(target),
            // `/undo` and `/rewind` restore a job run's own checkpoints. This
            // session runs no job, and its recorded edits are the per-edit
            // store `/recovery` operates, so the answer names that store
            // instead of pretending to undo something it never checkpointed.
            SlashCommand::Undo | SlashCommand::Rewind(_) => {
                SessionAction::Message(UNDO_NEEDS_A_RUN.into())
            }
            // `/init` is a turn, not a state change: the surface that sends
            // turns resolves it (`slash::init::request`) before this layer.
            SlashCommand::Init(_) => SessionAction::Error(crate::slash::init::NOT_A_STATE.into()),
            SlashCommand::Review(_) => {
                SessionAction::Error(crate::slash::review::NOT_A_STATE.into())
            }
            SlashCommand::Exit => SessionAction::Exit,
        }
    }

    pub(crate) fn prompt_overrides(&self) -> PromptOverrides {
        PromptOverrides {
            provider: saya_config::AiProvider::parse(&self.provider),
            model: Some(self.model.clone()),
            allow_data_sharing: Some(self.allow_data_sharing),
            profile: self.profile.clone(),
            included_profiles: self.included_profiles.clone(),
            endpoint: self.provider_endpoint.clone(),
            endpoint_bound: self.provider_endpoint_bound,
        }
    }
}
