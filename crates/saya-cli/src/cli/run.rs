use clap::Subcommand;

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum RunCommand {
    /// Refused: an old run is read, never continued. Start its goal as a job.
    Resume {
        /// The id of the run to resume (`saya run list` prints them).
        run_id: String,
        /// Retry an incomplete step that may already have produced effects.
        /// Reconcile possible effects before opting in; this is not exactly-once execution.
        #[arg(long)]
        retry_incomplete: bool,
    },
    /// Refused: an old run is read, never changed.
    Cancel {
        /// The id of the run to cancel.
        run_id: String,
    },
    /// List the runs made before runs became jobs, most recent first.
    List,
    /// Show one run's status, goal, scopes, pause reason, and the
    /// deliverables its steps recorded.
    Show {
        /// The id of the run to show.
        run_id: String,
    },
    /// Print one run's journal — every lifecycle and step event, in order.
    Log {
        /// The id of the run whose journal to print.
        run_id: String,
    },
}
