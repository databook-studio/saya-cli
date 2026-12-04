/// A provider whose stream delivers a delta, pauses for `gap`, then finishes,
/// and which reports `stall` as its configured stall window. A retry (second
/// request) answers at once, so a cut stream is visible as a second request.
struct SlowStreamProvider {
    stall: Duration,
    gap: Duration,
    requests: Arc<Mutex<Vec<ChatRequest>>>,
}
#[async_trait]
impl ChatProvider for SlowStreamProvider {
    fn name(&self) -> &str {
        "slow-stream"
    }
    fn stall_timeout(&self) -> Duration {
        self.stall
    }
    /// Longer than every pause here, so only the stall window can cut.
    fn request_timeout(&self) -> Duration {
        Duration::from_secs(900)
    }
    async fn complete(&self, _: ChatRequest) -> Result<ChatResponse, saya_agent::ProviderError> {
        unreachable!("the main loop drives the provider through stream")
    }
    async fn stream(
        &self,
        request: ChatRequest,
        _: CancellationToken,
    ) -> Result<ProviderStream, saya_agent::ProviderError> {
        let attempt = {
            let mut requests = self.requests.lock().unwrap();
            requests.push(request);
            requests.len() - 1
        };
        if attempt > 0 {
            return Ok(Box::pin(futures_util::stream::iter(vec![
                Ok(ProviderEvent::TextDelta("The answer is 42.".into())),
                Ok(ProviderEvent::Done),
            ])));
        }
        let gap = self.gap;
        let head = futures_util::stream::iter(vec![Ok(ProviderEvent::TextDelta("The an".into()))]);
        let late = futures_util::stream::once(async move {
            tokio::time::sleep(gap).await;
            Ok(ProviderEvent::TextDelta("swer is 42.".into()))
        });
        let tail = futures_util::stream::iter(vec![Ok(ProviderEvent::Done)]);
        Ok(Box::pin(head.chain(late).chain(tail)))
    }
}

/// How many requests the loop made for a stream with a 200 s pause under the
/// stated stall window. The clock is paused, so the pause elapses exactly.
async fn requests_for_a_pause(stall: Duration) -> usize {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let provider = SlowStreamProvider {
        stall,
        gap: Duration::from_secs(200),
        requests: requests.clone(),
    };
    let sink = RecordingSink {
        events: Arc::new(Mutex::new(Vec::new())),
    };
    let output = run_agent_with_sink(
        &provider,
        &MockTools {
            calls: Arc::new(Mutex::new(Vec::new())),
        },
        request(),
        definitions(),
        AgentLimits::default(),
        &AllowReadOnlyApproval,
        &sink,
        CancellationToken::new(),
    )
    .await
    .expect("the run completes");
    assert_eq!(output.answer, "The answer is 42.");
    let made = requests.lock().unwrap().len();
    made
}

/// A pause shorter than the configured stall window is not a stall: the same
/// stream is cut and retried under the two-minute default, and left alone
/// under a longer configured window.
#[tokio::test(start_paused = true)]
async fn a_slow_stream_within_the_configured_window_is_not_cut() {
    assert_eq!(
        requests_for_a_pause(Duration::from_secs(120)).await,
        2,
        "control: a 200 s pause outlasts the default 120 s window"
    );
    assert_eq!(
        requests_for_a_pause(Duration::from_secs(300)).await,
        1,
        "a 300 s window lets the same pause finish in one request"
    );
}
