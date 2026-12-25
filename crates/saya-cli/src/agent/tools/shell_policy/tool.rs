//! The shell itself: the tool, and the lane decision that says which call it
//! may serve. The routing that hands a `shell` call to that decision rather
//! than to a surface's coarse effect gate is the shared seam
//! ([`crate::agent::tools::consent::OwnedToolApproval`]).

use async_trait::async_trait;
use saya_agent::{
    ApprovalDecider, CancellationToken, ToolDefinition, ToolError, ToolExecutionContext,
    ToolExecutor,
};
use saya_harness::runner::{StreamCapture, WorkspaceShell};
use serde_json::{Value, json};

use super::ModeCell;
use super::confinement::Confinements;
use super::model_output::{self, OutputSpool};
use super::policy::ShellPolicy;
use super::schema::{Operation, operation};
use crate::agent::tools::consent::OwnApproval;

/// The shell itself: the composed lanes and the policy that governs them.
/// Both `execute` and the lane decision live here, so a surface that holds
/// one holds the other's answer.
pub(crate) struct ShellTool {
    pub(super) shell: WorkspaceShell,
    pub(super) policy: ShellPolicy,
    /// The sandboxes this shell may run a command in, chosen per call. `None`
    /// for a shell over the host alone.
    pub(super) confinements: Option<Confinements>,
    /// Whether this shell advertises — and serves — the background family.
    /// Composed where the shell is, because it is the same decision as the
    /// lanes: a surface whose shell does not outlive a call must not offer a
    /// run that outlives one.
    pub(super) background: bool,
    /// Where a result too large for the model's inline bound saves its full
    /// captured output. `None` on a surface with no job state directory; the
    /// result is still bounded, and its marker says the full output was not
    /// saved.
    pub(super) spool: Option<std::sync::Arc<OutputSpool>>,
    /// The consecutive silent reads of every run this shell started, so a
    /// model that polls anyway is answered with bounded waits, not a stream
    /// of instant requests.
    pub(super) reads: super::poll::ReadBook,
    /// The job's wall clock, where the surface has one: every silent-read
    /// wait is clamped to what remains of it.
    pub(super) wall_clock: Option<super::poll::WallClock>,
    /// The run's read-witness store and workspace root. A successful
    /// single-file view records the file's digest there, so a later `edit`
    /// with no `expected_digest` is admitted as if it followed a `read`.
    pub(super) read_witness: Option<super::view::ShellReadWitness>,
}

impl ShellTool {
    /// Wraps the composed lanes and the policy that governs them. Private to
    /// this module's composition seam, which is the only place a shell is made.
    pub(super) fn new(
        shell: WorkspaceShell,
        policy: ShellPolicy,
        background: bool,
        spool: Option<std::sync::Arc<OutputSpool>>,
    ) -> Self {
        Self {
            shell,
            policy,
            confinements: None,
            background,
            spool,
            reads: super::poll::ReadBook::default(),
            wall_clock: None,
            read_witness: None,
        }
    }

    /// Joins this shell to the run's read-witness store: a successful
    /// single-file view (`cat`, `head`, `tail`, `sed -n`, `nl`) then guards a
    /// later edit without a digest.
    pub(in crate::agent::tools) fn with_read_witnesses(
        mut self,
        witnesses: std::sync::Arc<crate::agent::tools::workspace::ReadWitnesses>,
        workspace: std::sync::Arc<saya_harness::workspace::Workspace>,
    ) -> Self {
        self.read_witness = Some(super::view::ShellReadWitness {
            witnesses,
            workspace,
        });
        self
    }

    /// Clamps every silent-read wait to the job's remaining wall clock.
    pub(crate) fn with_wall_clock(mut self, clock: super::poll::WallClock) -> Self {
        self.wall_clock = Some(clock);
        self
    }

    /// The test seam for the silent-read backoff: a table of short waits so a
    /// battery does not spend a real 30 s on every read.
    #[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
    pub(crate) fn with_silent_waits(mut self, waits: [std::time::Duration; 3]) -> Self {
        self.reads = super::poll::ReadBook::new(waits);
        self
    }

    /// Follows the caller's shared mode cell: every call resolves the mode the
    /// cell holds — a mode stated between two calls moves the lane without a
    /// rebuild — rather than the mode this shell was composed under.
    pub(crate) fn following_mode(mut self, mode: ModeCell) -> Self {
        self.policy = self.policy.following(mode);
        self
    }

    /// The registry of the background runs this shell holds, for a surface
    /// that lists them.
    pub(crate) fn background_runs(&self) -> std::sync::Arc<saya_harness::runner::BackgroundRuns> {
        self.shell.background_registry()
    }

    /// The background runs that ended since the loop last asked, when this
    /// shell advertises the background family at all.
    pub(crate) fn take_background_exits(&self) -> Vec<saya_agent::BackgroundExit> {
        if self.background {
            self.shell.take_background_exits()
        } else {
            Vec::new()
        }
    }

    /// Whether any background run this shell holds is still going.
    pub(crate) fn background_live(&self) -> bool {
        self.background && self.shell.background_live()
    }

    /// Whether a background run ended and its notice has not been delivered.
    pub(crate) fn background_notice_pending(&self) -> bool {
        self.background && self.shell.background_notice_pending()
    }

    /// Waits for the next background exit without issuing a model request.
    pub(crate) async fn wait_background_exit(
        &self,
        deadline: std::time::Instant,
        cancellation: &saya_agent::CancellationToken,
    ) -> bool {
        self.background
            && self
                .shell
                .wait_background_exit(deadline, cancellation)
                .await
    }

    /// Bounds one result for the model, saving the full captured output under
    /// the job's state directory where the result does not fit. Every
    /// model-facing shell result passes through here — the foreground run and
    /// the background read alike — so the 30,000-character ceiling cannot be
    /// missed by one path.
    pub(super) fn bound(
        &self,
        stdout: &StreamCapture,
        stderr: &StreamCapture,
    ) -> model_output::Bounded {
        match &self.spool {
            Some(spool) => spool.bound(stdout, stderr),
            None => model_output::bound_without_spool(stdout, stderr),
        }
    }

    /// The family's one entry: the name decides which of its three calls runs.
    /// A name that is not the shell's is unsupported here — the surfaces that
    /// route the family route exactly [`operation`]'s names.
    pub(crate) async fn call(&self, name: &str, arguments: &Value) -> Result<Value, ToolError> {
        self.call_until(name, arguments, None).await
    }

    /// [`Self::call`] for a turn that can be stopped: `stop` ends a command
    /// that is being waited for.
    pub(crate) async fn call_until(
        &self,
        name: &str,
        arguments: &Value,
        stop: Option<CancellationToken>,
    ) -> Result<Value, ToolError> {
        match operation(name) {
            Some(Operation::Run) => {
                self.run_in(arguments, self.policy.lane(arguments), stop)
                    .await
            }
            Some(Operation::Output) => self.output_call(arguments).await,
            Some(Operation::Kill) => self.kill_call(arguments).await,
            None => Err(ToolError::UnsupportedTool),
        }
    }

    /// Runs one approved call — waited for, or started in the background. A
    /// run that started and was cancelled is a [`ToolError::Runner`], never a
    /// `NoEffect`: the child did run. Named apart from the
    /// [`ToolExecutor::execute`] this type also implements, which carries the
    /// tool name this dispatches on.
    #[cfg(all(test, unix))]
    pub(crate) async fn run_call(&self, arguments: &Value) -> Result<Value, ToolError> {
        self.run_in(arguments, self.policy.lane(arguments), None)
            .await
    }

    /// Runs one command the user typed, in the lane the policy names for a
    /// command whose consent is the typing ([`ShellPolicy::user_lane`]): the
    /// same run as a model call, never the operator's question.
    pub(crate) async fn user_call(&self, command: &str) -> Result<Value, ToolError> {
        let arguments = json!({ "command": command });
        self.run_in(&arguments, self.policy.user_lane(&arguments), None)
            .await
    }
}

#[async_trait]
impl ApprovalDecider for ShellTool {
    /// The lane decision is the whole of what a `shell` call is asked about.
    /// The two readers are not: they reach only runs this shell started, so
    /// they carry no authority a start did not already carry — and asking the
    /// operator to read back a command they already approved would be a
    /// prompt with no decision in it.
    async fn approve(&self, tool: &ToolDefinition, arguments: &Value) -> bool {
        match operation(&tool.name) {
            Some(Operation::Run) => self.policy.approve(arguments).await,
            Some(Operation::Output | Operation::Kill) => self.background,
            None => false,
        }
    }

    fn would_ask(&self, tool: &ToolDefinition, arguments: &Value) -> Option<bool> {
        match operation(&tool.name) {
            Some(Operation::Run) => Some(self.policy.would_ask(arguments)),
            Some(Operation::Output | Operation::Kill) => Some(false),
            None => Some(false),
        }
    }

    fn refusal_detail(&self, tool: &ToolDefinition, arguments: &Value) -> Option<String> {
        match operation(&tool.name) {
            Some(Operation::Run) => self.policy.refusal_detail(arguments),
            Some(Operation::Output | Operation::Kill) => (!self.background).then(|| {
                "this shell starts no background run, so there is none to read or kill".to_owned()
            }),
            None => None,
        }
    }
}

#[async_trait]
impl OwnApproval for ShellTool {
    /// The shell owns its whole family — the run and the two calls that reach
    /// a background run it started — through [`operation`], the same table
    /// [`ShellTool::call`] dispatches on.
    fn owns(&self, name: &str) -> bool {
        operation(name).is_some()
    }
}

#[async_trait]
impl ToolExecutor for ShellTool {
    async fn execute_with_context(
        &self,
        name: &str,
        arguments: Value,
        context: ToolExecutionContext,
    ) -> Result<Value, ToolError> {
        self.call_until(name, &arguments, Some(context.cancellation))
            .await
    }

    async fn execute(&self, name: &str, arguments: Value) -> Result<Value, ToolError> {
        self.call(name, &arguments).await
    }

    fn take_background_exits(&self) -> Vec<saya_agent::BackgroundExit> {
        ShellTool::take_background_exits(self)
    }

    fn background_live(&self) -> bool {
        ShellTool::background_live(self)
    }

    fn background_notice_pending(&self) -> bool {
        ShellTool::background_notice_pending(self)
    }

    async fn wait_background_exit(
        &self,
        deadline: std::time::Instant,
        cancellation: &saya_agent::CancellationToken,
    ) -> bool {
        ShellTool::wait_background_exit(self, deadline, cancellation).await
    }
}
