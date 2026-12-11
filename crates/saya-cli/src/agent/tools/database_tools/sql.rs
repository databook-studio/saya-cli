//! The database half of the root tool executor: the connection registry and
//! the request-scoped collectors the SQL tools read and write, held as one
//! [`SqlParts`] by `DatabaseTools`, plus the definitions, argument shapes and
//! dispatch of the tools that use them. A build without the `databases`
//! feature compiles `sql_none.rs`, where [`SqlParts`] is empty.

#[path = "capture.rs"]
mod capture;
#[path = "column_health.rs"]
mod column_health;
#[path = "dispatch/data_tools.rs"]
mod data_tools;
#[path = "definitions/answer.rs"]
mod definitions_answer;
#[path = "definitions/queries.rs"]
mod definitions_queries;
#[path = "sql_events.rs"]
mod events;
#[path = "fan_out.rs"]
mod fan_out;
#[path = "join_check.rs"]
mod join_check;
#[path = "observations.rs"]
mod observations;
// Request-scoped log of override findings. Mirrors `propose/log.rs`; the
// runtime drains it after the loop to emit one `KnowledgeOverridden` event.
#[path = "override_log.rs"]
mod override_log;
#[path = "sql_parts.rs"]
mod parts;
#[path = "recorder.rs"]
mod recorder;
#[path = "result_shape.rs"]
mod result_shape;
#[path = "sql_tools.rs"]
mod tools;

// The capture hook types: the TUI builds the hook from its stream
// channel; the runtime attaches it to the tools; the drain consumes the
// messages it produces.
pub(crate) use capture::{AgentCapture, CaptureEvent, CaptureHook, CaptureRefusalReason};
// `ObservationLog` types the `observations` field; the observation records and
// the drained log are re-exported so the agent runtime's learning wiring
// (`agent::learning`) and the sibling integration test (`observations_tests`)
// can reach them without the private `observations` submodule being public.
pub(crate) use observations::{
    DrainedObservations, ObservationLog, ObservationOutcome, ToolObservation,
};
// `OverrideLog` types the `override_log` field; re-exported so the runtime can
// drain it to emit one `KnowledgeOverridden` event.
pub(crate) use override_log::OverrideLog;

// The host's structured SQL events: the hook it installs and what it receives.
pub(crate) use events::{SQL_EVENT_TOOL, SqlEvent, SqlEventHook, SqlStatus};

pub(in crate::agent::tools) use parts::SqlParts;
pub(super) use tools::{argument_shape, execute, execute_contract_tool, is_contract_tool};
