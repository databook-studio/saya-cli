//! The database commands of the CLI: connections, SQL, contracts, saved
//! investigations and the knowledge state. A build without the `databases`
//! feature compiles `db_none.rs`, which has none of them.

pub(crate) mod connection;
pub(crate) mod connection_schema;
pub(crate) mod connection_schema_cache;
pub(crate) mod contracts;
pub(crate) mod investigation;
pub(crate) mod query_sql;
mod state;

// Re-exported `pub(crate)` so the agent contract tools load the cached schema
// the same way the CLI read commands do — one schema-lookup convention, not a
// second one that could disagree on "no cache" vs "empty cache". The write
// path (`remember`/`import`) keeps its own `cached_schema` (it resolves a
// fingerprint, not a classification); the read/classify paths use
// `cached_schema_availability` so a store error or undiscovered profile is
// `LiveSchemaUnavailable`, not a collapsed empty tree that would read `Stale`.
pub(crate) use contracts::cached_schema_availability;
// Re-exported `pub(crate)` so the agent contract tools reuse the single
// identity-dropping `RetrievedContract → ContractView` mapping.
pub(crate) use contracts::contract_view;
// Re-exported `pub(crate)` so the agent contract tools (2b-3a) reuse the single
// all-zero "no schema observed" fingerprint rather than inventing a second one.
pub(crate) use contracts::unobserved_fingerprint;
pub use contracts::{run_contracts, run_contracts_request};
pub use investigation::run_investigation;
pub use investigation::{Replay, RunOutcome, run_investigation_outcome};
