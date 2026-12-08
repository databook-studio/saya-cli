//! `helpers` with `background: true`: validation before any state exists, the
//! at-once return, the cap, and the finished helper's result landing in the
//! queue once. The helpers run against a scripted provider that answers only
//! after the test opens its gate.
#![cfg(unix)]

use super::CodingError;
use super::direct_root_fixture::{RootFixture, fixture_with_endpoint_and_agents};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

const RUN: Duration = Duration::from_secs(30);

/// A provider that holds every child turn until `open` is set.
struct Gated {
    endpoint: String,
    open: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Gated {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
        let open = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (gate, done) = (Arc::clone(&open), Arc::clone(&stop));
        let worker = thread::spawn(move || {
            let mut pending: Vec<(TcpStream, String)> = Vec::new();
            while !done.load(Ordering::Acquire) {
                if let Ok((mut stream, _)) = listener.accept() {
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_secs(2)))
                        .unwrap();
                    if let Some(body) = read_request(&mut stream) {
                        pending.push((stream, helper_name(&body)));
                    }
                }
                if gate.load(Ordering::Acquire) {
                    for (mut stream, name) in pending.drain(..) {
                        let _ = stream.write_all(reply(&name).as_bytes());
                        let _ = stream.flush();
                    }
                }
                thread::sleep(Duration::from_millis(2));
            }
        });
        Self {
            endpoint,
            open,
            stop,
            worker: Some(worker),
        }
    }
}

impl Drop for Gated {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}

fn read_request(stream: &mut TcpStream) -> Option<String> {
    let mut bytes = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        let count = stream.read(&mut buffer).ok()?;
        if count == 0 {
            return None;
        }
        bytes.extend_from_slice(&buffer[..count]);
        if let Some(index) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            let header = String::from_utf8_lossy(&bytes[..index]);
            let length = header.lines().find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .and_then(|value| value.trim().parse::<usize>().ok())
            })?;
            if bytes.len() >= index + 4 + length {
                return String::from_utf8(bytes[index + 4..index + 4 + length].to_vec()).ok();
            }
        }
    }
}

fn helper_name(body: &str) -> String {
    let Some(start) = body.find("helper-") else {
        return "helper-?".into();
    };
    let rest = &body[start..];
    let end = rest
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-'))
        .unwrap_or(rest.len());
    rest[..end].to_owned()
}

fn reply(name: &str) -> String {
    let body = format!(
        "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
        json!({"choices":[{"index":0,"delta":{"content":format!("{name} finished its piece")},"finish_reason":"stop"}]}),
        json!({"choices":[],"usage":{"prompt_tokens":10,"completion_tokens":5}})
    );
    format!(
        "HTTP/1.1 200 Status\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn call(kind: &str, agent: &str, background: Option<Value>) -> Value {
    let mut args = json!({
        "description": format!("look at {agent}"),
        "prompt": format!("look at {agent}"),
        "subagent_type": kind,
        "agent_id": agent,
    });
    if let Some(background) = background {
        args["background"] = background;
    }
    args
}

/// A delivering job: `notes` collects what the surface would have shown.
async fn job(
    label: &str,
    provider: &Gated,
    agents: &str,
    deliver: bool,
) -> (RootFixture, Arc<Mutex<Vec<String>>>) {
    let f = fixture_with_endpoint_and_agents(
        label,
        vec!["tracked.txt".into()],
        &provider.endpoint,
        agents,
    )
    .await;
    let notes = Arc::new(Mutex::new(Vec::new()));
    if deliver {
        let sink = Arc::clone(&notes);
        f.job
            .background
            .deliver_through(Arc::new(move |line| sink.lock().unwrap().push(line)));
    }
    (f, notes)
}

fn task_records(f: &RootFixture) -> usize {
    std::fs::read_to_string(f.job.records.join("tasks.jsonl"))
        .map_or(0, |text| text.lines().count())
}

async fn until(what: &str, mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(RUN, async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
}

#[tokio::test]
async fn a_background_call_returns_started_at_once_and_the_helper_keeps_running() {
    let provider = Gated::start();
    let (f, _) = job("background-start", &provider, "", true).await;
    let started = tokio::time::timeout(
        RUN,
        f.job
            .task_run(call("explore", "helper-1", Some(json!(true)))),
    )
    .await
    .expect("a background call must not wait for its helper")
    .unwrap();
    assert_eq!(
        started,
        json!({"agent": "helper-1", "status": "started", "background": true})
    );
    assert_eq!(f.job.background.running(), 1);
    assert_eq!(f.job.active_helpers().await, 1, "the helper is still live");
    assert!(
        f.job.background.results().is_empty(),
        "nothing finished yet"
    );
    provider.open.store(true, Ordering::Release);
    until("the helper to end", || f.job.background.running() == 0).await;
}

#[tokio::test]
async fn a_writer_type_is_refused_in_the_background_and_leaves_no_state() {
    let provider = Gated::start();
    let (f, _) = job("background-writer", &provider, "", true).await;
    let refused = f
        .job
        .task_run(call("general", "helper-1", Some(json!(true))))
        .await
        .expect_err("a writer cannot run in the background");
    assert!(
        matches!(refused, CodingError::BackgroundWriter),
        "{refused:?}"
    );
    assert_eq!(
        refused.to_string(),
        "background helpers are read-only here; use subagent_type explore or run it in the foreground"
    );
    assert_eq!(task_records(&f), 0, "no helper was staged");
    assert_eq!(f.job.background.running(), 0);
    assert_eq!(f.job.active_helpers().await, 0);
}

#[tokio::test]
async fn a_launch_over_the_cap_is_refused_and_leaves_no_state() {
    let provider = Gated::start();
    let (f, _) = job(
        "background-cap",
        &provider,
        "[agents]\nmax_background = 1\n",
        true,
    )
    .await;
    f.job
        .task_run(call("explore", "helper-1", Some(json!(true))))
        .await
        .unwrap();
    let refused = f
        .job
        .task_run(call("explore", "helper-2", Some(json!(true))))
        .await
        .expect_err("the cap is one");
    assert_eq!(
        refused.to_string(),
        "1 background helper is already running"
    );
    assert_eq!(task_records(&f), 1, "only the first helper was staged");
    provider.open.store(true, Ordering::Release);
    until("the helper to end", || f.job.background.running() == 0).await;
}

#[tokio::test]
async fn an_admission_error_gives_the_place_back() {
    let provider = Gated::start();
    let (f, _) = job(
        "background-admission",
        &provider,
        "[agents]\nmax_background = 1\n",
        true,
    )
    .await;
    let refused = f
        .job
        .task_run(call("missing", "helper-1", Some(json!(true))))
        .await
        .expect_err("an unknown type is refused by admission");
    assert!(
        matches!(refused, CodingError::UnknownSubagentType { .. }),
        "{refused:?}"
    );
    assert_eq!(
        f.job.background.running(),
        0,
        "the cap place was given back"
    );
    f.job
        .task_run(call("explore", "helper-1", Some(json!(true))))
        .await
        .expect("the place is free again");
    provider.open.store(true, Ordering::Release);
    until("the helper to end", || f.job.background.running() == 0).await;
}

#[tokio::test]
async fn background_is_refused_where_no_result_can_come_back() {
    let provider = Gated::start();
    let (f, _) = job("background-no-surface", &provider, "", false).await;
    let refused = f
        .job
        .task_run(call("explore", "helper-1", Some(json!(true))))
        .await
        .expect_err("an undeliverable background call is refused");
    assert!(
        matches!(refused, CodingError::InvalidRequest),
        "{refused:?}"
    );
    assert_eq!(task_records(&f), 0);
    // `false` is the foreground call it always was.
    provider.open.store(true, Ordering::Release);
    let result = f
        .job
        .task_run(call("explore", "helper-1", Some(json!(false))))
        .await
        .unwrap();
    assert_eq!(result[0]["summary"], "helper-1 finished its piece");
}

#[tokio::test]
async fn a_finished_helper_queues_one_result_and_one_notice() {
    let provider = Gated::start();
    let (f, notes) = job("background-finish", &provider, "", true).await;
    f.job
        .task_run(call("explore", "helper-1", Some(json!(true))))
        .await
        .unwrap();
    provider.open.store(true, Ordering::Release);
    until("the result and its notice", || {
        !f.job.background.results().is_empty() && !notes.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(f.job.background.results().len(), 1);
    let mut messages = Vec::new();
    f.job.background.results().set_turn(2);
    f.job.background.results().deliver(&mut messages);
    let text = &messages[0].content;
    assert!(
        text.starts_with(
            "[background helper helper-1 \u{b7} explore \u{b7} done \u{b7} read at turn 2]\n"
        ),
        "{text}"
    );
    assert!(text.contains("helper-1 finished its piece"), "{text}");
    assert!(text.contains("\"authority\":\"none\""), "{text}");
    until("the session to settle", || f.job.background.running() == 0).await;
    assert_eq!(f.job.active_helpers().await, 0);
    let notes = notes.lock().unwrap();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].starts_with("helper-1 finished (explore, ")
            && notes[0].ends_with(") \u{2014} result will be sent with your next message"),
        "an idle parent: {}",
        notes[0]
    );
}

#[tokio::test]
async fn stopping_joins_the_helpers_and_drops_their_results_with_one_note() {
    let provider = Gated::start();
    let (f, notes) = job("background-stop", &provider, "", true).await;
    f.job
        .task_run(call("explore", "helper-1", Some(json!(true))))
        .await
        .unwrap();
    tokio::time::timeout(RUN, f.job.stop_background())
        .await
        .expect("stopping must not wait for the helper to finish");
    assert_eq!(f.job.background.running(), 0);
    assert!(
        f.job.background.results().is_empty(),
        "a stopped helper reports nothing"
    );
    assert_eq!(f.job.active_helpers().await, 0);
    let notes = notes.lock().unwrap();
    assert_eq!(notes.len(), 1, "one note: {notes:?}");
    assert_eq!(notes[0], "stopped 1 background helper");
}

#[tokio::test]
async fn a_helper_stopped_by_the_user_reports_no_result_and_says_who_stopped_it() {
    let provider = Gated::start();
    let (f, notes) = job("background-user-stop", &provider, "", true).await;
    f.job
        .task_run(call("explore", "helper-1", Some(json!(true))))
        .await
        .unwrap();
    let id = saya_types::AgentId::parse("helper-1").unwrap();
    assert!(f.job.stop_background_helper(&id));
    assert!(!f.job.stop_background_helper(&id), "already stopped");
    until("the helper to end", || f.job.background.running() == 0).await;
    assert!(
        f.job.background.results().is_empty(),
        "a stopped helper has no result"
    );
    until("the notice", || !notes.lock().unwrap().is_empty()).await;
    assert_eq!(
        *notes.lock().unwrap(),
        vec!["helper-1 stopped by user".to_owned()]
    );
    assert_eq!(f.job.active_helpers().await, 0);
}
