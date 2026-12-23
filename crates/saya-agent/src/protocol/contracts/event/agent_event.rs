use super::super::{
    BudgetDimension, KnowledgeOutcome, LearningSkipReason, OverrideFindingDto, ProposedClaimDto,
    ProviderContinuationPhase, ProviderRecoveryPhase, ProviderRecoveryReason, ProviderWaitCause,
    SuppliedContractDto, ToolEffect, UsageCall,
};
use crate::protocol::streaming::TokenUsage;
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)] // `arguments` carries a `serde_json::Value`, which is not `Eq`, so this enum is `PartialEq` only.
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum AgentEvent {
    /// The controlled answering loop stopped before work exceeded a fixed
    /// budget dimension. The answer, when present, is the evidence collected
    /// before this stop.
    AnsweringBudgetStopped {
        dimension: BudgetDimension,
    },
    AssistantText {
        text: String,
    },
    /// One delta of the model's chain-of-thought for this turn, streamed the way
    /// [`AgentEvent::AssistantText`] streams the answer. Capture is
    /// unconditional; the `show_thinking` toggle gates **display** only and is
    /// not a precondition for this event. The event carries reasoning across
    /// the crate boundary and no further: the headless renderer renders it to
    /// nothing (it
    /// is content the user has not asked for, not progress — see the note on granularity
    /// note on `terminal_event`), and the TUI accepts it without displaying it
    /// (display is a separate concern). Reasoning is **never** on [`ChatMessage`], so this
    /// event is the only way the turn's
    /// thinking leaves `saya-agent` — and it leaves to in-memory consumers only,
    /// never to a serialized session.
    ReasoningText {
        text: String,
    },
    /// The provider stream for this turn failed mid-response (dropped, stalled,
    /// incomplete, or over the `MAX_STREAM_BYTES` bound) and the loop is
    /// retrying the turn with the conversation as it stood at the turn start.
    /// Emitted once before each retried attempt, so a sink that has been
    /// accumulating [`AgentEvent::AssistantText`] (and
    /// [`AgentEvent::ReasoningText`]) deltas must **replace** the text emitted
    /// so far for this turn, never append to it: the partial attempt's answer
    /// is discarded, and the retried stream re-emits the full answer as fresh
    /// deltas. Carries nothing — the replacement arrives as new deltas.
    TurnReset,
    /// A provider receive is about to begin — emitted once before a turn's
    /// first attempt and once before each retried attempt. Carries nothing.
    ///
    /// This is the boundary [`AgentEvent::TurnReset`] rolls back to. Without
    /// it a sink cannot tell where "this turn" began: after a
    /// [`AgentEvent::ToolCompleted`], the next [`AgentEvent::AssistantText`]
    /// may be the same receive continuing or a new one, and nothing else in
    /// the stream distinguishes them. A sink that tried to infer the boundary
    /// from presentation — the TUI used its request chapter — rolls back an
    /// earlier step's delivered preamble and completed tool results.
    ///
    /// A sink that replays or accumulates should record a rollback watermark
    /// here. A sink with nothing to roll back may ignore it; it carries no
    /// content and means nothing to a pipe.
    TurnStarted,
    /// Steering messages the operator sent while the run worked reached the
    /// model: `count` of them joined the conversation at this safe point,
    /// after the tool results and before the next request. Content-free — the
    /// sender already holds the words, in the order it sent them.
    Steered {
        count: u32,
    },
    /// The run moved to another endpoint mid-turn: a fallback after the
    /// serving one stayed unavailable, or an escalation when the run was stuck.
    /// Content-free: the endpoint's names only.
    ModelRouteChanged {
        change: crate::RouteChange,
    },
    /// Finished background helpers' results reached the model: `count` entries
    /// joined the conversation at this safe point and an accepted request
    /// carried them. Content-free: the surface already holds the text.
    BackgroundDelivered {
        count: u32,
    },
    /// Typed, nonterminal progress for an attempt that did not produce a
    /// usable response. `limit` is the fixed total number of provider attempts
    /// allowed for this receive (four: the initial attempt plus three unchanged
    /// backoff delays). `attempt` is one-based: it identifies the next attempt
    /// for [`ProviderRecoveryPhase::Retrying`], and the settled last attempt for
    /// [`ProviderRecoveryPhase::NotRetried`] or [`ProviderRecoveryPhase::Exhausted`].
    /// No provider error text crosses this boundary.
    ProviderRecovery {
        phase: ProviderRecoveryPhase,
        reason: ProviderRecoveryReason,
        attempt: u8,
        limit: u8,
    },
    /// Said before every wait for another attempt of a request, in the
    /// transport and in the turn: retry `attempt` of `limit` starts in
    /// `seconds`.
    ProviderWaiting {
        cause: ProviderWaitCause,
        seconds: u32,
        attempt: u8,
        limit: u8,
    },
    /// The provider capped the response at its output-token limit. Emitted
    /// with [`ProviderContinuationPhase::Continuing`] once per **admitted**
    /// continuation — after the request preflight and admission accepted the
    /// re-ask, before any new provider work — and with
    /// [`ProviderContinuationPhase::Exhausted`] once, when the run stops
    /// **because** the fixed continuation allowance ran out. `index` is the
    /// one-based continuation number this transition names (the count already
    /// used, for `Exhausted`); `limit` is the run's allowance. The event is
    /// progress only: it never replaces [`AgentEvent::ProviderRecovery`]
    /// (same-request transport retries) or the truncation error itself.
    ProviderContinuation {
        phase: ProviderContinuationPhase,
        index: u32,
        limit: u32,
    },
    /// The provider cut the response stream after it had already delivered
    /// content, so the identical request is never re-sent: one bounded
    /// continuation spends the closed note. A time-cut does not lower the
    /// output ceiling. Carries the cut attempt's own clock, the token count
    /// estimated from the visible bytes it delivered (a cut reports no usage;
    /// the estimate does not size the next request), and the configured
    /// ceiling the run continues under. Payload-free: no provider text, no
    /// partial output.
    StreamCutRecovered {
        elapsed_secs: u32,
        estimated_tokens: u32,
        ceiling_after: u32,
    },
    /// A tool was requested. `arguments` is the raw call payload (e.g. the SQL),
    /// surfaced so the user can see exactly what will run before approving it.
    /// `effect` carries the tool's **declared effect** (`ToolEffect`) so a
    /// renderer can say what the call may do to the user's machine from the
    /// declaration the loop gates on — never from the tool's name. `None` only
    /// when no declaration exists (a call to an unknown tool, which cannot
    /// run); a declared effect is always carried whole, and the renderer — not
    /// the loop — decides what the line claims from it.
    ToolRequested {
        name: String,
        #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
        arguments: serde_json::Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        effect: Option<ToolEffect>,
        /// The helper whose loop made this call, or `None` for the root's own
        /// calls (`02` §3.6 groups a helper's work by it). Absent on the wire
        /// when `None`, so a root event keeps the bytes it always had.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caller: Option<String>,
    },
    ToolCompleted {
        name: String,
        summary: String,
        /// What the call printed, for the operator's step detail only: the
        /// redacted text of its result, cut to a few lines and bytes (head and
        /// tail around a cut marker). Never serialized — the event stream keeps
        /// the bytes it always had — and never sent to the model, whose tool
        /// result is shaped separately. `None` when the call printed nothing
        /// or the emitter has no text to show.
        #[serde(skip)]
        output: Option<String>,
        /// See [`Self::ToolRequested`]'s `caller`: the helper that ran the
        /// call, `None` for the root.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caller: Option<String>,
    },
    ToolDenied {
        name: String,
        reason: String,
        /// See [`Self::ToolRequested`]'s `caller`: the helper whose call was
        /// refused, `None` for the root.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caller: Option<String>,
        /// The call's own payload, carried for the same reason
        /// [`Self::ToolRequested`] carries it: the denial line names *what* was
        /// refused (the command), and only the renderer knows how to project
        /// and strip that detail from the raw arguments. Absent when the
        /// emitter has none, and skipped on the wire then, so a stream keeps
        /// the shape it always had.
        #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
        arguments: serde_json::Value,
    },
    /// What recall **supplied** to this turn's context block, emitted once per
    /// turn *before* any provider request (so a reader can see what shaped the
    /// SQL before it runs, not after). The payload says
    /// **supplied**, never *used*: a confirmed claim being supplied does not
    /// mean the generated SQL honoured it. Carries at most what recall supplied
    /// (already capped: ≤5 objects, ≤12 claims/object); no raw SQL or evidence.
    KnowledgeSupplied {
        outcome: KnowledgeOutcome,
        contracts: Vec<SuppliedContractDto>,
        /// Claims the byte or count bounds dropped (not the schema policy). A
        /// non-zero count is the event's way of saying "the list above is a
        /// subset, not the whole"; zero means the supply path kept everything.
        dropped_by_bounds: usize,
    },
    /// A candidate claim was **proposed** — persisted — this turn.
    /// Emitted once per persisted proposal, at the moment the store accepts it
    /// (the `Stored` arm), so a refused, duplicate, or validation-failed proposal
    /// emits nothing: the event names what was *written*, never what was merely
    /// *asked for*. Carries the persisted claim's id, profile name, object, kind,
    /// rendered value, and the `Candidate` status it landed with — never the
    /// opaque identity, raw SQL, or evidence. Bounded by the tool's per-turn
    /// proposal cap (≤8); the event stream inherits that bound, so no unbounded
    /// field is needed.
    KnowledgeProposed {
        claim: ProposedClaimDto,
    },
    /// Post-turn extraction has started. The answer is already streamed and on
    /// screen at this point, but the turn is not over: extraction is a second
    /// provider call that the loop awaits, so an adapter stays busy until it
    /// resolves. Emitted so that wait can be labelled — an unexplained spinner
    /// after a finished answer reads as a hang, which is what forces the
    /// extraction budget to be tighter than the work needs.
    ///
    /// Carries nothing. It is a progress signal, not content: an adapter with
    /// no progress surface (the headless renderer) is right to ignore it.
    KnowledgeLearningStarted,
    /// A confirmed claim the turn's SQL **contradicted**. Emitted at
    /// most once per turn, after the loop, carrying every finding the detector
    /// raised across the turn's statements. Silent when there is nothing to say
    /// (the detector fails closed on unparseable SQL, partial column lists, joins,
    /// and ambiguous objects); no event is emitted for an empty finding set.
    ///
    /// The finding says the claim was contradicted and names the time-named
    /// columns the SQL **referenced** — observed references, not "the time column
    /// SAYA used": from names alone the role of a column (predicate vs projection)
    /// is unknowable, so the finding stops at "these were referenced where the
    /// claim named a different column." No opaque identity, no raw SQL.
    KnowledgeOverridden {
        findings: Vec<OverrideFindingDto>,
    },
    /// Post-turn extraction was **skipped after the turn already succeeded** —
    /// the turn's answer is unaffected, but no memory was recorded for it. Emitted
    /// at most once per turn, after the loop, only when extraction was *expected*
    /// to run (the gate admitted it) and then failed unexpectedly: it timed out
    /// or the provider/parse/ingest step errored. A gate that *declines* emits
    /// nothing — declining is the common case on ordinary turns and a line every
    /// turn would be noise; only an unexpected failure surfaces. Carries the
    /// reason so a render can distinguish "timed out" from "failed" without
    /// re-deriving it. No raw response, no payload.
    KnowledgeLearningSkipped {
        reason: LearningSkipReason,
    },
    /// Post-turn extraction's per-session circuit breaker tripped: two
    /// consecutive misses (a reply cut off at the output limit, or the
    /// transport stalling or timing out) with no success or non-miss failure
    /// between them. Emitted once, in the turn whose miss tripped it,
    /// immediately after that turn's own
    /// [`AgentEvent::KnowledgeLearningSkipped`] — never again this session.
    /// From the next turn on the runtime makes **no** extraction request at
    /// all: no [`AgentEvent::KnowledgeLearningStarted`], no provider call.
    /// Recall and `/remember` are unaffected; only post-turn extraction
    /// stops. `misses` is always 2 (the trip threshold); `model` is the
    /// extraction model the misses were against.
    KnowledgeLearningDisabled {
        model: String,
        misses: u32,
    },
    /// The model stopped to ask the user one focused question instead of
    /// assuming a material definition — a grain, a time column, a metric, a
    /// filter — that nothing confirmed in the session resolved. Emitted by the
    /// loop when a `request_clarification` call lands: the turn ends here, the
    /// caller feeds the model a short tool result, and no further provider
    /// call happens until the user answers (their next message is ordinary
    /// input). `question` is the sanitised, bounded ask; `options` carries up
    /// to six candidate answers, each sanitised and bounded, and is empty when
    /// the model offered none. The question was never answered — nothing here
    /// is a result, and no session may mistake the ask for one.
    ClarificationNeeded {
        question: String,
        options: Vec<String>,
    },
    Complete,
    /// The token counts one provider call reported — one event per call that
    /// reported any, named by `call` (every answering round is its own event;
    /// the extraction call is a separate one). Emitted **only** when the
    /// provider actually reported usage, so absence on the stream means
    /// "unknown", not "cost nothing", and `usage` is carried verbatim: a
    /// reported zero stays a number, an unreported one serializes `null`.
    Usage {
        call: UsageCall,
        usage: TokenUsage,
    },
    /// The latest cumulative usage snapshot from an attempt that settled
    /// without a usable response. It is separate from `Usage`, whose answering
    /// reports remain the successful-response context signal.
    FailedAttemptUsage {
        usage: TokenUsage,
    },
    /// The model designated the SQL that answers the question — emitted once,
    /// at the terminal turn, so a headless reader can pair the prose answer
    /// with the query that produced it instead of guessing from the last query
    /// that ran. Carries the SQL text only (already user-visible via tool-call
    /// detail); never result rows.
    AnswerDesignated {
        sql: String,
    },
    /// The consensus decision over multiple candidate attempts — emitted once,
    /// after all attempts, whenever more than one attempt ran (including when
    /// there is no winner, because "the attempts disagreed" is the most
    /// interesting thing a reader can learn and hiding it would misrepresent a
    /// guess as a consensus). Carries the winning SQL (or `None` when the
    /// attempts did not agree and no evidence broke the tie) and the vote
    /// tallies. SQL text only, never result rows — mirroring `AnswerDesignated`.
    ConsensusDecided {
        /// The winning attempt's SQL, or `None` when no agreement/evidence
        /// picked a winner.
        sql: Option<String>,
        attempts: usize,
        /// How many produced a result that could vote.
        voted: usize,
        votes: usize,
        /// Leading votes minus runner-up; `0` when tied.
        margin: usize,
        tied: bool,
        /// True when a tie was resolved by fan-out evidence, not by votes.
        probe_broke_tie: bool,
    },
}
