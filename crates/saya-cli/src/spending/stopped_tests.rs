//! An answer that is stopped or cut before its end: what it is taken to have
//! cost, and what is said of it.

use futures_util::StreamExt;
use saya_agent::{ChatMessage, ProviderEvent, ProviderStream};
use tokio::sync::Notify;

use super::*;
use crate::spending::report::SpendingReport;
use crate::spending::test_support::{heard, resolved, scratch, spending};
use crate::spending::{PaidBy, SpendCall, Spending};

/// One US dollar for each input token and two for each output token.
const PRICED: &str = "[ai]\nprovider = 'openai'\nmodel = 'mine'\n[limits]\nday_cost_usd = 1000000\n\
                      [ai.prices.mine]\ninput_per_mtok = 1000000\noutput_per_mtok = 2000000\n";
const DOLLAR: u64 = 1_000_000;

/// Hands on its events and then says nothing more. Tells when it was asked for a
/// whole answer.
struct Hangs(Vec<Result<ProviderEvent, ProviderError>>, Arc<Notify>);

#[async_trait]
impl ChatProvider for Hangs {
    fn name(&self) -> &str {
        "hangs"
    }
    async fn complete(&self, _request: ChatRequest) -> Result<ChatResponse, ProviderError> {
        self.1.notify_one();
        std::future::pending().await
    }
    async fn stream(
        &self,
        _request: ChatRequest,
        _cancellation: CancellationToken,
    ) -> Result<ProviderStream, ProviderError> {
        let told = futures_util::stream::iter(self.0.clone());
        Ok(Box::pin(told.chain(futures_util::stream::pending())))
    }
}

fn text(bytes: usize) -> Result<ProviderEvent, ProviderError> {
    Ok(ProviderEvent::TextDelta("x".repeat(bytes)))
}

fn request(model: &str) -> ChatRequest {
    ChatRequest::new(model, vec![ChatMessage::text("user", "y".repeat(3_500))])
}

fn metered_by(spending: &Spending, events: Vec<Result<ProviderEvent, ProviderError>>) -> Metered {
    metered(spending, Hangs(events, Arc::default()))
}

fn metered(spending: &Spending, provider: Hangs) -> Metered {
    let payer = spending.payer(PaidBy::Chat("a".into()), SpendCall::Main);
    Metered::new(Box::new(provider), payer, &resolved(PRICED).ai)
}

/// Takes every event that comes and then goes away.
async fn stopped(
    spending: &Spending,
    model: &str,
    events: Vec<Result<ProviderEvent, ProviderError>>,
) {
    let count = events.len();
    let provider = metered_by(spending, events);
    let token = CancellationToken::new();
    let mut stream = provider.stream(request(model), token).await.unwrap();
    for _ in 0..count {
        stream.next().await;
    }
}

fn report(spending: &Spending) -> SpendingReport {
    spending.report(Some("a")).unwrap()
}

/// The request alone, of 3,500 bytes and a little around them.
fn is_the_input(micros: u64) -> bool {
    (1_000 * DOLLAR..1_050 * DOLLAR).contains(&micros)
}

#[tokio::test]
async fn a_stopped_answer_counts_its_request_and_the_text_that_came() {
    let root = scratch("stopped");
    let spending = spending(&root, PRICED);
    stopped(&spending, "mine", Vec::new()).await;
    let first = report(&spending).today;
    assert!(is_the_input(first.estimated_micros), "{first:?}");
    assert_eq!(
        (first.calls, first.unknown_calls, first.reported_micros),
        (1, 0, 0)
    );

    // Reasoning is paid for whether it is shown or not.
    let reasoning = Ok(ProviderEvent::ReasoningDelta("z".repeat(350)));
    stopped(&spending, "mine", vec![reasoning, text(350)]).await;
    let both = report(&spending).today.estimated_micros;
    assert_eq!(both - 2 * first.estimated_micros, 400 * DOLLAR);
}

#[tokio::test]
async fn what_was_reported_before_the_stop_stands_and_only_later_text_is_added() {
    let root = scratch("reported");
    let spending = spending(&root, PRICED);
    // As a provider that states the input first and the output at the end.
    let begun = Ok(ProviderEvent::Usage(TokenUsage::new(10, 1)));
    stopped(&spending, "mine", vec![text(700), begun, text(35)]).await;
    let sum = report(&spending).today;
    assert_eq!(sum.estimated_micros, (10 + 2 * (1 + 10)) * DOLLAR);
    // A stated cost is the cost.
    let usage = TokenUsage::new(10, 1).with_cost_micros(Some(7));
    stopped(
        &spending,
        "mine",
        vec![Ok(ProviderEvent::Usage(usage)), text(35)],
    )
    .await;
    assert_eq!(report(&spending).today.reported_micros, 7);
}

#[tokio::test]
async fn a_cut_answer_counts_as_a_stopped_one() {
    let root = scratch("cut");
    let spending = spending(&root, PRICED);
    stopped(
        &spending,
        "mine",
        vec![text(35), Err(ProviderError::StreamEnded)],
    )
    .await;
    let one = report(&spending).today.estimated_micros;
    assert!(is_the_input(one - 20 * DOLLAR), "{one}");
    // What had arrived without being handed on is known to the error.
    let error = ProviderError::StreamCut {
        elapsed_secs: 1,
        estimated_tokens: 100,
    };
    stopped(&spending, "mine", vec![Err(error)]).await;
    let two = report(&spending).today.estimated_micros - one;
    assert!(is_the_input(two - 200 * DOLLAR), "{two}");
}

/// Without a price no estimate can be made, and it is said at once: nobody is
/// waiting for the answer that would have said it.
#[tokio::test]
async fn a_stopped_answer_without_a_price_is_unknown_and_said() {
    let root = scratch("stopped-unpriced");
    let spending = spending(&root, PRICED);
    let heard = heard(&spending, "a");
    stopped(&spending, "a-new-model", vec![text(35)]).await;
    let sum = report(&spending).today;
    assert_eq!((sum.calls, sum.unknown_calls, sum.micros()), (1, 1, 0));
    let said = heard.lock().unwrap().clone();
    assert!(
        matches!(said.as_slice(), [SpendingNotice::Unpriced { model, reported: true, .. }]
            if model == "a-new-model"),
        "{said:?}"
    );
}

#[tokio::test]
async fn a_stopped_whole_answer_counts_and_one_that_never_left_does_not() {
    let root = scratch("before");
    let spending = spending(&root, PRICED);
    let asked = Arc::new(Notify::new());
    let provider = metered(&spending, Hangs(Vec::new(), Arc::clone(&asked)));
    // Dropped while it waits for the answer.
    tokio::select! {
        _ = provider.complete(request("mine")) => panic!("it never answers"),
        () = asked.notified() => {}
    }
    assert!(is_the_input(report(&spending).today.estimated_micros));
    // Cancelled before it was sent.
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let refused = provider.stream(request("mine"), cancelled).await;
    assert!(matches!(refused, Err(ProviderError::Cancelled)));
    // Prepared, and stopped before the send was started.
    for sent in [false, true] {
        let flag = Arc::new(AtomicBool::new(sent));
        drop(provider.open(&request("mine"), Arc::clone(&flag)));
        let call = provider.open(&request("mine"), flag);
        call.failed(ProviderError::Cancelled, may_have_cost).await;
        let calls = report(&spending).today.calls;
        assert_eq!(calls, if sent { 3 } else { 1 });
    }
}

#[test]
fn everything_that_is_sent_is_in_the_input() {
    let one = |message: ChatMessage| {
        crate::spending::estimate::input_tokens(&ChatRequest::new("m", vec![message]))
    };
    let plain = one(ChatMessage::text("user", "hi"));
    assert!(plain > 0);
    let mut pictured = ChatMessage::text("user", "hi");
    pictured.images = vec![saya_agent::ImageBlock {
        media_type: "image/png".into(),
        data_base64: "A".repeat(4_000_000),
    }];
    // A picture counts as one, not as the letters it is sent in.
    assert_eq!(one(pictured) - plain, 1_600);
    let mut reasoned = ChatMessage::text("assistant", "hi");
    reasoned.reasoning = Some("z".repeat(7_000));
    assert!(one(reasoned) - plain >= 2_000);
}
