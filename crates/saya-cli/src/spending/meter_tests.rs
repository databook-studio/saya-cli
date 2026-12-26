//! One provider's calls: what is checked, what is recorded, what is said.

use std::sync::atomic::Ordering;

use futures_util::StreamExt;
use saya_agent::{ChatMessage, ProviderEvent};

use super::*;
use crate::spending::notice::Trouble;
use crate::spending::test_support::{Answers, heard, resolved, scratch, spending, write};
use crate::spending::{LimitKind, PaidBy, SpendCall, Spending};
use saya_agent::SpendingStop;

const CONFIG: &str = "[ai]\nprovider = 'openai'\nmodel = 'gpt-4o'\n";

fn metered_by(spending: &Spending, by: PaidBy, answers: Answers) -> Box<dyn ChatProvider> {
    let ai = resolved(CONFIG).ai;
    spending
        .payer(by, SpendCall::Main)
        .meter(Box::new(answers), &ai)
}

fn chat(id: &str) -> PaidBy {
    PaidBy::Chat(id.to_owned())
}

fn request(model: &str) -> ChatRequest {
    ChatRequest::new(model, vec![ChatMessage::text("user", "a private question")])
}

fn stop(result: Result<ChatResponse, ProviderError>) -> SpendingStop {
    match result {
        Err(ProviderError::SpendingLimit(stop)) => *stop,
        other => panic!("expected the limit, got {other:?}"),
    }
}

fn limits(text: &str) -> String {
    format!("{CONFIG}[limits]\n{text}\n")
}

#[tokio::test]
async fn the_request_after_the_limit_is_not_sent_and_the_one_that_reached_it_was() {
    let root = scratch("reach");
    let spending = spending(&root, &limits("day_cost_usd = 1"));
    let answers = Answers::costing(600_000);
    let asked = Arc::clone(&answers.asked);
    let provider = metered_by(&spending, chat("a"), answers);
    provider.complete(request("gpt-4o")).await.expect("below");
    provider
        .complete(request("gpt-4o"))
        .await
        .expect("starts below, ends above");
    let stop = stop(provider.complete(request("gpt-4o")).await);
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    assert_eq!(stop.limit, "limits.day_cost_usd");
    assert_eq!(
        (stop.limit_micros, stop.spent_micros),
        (1_000_000, 1_200_000)
    );
    // Another chat, a job and a probe spend from the same day.
    for by in [chat("b"), PaidBy::Job("j".into()), PaidBy::Nobody] {
        let other = metered_by(&spending, by, Answers::costing(1));
        assert!(other.complete(request("gpt-4o")).await.is_err());
    }
}

#[tokio::test]
async fn a_chat_limit_holds_for_its_chat_only_and_never_for_a_job() {
    let root = scratch("chat");
    let spending = spending(&root, &limits("session_cost_usd = 1"));
    let first = metered_by(&spending, chat("a"), Answers::costing(1_000_000));
    first.complete(request("gpt-4o")).await.unwrap();
    assert_eq!(
        stop(first.complete(request("gpt-4o")).await).limit,
        "limits.session_cost_usd"
    );
    let other = metered_by(&spending, chat("b"), Answers::costing(1));
    other.complete(request("gpt-4o")).await.unwrap();
    let job = metered_by(&spending, PaidBy::Job("a".into()), Answers::costing(1));
    job.complete(request("gpt-4o")).await.unwrap();
    // The person gives this chat more, for this run of the program.
    spending.set_chat_limit("a", 5_000_000);
    first.complete(request("gpt-4o")).await.unwrap();
}

#[tokio::test]
async fn a_limit_raised_in_the_file_lets_the_work_go_on() {
    let root = scratch("raise");
    let spending = spending(&root, &limits("month_cost_usd = 1"));
    let provider = metered_by(&spending, chat("a"), Answers::costing(1_000_000));
    provider.complete(request("gpt-4o")).await.unwrap();
    assert!(provider.complete(request("gpt-4o")).await.is_err());
    // A half-saved file changes nothing.
    std::fs::write(root.join("spending.toml"), "[limits\n").unwrap();
    assert!(provider.complete(request("gpt-4o")).await.is_err());
    write(&root, &limits("month_cost_usd = 10"));
    provider.complete(request("gpt-4o")).await.unwrap();
}

#[tokio::test]
async fn at_eighty_percent_it_is_said_once_for_each_limit() {
    let root = scratch("near");
    let spending = spending(&root, &limits("day_cost_usd = 1"));
    let heard = heard(&spending, "a");
    let provider = metered_by(&spending, chat("a"), Answers::costing(400_000));
    provider.complete(request("gpt-4o")).await.unwrap();
    assert!(heard.lock().unwrap().is_empty());
    provider.complete(request("gpt-4o")).await.unwrap();
    provider.complete(request("gpt-4o")).await.unwrap();
    let said = heard.lock().unwrap().clone();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        matches!(&said[0], SpendingNotice::Near(near)
            if near.kind == LimitKind::Day && near.spent == 800_000 && !near.estimated),
        "{said:?}"
    );
}

#[tokio::test]
async fn an_estimate_counts_toward_a_limit_and_is_called_one() {
    let root = scratch("estimate");
    let spending = spending(&root, &limits("day_cost_usd = 2"));
    let usage = TokenUsage::new(1_000_000, 0);
    let provider = metered_by(&spending, chat("a"), Answers::new(vec![Ok(Some(usage))]));
    provider.complete(request("gpt-4o")).await.unwrap();
    let stop = stop(provider.complete(request("gpt-4o")).await);
    assert_eq!(stop.spent_micros, 2_500_000);
    assert!(
        stop.message.contains("partly an estimate"),
        "{}",
        stop.message
    );
}

#[tokio::test]
async fn a_model_without_a_price_stops_nothing_and_says_that_the_limit_cannot_work() {
    let root = scratch("unpriced");
    let spending = spending(&root, &limits("day_cost_usd = 0.01"));
    let heard = heard(&spending, "a");
    let usage = TokenUsage::new(1_000_000, 0);
    let provider = metered_by(&spending, chat("a"), Answers::new(vec![Ok(Some(usage))]));
    for _ in 0..3 {
        provider.complete(request("a-new-model")).await.unwrap();
    }
    let said = heard.lock().unwrap().clone();
    assert!(
        matches!(said.as_slice(), [SpendingNotice::Unpriced { model, reported: true, .. }]
            if model == "a-new-model"),
        "{said:?}"
    );
    let report = spending.report(Some("a")).unwrap();
    assert_eq!(report.today.unknown_calls, 3);
    assert_eq!(report.unpriced[0].model, "a-new-model");
    assert_eq!(report.today.micros(), 0);
    // With a price for it the next call counts.
    let priced = format!(
        "{}[ai.prices.a-new-model]\ninput_per_mtok = 1\noutput_per_mtok = 1\n",
        limits("day_cost_usd = 0.01")
    );
    write(&root, &priced);
    provider.complete(request("a-new-model")).await.unwrap();
    assert!(provider.complete(request("a-new-model")).await.is_err());
}

#[tokio::test]
async fn a_call_that_reports_no_usage_is_recorded_as_unknown() {
    let root = scratch("silent");
    let spending = spending(&root, &limits("day_cost_usd = 1"));
    let heard = heard(&spending, "a");
    let provider = metered_by(&spending, chat("a"), Answers::new(vec![Ok(None)]));
    provider.complete(request("gpt-4o")).await.unwrap();
    let report = spending.report(Some("a")).unwrap();
    assert_eq!((report.today.calls, report.today.unknown_calls), (1, 1));
    assert!(matches!(
        heard.lock().unwrap().as_slice(),
        [SpendingNotice::Unpriced {
            reported: false,
            ..
        }]
    ));
}

#[tokio::test]
async fn a_refused_request_costs_nothing_and_a_broken_answer_is_estimated() {
    let root = scratch("failed");
    let spending = spending(&root, CONFIG);
    let failures = [
        ProviderError::Request("HTTP 401: no".into()),
        ProviderError::Unavailable("HTTP 503: busy".into()),
        ProviderError::Unavailable("could not reach the provider".into()),
        ProviderError::Configuration("no key".into()),
        ProviderError::InvalidResponse,
    ];
    let script = failures.into_iter().map(Err).collect();
    let provider = metered_by(&spending, chat("a"), Answers::new(script));
    for _ in 0..5 {
        assert!(provider.complete(request("gpt-4o")).await.is_err());
    }
    let report = spending.report(Some("a")).unwrap();
    assert_eq!((report.today.calls, report.today.unknown_calls), (1, 0));
    assert!(report.today.estimated_micros > 0);
}

#[tokio::test]
async fn a_stream_is_counted_before_its_end_is_handed_on() {
    let root = scratch("stream");
    let spending = spending(&root, CONFIG);
    let provider = metered_by(&spending, chat("a"), Answers::costing(7));
    let token = CancellationToken::new();
    let mut stream = provider.stream(request("gpt-4o"), token).await.unwrap();
    while let Some(event) = stream.next().await {
        if event.unwrap() == ProviderEvent::Done {
            break;
        }
    }
    let report = spending.report(Some("a")).unwrap();
    assert_eq!((report.today.calls, report.today.micros()), (1, 7));
}

#[tokio::test]
async fn a_model_on_this_computer_is_free_and_no_limit_stops_it() {
    let root = scratch("local");
    let spending = spending(&root, &limits("day_cost_usd = 1"));
    let paid = metered_by(&spending, chat("a"), Answers::costing(2_000_000));
    paid.complete(request("gpt-4o")).await.unwrap();
    let ai = resolved("[ai]\nprovider = 'ollama'\nmodel = 'small'\n").ai;
    let usage = Ok(Some(TokenUsage::new(100, 100)));
    let local = spending
        .payer(chat("a"), SpendCall::Main)
        .meter(Box::new(Answers::new(vec![usage])), &ai);
    local.complete(request("small")).await.unwrap();
    let report = spending.report(Some("a")).unwrap();
    assert_eq!(report.today.micros(), 2_000_000);
    assert_eq!(report.today.unknown_calls, 0);
}

#[tokio::test]
async fn an_unsaved_record_is_said_and_the_limit_still_stops() {
    let root = scratch("full-disk");
    std::fs::create_dir(root.join("spending.sqlite3")).unwrap();
    let spending = spending(&root, &limits("day_cost_usd = 1"));
    let heard = heard(&spending, "a");
    let provider = metered_by(&spending, chat("a"), Answers::costing(1_000_000));
    provider.complete(request("gpt-4o")).await.unwrap();
    assert!(provider.complete(request("gpt-4o")).await.is_err());
    let said = heard.lock().unwrap().clone();
    assert!(
        said.contains(&SpendingNotice::Trouble(Trouble::Unsaved)),
        "{said:?}"
    );
}

#[tokio::test]
async fn nothing_that_was_said_is_in_the_record() {
    let root = scratch("private");
    let spending = spending(&root, CONFIG);
    let provider = metered_by(&spending, chat("a"), Answers::costing(7));
    provider.complete(request("gpt-4o")).await.unwrap();
    crate::spending::settle();
    for file in std::fs::read_dir(&root).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|kind| kind == "toml") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("private question"), "{}", path.display());
        assert!(!text.contains("answer"), "{}", path.display());
    }
}

/// Whatever a provider, a model or a person is called, the call is saved.
#[tokio::test]
async fn no_call_the_meter_can_make_is_refused_by_the_record() {
    let root = scratch("odd-names");
    let spending = spending(&root, CONFIG);
    let long = "\u{1f980}".repeat(5_000);
    let models = [
        "",
        " ",
        "a\0b",
        "a\nb",
        "'; DROP TABLE spending; --",
        "\"[%_",
        &long,
    ];
    let usages = [
        None,
        Some(TokenUsage::default()),
        Some(TokenUsage::new(u64::MAX, u64::MAX).with_cost_micros(Some(u64::MAX))),
        Some(TokenUsage::new(1, 1).with_cached_input(Some(u64::MAX))),
        Some(TokenUsage::new(1, 1).with_cost_micros(Some(0))),
    ];
    let mut calls = 0;
    for by in [chat(""), chat("a\0'b"), chat(&long), PaidBy::Nobody] {
        let script = usages.into_iter().map(Ok).collect();
        let provider = metered_by(&spending, by, Answers::new(script));
        for model in models {
            provider.complete(request(model)).await.unwrap();
            calls += 1;
        }
    }
    let report = spending.report(None).unwrap();
    assert_eq!(report.trouble, None, "nothing is left unsaved");
    assert_eq!(report.today.calls, calls);
}

/// With no limit set there is nothing to stop, and it is still said that the
/// call was not written down.
#[tokio::test]
async fn a_record_that_cannot_take_the_call_is_said_without_a_limit_too() {
    let root = scratch("no-limit-unsaved");
    std::fs::create_dir(root.join("spending.sqlite3")).unwrap();
    let spending = spending(&root, CONFIG);
    let heard = heard(&spending, "a");
    let provider = metered_by(&spending, chat("a"), Answers::costing(1));
    provider.complete(request("gpt-4o")).await.unwrap();
    provider.complete(request("gpt-4o")).await.unwrap();
    assert_eq!(
        *heard.lock().unwrap(),
        [SpendingNotice::Trouble(Trouble::Unsaved)]
    );
}

/// Two versions share the file. The older one refuses the newer file: it says
/// so before the first request, and its limit still stops what it spends.
#[tokio::test]
async fn a_newer_record_is_said_and_the_limit_counts_what_this_program_spends() {
    let root = scratch("two-versions");
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(root.join("spending.sqlite3"))
        .create_if_missing(true);
    let newer = sqlx::SqlitePool::connect_with(options).await.unwrap();
    sqlx::query("PRAGMA user_version = 99")
        .execute(&newer)
        .await
        .unwrap();
    newer.close().await;
    let spending = spending(&root, &limits("day_cost_usd = 1"));
    let heard = heard(&spending, "a");
    let failing = Answers::new(vec![Err(ProviderError::Request("HTTP 401: no".into()))]);
    let first = metered_by(&spending, chat("a"), failing);
    assert!(first.complete(request("gpt-4o")).await.is_err());
    assert_eq!(
        *heard.lock().unwrap(),
        [SpendingNotice::Trouble(Trouble::Newer)]
    );
    let provider = metered_by(&spending, chat("a"), Answers::costing(1_000_000));
    provider.complete(request("gpt-4o")).await.unwrap();
    assert!(provider.complete(request("gpt-4o")).await.is_err());
    let report = spending.report(Some("a")).unwrap();
    assert_eq!(report.trouble, Some(Trouble::Newer));
}
