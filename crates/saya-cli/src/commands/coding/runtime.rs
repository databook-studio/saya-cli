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
