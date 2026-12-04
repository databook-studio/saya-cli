//! The clarification arm: a `request_clarification` call ends the turn.
//! The question is surfaced as [`AgentEvent::ClarificationNeeded`], a short
//! tool result is fed for every call in the message, and no further provider
//! call happens until the user answers. Malformed asks are tool errors the
//! turn continues from — they never end a run, and never fabricate a question.
//! The argument contract ([`clarification_args`]) and the result feeding
//! ([`clarification_feed`]) are sibling concerns.

use super::clarification_args::{
    Clarification, ClarificationError, REQUEST_CLARIFICATION_TOOL, parse,
};
use super::clarification_feed::{
    NOT_EXECUTED_REFUSAL, PAUSED_REFUSAL, feed_malformed, refuse_others,
};
use super::{check_cancelled, designation, emit, output, tool_policy, tool_record, tools};
use crate::{
    AgentError, AgentEvent, AgentEventSink, AgentLimits, AgentOutput, ApprovalDecider,
    CancellationToken, ChatMessage, TokenUsage, ToolCall, ToolDefinition, ToolDiagnostic,
    ToolDiagnosticStatus, ToolExecutionContext, ToolExecutor, ToolMetadata,
};

/// What the clarification arm decided for a turn carrying at least one
/// `request_clarification` call.
pub(super) enum Outcome {
    /// No such call in the message: the ordinary tool path applies untouched.
    NotCalled,
    /// No ask landed (every call malformed, or the executor refused it): the
    /// results are fed and the loop continues into the next turn.
    Continue,
    /// The ask landed: the question was surfaced and the turn ended.
    Done(Box<AgentOutput>),
}

/// Where the arm emits: the event list, the sink, and the cancellation token.
type Emit<'a> = (
    &'a mut Vec<AgentEvent>,
    &'a dyn AgentEventSink,
    &'a CancellationToken,
);

/// The answer-side accumulators, as [`designation`] takes them.
type Totals<'a> = (TokenUsage, bool, &'a mut Vec<ToolMetadata>);

/// Runs the clarification arm over one assistant message. Called before the
/// ordinary tool path; when it returns [`Outcome::Done`] the run is over.
#[allow(clippy::too_many_arguments)]
pub(super) async fn handle(
    assistant: &ChatMessage,
    definitions: &[ToolDefinition],
    limits: &AgentLimits,
    result_caps: &[usize],
    approval: &dyn ApprovalDecider,
    executor: &dyn ToolExecutor,
    designation: &designation::State,
    (events, sink, cancellation): Emit<'_>,
    messages: &mut Vec<ChatMessage>,
    totals: Totals<'_>,
) -> Result<Outcome, AgentError> {
    // A call with no id cannot anchor a tool result; leave the message to the
    // ordinary path, which fails closed on exactly that.
    if assistant
        .tool_calls
        .iter()
        .any(|call| call.id.trim().is_empty())
    {
        return Ok(Outcome::NotCalled);
    }
    let parsed: Vec<(usize, &ToolCall, Result<Clarification, ClarificationError>)> = assistant
        .tool_calls
        .iter()
        .enumerate()
        .filter(|(_, call)| call.name == REQUEST_CLARIFICATION_TOOL)
        .map(|(index, call)| (index, call, parse(&call.arguments)))
        .collect();
    if parsed.is_empty() {
        return Ok(Outcome::NotCalled);
    }
    let Some((asked_index, asked)) = parsed
        .iter()
        .enumerate()
        .find_map(|(index, (_, _, result))| result.as_ref().ok().map(|ask| (index, ask.clone())))
    else {
        // Every ask in the message is malformed: each is fed its own named
        // validation error and the siblings are refused, so the model can
        // retry — the turn continues, and nothing asks.
        check_cancelled(cancellation)?;
        for (call_index, call, result) in &parsed {
            feed_malformed(
                call,
                result.as_ref().expect_err("branch holds only errors"),
                definitions,
                result_caps[*call_index],
                (events, sink),
                messages,
                totals.2,
            )
            .await;
        }
        let fed_ids = parsed
            .iter()
            .map(|(_, call, _)| call.id.as_str())
            .collect::<Vec<_>>();
        refuse_others(
            assistant,
            &fed_ids,
            result_caps,
            messages,
            NOT_EXECUTED_REFUSAL,
            definitions,
            sink,
        )
        .await;
        return Ok(Outcome::Continue);
    };
    let (asked_call_index, asked_call, _) = parsed[asked_index];
    check_cancelled(cancellation)?;
    let definition = definitions
        .iter()
        .find(|definition| definition.name == REQUEST_CLARIFICATION_TOOL);
    sink.observe_tool(ToolDiagnostic::special(
        REQUEST_CLARIFICATION_TOOL,
        definitions,
        ToolDiagnosticStatus::Requested,
    ))
    .await;
    check_cancelled(cancellation)?;
    emit(
        events,
        sink,
        AgentEvent::tool_requested(
            asked_call.name.clone(),
            asked_call.arguments.clone(),
            definition.map(|definition| definition.effect),
        ),
    )
    .await;
    let (decision, refusal_detail) = if let Some(definition) = definition {
        let (approval_state, refusal_detail, _) =
            tool_policy::resolve_approval(definition, &asked_call.arguments, approval).await;
        (
            tool_policy::execution_decision(definition, limits, approval_state),
            refusal_detail,
        )
    } else {
        (tool_policy::ExecutionDecision::Allow, None)
    };
    let (result, summary, denied, succeeded) = match decision {
        tool_policy::ExecutionDecision::Allow => {
            let outcome = tools::execute_with_outcome(
                executor,
                REQUEST_CLARIFICATION_TOOL,
                asked_call.arguments.clone(),
                definition,
                ToolExecutionContext {
                    result_cap: tools::tool_message_cap(result_caps[asked_call_index]),
                    cancellation: cancellation.clone(),
                },
            )
            .await;
            (outcome.result, outcome.summary, false, outcome.succeeded)
        }
        tool_policy::ExecutionDecision::Deny(denial) => {
            let reason = refusal_detail.unwrap_or_else(|| denial.reason().into());
            emit(
                events,
                sink,
                AgentEvent::ToolDenied {
                    name: REQUEST_CLARIFICATION_TOOL.into(),
                    arguments: asked_call.arguments.clone(),
                    reason: reason.clone(),
                    caller: None,
                },
            )
            .await;
            (
                serde_json::json!({"error": format!("tool call denied by approval policy: {reason}")}),
                "read-only database tool denied".to_owned(),
                true,
                false,
            )
        }
        tool_policy::ExecutionDecision::RequireApproval => {
            unreachable!("resolved approval cannot still require approval")
        }
    };
    let failed = !succeeded && !denied;
    let status = if denied {
        ToolDiagnosticStatus::Denied
    } else {
        ToolDiagnostic::result_status(&result, succeeded)
    };
    sink.observe_tool(ToolDiagnostic::special(
        REQUEST_CLARIFICATION_TOOL,
        definitions,
        status,
    ))
    .await;
    totals.2.push(ToolMetadata {
        name: REQUEST_CLARIFICATION_TOOL.into(),
        status: if denied {
            "denied"
        } else if failed {
            "failed"
        } else {
            "completed"
        }
        .into(),
        arguments: serde_json::to_string(&asked_call.arguments).unwrap_or_default(),
        result_shape: tool_record::result_shape_of(&result),
    });
    let (message, truncated) =
        tools::tool_message(asked_call.id.clone(), result, result_caps[asked_call_index]);
    messages.push(message);
    emit(
        events,
        sink,
        AgentEvent::ToolCompleted {
            name: REQUEST_CLARIFICATION_TOOL.into(),
            summary: output::completion_summary(&summary, truncated),
            output: None,
            caller: None,
        },
    )
    .await;
    if denied || failed {
        refuse_others(
            assistant,
            &[asked_call.id.as_str()],
            result_caps,
            messages,
            NOT_EXECUTED_REFUSAL,
            definitions,
            sink,
        )
        .await;
        return Ok(Outcome::Continue);
    }
    emit(
        events,
        sink,
        AgentEvent::clarification_needed(asked.question, asked.options),
    )
    .await;
    refuse_others(
        assistant,
        &[asked_call.id.as_str()],
        result_caps,
        messages,
        PAUSED_REFUSAL,
        definitions,
        sink,
    )
    .await;
    check_cancelled(cancellation)?;
    emit(events, sink, AgentEvent::Complete).await;
    let (usage, used_bounded_sql_query, tool_metadata) = totals;
    Ok(Outcome::Done(Box::new(AgentOutput {
        answer: assistant.content.clone(),
        events: std::mem::take(events),
        used_bounded_sql_query,
        tool_metadata: std::mem::take(tool_metadata),
        usage,
        learning_usage: None,
        truncated: false,
        answer_sql: designation.sql.clone(),
    })))
}

#[cfg(test)]
#[path = "clarification_tests.rs"]
mod tests;
