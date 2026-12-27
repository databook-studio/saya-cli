//! Agent protocol contracts — the request/response shapes, event stream, tool
//! definitions, and errors that cross the `saya-agent` → `saya-cli` boundary.
//! Declarations and the public surface live here; the types are split into
//! per-concern submodules.

mod approval;
mod budget;
mod builders;
mod chat;
mod coding_admission;
mod coding_usage;
mod context;
mod error;
mod event;
mod failure_kind;
mod knowledge;
mod learning;
mod recovery;
mod route;
mod session_grants;
mod session_policy;
mod tool;
mod tool_error;
mod usage;

#[cfg(test)]
mod chat_wire_tests;
#[cfg(test)]
mod knowledge_reasoning_tests;
#[cfg(test)]
mod session_policy_tests;
#[cfg(test)]
mod tool_effect_tests;

pub(crate) mod person_reply;
pub use approval::{
    AgentMode, AgentModeParseError, AllowReadOnlyApproval, ApprovalDecider,
    ImmutableAuthorityRefusal, PermissionMode, WORKSPACE_WRITE_TOKEN, read_only_permits,
};
pub use budget::{AnsweringObservation, BudgetDimension};
pub use chat::{
    AgentRequest, ChatMessage, ChatRequest, ChatResponse, ContextBlock, IMAGE_RESULT_FIELD,
    ImageBlock, MAX_REPLAYED_REASONING_BYTES, ReasoningEffort, ResponseFormat, ToolCall,
    ToolMetadata, ToolResultShape, take_image_blocks,
};
pub use coding_admission::{
    EffectAdmission, EffectAdmissionError, EffectOutcome, EffectOwnerFailure, EffectPermit,
    EffectSettlement,
};
pub use coding_usage::{EffectCallKind, PhysicalAttempt};
pub use context::{CONTEXT_COMPACT_PERCENT, CONTEXT_WARN_PERCENT, context_utilisation_percent};
pub use error::{ProviderError, SpendingStop, ToolError};
pub use event::{AgentEvent, ProviderContinuationPhase};
pub(crate) use failure_kind::CONTEXT_TOO_LONG;
pub use failure_kind::{ProviderFailureKind, ProviderWaitCause};
pub use knowledge::{
    KnowledgeOutcome, OverrideFindingDto, ProposedClaimDto, SuppliedClaimDto, SuppliedContractDto,
};
pub use learning::LearningSkipReason;
pub use person_reply::{hearing_the_person, nobody_answered, person_said_no};
pub use recovery::{ProviderRecoveryPhase, ProviderRecoveryReason};
pub use route::{EscalationTrigger, RouteChange, RouteReason};
pub use session_grants::SessionGrants;
pub use session_policy::{ApprovalChoice, ApprovalDecision, PlanGateCell, SessionPolicy};
pub use tool::{
    BackgroundExit, LocalStateEffect, ToolConcurrency, ToolDefinition, ToolEffect,
    ToolExecutionContext, ToolExecutor,
};
pub use usage::UsageCall;
