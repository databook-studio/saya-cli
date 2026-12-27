//! Producer regression for candidate receipts: actual provider events, an
//! actual SQLite tool call, and a protocol-rejected first candidate.

use super::super::question_scope::QuestionScope;
use super::super::turn_config::PromptOverrides;
use super::run_with_candidates;
use crate::config::runtime::RuntimeConfig;
use async_trait::async_trait;
use saya_agent::{AgentEvent, AgentEventSink, ApprovalPolicy, CancellationToken};
use saya_config::{
    AiProvider, BudgetLimit, ColorChoice, ConnectionsFile, OutputFormat, ResolvedAi,
    ResolvedAnsweringLimits, ResolvedConfig, ResolvedHostCommands, ResolvedJobs, ResolvedLimits,
    ResolvedMemory, ThemeChoice,
};
use saya_types::DatabaseProfile;
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    num::NonZeroU64,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Hang guards, not behaviour bounds. The mock provider answers instantly and
/// the run settles in well under a second on a quiet machine; these only turn
/// a deadlock into a failure. A loaded Windows runner stretched a 5 s outer
/// guard past its limit, so each guard is now at least 10x any observed run.
const SOURCE_ACCEPT_GUARD: Duration = Duration::from_secs(30);
const SOURCE_READ_GUARD: Duration = Duration::from_secs(30);
const RUN_GUARD: Duration = Duration::from_secs(60);
/// The session elapsed budget the runtime enforces; generous so a slow
/// runner never cancels the scripted run through the budget path.
const SESSION_ELAPSED_SECONDS: u64 = 300;

#[derive(Clone)]
struct RecordingSink(Arc<Mutex<Vec<AgentEvent>>>);

#[async_trait]
impl AgentEventSink for RecordingSink {
    async fn emit(&self, event: AgentEvent) {
        self.0.lock().expect("event log lock").push(event);
    }
}

fn candidate_source(
    requests: Arc<Mutex<Vec<String>>>,
    responses: &'static [&'static str],
) -> (String, thread::JoinHandle<Result<(), String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind candidate source");
    listener
        .set_nonblocking(true)
        .expect("candidate source listener becomes nonblocking");
    let address = listener.local_addr().expect("candidate source address");
    let source = thread::spawn(move || {
        for response in responses {
            let deadline = std::time::Instant::now() + SOURCE_ACCEPT_GUARD;
            let (mut stream, _) = loop {
                match listener.accept() {
                    Ok(accepted) => break accepted,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        if std::time::Instant::now() >= deadline {
                            return Err("candidate source timed out waiting for request".into());
                        }
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => return Err(error.to_string()),
                }
            };
            // Accepted sockets inherit O_NONBLOCK from a non-blocking listener on macOS.
            stream
                .set_nonblocking(false)
                .map_err(|error| error.to_string())?;
            let request = read_request(&mut stream)?;
            requests
                .lock()
                .map_err(|_| "request log poisoned".to_string())?
                .push(request);
            respond(&mut stream, response)?;
        }
        Ok(())
    });
    (format!("http://{address}/v1"), source)
}

fn read_request(stream: &mut TcpStream) -> Result<String, String> {
    stream
        .set_read_timeout(Some(SOURCE_READ_GUARD))
        .map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 4096];
    let (header_end, content_length) = loop {
        let read = stream
            .read(&mut buffer)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            return Err("source request ended before headers".into());
        }
        bytes.extend_from_slice(&buffer[..read]);
        if let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            let header = std::str::from_utf8(&bytes[..end]).map_err(|error| error.to_string())?;
            let content_length = header
                .lines()
                .find_map(|line| {
                    line.split_once(':')
                        .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                        .map(|(_, value)| value.trim())
                })
                .ok_or_else(|| "source request omitted content length".to_string())?
                .parse::<usize>()
                .map_err(|error| error.to_string())?;
            break (end + 4, content_length);
        }
    };
    while bytes.len() < header_end + content_length {
        let read = stream
            .read(&mut buffer)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            return Err("source request ended before body".into());
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
    String::from_utf8(bytes[header_end..header_end + content_length].to_vec())
        .map_err(|error| error.to_string())
}

fn respond(stream: &mut TcpStream, body: &str) -> Result<(), String> {
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(response.as_bytes())
        .map_err(|error| error.to_string())
}

async fn runtime_with_sqlite(root: &Path, base_url: String) -> RuntimeConfig {
    let database = root.join("candidate.sqlite3");
    let pool = sqlx::SqlitePool::connect_with(
        sqlx::sqlite::SqliteConnectOptions::new()
            .filename(&database)
            .create_if_missing(true),
    )
    .await
    .expect("open synthetic SQLite database");
    sqlx::query("CREATE TABLE orders (id INTEGER)")
        .execute(&pool)
        .await
        .expect("seed synthetic SQLite table");
    sqlx::query("INSERT INTO orders (id) VALUES (1)")
        .execute(&pool)
        .await
        .expect("seed synthetic SQLite row");
    pool.close().await;

    let profile = DatabaseProfile::Sqlite {
        path: database.display().to_string(),
        read_only: true,
    };
    RuntimeConfig {
        resolved: ResolvedConfig {
            prices: Default::default(),
            hooks: Default::default(),
            tools: Default::default(),
            web_search: Default::default(),
            mcp_servers: Default::default(),
            permissions: Default::default(),
            coding: Default::default(),
            agents: Default::default(),
            instructions: Default::default(),
            profile_name: Some("analytics".into()),
            profile: Some(profile.clone()),
            limits: ResolvedLimits {
                session: ResolvedAnsweringLimits {
                    requests: finite(8),
                    tool_calls: finite(8),
                    elapsed_seconds: finite(SESSION_ELAPSED_SECONDS),
                    known_tokens: finite(1000),
                },
                ask: ResolvedAnsweringLimits {
                    requests: finite(8),
                    tool_calls: finite(8),
                    elapsed_seconds: finite(SESSION_ELAPSED_SECONDS),
                    known_tokens: finite(1000),
                },
                ..Default::default()
            },
            ai: ResolvedAi {
                app_attribution: true,
                provider: AiProvider::OpenaiCompatible,
                preset: None,
                model: "candidate-receipt-test".into(),
                small_model: None,
                cloud: None,
                api: saya_config::OpenAiApi::Chat,
                base_url: Some(base_url),
                api_key: None,
                allow_data_sharing: true,
                temperature: 0.0,
                timeout_seconds: 2,
                idle_timeout_seconds: 2,
                request_timeout_seconds: 180,
                stall_timeout_seconds: 120,
                max_output_tokens: Some(128),
                reasoning_effort: None,
                context_byte_budget: 256 * 1024,
                context_window_tokens: None,
                accepts_images: None,
                prices: Default::default(),
                show_thinking: false,
                compaction: saya_config::CompactionMode::Auto,
                compaction_trigger_percent: 50,
                retry_delays_ms: Vec::new(),
            },
            max_rows: 100,
            read_only: true,
            candidates: 2,
            jobs: ResolvedJobs::default(),
            query_timeout_seconds: 2,
            output_format: OutputFormat::Text,
            output_color: ColorChoice::Never,
            ui_theme: ThemeChoice::Auto,
            ui_notifications: true,
            ui_notify_after_seconds: 30,
            ui_update_check: true,
            ui_status_cost: true,
            memory: ResolvedMemory {
                choices: true,
                mode: saya_config::MemoryMode::Off,
                max_contracts: 5,
                max_claims_per_contract: 12,
                max_context_bytes: 16_384,
            },
            host_commands: ResolvedHostCommands::default(),
            session_deny: Default::default(),
            ignored_project_overrides: Vec::new(),
            provenance: Default::default(),
            roles: Default::default(),
            endpoints: BTreeMap::from([(
                saya_config::ORCHESTRATOR_ROLE.to_owned(),
                saya_config::ResolvedEndpoint {
                    name: saya_config::ORCHESTRATOR_ROLE.to_owned(),
                    provider: AiProvider::OpenaiCompatible,
                    preset: None,
                    model: "candidate-receipt-test".into(),
                    base_url: None,
                    api_key: None,
                    api: saya_config::OpenAiApi::Chat,
                    description: None,
                },
            )]),
        },
        connections: ConnectionsFile {
            profiles: BTreeMap::from([("analytics".into(), profile)]),
        },
        config_path: None,
        connections_path: Some(root.join("connections.toml")),
        cache_scope: root.to_path_buf(),
        investigations_root: root.join("investigations"),
        secret_values: BTreeMap::new(),
        spending: Default::default(),
    }
}

const fn finite(value: u64) -> BudgetLimit {
    BudgetLimit::Finite(NonZeroU64::new(value).expect("test budget is nonzero"))
}

fn temp_root() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "saya-candidate-receipt-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("create test root");
    root
}

const BAD_TOOL_RESPONSE: &str = "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"duplicate\",\"function\":{\"name\":\"bounded_sql_query\",\"arguments\":\"{\\\"connection\\\":\\\"analytics\\\",\\\"sql\\\":\\\"SELECT id FROM orders\\\"}\"}},{\"index\":1,\"id\":\"duplicate\",\"function\":{\"name\":\"bounded_sql_query\",\"arguments\":\"{\\\"connection\\\":\\\"analytics\\\",\\\"sql\\\":\\\"SELECT id FROM orders\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":11,\"completion_tokens\":13}}\n\ndata: [DONE]\n\n";
const TOOL_RESPONSE: &str = "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call-sql\",\"function\":{\"name\":\"bounded_sql_query\",\"arguments\":\"{\\\"connection\\\":\\\"analytics\\\",\\\"sql\\\":\\\"SELECT id FROM orders\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":17,\"completion_tokens\":19}}\n\ndata: [DONE]\n\n";
const ANSWER_RESPONSE: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"The query returned one.\"},\"finish_reason\":\"stop\"}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":23,\"completion_tokens\":29}}\n\ndata: [DONE]\n\n";

#[path = "receipt_tests/candidate_receipt.rs"]
mod candidate_receipt;
#[path = "receipt_tests/repeat_ask.rs"]
mod repeat_ask;
