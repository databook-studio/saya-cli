use super::{CodingApplication, CodingJobRequest};
use saya_agent::CancellationToken;
use saya_harness::coding::{
    budget::JobBudgetLedger, context::OriginalProjectContext, local::JobBaseline,
};
use saya_types::{RepositoryId, Sha256Digest};
use std::{path::PathBuf, sync::Arc};

/// The one live owner of an approved native job. No grants are deserialized.
pub struct NativeCodingJob {
    pub(super) application: Arc<CodingApplication>,
    pub(super) request: CodingJobRequest,
    pub(super) plan: JobBaseline,
    pub(super) repository_id: RepositoryId,
    pub(super) policy_digest: Sha256Digest,
    pub(super) epoch: u64,
    pub(super) ledger: JobBudgetLedger,
    pub(super) project: OriginalProjectContext,
    pub(super) records: PathBuf,
    /// The job's shared before-image store, for an in-place job. Root and
    /// helpers capture the first bytes each edit saw here; `None` for a
    /// managed checkout, whose rewind store already holds the baseline.
    pub(super) before_images:
        Option<Arc<saya_harness::coding::local::before_image::BeforeImageStore>>,
    /// The one-live-job lease over an in-place root. Held for the job's
    /// lifetime; `None` for a managed checkout, and for a run that states no
    /// write scope. Behind a shared cell so the folder's descriptor can be
    /// handed into a dependent job's slot without closing it, and a run's end
    /// can give it back on the spot: the lease a job holds is released when the
    /// job goes, and a prepared run no line adopted is given up while its own
    /// handles are still alive.
    pub(super) in_place_lease: Option<super::in_place_lease::LeaseCell>,
    /// The one `[tools] allow` list this job runs under: what its request
    /// stated, or — when it stated none — the default that narrows nothing.
    /// Resolved once here from the persisted request, so a resume runs the set
    /// the job started with and a helper can derive its own from it.
    pub(super) tools: saya_config::ResolvedTools,
    pub(super) root_steering: saya_agent::AgentSteering,
    pub(super) root_mailbox: tokio::sync::Mutex<Option<saya_agent::AgentMailbox>>,
    /// The job's open root run: the one-time composition a turn runs on. It
    /// is present from the first turn until the run is closed, so a message
    /// after the previous turn ended normally is another turn of this same
    /// run — same epoch, ledger, lease and cancellation token — rather than a
    /// resumed one.
    pub(super) root_run: super::parent::RootRun,
    pub(super) observation_sequence: std::sync::atomic::AtomicU64,
    pub(super) observation_failed: std::sync::atomic::AtomicBool,
    /// How much tool-call transcript this job's journal has recorded, and
    /// whether it has already said that recording stopped.
    pub(super) transcripts: super::transcript::TranscriptBudget,
    /// Serializes one tool event's attach, append and marker check, so a
    /// concurrent call cannot record a body after the marker named the first
    /// dropped body. The append itself already serializes on the file lock;
    /// this keeps the budget's ordinals in that same order.
    pub(super) transcript_lock: std::sync::Mutex<()>,
    pub(super) failure: std::sync::Mutex<super::failure::FailureState>,
    /// Why the end-of-run owner preparation produced no ready candidate: the
    /// closed reason the advisory view names, set once by `prepare_at_finish`.
    pub(super) preparation: std::sync::Mutex<Option<super::finish_direct::PreparationRefusal>>,
    /// Children started by `delegate` in this run (a one-path job allows one).
    pub(super) delegated_children: std::sync::atomic::AtomicUsize,
    /// W's invalidation epoch: bumped on every root tool ATTEMPT that could
    /// have changed the root working checkout, whatever its outcome. This is
    /// the conservative key of the advisory readiness cache.
    pub(super) root_w_epoch: std::sync::atomic::AtomicU64,
    /// The advisory readiness cache (`readiness_cache`): W's delta and the
    /// current generation's evidence binding, reused until the key moves.
    pub(super) readiness_cache: super::readiness_cache::ReadinessCache,
    /// The working-checkout proof this start flow produced (a completed
    /// create or a resume verification), keyed by W's invalidation epoch. The
    /// advisory readiness spends it only while the epoch is unchanged; every
    /// root tool attempt moves the epoch and forces a live verification.
    pub(super) root_checkout_seed:
        std::sync::Mutex<Option<(u64, Arc<saya_harness::coding::worktree::VerifiedCheckout>)>>,
    /// The helpers launched with `background: true`: their registry and the
    /// queue their results wait in until the loop's next safe point.
    pub(super) background: super::background::BackgroundHelpers,
    /// The managed checkout this job's tools execute in, once composed.
    pub(super) executes_in: std::sync::OnceLock<String>,
    /// The configured `[job.check]`, installed once by the root's composition.
    pub(super) check: std::sync::OnceLock<saya_agent::CheckResults>,
    /// The folder the check runs in; set only with `check`.
    pub(super) check_root: std::sync::OnceLock<std::path::PathBuf>,
    pub(super) operation: tokio::sync::Mutex<()>,
    pub(super) active: tokio::sync::Mutex<Option<super::controls::LiveSession>>,
    pub(super) progress:
        tokio::sync::broadcast::Sender<saya_harness::coding::coordinator::ChildEvent>,
    /// The stream a helper's own tool calls are forwarded into while a turn
    /// runs: the front's sink for that turn, stated by the surface that runs it
    /// and cleared when the turn ends. `None` — every job surface, and the gaps
    /// between a chat's turns — forwards nothing.
    pub(super) forward: std::sync::Mutex<Option<Arc<dyn saya_agent::AgentEventSink>>>,
    pub(super) cancellation: CancellationToken,
    /// The operator's approver for every egressing call this job makes — a
    /// `shell` run outside the sandbox, and a `web_fetch` — serialised so one
    /// prompt is pending at a time whatever asks. A refusal is a normal
    /// denial. `None` means no operator is present, so such a shell run falls
    /// back to the sandbox (or is refused unasked) and a fetch is refused
    /// unasked.
    pub(super) operator: Option<Arc<dyn crate::agent::tools::consent::Operator>>,
    /// The one egress this job's web tools run through: the session's own
    /// fetch policy shape over the production wire, plus the search backend
    /// the user configured — which is absent unless they stated one. Built
    /// once here, shared by the root and every helper, or `None` where the
    /// mode reaches no host or the wire could not be built — in which case no
    /// surface advertises a web tool at all.
    pub(super) web_egress: Option<Arc<crate::agent::tools::web::WebEgress>>,
    /// The job's plan gate: present only for a job its request stated
    /// plan-first, and then closed until an operator approves a submitted
    /// plan. `None` is every job that never entered plan mode — its root
    /// advertises the composition's whole surface from the first request.
    pub(super) plan_gate: Option<Arc<crate::agent::tools::coding::plan_gate::PlanGate>>,
    /// This run's bounded lifecycle spans, handed over by `create`.
    pub(super) lifecycle: Arc<super::lifecycle::LifecycleTimeline>,
    /// The advisory readiness computed off the critical path, when this run
    /// can start one safely: no hooks and no MCP server can change W without
    /// moving the cache key. `None` means the outcome computes it as before.
    pub(super) readiness_precompute:
        std::sync::Mutex<Option<Arc<super::readiness_cache::ReadinessPrecompute>>>,
    /// Set by a headless `start`: nobody waits on a ready candidate, so the
    /// end-of-run checkout-and-integrate pass is skipped and `saya job review`
    /// prepares one on demand.
    pub(super) deferred_preparation: std::sync::atomic::AtomicBool,
    /// What the run's composition stated for a surface to read back: its MCP
    /// client and its shell's background runs.
    pub(super) handles: Arc<super::session_handles::SessionHandles>,
}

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
