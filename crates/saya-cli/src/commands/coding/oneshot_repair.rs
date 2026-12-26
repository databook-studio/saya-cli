//! The repair turn of `saya -p --json-schema`: it runs as a job of its own
//! over the same conversation, and the result accounts for both jobs.

use super::{
    CodingApplication, LaunchPlan, NativeCodingJob, OneShotRequest, generate_job_id,
    oneshot_finish, oneshot_start, oneshot_structured::StructuredSchema,
};
use saya_agent::{AgentEventSink, AgentOutput, CancellationToken};
use serde_json::Value;
use std::{sync::Arc, time::Instant};

/// What the structured step settled: the verdict, the output the session
/// records, the job the session links to (the repair job when one ran), and
/// the repair job's own result value to fold into the first.
pub(super) struct Settled {
    pub checked: Result<Value, Vec<String>>,
    pub output: AgentOutput,
    pub job: Arc<NativeCodingJob>,
    pub repair: Option<Value>,
}

/// The first turn's inputs, so a repair continues its conversation.
pub(super) struct FirstTurn {
    pub seed: Vec<crate::chat::SettledTurn>,
    pub task: String,
    pub output: AgentOutput,
}

/// The model's final text: the finished job's recorded answer, else the run's.
pub(super) fn model_answer(job: &NativeCodingJob, output: &AgentOutput) -> String {
    job.outcome()
        .and_then(|outcome| {
            outcome
                .get("answer")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| output.answer.clone())
}

/// Validates the first answer; on a mismatch runs the one repair turn.
pub(super) async fn settle(
    schema: &StructuredSchema,
    application: &Arc<CodingApplication>,
    job: Arc<NativeCodingJob>,
    plan: &LaunchPlan,
    mut request: OneShotRequest,
    first: FirstTurn,
    sink: impl Fn() -> Arc<dyn AgentEventSink>,
) -> Settled {
    let FirstTurn {
        mut seed,
        task,
        mut output,
    } = first;
    // The job's own answer is the model's text; the run's output can carry the
    // candidate's readiness report instead.
    let answer = model_answer(&job, &output);
    // The session records the model's text, not that report.
    output.answer.clone_from(&answer);
    let errors = match schema.check(&answer) {
        Ok(value) => {
            return Settled {
                checked: Ok(value),
                output,
                job,
                repair: None,
            };
        }
        Err(errors) => errors,
    };
    // The same endpoint answers the repair, so nothing is withheld from it.
    seed.push(crate::chat::SettledTurn {
        prompt: task,
        answer,
        data_derived: false,
    });
    // The folder is the next job's to take.
    job.release_folder_lease();
    request.task = schema.repair_message(&errors);
    request.job_id = Some(generate_job_id().to_string());
    let started = Instant::now();
    let repair_job =
        match oneshot_start(application, request.clone(), plan, CancellationToken::new()).await {
            Ok(repair_job) => repair_job,
            Err(error) => {
                let mut errors = errors;
                errors.push(format!("the repair turn did not run: {error}"));
                return Settled {
                    checked: Err(errors),
                    output,
                    job,
                    repair: None,
                };
            }
        };
    let skills = repair_job.load_skills();
    let run = super::oneshot_cli::drive(
        &repair_job,
        sink(),
        seed,
        request.task,
        skills,
        Arc::default(),
    )
    .await;
    let second = run.as_ref().ok().cloned();
    let value = oneshot_finish(application, &repair_job, run, started.elapsed())
        .await
        .value;
    repair_job.release_folder_lease();
    let Some(second) = second else {
        let mut errors = errors;
        errors.push("the repair turn did not finish".to_owned());
        return Settled {
            checked: Err(errors),
            output,
            job: repair_job,
            repair: Some(value),
        };
    };
    let mut second = second;
    second.answer = model_answer(&repair_job, &second);
    let checked = schema.check(&second.answer);
    Settled {
        checked,
        output: second,
        job: repair_job,
        repair: Some(value),
    }
}

/// Folds the repair job's result into the first: counts and times add, cost
/// and usage add where both state them, `complete` holds only if both do, and
/// the ids name the final job and both jobs.
pub(super) fn fold_totals(first: &mut Value, repair: &Value, wall_ms: u64) {
    let Some(object) = first.as_object_mut() else {
        return;
    };
    let first_job = object.get("job_id").cloned().unwrap_or(Value::Null);
    for key in ["num_turns", "duration_api_ms", "total_cost_usd", "usage"] {
        let mut total = object.remove(key).unwrap_or(Value::Null);
        add(key, &mut total, repair.get(key).unwrap_or(&Value::Null));
        object.insert(key.to_owned(), total);
    }
    object.insert("duration_ms".into(), Value::from(wall_ms));
    let last_job = repair.get("job_id").cloned().unwrap_or(Value::Null);
    object.insert(
        "jobs".into(),
        Value::Array(vec![first_job, last_job.clone()]),
    );
    object.insert("job_id".into(), last_job);
}

fn add(key: &str, total: &mut Value, more: &Value) {
    match (&mut *total, more) {
        (_, Value::Null) => {}
        (Value::Null, more) => *total = more.clone(),
        (Value::Number(a), Value::Number(b)) => {
            *total = match (a.as_u64(), b.as_u64()) {
                (Some(a), Some(b)) => Value::from(a.saturating_add(b)),
                _ => Value::from(a.as_f64().unwrap_or(0.0) + b.as_f64().unwrap_or(0.0)),
            };
        }
        (Value::Bool(a), Value::Bool(b)) => {
            *a = if key == "complete" {
                *a && *b
            } else {
                *a || *b
            };
        }
        (Value::Object(a), Value::Object(b)) => {
            for (name, value) in b {
                add(name, a.entry(name.clone()).or_insert(Value::Null), value);
            }
        }
        _ => {}
    }
}
