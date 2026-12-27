//! Redacted session storage contracts for SAYA CLI.

mod audit_store;
mod bounded;
mod checkpoints;
mod coding;
mod continuation;
mod contracts;
mod error;
mod filesystem;
mod history;
mod investigations;
mod knowledge_items;
mod memory_file;
mod migration;
mod private_file;
mod redaction;
mod replace;
mod runs;
mod schema_store;
mod session;
mod session_journal;
mod session_lifecycle;
mod session_search;
mod session_store;
mod spending;
mod sqlite;
mod sqlite_support;
mod state_contracts;
mod steps;
mod turn_ending;

pub use checkpoints::{
    CheckpointStoreError, NewCheckpoint, RecoveryReport, ScreenRefusal, screen_private_content,
};
pub use coding::{
    CheckoutOperationPage, CheckoutPlanAppend, CodingApprovalClosure,
    CodingApprovalConsumptionAppend, CodingApprovalConsumptionContext,
    CodingApprovalConsumptionReceipt, CodingApprovalRequestPage, CodingApprovalRequestRecord,
    CodingBudgetPolicyAppend, CodingBudgetReservationPage, CodingBudgetReservationRecord,
    CodingChildPage, CodingChildRecord, CodingEventAppend, CodingEventPage, CodingJobRecord,
    MAX_CHECKOUT_OPERATION_INTENTS_PER_JOB, MAX_CHECKOUT_OPERATIONS_PER_JOB,
    MAX_CHECKOUT_PLAN_BYTES, MAX_CHECKOUT_RECORDS_PER_JOB, MAX_CODING_EVENT_PAGE_SIZE,
    ManagedCheckoutPage, ManagedCheckoutRecord, NewCodingChild, NewCodingJob, StoredBudgetPolicy,
    StoredCheckoutPlan,
};
pub use continuation::StoredContinuation;
pub use contracts::{ForgetReason, MAX_PREFERENCE_VALUE_BYTES, PreferenceStore};
pub use error::StoreError;
pub use filesystem::{FsSessionStore, MAX_SESSION_BYTES};
pub use history::{
    MAX_SESSION_HISTORY_PAGE_SIZE, SessionHistoryCursor, SessionHistoryLimit, SessionHistoryPage,
};
pub use investigations::{
    InvestigationListIssue, InvestigationPage, InvestigationRepository, InvestigationSummary,
    LocalBinding, MAX_BINDING_BYTES, MAX_DOCUMENTS, MAX_LIST_PAGE,
};
pub use knowledge_items::{
    BatchItemOutcome, BatchOutcome, CleanupState, ForgetOutcome, KnowledgeCursor, KnowledgeItem,
    KnowledgeItemRequest, KnowledgeItemStore, KnowledgeItemsQuery, KnowledgeObjectsQuery,
    KnowledgePage, KnowledgeStoreError, MAX_KNOWLEDGE_ITEM_BYTES, MAX_KNOWLEDGE_PAGE_SIZE,
    MAX_PENDING_BATCH_ITEMS, MAX_SCHEMA_BINDING_BYTES, NewKnowledgeItem, knowledge_item_id_for,
    validate_new_item,
};
pub use memory_file::{
    Added, MAX_MEMORY_FILE_BYTES, MEMORY_FILE_NAME, MemoryError, MemoryFile, MemoryItem,
    MemoryScope, move_project_preferences,
};
pub use redaction::redact;
pub use runs::{
    NewRun, RunBudgets, RunCapabilityFlags, RunRecord, RunStatus, RunStepRecord, RunStepStatus,
    RunStore, RunSummary, RunUsage,
};
pub use session::{
    HelperRecord, ParentLink, RedactedMessage, RedactedSession, RedactedSteer,
    RedactedToolMetadata, RedactedToolResultShape, RedactedTurn, RunLink, SESSION_VERSION,
};
pub use session_journal::{
    BypassSource, GrantSource, JournalEvent, MAX_JOURNAL_BYTES, SessionJournal,
};
pub use session_lifecycle::{
    CHILD_ROTATION_MARK, DeleteStatus, Relatives, SESSION_WARN_BYTES, SessionCapacity,
    SessionCapacityStatus, SuccessorOutcome,
};
pub use session_search::{SNIPPET_CHARS, SearchBounds, SearchHit, SearchOutcome};
pub use session_store::{SessionHistoryQuery, SessionStore, SessionSummary};
pub use spending::{
    MAX_SPENDING_DAYS, MAX_SPENDING_ROWS, SpendingBasis, SpendingDay, SpendingEntry, SpendingStore,
    SpendingSum, SpendingTotals, UnpricedModel,
};
pub use sqlite::{OPEN_BUSY_CEILING, SqliteStateStore};
pub use sqlite_support::state_sidecar_path;
pub use state_contracts::{
    AuditEntry, AuditOperation, AuditRecord, AuditStatus, AuditStore, CachedSchema, SCHEMA_VERSION,
    SchemaCacheEntry, SchemaStore,
};
pub use steps::{RedactedStep, STEPS_PER_TURN_MAX, STEPS_RECORD_MAX_BYTES, StepStatus};
pub use turn_ending::{ENDING_FILES_MAX, EndingLimit, TurnEndKind, TurnEnding};

pub use coding::{
    CodingCompletion, CodingCompletionPage, MAX_COMPLETION_PAGE_SIZE, MAX_COMPLETIONS_PER_JOB,
};

pub use coding::ChildInvocationError;
pub use coding::{CodingRecoveryStatus, CodingRuntimeAuthority};

pub use coding::CodingJobPage;

pub use coding::{CodingTransportAttemptPage, CodingTransportAttemptRecord};
