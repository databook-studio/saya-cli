// The OpenAI Responses adapter over a loopback server: its request, its
// retry and redirect behaviour, and the stream clocks every streaming provider
// shares. Fixtures are hand-authored recorded shapes under tests/fixtures.

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/responses/",
            $name,
            ".sse"
        ))
    };
}

fn responses(base: String) -> saya_agent::OpenAiResponsesProvider {
    saya_agent::OpenAiResponsesProvider::new(
        ProviderSettings::new("gpt-5", Some(format!("{base}/v1")))
            .with_retry_delays(vec![Duration::ZERO]),
        Some("secret-sentinel"),
    )
    .unwrap()
}

#[tokio::test]
async fn responses_posts_a_stateless_body_to_the_responses_path_with_the_bearer_key() {
    let (base, requests, handle) = server(vec![Reply {
        status: 200,
        chunks: vec![fixture!("text_only")],
    }]);
    let response = responses(base).complete(request()).await.unwrap();
    handle.join().unwrap();
    assert_eq!(response.message.content, "Hello");
    let raw = requests.lock().unwrap()[0].clone();
    assert!(raw.starts_with("POST /v1/responses HTTP/1.1"), "{raw}");
    assert!(
        raw.contains("authorization: Bearer secret-sentinel"),
        "{raw}"
    );
    assert!(raw.contains("user-agent: saya-cli/"), "{raw}");
    let body: serde_json::Value =
        serde_json::from_str(raw.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(body["store"], false);
    assert_eq!(body["stream"], true);
    assert_eq!(body["tools"][0]["name"], "schema_discovery");
    assert!(body.get("previous_response_id").is_none());
}

#[tokio::test]
async fn responses_stream_carries_the_reasoning_signature_and_tool_calls() {
    let (base, _, handle) = server(vec![Reply {
        status: 200,
        chunks: vec![fixture!("reasoning_then_tool_call")],
    }]);
    let provider = responses(base);
    let mut stream = provider
        .stream(request(), CancellationToken::new())
        .await
        .unwrap();
    let mut events = Vec::new();
    while let Some(event) = stream.next().await {
        events.push(event.unwrap());
    }
    handle.join().unwrap();
    assert!(
        events.contains(&saya_agent::ProviderEvent::ReasoningSignature(
            r#"[{"i":"rs_test_1","e":"ENC_TEST_PLACEHOLDER"}]"#.into()
        ))
    );
    assert!(events.iter().any(|event| matches!(
        event,
        saya_agent::ProviderEvent::ToolCalls(calls) if calls[0].id == "call_test_1"
    )));
    assert_eq!(events.last(), Some(&saya_agent::ProviderEvent::Done));
}

#[tokio::test]
async fn responses_complete_returns_the_reasoning_summary_and_the_call() {
    let (base, _, handle) = server(vec![Reply {
        status: 200,
        chunks: vec![fixture!("reasoning_then_tool_call")],
    }]);
    let response = responses(base).complete(request()).await.unwrap();
    handle.join().unwrap();
    assert_eq!(response.message.tool_calls[0].name, "schema_discovery");
    assert_eq!(response.reasoning.as_deref(), Some("Check orders."));
}

#[tokio::test]
async fn responses_retries_a_429_before_the_first_event_and_not_after_a_partial_stream() {
    let (base, requests, handle) = server(vec![
        Reply {
            status: 429,
            chunks: vec![],
        },
        Reply {
            status: 200,
            chunks: vec![fixture!("text_only")],
        },
    ]);
    let response = responses(base).complete(request()).await.unwrap();
    handle.join().unwrap();
    assert_eq!(response.message.content, "Hello");
    assert_eq!(requests.lock().unwrap().len(), 2);

    let partial =
        "data: {\"type\":\"response.output_text.delta\",\"output_index\":0,\"delta\":\"x\"}\n\n";
    let (base, requests, handle) = server(vec![Reply {
        status: 200,
        chunks: vec![partial],
    }]);
    assert!(matches!(
        responses(base).complete(request()).await,
        Err(ProviderError::StreamEnded)
    ));
    handle.join().unwrap();
    assert_eq!(
        requests.lock().unwrap().len(),
        1,
        "a partial stream is never replayed"
    );
}

#[tokio::test]
async fn responses_errors_never_carry_the_key_or_the_provider_body() {
    let (base, _, handle) = server(vec![Reply {
        status: 401,
        chunks: vec!["secret-sentinel PROVIDER_ERROR_TEXT"],
    }]);
    let error = responses(base).complete(request()).await.unwrap_err();
    handle.join().unwrap();
    let text = error.to_string();
    assert!(
        !text.contains("secret-sentinel") && !text.contains("PROVIDER_ERROR_TEXT"),
        "{text}"
    );
    let (base, _, handle) = server(vec![Reply {
        status: 200,
        chunks: vec![fixture!("failed_error")],
    }]);
    let error = responses(base).complete(request()).await.unwrap_err();
    handle.join().unwrap();
    assert!(
        !error.to_string().contains("PROVIDER_ERROR_TEXT"),
        "{error}"
    );
}

#[tokio::test]
async fn responses_does_not_replay_the_post_to_a_cross_host_redirect() {
    let capture = redirect_capture("/v1/responses", fixture!("text_only"));
    let _ = responses(capture.origin_base.clone())
        .complete(request())
        .await;
    let (_, reached) = await_capture(capture);
    assert_eq!(reached.lock().unwrap().len(), 0);
}

#[tokio::test]
async fn responses_truncation_is_a_typed_error_carrying_the_partial_text() {
    let (base, _, handle) = server(vec![Reply {
        status: 200,
        chunks: vec![fixture!("incomplete_max_tokens")],
    }]);
    let error = responses(base).complete(request()).await.unwrap_err();
    handle.join().unwrap();
    assert!(
        matches!(&error, ProviderError::OutputTruncated { partial_text, .. } if partial_text == "part"),
        "{error:?}"
    );
}

#[tokio::test]
async fn responses_stream_cancellation_is_typed() {
    let (base, _, handle) = server(vec![Reply {
        status: 200,
        chunks: vec![fixture!("text_only")],
    }]);
    let provider = responses(base);
    let token = CancellationToken::new();
    let mut stream = provider.stream(request(), token.clone()).await.unwrap();
    token.cancel();
    assert!(matches!(
        stream.next().await.unwrap(),
        Err(ProviderError::Cancelled)
    ));
    handle.join().unwrap();
}

#[tokio::test]
async fn responses_stream_reports_stall_on_idle_timeout() {
    let (base, handle) = keep_open_server(
        "data: {\"type\":\"response.output_text.delta\",\"output_index\":0,\"delta\":\"hi\"}\n\n",
    );
    let provider = saya_agent::OpenAiResponsesProvider::new(
        ProviderSettings::new("gpt-5", Some(format!("{base}/v1")))
            .with_retry_delays(vec![Duration::ZERO])
            .with_idle_timeout(Duration::from_millis(120)),
        Some("k"),
    )
    .unwrap();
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
    assert!(stalled, "a silent stream surfaces as a stall");
    handle.join().unwrap();
}

/// Keep-alive comments and frames that carry no content do not reset the
/// progress window: only text, reasoning and argument deltas do.
#[tokio::test]
async fn responses_stall_clock_counts_only_content() {
    let (base, handle) = content_then_keepalive_server(
        "data: {\"type\":\"response.output_text.delta\",\"output_index\":0,\"delta\":\"a\"}\n\n",
        "data: {\"type\":\"response.in_progress\"}\n\n",
        Duration::from_millis(40),
        40,
    );
    let mut settings = ProviderSettings::new("gpt-5", Some(format!("{base}/v1")))
        .with_retry_delays(vec![Duration::ZERO])
        .with_idle_timeout(Duration::from_secs(5));
    settings.stall_timeout = Duration::from_millis(150);
    let provider = saya_agent::OpenAiResponsesProvider::new(settings, Some("k")).unwrap();
    let started = std::time::Instant::now();
    let mut stream = provider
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
    assert!(
        matches!(error, Some(ProviderError::StreamStalled)),
        "{error:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(3));
    handle.join().unwrap();
}
