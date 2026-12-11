// The module is wired in via `candidates`; `Decision.fanout` is the one field
// no production caller reads yet, and it carries the allowance itself.
pub(crate) mod candidates;
pub(crate) mod cloud_ready;
pub(crate) mod context;
#[cfg(feature = "databases")]
pub(crate) mod decide;
#[cfg(feature = "databases")]
pub(crate) mod extraction_trace;
pub(crate) mod file_sources;
pub(crate) mod hooks;
#[cfg(feature = "databases")]
pub(crate) mod knowledge_event;
#[cfg(feature = "databases")]
pub(crate) mod learning;
pub(crate) mod limits;
pub(crate) mod missing_key;
pub(crate) mod preflight_config;
#[cfg(feature = "databases")]
pub(crate) mod profile;
pub(crate) mod provider;
// The old surface was this seam's only caller; X1 deleted it. The code here
// is X2/X3's to remove, kept compiled rather than deleted twice.
#[allow(dead_code)]
pub(crate) mod question_scope;
#[cfg(feature = "databases")]
pub(crate) mod recall_context;
#[cfg(feature = "databases")]
pub(crate) mod recall_turn;
#[allow(dead_code)]
// mechanism only — not yet wired into the agent loop; a later change decides when it runs
pub(crate) mod roundtrip;
// The session wiring for checkpoint recovery: the one line the
// per-turn `DatabaseTools` build gains.
pub(crate) mod session_facts;
#[cfg(feature = "databases")]
pub(crate) mod state_tools;
pub(crate) mod tools;
pub(crate) mod turn_config;
pub(crate) mod turn_context;
pub(crate) mod turn_inputs;
