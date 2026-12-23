//! The constructors for [`AgentEvent`]. The enum lives in `event.rs`; these
//! builders are its named way in, so a caller never assembles a variant
//! literal (several payloads cross crates and are `#[non_exhaustive]`).

use super::{
    BudgetDimension, KnowledgeOutcome, LearningSkipReason, OverrideFindingDto, ProposedClaimDto,
    ProviderContinuationPhase, ProviderRecoveryPhase, ProviderRecoveryReason, ProviderWaitCause,
    SuppliedContractDto, ToolEffect, UsageCall,
};
use crate::AgentEvent;
use crate::protocol::streaming::TokenUsage;

impl AgentEvent {
    pub fn answering_budget_stopped(dimension: BudgetDimension) -> Self {
        Self::AnsweringBudgetStopped { dimension }
    }

    pub fn assistant_text(text: impl Into<String>) -> Self {
        Self::AssistantText { text: text.into() }
    }

    /// Builds one chain-of-thought delta event, mirroring [`AgentEvent::assistant_text`].
    /// The caller is `receive`, forwarding a `ProviderEvent::ReasoningDelta` so the
    /// turn's thinking crosses the crate boundary the same way the answer does.
    /// Display is gated elsewhere; this event carries the text, it does not
    /// decide whether to show it.
    pub fn reasoning_text(text: impl Into<String>) -> Self {
        Self::ReasoningText { text: text.into() }
    }

    /// Builds the per-retry [`AgentEvent::TurnReset`] signal. The caller is
    /// `receive`, immediately before a retried attempt after the previous
    /// attempt's stream failed mid-response. Carries nothing: a sink must
    /// discard the text it has accumulated for this turn.
    pub fn turn_reset() -> Self {
        Self::TurnReset
    }

    /// Builds the per-attempt [`AgentEvent::TurnStarted`] signal. The caller
    /// is `stream_attempt`, at the top of every attempt — the first and each
    /// retry — so a sink's rollback watermark always marks the attempt now in
    /// flight.
    pub fn turn_started() -> Self {
        Self::TurnStarted
    }

    /// Builds typed, nonterminal provider-attempt recovery progress.
    pub fn provider_recovery(
        phase: ProviderRecoveryPhase,
        reason: ProviderRecoveryReason,
        attempt: u8,
        limit: u8,
    ) -> Self {
        Self::ProviderRecovery {
            phase,
            reason,
            attempt,
            limit,
        }
    }

    /// Builds the line-worthy wait before retry `attempt` of `limit`: whole
    /// seconds, rounded up, never zero.
    pub fn provider_waiting(
        cause: ProviderWaitCause,
        delay: std::time::Duration,
        attempt: usize,
        limit: usize,
    ) -> Self {
        let seconds = delay.as_secs() + u64::from(delay.subsec_nanos() > 0);
        Self::ProviderWaiting {
            cause,
            seconds: u32::try_from(seconds.max(1)).unwrap_or(u32::MAX),
            attempt: u8::try_from(attempt).unwrap_or(u8::MAX),
            limit: u8::try_from(limit).unwrap_or(u8::MAX),
        }
    }

    /// Builds the typed provider-continuation transition. The caller is
    /// `receive` at the admitted continuation (`Continuing`, carrying the
    /// pending `ContinuationProgress` values) or the loop's truncation guard
    /// when the allowance is spent (`Exhausted`).
    pub fn provider_continuation(phase: ProviderContinuationPhase, index: u32, limit: u32) -> Self {
        Self::ProviderContinuation {
            phase,
            index,
            limit,
        }
    }

    /// Builds the per-cut [`AgentEvent::StreamCutRecovered`] event. The caller
    /// is the loop's stream-cut continuation arm, once per admitted
    /// continuation, carrying the ceiling the next request will ask for.
    pub fn stream_cut_recovered(
        elapsed_secs: u32,
        estimated_tokens: u32,
        ceiling_after: u32,
    ) -> Self {
        Self::StreamCutRecovered {
            elapsed_secs,
            estimated_tokens,
            ceiling_after,
        }
    }

    /// Builds the per-call request event. `effect` is the tool's **declared
    /// effect**, carried so a renderer can derive its label from the
    /// declaration the loop gates on; `None` only when no declaration exists
    /// (an unknown tool, which cannot run). A caller that knows the tool must
    /// pass the definition's effect — the event carries the declaration, it
    /// does not guess one.
    pub fn tool_requested(
        name: impl Into<String>,
        arguments: serde_json::Value,
        effect: Option<ToolEffect>,
    ) -> Self {
        Self::ToolRequested {
            name: name.into(),
            arguments,
            effect,
            caller: None,
        }
    }

    /// Builds the per-turn `KnowledgeSupplied` event from recall's outcome, the
    /// supplied contracts, and the count the bounds dropped.
    pub fn knowledge_supplied(
        outcome: KnowledgeOutcome,
        contracts: Vec<SuppliedContractDto>,
        dropped_by_bounds: usize,
    ) -> Self {
        Self::KnowledgeSupplied {
            outcome,
            contracts,
            dropped_by_bounds,
        }
    }

    /// Builds the per-proposal `KnowledgeProposed` event for one persisted
    /// candidate claim. The caller is the propose tool, at the `Stored` arm.
    pub fn knowledge_proposed(claim: ProposedClaimDto) -> Self {
        Self::KnowledgeProposed { claim }
    }

    /// Builds the per-turn `KnowledgeOverridden` event carrying every finding
    /// the detector raised across the turn's statements. The caller is the
    /// runtime, after the loop drains the override log; an empty `findings`
    /// means the caller emits nothing.
    pub fn knowledge_overridden(findings: Vec<OverrideFindingDto>) -> Self {
        Self::KnowledgeOverridden { findings }
    }

    /// Builds the per-turn `KnowledgeLearningSkipped` event the runtime emits
    /// when the gate admitted extraction but it then timed out or errored. The
    /// caller is the runtime, after the loop; a gate decline never calls this —
    /// declining is silent, and only an unexpected failure surfaces.
    pub fn knowledge_learning_skipped(reason: LearningSkipReason) -> Self {
        Self::KnowledgeLearningSkipped { reason }
    }

    /// Builds the once-per-session `KnowledgeLearningDisabled` event the
    /// runtime emits when the extraction circuit breaker trips (two
    /// consecutive misses). The caller is the runtime, immediately after
    /// that turn's own `KnowledgeLearningSkipped`.
    pub fn knowledge_learning_disabled(model: impl Into<String>, misses: u32) -> Self {
        Self::KnowledgeLearningDisabled {
            model: model.into(),
            misses,
        }
    }

    pub fn complete() -> Self {
        Self::Complete
    }

    /// Builds the turn-ending [`AgentEvent::ClarificationNeeded`] event. The
    /// caller is the loop's clarification arm, when a `request_clarification`
    /// call lands with a valid question; `question` and `options` arrive
    /// already sanitised and bounded by the arm's parser.
    pub fn clarification_needed(question: impl Into<String>, options: Vec<String>) -> Self {
        Self::ClarificationNeeded {
            question: question.into(),
            options,
        }
    }

    /// Builds the per-call [`AgentEvent::Usage`] event for one provider call's
    /// reported token counts. The caller is `receive` (answering rounds) or the
    /// CLI runtime (the extraction call), and each passes the call kind so a
    /// consumer can tell the answer's cost from the extraction's.
    pub fn usage(call: UsageCall, usage: TokenUsage) -> Self {
        Self::Usage { call, usage }
    }

    /// Builds usage from an attempt that settled without a usable response.
    pub fn failed_attempt_usage(usage: TokenUsage) -> Self {
        Self::FailedAttemptUsage { usage }
    }

    /// Builds the terminal `AnswerDesignated` event carrying the SQL the model
    /// flagged as the answering query. Emitted once, at the terminal turn.
    pub fn answer_designated(sql: impl Into<String>) -> Self {
        Self::AnswerDesignated { sql: sql.into() }
    }

    /// Builds the `ConsensusDecided` event carrying the winning SQL (or `None`
    /// when no winner emerged) and the vote tallies. Emitted once, after all
    /// attempts, whenever more than one attempt ran.
    pub fn consensus_decided(
        sql: Option<String>,
        attempts: usize,
        voted: usize,
        votes: usize,
        margin: usize,
        tied: bool,
        probe_broke_tie: bool,
    ) -> Self {
        Self::ConsensusDecided {
            sql,
            attempts,
            voted,
            votes,
            margin,
            tied,
            probe_broke_tie,
        }
    }
}
