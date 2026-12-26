//! The direct-mode `helpers` tool orchestration: one call launches one helper
//! into the job's live schedule session, waits for THAT helper's own completion,
//! and returns its redacted summary. Several calls of one turn run at the same
//! time, each returning its own helper's summary. Helpers work in the root's own
//! working checkout W, so there is no per-helper checkout.
//!
//! `task_run` is `delegate` (stage + admit) + the helper's own waiter; the
//! per-helper summary lives in `task_merge`. Direct mode only — the `helpers`
//! tool is advertised solely by `DirectCodingTools`.

use super::delegate::CodingTask;
use super::task_merge_record::ChildSummary;
use super::{CodingError, HelperEnd, HelperExtras, HelperObserver, NativeCodingJob};
use saya_harness::coding::coordinator::ChildOutcome;
use saya_types::{AgentId, CodingResultOutcome};
use serde_json::Value;
use std::sync::atomic::Ordering;
use tokio::sync::oneshot;

/// The helper assignment cap: the description, the blank line, and the
/// prompt. Defined here, next to `one_helper`, because the `helpers` tool owns
/// the bound; `delegate` re-checks it.
pub(crate) const MAX_HELPER_ASSIGNMENT_BYTES: usize = 32 * 1024;

impl NativeCodingJob {
    /// Runs one `helpers` call: one helper, then its OWN completion and
    /// summary. Direct mode only.
    pub(crate) async fn task_run(
        self: &std::sync::Arc<Self>,
        args: Value,
    ) -> Result<Value, CodingError> {
        let (mut task, background, extras) = one_helper(self, &args)?;
        let auto_id = args.get("agent_id").and_then(Value::as_str).is_none();
        if background {
            return self.background_launch(task, auto_id, extras).await;
        }
        // The id is claimed through the registry's own reservation, the one a
        // background helper takes, so no two helpers of a turn share one. The
        // claim lasts as long as the call does.
        let (_claim, id) = self.background.claim_id(&task.agent_id, auto_id)?;
        task.agent_id = id;
        self.handles
            .choices()
            .keep(task.agent_id.as_str(), extras.clone());
        let observer = self.handles.observer();
        let agent = task.agent_id.to_string();
        let said = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default();
        if let Some(observer) = &observer {
            let facts = self.helper_facts(&task.subagent_type, &extras, false);
            observer.started(&agent, said("description"), said("prompt"), &facts);
        }
        let waiters = match self.delegate(vec![task]).await {
            Ok(waiters) => waiters,
            Err(error) => {
                if let Some(observer) = &observer {
                    observer.finished(&agent, HelperEnd::Failed, &error.to_string(), None);
                }
                return Err(error);
            }
        };
        let result = self.summarize_helpers(waiters).await;
        if let Some(observer) = &observer {
            self.announce_end(observer.as_ref(), &agent, &result);
        }
        result
    }

    /// The post-delegate half of `task_run`: await each helper's own completion
    /// waiter and return a redacted summary per helper, then release the batch
    /// from the job's live session. Helpers write W directly, so there is
    /// nothing to merge. A waiter that never fires means that helper never
    /// started (the session stopped while it was queued): it is summarized as
    /// failed rather than awaited forever.
    async fn summarize_helpers(
        &self,
        waiters: Vec<(AgentId, oneshot::Receiver<ChildOutcome>)>,
    ) -> Result<Value, CodingError> {
        // The release runs whatever the summaries did: a helper that finished
        // must leave the session's in-flight count even when its summary could
        // not be read.
        let launched = waiters.len();
        let summaries = self.collect_guarded(waiters).await;
        self.release_helpers(launched).await;
        summaries
    }

    /// Where a session's helpers outlive Esc (background helpers share its one
    /// live session), the session no longer follows the turn's stop, so this
    /// call's own helpers are cancelled when the turn is: Esc still ends the
    /// helper a turn launched in the foreground.
    async fn collect_guarded(
        &self,
        waiters: Vec<(AgentId, oneshot::Receiver<ChildOutcome>)>,
    ) -> Result<Value, CodingError> {
        let turn = self
            .background
            .delivers()
            .then(|| self.turn_cancellation())
            .flatten();
        let Some(turn) = turn else {
            return self.collect_summaries(waiters).await;
        };
        let agents: Vec<AgentId> = waiters.iter().map(|(agent, _)| agent.clone()).collect();
        let collect = self.collect_summaries(waiters);
        tokio::pin!(collect);
        tokio::select! {
            result = &mut collect => result,
            () = turn.cancelled() => {
                // With nothing in the background the turn's stop ends the whole
                // session, as it always did; otherwise only this call's own
                // helpers go, and the background ones carry on.
                let reason = turn.reason().unwrap_or(saya_agent::CancellationReason::User);
                if self.background.running() > 0 || !self.stop_session(reason).await {
                    for agent in &agents {
                        let _ = self.cancel_child(agent).await;
                    }
                }
                collect.await
            }
        }
    }

    async fn collect_summaries(
        &self,
        waiters: Vec<(AgentId, oneshot::Receiver<ChildOutcome>)>,
    ) -> Result<Value, CodingError> {
        let mut summaries = Vec::with_capacity(waiters.len());
        for (agent, waiter) in waiters {
            let summary = match waiter.await {
                Ok(_) => self.child_summary(&agent).await?,
                Err(_) => not_started_summary(&agent),
            };
            summaries.push(serde_json::to_value(&summary).map_err(CodingError::owner)?);
        }
        Ok(Value::Array(summaries))
    }
}

impl NativeCodingJob {
    /// Tells an observer how the helper's call ended: from its summary when it
    /// produced one, else from the error that ended the call.
    fn announce_end(
        &self,
        observer: &dyn HelperObserver,
        agent: &str,
        result: &Result<Value, CodingError>,
    ) {
        let Ok(Value::Array(items)) = result else {
            let reason = result.as_ref().err().map(ToString::to_string);
            let reason = reason.unwrap_or_default();
            observer.finished(agent, HelperEnd::Failed, &reason, None);
            return;
        };
        for item in items {
            let text = |key: &str| item.get(key).and_then(Value::as_str).unwrap_or_default();
            let end = match text("outcome") {
                "completed" => HelperEnd::Done,
                "cancelled" => HelperEnd::Cancelled,
                _ => HelperEnd::Failed,
            };
            let named = if text("agent").is_empty() {
                agent
            } else {
                text("agent")
            };
            let cost = self.cost_stop(named, Some(text("failure_class")));
            observer.finished(named, end, text("summary"), cost.as_ref());
        }
    }
}

/// The summary of a helper that never started: its waiter was dropped before
/// it could run, so there is no durable completion to read.
pub(super) fn not_started_summary(agent: &AgentId) -> ChildSummary {
    ChildSummary {
        agent: agent.clone(),
        outcome: CodingResultOutcome::Failed,
        failure_class: None,
        summary: "the helper never started: the schedule session stopped before it ran".into(),
        summary_truncated: false,
        assignment_added: Vec::new(),
        authority: "none",
    }
}

/// One `helpers` call is one helper. `subagent_type` names the helper type,
/// which admission then checks against the job's registry; every helper writes
/// the same checkout, so none declares paths. `agent_id` is optional; a
/// missing one is assigned from how many children this job has already
/// launched.
///
/// `write_paths` is tolerated and ignored, not read: helpers share W, so
/// declared paths mean nothing. It stays accepted because scripted fixtures
/// still send it.
fn one_helper(
    job: &NativeCodingJob,
    args: &Value,
) -> Result<(CodingTask, bool, HelperExtras), CodingError> {
    let object = args.as_object().ok_or(CodingError::InvalidRequest)?;
    if object.keys().any(|key| {
        !matches!(
            key.as_str(),
            "description"
                | "prompt"
                | "subagent_type"
                | "agent_id"
                | "write_paths"
                | "background"
                | "profile"
                | "skills"
        )
    }) {
        return Err(CodingError::InvalidRequest);
    }
    let description = object
        .get("description")
        .and_then(Value::as_str)
        .filter(|text| {
            !text.is_empty() && text.len() <= super::delegate::MAX_HELPER_DESCRIPTION_BYTES
        })
        .ok_or(CodingError::InvalidRequest)?;
    let prompt = object
        .get("prompt")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .ok_or(CodingError::InvalidRequest)?;
    let assignment = format!("{description}\n\n{prompt}");
    if assignment.len() > MAX_HELPER_ASSIGNMENT_BYTES {
        return Err(CodingError::AssignmentTooLong);
    }
    // The type the helper is composed as. Whether this job advertises it is
    // decided at admission (`validate_delegate_tasks`), which refuses a name
    // the registry does not hold by name, with the ones it does.
    let subagent_type = object
        .get("subagent_type")
        .and_then(Value::as_str)
        .ok_or(CodingError::InvalidRequest)?
        .to_owned();
    // Background means "return now, deliver later": refused where nothing can
    // deliver later. A type that writes is admitted by the launch, which runs it
    // in a checkout of its own.
    let background = match object.get("background") {
        None => false,
        Some(value) => value.as_bool().ok_or(CodingError::InvalidRequest)?,
    };
    if background && !job.background.delivers() {
        return Err(CodingError::InvalidRequest);
    }
    let agent_id = match object.get("agent_id").and_then(Value::as_str) {
        Some(id) => AgentId::parse(id).map_err(|_| CodingError::InvalidRequest)?,
        None => {
            let n = job
                .delegated_children
                .load(Ordering::Acquire)
                .saturating_add(1);
            AgentId::parse(&format!("helper-{n}")).map_err(CodingError::owner)?
        }
    };
    let profile = match object.get("profile") {
        None => None,
        Some(value) => Some(value.as_str().ok_or(CodingError::InvalidRequest)?),
    };
    let skills = match object.get("skills") {
        None => Vec::new(),
        Some(value) => value
            .as_array()
            .ok_or(CodingError::InvalidRequest)?
            .iter()
            .map(|name| name.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
            .ok_or(CodingError::InvalidRequest)?,
    };
    let extras = job.check_choices(profile, &skills)?;
    Ok((
        CodingTask {
            agent_id,
            task: assignment,
            subagent_type,
            write_paths: Vec::new(),
            dependencies: Vec::new(),
        },
        background,
        extras,
    ))
}
