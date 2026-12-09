/// A Bedrock provider with a bearer key, for the contract lists.
fn bedrock_with(settings: ProviderSettings) -> saya_agent::BedrockProvider {
    let auth = saya_agent::BedrockAuth::bearer("k").unwrap();
    saya_agent::BedrockProvider::new(settings, "us-east-1", auth).unwrap()
}

fn bedrock_provider(settings: ProviderSettings) -> saya_agent::BedrockProvider {
    let auth = saya_agent::BedrockAuth::keys("AKIDEXAMPLE", "secret-sentinel", None).unwrap();
    saya_agent::BedrockProvider::new(settings, "us-east-1", auth).unwrap()
}

fn bedrock_text_frame(text: &str) -> Vec<u8> {
    let json = serde_json::json!({"contentBlockIndex": 0, "delta": {"text": text}});
    bedrock_frames::event("contentBlockDelta", &json.to_string())
}

/// Answers 200 with `body` and then keeps the connection open, so the client
/// waits for a terminator that never comes.
fn bedrock_keep_open(body: Vec<u8>) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = read_request(&mut stream);
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/vnd.amazon.eventstream\r\nConnection: keep-alive\r\n\r\n",
            body.len() + 1
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&body);
        let _ = stream.flush();
        thread::sleep(Duration::from_millis(250));
    });
    (base, handle)
}

#[tokio::test]
async fn bedrock_applies_the_establishment_deadline() {
    let (base, handle) = silent_server();
    let error = bedrock_provider(
        ProviderSettings::new("m", Some(base))
            .with_retry_delays(Vec::new())
            .with_timeout(Duration::from_millis(20)),
    )
    .complete(request())
    .await
    .unwrap_err();
    handle.join().unwrap();
    assert!(error.to_string().contains("timed out"), "{error}");
}

#[tokio::test]
async fn bedrock_cuts_at_the_request_deadline_with_the_text_so_far() {
    let (base, handle) = bedrock_keep_open(bedrock_text_frame("partial answer"));
    let error = bedrock_provider(
        ProviderSettings::new("m", Some(base))
            .with_retry_delays(Vec::new())
            .with_idle_timeout(Duration::from_secs(5))
            .with_request_timeout(Duration::from_millis(80)),
    )
    .complete(request())
    .await
    .unwrap_err();
    handle.join().unwrap();
    assert!(
        matches!(error, ProviderError::StreamCut { estimated_tokens, .. } if estimated_tokens > 0),
        "a Bedrock stream is cut at the deadline: {error:?}"
    );
}

#[tokio::test]
async fn bedrock_reports_a_stall_on_the_idle_timeout() {
    let (base, handle) = bedrock_keep_open(bedrock_frames::event("messageStart", "{}"));
    let provider = bedrock_provider(
        ProviderSettings::new("m", Some(base))
            .with_retry_delays(Vec::new())
            .with_idle_timeout(Duration::from_millis(120)),
    );
    let started = std::time::Instant::now();
    let mut stream = provider
        .stream(request(), CancellationToken::new())
        .await
        .unwrap();
    let mut stalled = false;
    while let Some(event) = stream.next().await {
        if let Err(error) = event {
            stalled = format!("{error:?}").contains("stalled");
            break;
        }
    }
    assert!(stalled, "a silent stream surfaces as a stall error");
    assert!(started.elapsed() < Duration::from_secs(5));
    handle.join().unwrap();
}

/// Writes `frames` `repeats` times, pausing `interval` after each frame, so
/// the client sees steady chunks rather than a gap.
fn bedrock_paced(
    frames: Vec<Vec<u8>>,
    interval: Duration,
    repeats: usize,
) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let length: usize = frames.iter().map(Vec::len).sum::<usize>() * repeats;
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = read_request(&mut stream);
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nContent-Type: application/vnd.amazon.eventstream\r\nConnection: keep-alive\r\n\r\n"
        );
        let _ = stream.write_all(head.as_bytes());
        for _ in 0..repeats {
            for frame in &frames {
                if stream.write_all(frame).is_err() {
                    return;
                }
                let _ = stream.flush();
                thread::sleep(interval);
            }
        }
    });
    (base, handle)
}

fn bedrock_stalling(base: String, stall: Duration) -> saya_agent::BedrockProvider {
    let mut settings = ProviderSettings::new("test-model", Some(base))
        .with_retry_delays(Vec::new())
        .with_idle_timeout(Duration::from_secs(5));
    settings.stall_timeout = stall;
    bedrock_provider(settings)
}

/// A block-stop frame is framing, not model progress: a stream that sends
/// nothing else is aborted as stalled even though chunks keep arriving.
#[tokio::test]
async fn bedrock_stall_timer_counts_only_content() {
    let ticks = vec![bedrock_frames::event("contentBlockStop", r#"{"contentBlockIndex":0}"#)];
    let (base, handle) = bedrock_paced(ticks, Duration::from_millis(40), 12);
    let mut stream = bedrock_stalling(base, Duration::from_millis(150))
        .stream(request(), CancellationToken::new())
        .await
        .unwrap();
    let mut error = None;
    while let Some(event) = stream.next().await {
        if let Err(failure) = event {
            error = Some(failure);
            break;
        }
    }
    assert_eq!(error, Some(ProviderError::StreamStalled));
    handle.join().unwrap();
}

/// Slow but steady reasoning deltas keep the request alive past the stall
/// window, because each delta is progress.
#[tokio::test]
async fn bedrock_keeps_a_slow_steady_reasoning_stream_alive() {
    let reasoning = |text: &str| {
        let json = serde_json::json!({"contentBlockIndex": 0,
            "delta": {"reasoningContent": {"text": text}}});
        bedrock_frames::event("contentBlockDelta", &json.to_string())
    };
    // Each gap (100 ms) is a tenth of the stall window (1 s), so a loaded
    // runner cannot fake a stall, while the whole stream (~1.4 s) still
    // outlasts the window.
    let mut frames: Vec<Vec<u8>> = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"]
        .map(reasoning)
        .to_vec();
    frames.push(bedrock_text_frame("answer"));
    frames.push(bedrock_frames::event("messageStop", r#"{"stopReason":"end_turn"}"#));
    let (base, handle) = bedrock_paced(frames.clone(), Duration::from_millis(100), 1);
    let mut stream = bedrock_stalling(base, Duration::from_secs(1))
        .stream(request(), CancellationToken::new())
        .await
        .unwrap();
    let mut done = false;
    while let Some(event) = stream.next().await {
        match event {
            Ok(ProviderEvent::Done) => done = true,
            Ok(_) => {}
            Err(error) => panic!("a steady stream must not stall: {error:?}"),
        }
    }
    assert!(done);
    handle.join().unwrap();
}

#[tokio::test]
async fn bedrock_does_not_replay_the_post_to_a_cross_host_redirect() {
    let capture = redirect_capture("/model/test-model/converse-stream", "");
    let provider = bedrock_provider(
        ProviderSettings::new("test-model", Some(capture.origin_base.clone()))
            .with_retry_delays(vec![Duration::ZERO]),
    );
    let _ = provider.complete(request()).await;
    let (_, reached) = await_capture(capture);
    assert_eq!(
        reached.lock().unwrap().len(),
        0,
        "a cross-host 307 must not replay the prompt body and credential headers"
    );
}
