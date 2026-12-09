//! The runner's own guarantees: what it sets for every git, and that a child it
//! cannot watch is never left running.

use std::process::ExitStatus;
use std::time::Duration;

use super::{Git, Proc, Run};
use crate::plugins::packages::fetch::FetchError;

fn git() -> Git {
    Git {
        empty: std::path::PathBuf::from("/empty"),
        scratch: std::env::temp_dir(),
        timeout: Duration::from_secs(5),
        max_pack: 1 << 20,
        local_transport: false,
        extra_config: Vec::new(),
    }
}

#[test]
fn ssh_never_prompts_and_objects_are_not_inflated() {
    let command = git().command();
    let env = command
        .get_envs()
        .find(|(key, _)| *key == "GIT_SSH_COMMAND")
        .and_then(|(_, value)| value)
        .expect("GIT_SSH_COMMAND is set");
    assert!(env.to_string_lossy().contains("BatchMode=yes"), "{env:?}");
    let args: Vec<String> = command
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    for wanted in ["fetch.unpackLimit=1", "transfer.unpackLimit=1"] {
        assert!(args.iter().any(|a| a == wanted), "{wanted} in {args:?}");
    }
}

struct Failing {
    stopped: bool,
}

impl Proc for Failing {
    fn poll(&mut self) -> std::io::Result<Option<ExitStatus>> {
        Err(std::io::Error::other("wait failed"))
    }

    fn stop(&mut self) {
        self.stopped = true;
    }
}

#[test]
fn a_poll_error_kills_the_child_before_returning() {
    let mut child = Failing { stopped: false };
    let run = Run {
        args: &[],
        stdin: None,
        stdout: None,
        watch: None,
        limit: None,
    };
    let result = git().supervise(&mut child, &run);
    assert!(matches!(result, Err(FetchError::Io(_))), "{result:?}");
    assert!(child.stopped, "the child must be stopped, not abandoned");
}
