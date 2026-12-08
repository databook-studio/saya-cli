use super::super::{
    DeferredAnsweringScope, admission::Admission, preflight::RequestPreflightConfig,
};
use crate::{
    ActorCorrelationDigest, AgentEvent, AgentEventSink, CancellationToken, ChatMessage,
    ChatProvider, CorrelationId, EffectAdmission, EffectCallKind, ToolDefinition,
};

#[derive(Clone, Copy)]
pub(in crate::loop_runner) struct ContinuationProgress {
    pub(in crate::loop_runner) index: usize,
    pub(in crate::loop_runner) limit: usize,
}

/// Streams one provider turn and returns the assembled assistant message. A
/// failed attempt's latest reported cumulative usage remains billable even
/// though its content is discarded.
pub(in crate::loop_runner) struct ReceiveContext<'a> {
    pub(in crate::loop_runner) provider: &'a dyn ChatProvider,
    pub(in crate::loop_runner) model: &'a str,
    pub(in crate::loop_runner) checkpoint: &'a super::super::coding_checkpoint::CodingCheckpoint,
    pub(in crate::loop_runner) messages: &'a mut Vec<ChatMessage>,
    /// The loop's history-policy state: where the settled region ends. It
    /// survives across requests so a batch rewrite happens rarely.
    pub(in crate::loop_runner) history_stub: &'a mut super::super::output::HistoryStubState,
    pub(in crate::loop_runner) ordinary_history_pairs: &'a mut usize,
    pub(in crate::loop_runner) protected_prefix_len: &'a mut usize,
    pub(in crate::loop_runner) definitions: &'a [ToolDefinition],
    pub(in crate::loop_runner) context_byte_budget: usize,
    pub(in crate::loop_runner) request_preflight: Option<RequestPreflightConfig>,
    pub(in crate::loop_runner) continuation: Option<ContinuationProgress>,
    /// The effort the loop's policy chose for this request. A configured
    /// effort arrives here already pinned.
    pub(in crate::loop_runner) reasoning_effort: crate::ReasoningEffort,
    /// What remains of the job's wall-clock ceiling, when it has one. The
    /// per-request deadline is the smaller of this and the provider's cap.
    pub(in crate::loop_runner) remaining_wall: Option<std::time::Duration>,
    pub(in crate::loop_runner) sink: &'a dyn AgentEventSink,
    pub(in crate::loop_runner) cancellation: &'a CancellationToken,
    pub(in crate::loop_runner) events: &'a mut Vec<AgentEvent>,
    /// Steers already in `messages` but not yet reported; reported (and
    /// cleared) once the request carrying them is accepted for sending.
    pub(in crate::loop_runner) steered: &'a mut u32,
    /// Background results already in `messages`; confirmed (and reported) once
    /// the request carrying them is accepted for sending.
    pub(in crate::loop_runner) background:
        Option<&'a crate::loop_runner::background_results::BackgroundResults>,
    pub(in crate::loop_runner) admission: &'a mut Admission,
    /// The turn's deferred plugin budget: unarmed it admits and counts nothing;
    /// armed it counts the same request and settlement the supplied scope does.
    pub(in crate::loop_runner) deferred_budget: Option<&'a DeferredAnsweringScope>,
    pub(in crate::loop_runner) effect_admission: Option<&'a dyn EffectAdmission>,
    pub(in crate::loop_runner) require_physical_effect_admission: bool,
    pub(in crate::loop_runner) call_kind: EffectCallKind,
    pub(in crate::loop_runner) conversation_correlation: CorrelationId,
    pub(in crate::loop_runner) invocation_correlation: CorrelationId,
    pub(in crate::loop_runner) actor_correlation: Option<ActorCorrelationDigest>,
    pub(in crate::loop_runner) request_ordinal: u64,
}
