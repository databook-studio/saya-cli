//! A command the user typed (`!git status`) takes the shell's own policy with
//! one difference: typing it is the consent a model call would have been asked
//! for. A deny rule, `read-only` and `never` are not about who is asking, so
//! they decide exactly as they do for the model.

use saya_agent::ApprovalPolicy;
use saya_config::{CommandRule, CommandRules};
use serde_json::{Value, json};

use super::policy::{Lane, NEVER_REFUSAL, READ_ONLY_REFUSAL, ShellPolicy};

fn deny(prefix: &str) -> CommandRules {
    CommandRules {
        deny: vec![CommandRule::parse(prefix).expect("the test rule parses")],
        ..Default::default()
    }
}

fn policy(mode: ApprovalPolicy, has_sandbox: bool, rules: CommandRules) -> ShellPolicy {
    ShellPolicy::new(mode, None, has_sandbox, rules, None)
}

fn call(command: &str) -> Value {
    json!({ "command": command })
}

#[test]
fn typing_a_command_is_the_consent_under_ask_where_a_model_call_would_have_been_rerouted() {
    for mode in [
        ApprovalPolicy::Ask,
        ApprovalPolicy::AcceptEdits,
        ApprovalPolicy::Bypass,
    ] {
        let shell = policy(mode, true, CommandRules::default());
        assert_eq!(
            shell.user_lane(&call("git status")),
            Lane::Host(true),
            "{mode:?}"
        );
    }
    let ask = policy(ApprovalPolicy::Ask, true, CommandRules::default());
    assert!(
        matches!(ask.lane(&call("git status")), Lane::Sandbox(Some(_))),
        "the model's own call under ask with nobody to ask is not the host: the typing is the difference"
    );
}

#[test]
fn a_denied_program_stays_denied_in_every_mode_whoever_typed_it() {
    for mode in [
        ApprovalPolicy::Ask,
        ApprovalPolicy::AcceptEdits,
        ApprovalPolicy::Bypass,
        ApprovalPolicy::ReadOnly,
        ApprovalPolicy::Never,
    ] {
        let shell = policy(mode, true, deny("rm"));
        let lane = shell.user_lane(&call("rm -rf build"));
        assert!(
            matches!(&lane, Lane::Refused(reason) if reason.contains("denied by the permission rule `rm`")),
            "{mode:?} refuses with the deny words: {lane:?}"
        );
    }
}

#[test]
fn read_only_serves_a_typed_command_from_the_sandbox_and_never_runs_a_shell_under_never() {
    let sandboxed = policy(ApprovalPolicy::ReadOnly, true, CommandRules::default());
    assert_eq!(sandboxed.user_lane(&call("ls")), Lane::Sandbox(None));
    let bare = policy(ApprovalPolicy::ReadOnly, false, CommandRules::default());
    assert_eq!(
        bare.user_lane(&call("ls")),
        Lane::Refused(READ_ONLY_REFUSAL.to_owned())
    );
    let never = policy(ApprovalPolicy::Never, true, CommandRules::default());
    assert_eq!(
        never.user_lane(&call("ls")),
        Lane::Refused(NEVER_REFUSAL.to_owned())
    );
}

#[cfg(unix)]
mod running {
    use std::path::{Path, PathBuf};

    use saya_agent::{ApprovalPolicy, CancellationToken, ToolError};
    use saya_harness::runner::HostPolicy;

    use super::super::policy::HOST_APPROVAL_UNAVAILABLE;
    use super::*;
    use crate::agent::tools::shell_policy::{Background, ShellTool, compose_host_only};

    fn root(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("saya-user-shell-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("the root creates");
        root
    }

    fn host_shell(root: &Path, mode: ApprovalPolicy, rules: CommandRules) -> ShellTool {
        compose_host_only(
            root,
            mode,
            None,
            HostPolicy::default(),
            CancellationToken::new(),
            Background::Owned,
            None,
            rules,
        )
        .expect("a host-only shell composes")
    }

    #[tokio::test]
    async fn a_typed_command_runs_under_ask_with_nobody_to_ask() {
        let root = root("runs");
        let shell = host_shell(&root, ApprovalPolicy::Ask, CommandRules::default());
        let result = shell
            .user_call("printf typed-ok")
            .await
            .expect("the typed command runs");
        assert_eq!(result["exit_code"], 0, "{result}");
        assert_eq!(result["stdout"], "typed-ok", "{result}");
        let model = shell.run_call(&call("printf typed-ok")).await;
        assert!(
            matches!(&model, Err(ToolError::Runner(reason)) if reason == HOST_APPROVAL_UNAVAILABLE),
            "the model's own call needs the approval nobody can give: {model:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn a_denied_program_is_refused_before_it_spawns() {
        for mode in [ApprovalPolicy::Ask, ApprovalPolicy::Bypass] {
            let root = root(&format!("deny-{mode:?}"));
            let shell = host_shell(&root, mode, deny("touch"));
            let refused = shell.user_call("touch marker").await;
            assert!(
                matches!(&refused, Err(ToolError::Runner(reason)) if reason.contains("denied by the permission rule `touch`")),
                "{mode:?}: {refused:?}"
            );
            assert!(
                !root.join("marker").exists(),
                "{mode:?}: a refused command never spawned"
            );
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    #[tokio::test]
    async fn read_only_without_a_sandbox_runs_nothing() {
        let root = root("readonly");
        let shell = host_shell(&root, ApprovalPolicy::ReadOnly, CommandRules::default());
        let refused = shell.user_call("touch marker").await;
        assert!(
            matches!(&refused, Err(ToolError::Runner(reason)) if reason == READ_ONLY_REFUSAL),
            "{refused:?}"
        );
        assert!(!root.join("marker").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
