//! A writing background helper: the helper runs as a job of its own in a
//! managed checkout `C` of the session's Git folder `W`, so its edits stay in
//! `C` and `W` is untouched until the user applies them. Nothing merges
//! automatically; `/job review` and `/job apply` bring the changes in under
//! the same fresh approval and the same staleness check any job's apply has.
//!
//! The registry row, the cap, the stop and the delivered result are the ones a
//! reading background helper has; this file adds the checkout, the job and
//! what the finished helper says about its changes.

use super::background::writer_state::{Changes, MAX_LISTED_PATHS, file_count};
use super::background_writer_operator::AsHelper;
use super::delegate::CodingTask;
use super::task_merge_record::{ChildSummary, cap_summary};
use super::{
    CodingApplication, CodingAuthorization, CodingError, CodingJobRequest, Launch, NativeCodingJob,
    checkout_changes, read_root_checkout, verify_root_checkout,
};
use crate::cli::RootMode;
use saya_agent::CancellationToken;
use saya_types::{AgentId, CodingResultOutcome, JobId};
use serde_json::{Value, json};
use std::sync::{Arc, atomic::Ordering};

/// What a job root takes from the helper type it runs as: the type's model and
/// its framed instructions, exactly as a foreground helper of that type gets
/// them.
#[derive(Debug, Clone)]
pub(crate) struct HelperTypeHook {
    pub(crate) model: Option<String>,
    pub(crate) instructions: Option<String>,
}

impl From<super::helper_shape::HelperShape> for HelperTypeHook {
    fn from(shape: super::helper_shape::HelperShape) -> Self {
        Self {
            model: shape.model,
            instructions: shape.instructions,
        }
    }
}

impl NativeCodingJob {
    /// Launches a writing helper: a job of its own in a managed checkout,
    /// registered as a background row, returning `started` at once. Refused
    /// where no managed checkout can be made (a folder Git does not root, or a
    /// configuration that keeps checkouts away), and nothing is created then.
    pub(super) async fn background_launch_writer(
        self: &Arc<Self>,
        task: CodingTask,
        place: super::background::Place<'_>,
        extras: super::HelperExtras,
    ) -> Result<Value, CodingError> {
        self.validate_delegate_tasks(std::slice::from_ref(&task))?;
        let token = CancellationToken::new();
        // Creating the job captures the folder's snapshot, whose future is not
        // `Send`: it runs on a blocking thread, as the panel's own worker runs
        // a start, and only its `Send` result comes back.
        let (job, job_id) = {
            let owner = Arc::clone(self);
            let (task, token, extras) = (task.clone(), token.clone(), extras.clone());
            let handle = tokio::runtime::Handle::current();
            tokio::task::spawn_blocking(move || {
                handle.block_on(async move { owner.writer_job(task, token, extras).await })
            })
            .await
            .map_err(CodingError::owner)??
        };
        let id = task.agent_id.clone();
        let description = task.task.lines().next().unwrap_or_default().to_owned();
        self.observe_started(&task.subagent_type, &task.task, &id, &extras);
        self.team_joined(
            &id,
            &description,
            &task.subagent_type,
            &extras,
            Arc::new(job.root_steering.clone()),
        );
        self.background.register_writer(
            place,
            id.clone(),
            task.subagent_type,
            description,
            super::background::writer_state::WriterParts {
                job: job_id,
                token,
                application: job.application(),
            },
        );
        // The id counter is what `helpers` numbers its next helper from.
        self.delegated_children.fetch_add(1, Ordering::AcqRel);
        let owner = Arc::clone(self);
        let waiter = id.clone();
        let handle = tokio::spawn(async move { owner.writer_wait(waiter, job).await });
        self.background.attach_task(&id, handle);
        Ok(json!({"agent": id.as_str(), "status": "started", "background": true}))
    }

    /// Opens, plans and creates the writer's job in its managed checkout's
    /// repository. Nothing is registered: a refusal anywhere here leaves the
    /// session exactly as it was.
    async fn writer_job(
        &self,
        task: CodingTask,
        token: CancellationToken,
        extras: super::HelperExtras,
    ) -> Result<(Arc<NativeCodingJob>, JobId), CodingError> {
        let slot = super::JobSlot::default();
        let (application, request) = self
            .writer_application(&task, &extras, &token, &slot)
            .await?;
        let (application, proposed, plan, _) = application.plan_for_start(&request, &token).await?;
        if application.is_in_place() {
            return Err(CodingError::BackgroundWriter);
        }
        let consent = CodingAuthorization::scoped(&proposed)?;
        let job_id = request.job_id.clone();
        let job = application
            .create_for_start(request, plan, &consent, token)
            .await?;
        slot.bind(&job);
        Ok((job, job_id))
    }

    /// The application and the request the writer's job opens over: managed
    /// mode, the helper's assignment as its task, the folder as its scope, the
    /// session's approval mode and operator.
    async fn writer_application(
        &self,
        task: &CodingTask,
        extras: &super::HelperExtras,
        token: &CancellationToken,
        slot: &super::JobSlot,
    ) -> Result<(Arc<CodingApplication>, CodingJobRequest), CodingError> {
        let host = &self.application;
        let runtime = self.helper_runtime(extras)?;
        let (application, fallback) = CodingApplication::open_for_start(
            runtime,
            host.store.clone(),
            host.root_path(),
            host.state_root(),
            &host.git,
            &host.program_dir,
            RootMode::Managed,
            true,
            token,
        )
        .await
        .map_err(|error| match error {
            CodingError::CheckoutNeedsRepository => CodingError::BackgroundWriter,
            other => other,
        })?;
        if fallback.is_some() || application.is_in_place() {
            return Err(CodingError::BackgroundWriter);
        }
        let shape = super::helper_shape::helper_shape(
            self.helper_agents(),
            &crate::agent::endpoint_ai::helper_ai(&self.application.runtime.resolved),
            &task.subagent_type,
        )?;
        let mut hook = HelperTypeHook::from(shape);
        self.apply_choices(&mut hook, extras)?;
        // A worker of the team: it holds the team's tools and ends its report
        // with what it leaves open.
        let link = self.handles.team().link_for(task.agent_id.as_str());
        if link.is_some() {
            hook.instructions = Some(match hook.instructions.take() {
                Some(own) => format!("{own}\n\n{}", super::team::OPEN_ISSUES_INSTRUCTION),
                None => super::team::OPEN_ISSUES_INSTRUCTION.to_owned(),
            });
        }
        *application
            .team_link
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = link;
        *application
            .helper_type
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(hook);
        let application = Launch::Attached(self.approval_policy()).compose(application);
        let application = match self.operator() {
            Some(operator) => application.with_operator(Arc::new(AsHelper::new(
                operator,
                task.agent_id.clone(),
                slot.clone(),
            ))),
            None => application,
        };
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis());
        let job_id = JobId::parse(&format!("{}-{millis}", task.agent_id.as_str()))
            .map_err(CodingError::owner)?;
        let request = CodingJobRequest::new(job_id, task.task.clone(), vec![".".to_owned()])?;
        Ok((application, request))
    }

    /// The waiter of one writing helper: its job's own run, then what it
    /// changed, then its result into the queue.
    async fn writer_wait(self: Arc<Self>, agent: AgentId, job: Arc<NativeCodingJob>) {
        let usage = super::team::UsageSink::new(Arc::clone(self.handles.team()), agent.as_str());
        let run = job.run(&usage).await;
        let failure = job.failure();
        let done = run.is_ok() && failure.is_none();
        let answer = job
            .outcome()
            .and_then(|outcome| outcome["answer"].as_str().map(str::to_owned))
            .or_else(|| run.as_ref().ok().map(|output| output.answer.clone()))
            .or_else(|| run.as_ref().err().map(ToString::to_string))
            .unwrap_or_default();
        let changes = writer_changes(&job).await;
        self.background.set_changes(&agent, changes.clone());
        self.handles
            .team()
            .set_changes(agent.as_str(), changes.paths.clone());
        let tail = self.team_tail(&agent, &answer);
        let class = failure.map(|failure| failure.class.as_str().to_owned());
        let body = writer_body(
            &agent,
            job.job_id(),
            done,
            class.clone(),
            &answer,
            &changes,
            tail,
        );
        let finished = self.background.finish(&agent, done, body, class);
        self.observe_ended(&agent, finished.as_ref(), &answer);
        self.announce(&agent, finished);
    }
}

/// What the writer's checkout holds now against the snapshot it was cut from.
/// Read under a token of its own: a writer stopped on purpose has a cancelled
/// job token, and its partial changes are exactly what must still be listed.
async fn writer_changes(job: &NativeCodingJob) -> Changes {
    let fresh = CancellationToken::new();
    let Ok(Some(id)) = read_root_checkout(&job.records) else {
        return Changes::default();
    };
    let Ok(ownership) = job.ownership(&id) else {
        return Changes::default();
    };
    let Ok(verified) = verify_root_checkout(&ownership, &fresh).await else {
        return Changes::default();
    };
    let checkout = Some(verified.path().as_str().to_owned());
    let listed = match job.application.checkout_ignored_paths(&verified).await {
        Ok(ignored) => checkout_changes(&job.application.artifacts, &verified, &ignored, &fresh),
        Err(error) => Err(error),
    };
    let Ok(changes) = listed else {
        return Changes {
            checkout,
            ..Changes::default()
        };
    };
    Changes {
        files: changes.len(),
        paths: changes
            .into_iter()
            .take(MAX_LISTED_PATHS)
            .map(|change| change.path)
            .collect(),
        checkout,
    }
}

/// The review command a writer's changes are brought in through.
pub(super) fn review_command(job: &JobId) -> String {
    format!("/job review {job} {job}-review --approve")
}

/// What the helper's result and the session's end say about its changes, and
/// how to bring them in. The apply command needs the digest `review` prints,
/// so it is named by its shape.
pub(super) fn changes_text(job: &JobId, changes: &Changes) -> String {
    let more = changes.files.saturating_sub(changes.paths.len());
    let mut listed = changes.paths.join(", ");
    if more > 0 {
        listed.push_str(&format!(" (+{more} more)"));
    }
    format!(
        "{} changed in the helper's own checkout (job {job}): {listed}. \
         Your folder is unchanged and nothing is applied automatically. \
         Review: {}; then apply the reviewed candidate with \
         `/job apply {job} {job}-review --source-sha256 <digest review printed> --approve`.",
        file_count(changes.files),
        review_command(job),
    )
}

/// The result body a writer queues: the usual summary object, whose
/// `summary` also carries the changes, plus the changes as data.
fn writer_body(
    agent: &AgentId,
    job: &JobId,
    done: bool,
    class: Option<String>,
    answer: &str,
    changes: &Changes,
    tail: Value,
) -> String {
    let (mut summary, summary_truncated) = cap_summary(answer);
    if changes.files > 0 {
        summary.push_str("\n\n");
        summary.push_str(&changes_text(job, changes));
    }
    let record = ChildSummary {
        agent: agent.clone(),
        outcome: if done {
            CodingResultOutcome::Completed
        } else {
            CodingResultOutcome::Failed
        },
        failure_class: None,
        summary,
        summary_truncated,
        assignment_added: Vec::new(),
        authority: "none",
    };
    let mut body = serde_json::to_value(&record).unwrap_or_default();
    if let Some(class) = class {
        body["failure_class"] = json!(class);
    }
    body["tail"] = tail;
    body["changes"] = json!({
        "files": changes.files,
        "paths": changes.paths,
        "paths_truncated": changes.files > changes.paths.len(),
        "checkout": changes.checkout,
        "job": job.as_str(),
    });
    body.to_string()
}
