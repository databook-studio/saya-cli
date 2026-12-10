//! The root's `[job.check]` runner: the user's own diagnostics command, run
//! on the host lane under the root shell's policy. It adds no model tool and
//! no authority: every run is composed afresh from the job's current mode,
//! the permission rules and the operator, so a mode stated mid-run decides
//! the next check, a deny rule refuses it, and `ask` puts it to the operator.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use saya_agent::{CancellationToken, CheckResults, CheckRun, CheckRunner};
use saya_harness::coding::check::CheckSpec;
use saya_harness::runner::HostPolicy;
use saya_types::JobId;

use crate::agent::tools::consent::{Caller, Operator};
use crate::agent::tools::shell_policy::{
    self, Background, ModeCell, advertised, compose_host_only,
};
use crate::commands::coding::NativeCodingJob;

struct RootCheck {
    spec: CheckSpec,
    root: PathBuf,
    mode: ModeCell,
    rules: saya_config::CommandRules,
    host: HostPolicy,
    operator: Option<Arc<dyn Operator>>,
    job_id: JobId,
}

#[async_trait]
impl CheckRunner for RootCheck {
    async fn run(&self, cancellation: &CancellationToken) -> Option<CheckRun> {
        let policy = self.mode.get();
        if !advertised(policy) {
            return None;
        }
        let prompt = self.operator.clone().map(|operator| {
            shell_policy::prompt(
                operator,
                Caller::Root {
                    job_id: self.job_id.clone(),
                },
            )
        });
        let tool = compose_host_only(
            &self.root,
            policy,
            prompt,
            self.host.clone(),
            cancellation.clone(),
            Background::Off,
            None,
            self.rules.clone(),
        )?
        .following_mode(self.mode.clone());
        tool.run_check(&self.spec).await
    }
}

/// Installs the check on the job when `[job.check]` is configured and valid;
/// otherwise nothing changes, so the request and its tools are as before.
pub(super) fn install(job: &Arc<NativeCodingJob>, checkout_root: &Path) {
    let config = job.runtime_config();
    let Some(check) = config.resolved.coding.check.as_ref() else {
        return;
    };
    let Ok(spec) = CheckSpec::new(
        check.program(),
        check.args().to_vec(),
        check.timeout(),
        check.max_output_bytes(),
    ) else {
        return;
    };
    let runner = RootCheck {
        spec,
        root: checkout_root.to_path_buf(),
        mode: job.approval_mode(),
        rules: config.resolved.permissions.rules.clone(),
        host: shell_policy::host_policy(config),
        operator: job.operator(),
        job_id: job.job_id().clone(),
    };
    job.install_check(
        CheckResults::new(Arc::new(runner), job.background_results()),
        checkout_root,
    );
}
