//! Launching a background helper and ending the ones that still run.
//!
//! A background call is admitted exactly like a foreground one (`delegate`),
//! then handed to a waiter task instead of the caller: the call returns at
//! once, and the task queues the helper's redacted summary when it ends.

use super::background::elapsed_text;
use super::delegate::{CodingTask, MAX_HELPER_DESCRIPTION_BYTES};
use super::task_flow::not_started_summary;
use super::task_merge_record::ChildSummary;
use super::{CodingError, NativeCodingJob};
use saya_harness::coding::coordinator::ChildOutcome;
use saya_types::{AgentId, CodingResultOutcome};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::oneshot;

/// The helper type `/bg` starts: the read-only one.
const BACKGROUND_TYPE: &str = "explore";

impl NativeCodingJob {
    /// States that this session can deliver a background helper's result
    /// later, and where its notices go. Called once by the interactive session
    /// that owns the run, before the run's tools are composed: from then on the
    /// `helpers` tool offers `background`.
    pub(crate) fn deliver_background_through(&self, notifier: Arc<dyn Fn(String) + Send + Sync>) {
        self.handles.team().notice_through(Arc::clone(&notifier));
        self.background.deliver_through(notifier);
    }

    /// Whether a result can come back on this surface.
    pub(crate) fn delivers_background(&self) -> bool {
        self.background.delivers()
    }

    /// The queue the loop reads background results from.
    pub(crate) fn background_results(&self) -> saya_agent::BackgroundResults {
        self.background.results().clone()
    }

    /// Runs one `helpers` call that asked for `background`: takes a place under
    /// the cap, admits the helper, and returns `started` without waiting for
    /// it. Nothing is created when the call is refused: the place is given back
    /// and admission stages nothing on an error.
    pub(super) async fn background_launch(
        self: &Arc<Self>,
        mut task: CodingTask,
        auto_id: bool,
        extras: super::HelperExtras,
    ) -> Result<Value, CodingError> {
        // The id is taken with the place, before anything is created: another
        // launch in the same batch cannot be given it, and a refusal below
        // gives it back with the place.
        let (place, id) = self.background.reserve_id(&task.agent_id, auto_id)?;
        task.agent_id = id.clone();
        self.handles.choices().keep(id.as_str(), extras.clone());
        // A worker is told of the team before it is composed, so its tools
        // include the team's; a refused launch takes that back.
        let team = self.handles.team();
        team.bind_lead(self.background.results().clone());
        team.expect(id.as_str());
        let launched = self
            .background_launch_expected(task, place, id.clone(), extras)
            .await;
        if launched.is_err() {
            team.forget_expected(id.as_str());
        }
        launched
    }

    async fn background_launch_expected(
        self: &Arc<Self>,
        task: CodingTask,
        place: super::background::Place<'_>,
        id: AgentId,
        extras: super::HelperExtras,
    ) -> Result<Value, CodingError> {
        if self
            .helper_agents()
            .get(&task.subagent_type)
            .is_some_and(|agent| agent.allow_write)
        {
            return self.background_launch_writer(task, place, extras).await;
        }
        let kind = task.subagent_type.clone();
        let task_text = task.task.clone();
        let description = task.task.lines().next().unwrap_or_default().to_owned();
        let (agent, waiter) = self
            .delegate(vec![task])
            .await?
            .into_iter()
            .next()
            .ok_or(CodingError::InvalidRequest)?;
        let control = self.control(&agent).await?;
        // Registered before the waiter runs, so a helper that ends at once
        // still finds its row.
        self.background.register(
            place,
            id.clone(),
            kind.clone(),
            description.clone(),
            control.clone(),
        );
        self.observe_started(&kind, &task_text, &id, &extras);
        self.team_joined(&id, &description, &kind, &extras, Arc::new(control));
        let owner = Arc::clone(self);
        let task = tokio::spawn(async move { owner.background_wait(agent, waiter).await });
        self.background.attach_task(&id, task);
        Ok(json!({"agent": id.as_str(), "status": "started", "background": true}))
    }

    /// The waiter of one background helper: its own completion, then its
    /// summary into the result queue, then its slot back to the session.
    async fn background_wait(
        self: Arc<Self>,
        agent: AgentId,
        waiter: oneshot::Receiver<ChildOutcome>,
    ) {
        let summary = match waiter.await {
            Ok(_) => self
                .child_summary(&agent)
                .await
                .unwrap_or_else(|_| unreadable_summary(&agent)),
            Err(_) => not_started_summary(&agent),
        };
        let done = summary.outcome == CodingResultOutcome::Completed;
        let class = summary
            .failure_class
            .and_then(|class| serde_json::to_value(class).ok())
            .and_then(|value| value.as_str().map(str::to_owned));
        let mut body = serde_json::to_value(&summary).unwrap_or_default();
        body["tail"] = self.team_tail(&agent, &summary.summary);
        let body = body.to_string();
        let cost = self.cost_stop(agent.as_str(), class.as_deref());
        let finished = self.background.finish(&agent, done, body, class);
        self.observe_ended(&agent, finished.as_ref(), &summary.summary, cost);
        self.announce(&agent, finished);
        self.release_helpers(1).await;
    }

    /// The one transcript notice a helper's end earns: who stopped it, or that
    /// it finished or failed and where its result goes. A writing helper's
    /// notice also says its changes are ready.
    pub(super) fn announce(&self, agent: &AgentId, finished: Option<super::background::Finished>) {
        let Some(finished) = finished else { return };
        if finished.stopped {
            if finished.by_user {
                self.background
                    .notify(format!("{} stopped by user", agent.as_str()));
            }
            return;
        }
        let how = if finished.done { "finished" } else { "failed" };
        let then = if self.turn_cancellation().is_some() {
            "result queued"
        } else {
            "result will be sent with your next message"
        };
        let ready = self
            .background
            .changes_of(agent)
            .filter(|changes| changes.files > 0)
            .map(|changes| {
                format!(
                    " \u{b7} changes ready ({})",
                    super::background::writer_state::file_count(changes.files)
                )
            })
            .unwrap_or_default();
        self.background.notify(format!(
            "{agent} {how} ({}, {}){ready} \u{2014} {then}",
            finished.kind,
            elapsed_text(finished.elapsed),
            agent = agent.as_str()
        ));
    }

    /// Stops one background helper at the user's word: it is cancelled, queues
    /// no result and says "stopped by user" once. False when none such runs.
    pub(crate) fn stop_background_helper(&self, id: &AgentId) -> bool {
        self.background.stop_one(id)
    }

    /// Stops every running background helper at the user's word, one notice
    /// each. How many were running.
    pub(crate) fn stop_background_helpers(&self) -> usize {
        self.background.stop_all()
    }

    /// The rows the running-work panel and `/work` list: every background
    /// helper still running and the finished ones kept for a while.
    pub(crate) fn background_rows(&self) -> Vec<super::background::view::HelperRow> {
        self.background.rows()
    }

    /// How many background helpers run now: what a stopped turn says still
    /// works, and what the status row counts.
    pub(crate) fn background_running(&self) -> usize {
        self.background.running()
    }

    /// States that a call of `agent`'s own waits for the operator, or no
    /// longer does, so its row in the panel says so.
    pub(crate) fn note_background_waiting(&self, agent: &str, waiting: bool) {
        self.background.note_waiting(agent, waiting);
        self.handles.team().note_waiting(agent, waiting);
    }

    /// Starts one read-only explore helper in the background at the user's
    /// word (`/bg`): the same admission, the same cap and the same refusals as
    /// the model's `helpers` call with `background: true`, because it is that
    /// call. Returns the helper's id.
    pub(crate) async fn start_background_helper(
        self: &Arc<Self>,
        task: &str,
    ) -> Result<String, CodingError> {
        let task = task.trim();
        if task.is_empty() || !self.background.delivers() {
            return Err(CodingError::InvalidRequest);
        }
        // The first line, cut to the bytes the helper tool allows a description.
        let mut description = String::new();
        for character in task.lines().next().unwrap_or_default().chars() {
            if description.len() + character.len_utf8() > MAX_HELPER_DESCRIPTION_BYTES {
                break;
            }
            description.push(character);
        }
        let started = self
            .task_run(json!({
                "description": description,
                "prompt": task,
                "subagent_type": BACKGROUND_TYPE,
                "background": true,
            }))
            .await?;
        started
            .get("agent")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or(CodingError::InvalidRequest)
    }

    /// Ends the session's background helpers: cancels each, joins its waiter,
    /// and drops what was never delivered, with one note. Esc never comes
    /// here; quit, `/clear` and `/resume` do, through the run's end.
    pub(crate) async fn stop_background(&self) {
        let (tasks, running) = self.background.begin_stop();
        for task in tasks {
            let _ = task.await;
        }
        let dropped = self.background.results().clear();
        let mut parts = Vec::new();
        if running > 0 {
            parts.push(format!(
                "stopped {running} background helper{}",
                if running == 1 { "" } else { "s" }
            ));
        }
        if dropped > 0 {
            parts.push(format!(
                "dropped {dropped} undelivered result{}",
                if dropped == 1 { "" } else { "s" }
            ));
        }
        if !parts.is_empty() {
            self.background.notify(parts.join("; "));
        }
        self.note_kept_changes().await;
    }
}

/// The summary of a helper that ended but whose completion could not be read.
fn unreadable_summary(agent: &AgentId) -> ChildSummary {
    ChildSummary {
        agent: agent.clone(),
        outcome: CodingResultOutcome::Failed,
        failure_class: None,
        summary: "the helper ended but its result could not be read".into(),
        summary_truncated: false,
        assignment_added: Vec::new(),
        authority: "none",
    }
}
