//! The job's read accessors and small state setters: what a surface or a
//! composition reads back from the job without reaching into its fields.

use super::{CodingApplication, NativeCodingJob};
use saya_agent::CancellationToken;
use std::sync::Arc;

impl NativeCodingJob {
    pub fn subscribe(
        &self,
    ) -> tokio::sync::broadcast::Receiver<saya_harness::coding::coordinator::ChildEvent> {
        self.progress.subscribe()
    }
    /// What the run's composition stated for a surface to read back.
    pub(crate) fn handles(&self) -> &super::session_handles::SessionHandles {
        &self.handles
    }
    /// The same, shared into a composition that outlives this borrow.
    pub(crate) fn handles_arc(&self) -> Arc<super::session_handles::SessionHandles> {
        Arc::clone(&self.handles)
    }
    pub fn job_id(&self) -> &saya_types::JobId {
        self.request.job_id()
    }
    /// Whether this job's request scopes it to write its folder.
    pub(crate) fn writes_folder(&self) -> bool {
        !self.request.write_paths.is_empty()
    }
    /// The epoch this run opened: one per run of the job, so a surface can tell
    /// a further turn of this run from a rolled-over one.
    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }
    /// Whether this run still holds its one folder lease, as a run that ended
    /// no longer does: the lease is the run's, never a turn's. A rollover and a
    /// reopened run read it before giving the run up, to know whether the folder
    /// must be read again after it has let it go.
    pub(crate) fn holds_folder_lease(&self) -> bool {
        self.in_place_lease.as_ref().is_some_and(|cell| {
            cell.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_some()
        })
    }
    /// Gives the folder's lease back now, rather than when the job object goes:
    /// dropping the lease closes its descriptor and clears this process's own
    /// record of it — or hands it to a dependent job still running — so the
    /// folder is free for the next job over it.
    /// Whether this job still holds its folder's lease; `None` for a job that
    /// has none to hold.
    #[cfg(all(test, unix))]
    pub(super) fn folder_lease_held(&self) -> Option<bool> {
        self.in_place_lease.as_ref().map(|cell| {
            cell.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_some()
        })
    }

    pub(super) fn release_folder_lease(&self) {
        let lease = self.in_place_lease.as_ref().and_then(|cell| {
            cell.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
        });
        drop(lease);
    }
    pub fn cancel(&self) {
        self.cancellation.cancel();
    }

    pub fn cancellation(&self) -> CancellationToken {
        self.cancellation.clone()
    }
    /// The stream a helper's tool calls join right now, or `None` when the
    /// surface running this job forwards nothing.
    pub(crate) fn helper_forward(&self) -> Option<Arc<dyn saya_agent::AgentEventSink>> {
        self.forward
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// States the stream a helper's tool calls join — the front's sink for the
    /// turn about to run — or clears it. A surface that draws a helper's work
    /// by its caller states one for the turn and clears it when the turn ends.
    pub(crate) fn set_helper_forward(&self, sink: Option<Arc<dyn saya_agent::AgentEventSink>>) {
        *self
            .forward
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = sink;
    }

    /// The job's private state directory: where the job's records live, and
    /// where a shell result too large for the model's inline bound saves its
    /// full captured output.
    pub(crate) fn records(&self) -> &std::path::Path {
        &self.records
    }
    /// The job's shared before-image store, for an in-place job.
    pub(crate) fn before_images(
        &self,
    ) -> Option<Arc<saya_harness::coding::local::before_image::BeforeImageStore>> {
        self.before_images.clone()
    }
    /// The tool set this job runs under: the root's, and — minus `helpers` —
    /// every helper's. Carried on the job, not read from the runtime, so a
    /// resumed job runs the set its own request persisted.
    pub(crate) fn tools(&self) -> &saya_config::ResolvedTools {
        &self.tools
    }
    /// The request text this job was started with. The optional tools are
    /// advertised from what it asks for — a URL, a helper — so the root reads
    /// it here rather than from the loop's first message.
    pub(crate) fn task(&self) -> &str {
        self.request.task()
    }
    /// The helper agent types this job's `helpers` tool advertises: the two
    /// built-ins, plus whatever trusted `[agents]` added and narrowed.
    pub(crate) fn helper_agents(&self) -> &saya_config::HelperAgents {
        &self.application.runtime.resolved.agents.types
    }
    /// The composed runtime the job was built over: the resolved config and
    /// the secret values saya already holds, read where the host policy for a
    /// host shell run is built.
    pub(crate) fn runtime_config(&self) -> &crate::config::runtime::RuntimeConfig {
        &self.application.runtime
    }
    /// The host this job was composed over. A surface that builds a run states
    /// facts on that host (the operator its calls are put to), and a state that
    /// can only be made on the host's one handle is read back here: composing a
    /// run therefore hands the host over rather than keeping a second handle to
    /// it.
    pub(crate) fn application(&self) -> Arc<CodingApplication> {
        Arc::clone(&self.application)
    }
    /// The operator's approver for an egressing call — a `shell` run outside
    /// the sandbox, or a `web_fetch` — when one is present. Without it such a
    /// run falls back to the sandbox under `ask` (and is refused when no
    /// sandbox is proven), and a fetch is refused with the reason naming the
    /// flag that would reach the network.
    pub(crate) fn operator(&self) -> Option<Arc<dyn crate::agent::tools::consent::Operator>> {
        self.operator.clone()
    }
    /// The `[mcp_servers]` table this job was built over. Read from the
    /// runtime rather than carried on the job: it is a protected setting, so
    /// no layer of the job's own request could have stated it, and every
    /// surface of one process must see the same servers.
    pub(crate) fn mcp_servers(&self) -> &saya_config::ResolvedMcpServers {
        &self.application.runtime.resolved.mcp_servers
    }
    /// The job's one web egress, shared by the root and every helper, or
    /// `None` where none could be composed.
    ///
    /// A job that stated fetch destinations gets its egress limited to them,
    /// so the root and every helper read one scope from the request.
    pub(crate) fn web_egress(&self) -> Option<Arc<crate::agent::tools::web::WebEgress>> {
        let egress = self.web_egress.clone()?;
        let destinations = self.request.fetch_destinations();
        if destinations.is_empty() {
            return Some(egress);
        }
        Some(Arc::new(
            egress.as_ref().clone().with_fetch_scope(destinations),
        ))
    }
    /// The job's plan gate, or `None` for a job that never entered plan mode.
    /// Carried on the job, not read from the runtime, so a resumed plan-first
    /// job runs under the gate its own request persisted.
    pub(crate) fn plan_gate(
        &self,
    ) -> Option<Arc<crate::agent::tools::coding::plan_gate::PlanGate>> {
        self.plan_gate.clone()
    }
    /// Whether an operator surface is attached to this job: the interactive
    /// panel that answers a `shell` or a `web_fetch` prompt. It is the same
    /// surface that can answer a clarification question and a submitted plan,
    /// so a job without one advertises no ask — a headless run must never stop
    /// for a question nobody can answer — and is refused `--plan` at start.
    #[cfg(feature = "databases")]
    pub(crate) fn operator_present(&self) -> bool {
        self.operator.is_some()
    }
    /// This run's lifecycle timeline.
    pub(crate) fn lifecycle(&self) -> &super::lifecycle::LifecycleTimeline {
        &self.lifecycle
    }

    /// The same timeline as an owned handle, for a background task that
    /// records a timer after the call that started it has returned.
    pub(crate) fn lifecycle_arc(&self) -> Arc<super::lifecycle::LifecycleTimeline> {
        Arc::clone(&self.lifecycle)
    }
}
