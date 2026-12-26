//! A writing helper spends for whoever its session's run spends for, stops at
//! the same limit, and leaves what it made in its checkout.
#![cfg(unix)]

use super::background_writer_fixture::{Written, call, job, until};
use super::parent_turn_provider::{Reply, Scripted};
use crate::spending::{PaidBy, SpendCall};

#[tokio::test]
async fn a_writer_stops_at_the_limit_of_its_chat_and_its_file_stays() {
    let provider = Scripted::start_with_script(vec![
        Reply::Write {
            path: "made.txt",
            content: "from the helper\n",
        },
        Reply::Text("never asked for"),
    ]);
    let f = job("writer-limit", &provider, "").await;
    f.job
        .application()
        .set_paid_by(PaidBy::Chat("writer-limit-chat".into()));
    // Used up while the writer's first request is in flight.
    provider.hold_first();
    f.job
        .task_run(call("general", "helper-1", true))
        .await
        .expect("the writer starts");
    until("the first request", || provider.arrived() == 1).await;
    let spending = &f.job.runtime_config().spending;
    spending.set_chat_limit("writer-limit-chat", 1);
    let other = f.job.payer(SpendCall::Main);
    let paid = other.meter(
        Box::new(crate::spending::test_support::Answers::costing(5)),
        &f.job.runtime_config().resolved.ai,
    );
    let ask = saya_agent::ChatRequest::new("m", Vec::new());
    paid.complete(ask).await.expect("below the limit until now");
    provider.release();
    until("the writer to end", || f.job.background_running() == 0).await;

    assert_eq!(provider.arrived(), 1, "its next request is not sent");
    let done = Written::of(&f);
    assert_eq!(done.paths, ["made.txt"]);
    assert!(done.checkout.join("made.txt").is_file());
    assert!(done.message.contains("cost"), "{}", done.message);
    let report = spending.report(Some("writer-limit-chat")).unwrap();
    let chat = report.chat.unwrap();
    assert_eq!(chat.calls, 2, "the writer's call is the chat's");
}
