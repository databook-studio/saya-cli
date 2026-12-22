//! The agent's database half: the SQL decider, learning from turns, recall,
//! the knowledge events and the state tools. A build without the `databases`
//! feature compiles `db_none.rs`, which has none of them.

pub(crate) mod decide;
pub(crate) mod extraction_trace;
pub(crate) mod knowledge_event;
pub(crate) mod learning;
pub(crate) mod profile;
pub(crate) mod recall_context;
pub(crate) mod recall_turn;
pub(crate) mod state_tools;
