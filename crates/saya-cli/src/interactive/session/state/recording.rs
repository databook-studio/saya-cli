impl SessionState {
    pub fn new(id: impl Into<String>, profile: Option<String>, model: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            profile,
            included_profiles: Vec::new(),
            provider: "ollama".into(),
            provider_preset: None,
            model: model.into(),
            provider_endpoint: None,
            provider_endpoint_bound: false,
            allow_data_sharing: false,
            reasoning_effort: None,
            approval_mode: "ask".into(),
            agent_mode: default_agent_mode(),
            workspace_root: None,
            task_list: saya_types::SessionTaskList::default(),
            prior_tool_outcomes: None,
            observations: crate::interactive::session::continuation::SessionObservations::default(),
            continuation: None,
            parent: None,
            run: None,
            messages: Vec::new(),
            turns: Vec::new(),
            title: None,
            direct_commands: 0,
            ready_routes: Vec::new(),
            phase: Default::default(),
            compaction_summary: None,
            compacted_turns: 0,
            show_thinking: false,
            usage: SessionUsage::default(),
            session_cost_limit_micros: None,
            host_composed: false,
            context_warned: default_context_warned(),
            capacity_warned: default_capacity_warned(),
            auto_compact_failed: default_auto_compact_failed(),
            denied_programs: Vec::new(),
            allow_bypass: false,
            user_commands: Default::default(),
            skills: Default::default(),
            typed: Default::default(),
            status_notes: Default::default(),
            job_notes: Default::default(),
        }
    }

    pub fn record(&mut self, role: &str, content: impl Into<String>) {
        self.messages.push(SessionLine {
            role: role.into(),
            content: content.into(),
        });
    }

    /// Binds a legacy or fresh session to the current runtime endpoint once.
    /// A persisted explicit clear is left untouched so switching provider
    /// cannot silently restore the old endpoint on the next turn.
    pub(crate) fn bind_runtime_endpoint(&mut self, endpoint: Option<&str>) {
        if !self.provider_endpoint_bound {
            self.provider_endpoint = endpoint.map(str::to_owned);
            self.provider_endpoint_bound = true;
        }
    }

    /// Re-derives the runtime-only host-posture facts (the status header's
    /// `host:` segment and its deny list) from the session's live universe.
    /// A state swapped in after a `reacquire` — a `/resume` or a `/rotate` —
    /// arrives with both reset (the `#[serde(skip)]` defaults), while the
    /// recomposed universe composes the host lane wherever a workspace root
    /// binds: the header must say what the swapped-in session will actually
    /// run, never what the previous state carried.
    pub(crate) fn sync_host_posture(&mut self, universe: &SessionUniverse) {
        self.host_composed = universe.host_composed();
        self.denied_programs = universe.deny_programs();
    }

    pub fn record_turn(
        &mut self,
        user: impl Into<String>,
        assistant: impl Into<String>,
        database_derived: bool,
        tools: Vec<ToolMetadata>,
    ) {
        self.prior_tool_outcomes = None;
        let user = user.into();
        let assistant = assistant.into();
        self.messages.push(SessionLine {
            role: "user".into(),
            content: user.clone(),
        });
        self.messages.push(SessionLine {
            role: "assistant".into(),
            content: assistant.clone(),
        });
        self.turns.push(RedactedTurn {
            user,
            assistant,
            database_derived,
            tools: tools
                .into_iter()
                .map(|tool| RedactedToolMetadata {
                    name: tool.name,
                    status: tool.status,
                    arguments: tool.arguments,
                    result_shape: tool.result_shape.map(|shape| RedactedToolResultShape {
                        row_count: shape.row_count,
                        columns: shape.columns,
                    }),
                })
                .collect(),
            ..Default::default()
        });
    }

    /// Records a turn that did not answer: the request, what the agent had
    /// written and how it ended.
    pub(crate) fn record_unfinished(
        &mut self,
        user: impl Into<String>,
        written: impl Into<String>,
        ended: saya_store::TurnEnding,
        database_derived: bool,
    ) {
        self.record_turn(user, written, database_derived, Vec::new());
        if let Some(turn) = self.turns.last_mut() {
            turn.ended = Some(ended);
        }
    }

    /// Records a completed turn and its bounded live outcome observation.
    /// Status strings are interpreted only here, while they belong to the
    /// actual runtime output; resumed strings never feed this projection.
    // The old surface was this seam's only caller; X1 deleted it. The code here
    // is X2/X3's to remove, kept compiled rather than deleted twice.
    #[allow(dead_code)]
    pub(crate) fn record_agent_output(&mut self, user: impl Into<String>, output: &AgentOutput) {
        self.record_turn(
            user,
            output.answer.clone(),
            output.used_bounded_sql_query,
            output.tool_metadata.clone(),
        );
        self.observe_agent_output(output);
    }

    /// The live half of a completed turn's recording: what its tools observed,
    /// kept for the session's continuation and for the next request's recall.
    /// The turn body settles a turn through this, whichever surface ran it, so
    /// the record a compaction saves states the same file and check facts
    /// however the turn was driven.
    pub(crate) fn observe_agent_output(&mut self, output: &AgentOutput) {
        self.prior_tool_outcomes = Some(
            crate::interactive::session::continuation::PriorToolOutcomes::from_live_output(output),
        );
        self.observations.absorb(
            output,
            crate::interactive::session::continuation::now_unix_ms(),
        );
    }

    /// The conversation a run of this session replays, as the record states it:
    /// the settled pairs behind the compaction boundary, oldest first. The
    /// narrative rides the request's own block, never this history, so a
    /// compaction's fold is applied here exactly once.
    pub(crate) fn replayed_pairs(&self) -> Vec<crate::chat::SettledTurn> {
        let folded = match self.compaction_narrative() {
            Some(_) => self.compacted_turns,
            None => 0,
        };
        self.turns
            .iter()
            .skip(folded.min(self.turns.len()))
            .map(|turn| crate::chat::SettledTurn {
                prompt: turn.user.clone(),
                answer: crate::turn_ending::replayed_turn(turn),
                data_derived: turn.database_derived,
            })
            .collect()
    }

    pub fn provider_history(&self) -> Vec<ChatMessage> {
        let mut history = self.provider_request_history();
        if let Some(summary) = self.compaction_narrative() {
            history.insert(0, ChatMessage::text("user", summary));
        }
        history
    }

    pub(crate) fn provider_request_history(&self) -> Vec<ChatMessage> {
        let provider = saya_config::AiProvider::parse(&self.provider)
            .unwrap_or(saya_config::AiProvider::Ollama);
        let include_sensitive = crate::agent::turn_config::query_data_allowed_for_endpoint(
            provider,
            self.provider_endpoint.as_deref(),
            self.allow_data_sharing,
        );
        let mut history: Vec<ChatMessage> = self
            .turns
            .iter()
            .filter(|turn| {
                crate::data_replay::may_send(turn.database_derived, include_sensitive)
            })
            .flat_map(|turn| {
                [
                    ChatMessage::text("user", turn.user.clone()),
                    ChatMessage::text("assistant", crate::turn_ending::replayed_turn(turn)),
                ]
            })
            .collect();
        if self.compaction_narrative().is_some() {
            let drop = (self.compacted_turns * 2).min(history.len());
            history.drain(..drop);
        }
        history
    }
}
