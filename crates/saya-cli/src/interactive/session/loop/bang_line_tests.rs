//! `!command` on the plain loop, end to end: the command runs in the run's own
//! shell under the shell's policy and starts no turn; the next request carries
//! its note and a request without `!` does not; Plan mode and a deny rule
//! refuse before anything spawns; and a scripted `-p` / `--turn-file` turn
//! sends `!` to the model as plain text.

use super::*;
use saya_agent::ApprovalPolicy;
use saya_config::CommandRule;
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;

/// The one SSE answer the stub provider serves.
const ANSWER: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"done\"},\"finish_reason\":\"stop\"}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1}}\n\ndata: [DONE]\n\n";

/// The session a `!` line reaches: its folder, runtime, store and state.
struct Fixture {
    root: PathBuf,
    runtime: std::sync::Arc<RuntimeConfig>,
    store: FsSessionStore,
    state_db: SqliteStateStore,
    state: SessionState,
    session: SessionRuntime,
}

impl Fixture {
    fn new(tag: &str, endpoint: Option<String>, deny: &[&str]) -> Self {
        let root = std::env::temp_dir().join(format!("saya-bang-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("the session folder");
        let mut runtime = super::session_headless_receipt_tests::receipt_runtime();
        runtime.resolved.ai.provider = saya_config::AiProvider::OpenaiCompatible;
        runtime.resolved.ai.base_url = endpoint;
        runtime.resolved.ai.retry_delays_ms.clear();
        runtime.resolved.permissions.rules.deny = deny
            .iter()
            .map(|rule| CommandRule::parse(rule).expect("the test rule parses"))
            .collect();
        super::session_headless_receipt_tests::state_orchestrator_endpoint(&mut runtime);
        let mut state = SessionState::new(tag, None, "test-model");
        state.provider = "openai_compatible".into();
        let session = SessionRuntime::acquire(
            &runtime,
            Some(&root),
            true,
            None,
            tag,
            ApprovalPolicy::Ask,
            &root.join("session-dirs"),
        )
        .expect("the session runtime acquires");
        Self {
            store: FsSessionStore::new(root.join("sessions")),
            state_db: SqliteStateStore::new(PathBuf::new()),
            runtime: std::sync::Arc::new(runtime),
            root,
            state,
            session,
        }
    }

    /// The loop's context over this session, on a terminal: a run whose host
    /// lane may be offered, because someone could answer a question.
    fn ctx(&mut self) -> TurnContext<'_> {
        TurnContext {
            state: &mut self.state,
            runtime: std::sync::Arc::clone(&self.runtime),
            store: &self.store,
            state_db: &self.state_db,
            format: RenderFormat::Text,
            terminal: true,
            session: &mut self.session,
            trusted_echo: None,
            last_turn: None,
            save_refused: false,
            launch_options: GlobalOptions::default(),
            chat: None,
            prepared: None,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A stub provider that serves one request and hands its body back.
fn serve_once() -> (String, thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind local provider");
    let endpoint = format!("http://{}/v1", listener.local_addr().expect("address"));
    let served = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept the provider request");
        let body = super::session_headless_task_sync_tests::read_request(&mut stream);
        super::session_headless_task_sync_tests::respond(&mut stream, "200 OK", ANSWER);
        body
    });
    (endpoint, served)
}

/// The content of the last user message in a provider request body.
fn last_user_message(body: &str) -> String {
    let request: serde_json::Value = serde_json::from_str(body).expect("the request is JSON");
    request["messages"]
        .as_array()
        .expect("the request carries messages")
        .iter()
        .rev()
        .find(|message| message["role"] == "user")
        .and_then(|message| message["content"].as_str())
        .expect("the request carries the user's message")
        .to_owned()
}

#[test]
fn a_bang_command_runs_in_the_session_shell_and_starts_no_turn() {
    // No provider listens: a turn would fail to connect. The command must not
    // need one.
    let mut fixture = Fixture::new("runs", None, &[]);
    let mut ctx = fixture.ctx();
    let exit = handle_line("!touch ran-marker\n", &mut ctx).expect("the line is handled");
    assert!(!exit, "a command does not end the session");
    assert!(ctx.chat.is_some(), "the run opened for its shell");
    assert!(
        ctx.last_turn.is_none(),
        "no turn ran: {:?}",
        ctx.last_turn.is_some()
    );
    drop(ctx);
    assert!(
        fixture.root.join("ran-marker").exists(),
        "the command ran in the session folder"
    );
}

#[test]
fn a_denied_program_typed_with_bang_is_refused_before_it_spawns() {
    let mut fixture = Fixture::new("deny", None, &["touch"]);
    let mut ctx = fixture.ctx();
    let outcome = handle_bang("touch denied-marker", &mut ctx).expect("the line is handled");
    assert!(
        matches!(outcome, TurnOutcome::Errored),
        "a refusal is an errored line"
    );
    drop(ctx);
    assert!(
        !fixture.root.join("denied-marker").exists(),
        "the deny rule held for the user too"
    );
}

#[test]
fn plan_mode_refuses_a_bang_command_and_opens_no_run() {
    let mut fixture = Fixture::new("plan", None, &[]);
    fixture.state.agent_mode = saya_agent::AgentMode::Plan.as_str().into();
    let mut ctx = fixture.ctx();
    let outcome = handle_bang("touch plan-marker", &mut ctx).expect("the line is handled");
    assert!(matches!(outcome, TurnOutcome::Errored));
    assert!(ctx.chat.is_none(), "Plan opens nothing for a command");
    drop(ctx);
    assert!(!fixture.root.join("plan-marker").exists());
}

#[test]
fn the_next_request_carries_the_command_note_and_a_request_without_bang_does_not() {
    let (endpoint, served) = serve_once();
    let mut fixture = Fixture::new("note", Some(endpoint), &[]);
    let mut ctx = fixture.ctx();
    handle_line(
        "!printf 'OPENAI_API_KEY=sk-live-0123456789\\nvisible-line\\n'\n",
        &mut ctx,
    )
    .expect("the command is handled");
    handle_line("what did that print?\n", &mut ctx).expect("the turn settles");
    drop(ctx);
    let sent = last_user_message(&served.join().expect("the provider request settles"));
    assert!(
        sent.contains("user-command") && sent.contains("$ printf"),
        "the note rides the request: {sent}"
    );
    assert!(sent.contains("visible-line"), "the output rides it: {sent}");
    assert!(
        !sent.contains("sk-live-0123456789"),
        "a secret-looking value is redacted: {sent}"
    );
    assert!(
        sent.ends_with("what did that print?"),
        "the user's own words come last: {sent}"
    );

    let (endpoint, served) = serve_once();
    let mut fixture = Fixture::new("plain", Some(endpoint), &[]);
    let mut ctx = fixture.ctx();
    handle_line("what did that print?\n", &mut ctx).expect("the turn settles");
    drop(ctx);
    let sent = last_user_message(&served.join().expect("the provider request settles"));
    assert!(
        !sent.contains("user-command"),
        "a session that never used ! pays nothing: {sent}"
    );
}

#[test]
fn a_bare_bang_hints_and_an_escaped_bang_reaches_the_model_as_text() {
    let mut fixture = Fixture::new("hint", None, &[]);
    let mut ctx = fixture.ctx();
    handle_line("!\n", &mut ctx).expect("the hint is said");
    assert!(ctx.chat.is_none(), "a hint opens no run");
    drop(ctx);

    let (endpoint, served) = serve_once();
    let mut fixture = Fixture::new("escape", Some(endpoint), &[]);
    let mut ctx = fixture.ctx();
    handle_line("\\!touch escaped-marker\n", &mut ctx).expect("the turn settles");
    drop(ctx);
    let sent = last_user_message(&served.join().expect("the provider request settles"));
    assert!(
        sent.ends_with("!touch escaped-marker"),
        "the model reads the literal text: {sent}"
    );
    assert!(
        !fixture.root.join("escaped-marker").exists(),
        "it was never a command"
    );
}

#[test]
fn a_scripted_turn_sends_a_bang_line_to_the_model_as_plain_text() {
    let (endpoint, served) = serve_once();
    let mut fixture = Fixture::new("scripted", Some(endpoint), &[]);
    let mut ctx = fixture.ctx();
    handle_line_verbatim("!touch scripted-marker", &mut ctx).expect("the turn settles");
    drop(ctx);
    let sent = last_user_message(&served.join().expect("the provider request settles"));
    assert!(
        sent.ends_with("!touch scripted-marker"),
        "`-p` and `--turn-file` do not read `!`: {sent}"
    );
    assert!(!fixture.root.join("scripted-marker").exists());
}
