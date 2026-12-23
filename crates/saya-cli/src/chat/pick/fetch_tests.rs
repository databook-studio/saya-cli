//! The model listing against a fake loopback endpoint: the two wire shapes,
//! and every way the answer can be refused.

use std::time::Duration;

use saya_config::AiProvider;

use super::fake_endpoint::{json, serve};
use super::{DISPLAY_ENTRIES, FetchSpec, Listing, MAX_ENTRIES, fetch_models};

fn spec(protocol: AiProvider, base: String) -> FetchSpec {
    FetchSpec {
        protocol,
        base_url: Some(base),
        key: Some("sk-test".into()),
        timeout: Duration::from_secs(5),
    }
}

fn failure(listing: Listing) -> String {
    match listing {
        Listing::Failed(reason) => reason,
        other => panic!("expected a failure, got {other:?}"),
    }
}

#[tokio::test]
async fn an_openai_compatible_listing_is_read_from_models_with_the_key() {
    let (base, server) = serve(json("200 OK", r#"{"data":[{"id":"a"},{"id":"b"}]}"#), false);
    let listing = fetch_models(&spec(AiProvider::OpenaiCompatible, base)).await;
    assert_eq!(listing, Listing::Listed(vec!["a".into(), "b".into()]));
    let head = server.join().unwrap();
    assert!(head.starts_with("get /v1/models "), "{head}");
    assert!(head.contains("authorization: bearer sk-test"), "{head}");
}

#[tokio::test]
async fn an_ollama_listing_is_read_from_api_tags() {
    let body = r#"{"models":[{"name":"llama3.1:8b"},{"name":"qwen3"}]}"#;
    let (base, server) = serve(json("200 OK", body), false);
    let base = base.trim_end_matches("/v1").to_owned();
    let listing = fetch_models(&spec(AiProvider::Ollama, base)).await;
    assert_eq!(
        listing,
        Listing::Listed(vec!["llama3.1:8b".into(), "qwen3".into()])
    );
    assert!(server.join().unwrap().starts_with("get /api/tags "));
}

#[tokio::test]
async fn a_listing_past_the_old_display_size_is_kept_up_to_the_cap_and_cut_there() {
    let entries: Vec<String> = (0..MAX_ENTRIES * 3)
        .map(|n| format!(r#"{{"id":"m{n}"}}"#))
        .collect();
    let body = format!(r#"{{"data":[{}]}}"#, entries.join(","));
    let (base, _server) = serve(json("200 OK", &body), false);
    let Listing::Listed(ids) = fetch_models(&spec(AiProvider::Openai, base)).await else {
        panic!("a long listing is still a listing");
    };
    assert!(
        ids.len() > DISPLAY_ENTRIES,
        "the fetch holds more than is shown"
    );
    assert_eq!(ids.len(), MAX_ENTRIES);
    assert_eq!(ids[0].id, "m0");
}

#[tokio::test]
async fn an_oversize_body_is_refused() {
    let entries: Vec<String> = (0..30_000)
        .map(|n| format!(r#"{{"id":"m{n}-{}"}}"#, "x".repeat(100)))
        .collect();
    let body = format!(r#"{{"data":[{}]}}"#, entries.join(","));
    assert!(body.len() > 2_200_000);
    let (base, _server) = serve(json("200 OK", &body), false);
    let reason = failure(fetch_models(&spec(AiProvider::Openai, base)).await);
    assert!(reason.contains("too large"), "{reason}");
}

#[tokio::test]
async fn a_slow_endpoint_times_out() {
    let (base, _server) = serve(Vec::new(), true);
    let mut slow = spec(AiProvider::Openai, base);
    slow.timeout = Duration::from_millis(150);
    let reason = failure(fetch_models(&slow).await);
    assert!(reason.contains("timed out"), "{reason}");
}

#[tokio::test]
async fn an_http_error_is_a_failure_that_names_the_status_and_never_the_key() {
    let (base, _server) = serve(
        json("401 Unauthorized", r#"{"error":"sk-test bad"}"#),
        false,
    );
    let reason = failure(fetch_models(&spec(AiProvider::Openai, base)).await);
    assert_eq!(reason, "HTTP 401");
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let reply = b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:9/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec();
    let (base, _server) = serve(reply, false);
    let reason = failure(fetch_models(&spec(AiProvider::Openai, base)).await);
    assert_eq!(reason, "HTTP 302");
}

#[tokio::test]
async fn a_body_of_the_wrong_shape_is_a_failure() {
    let (base, _server) = serve(json("200 OK", r#"{"nope":1}"#), false);
    let reason = failure(fetch_models(&spec(AiProvider::Openai, base)).await);
    assert!(reason.contains("unexpected"), "{reason}");
}

#[tokio::test]
async fn protocols_without_a_listing_send_nothing() {
    for protocol in [AiProvider::Anthropic, AiProvider::Gemini] {
        let listing = fetch_models(&FetchSpec {
            protocol,
            base_url: Some("http://127.0.0.1:9/v1".into()),
            key: None,
            timeout: Duration::from_millis(100),
        })
        .await;
        assert_eq!(listing, Listing::Unsupported);
    }
}

#[tokio::test]
async fn a_refused_preset_listing_leaves_only_that_presets_models_and_the_reason() {
    let (base, _server) = serve(json("401 Unauthorized", r#"{"error":"no key"}"#), false);
    let listing = fetch_models(&spec(AiProvider::OpenaiCompatible, base)).await;
    let list = super::list::models(
        &super::list::ModelSource {
            protocol: AiProvider::OpenaiCompatible,
            preset: Some("groq"),
            current: "llama-3.3-70b-versatile".into(),
        },
        listing,
    );
    let names: Vec<&str> = list.entries.iter().map(|e| e.value.as_str()).collect();
    assert_eq!(names, vec!["llama-3.3-70b-versatile"]);
    assert!(list.note.expect("the reason").contains("HTTP 401"));
}

fn windows(listing: Listing) -> Vec<(String, Option<u64>)> {
    match listing {
        Listing::Listed(models) => models
            .into_iter()
            .map(|model| (model.id, model.context_window_tokens))
            .collect(),
        other => panic!("expected a listing, got {other:?}"),
    }
}

#[tokio::test]
async fn a_listed_context_length_is_carried_with_its_model() {
    let body = r#"{"data":[
        {"id":"vendor/a","context_length":200000},
        {"id":"vendor/b","context_window":32768},
        {"id":"vendor/c","max_context_length":131072},
        {"id":"vendor/d"}]}"#;
    let (base, _server) = serve(json("200 OK", body), false);
    let got = windows(fetch_models(&spec(AiProvider::OpenaiCompatible, base)).await);
    assert_eq!(
        got,
        vec![
            ("vendor/a".to_owned(), Some(200_000)),
            ("vendor/b".to_owned(), Some(32_768)),
            ("vendor/c".to_owned(), Some(131_072)),
            ("vendor/d".to_owned(), None),
        ]
    );
}

#[tokio::test]
async fn odd_context_values_are_dropped_not_fatal() {
    let body = r#"{"data":[
        {"id":"a","context_length":null},
        {"id":"b","context_length":"big"},
        {"id":"c","context_length":-5},
        {"id":"d","context_length":0},
        {"id":"e","context_length":1.5},
        {"id":"f","context_length":[1]},
        {"id":"g","context_length":99999999999999999999},
        {"id":"h","context_length":4096}]}"#;
    let (base, _server) = serve(json("200 OK", body), false);
    let got = windows(fetch_models(&spec(AiProvider::OpenaiCompatible, base)).await);
    let ids: Vec<&str> = got.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c", "d", "e", "f", "g", "h"]);
    assert!(
        got[..7].iter().all(|(_, window)| window.is_none()),
        "{got:?}"
    );
    assert_eq!(got[7].1, Some(4096));
}

#[tokio::test]
async fn two_context_spellings_on_one_model_do_not_fail_the_listing() {
    let body = r#"{"data":[{"id":"a","context_length":8192,"context_window":4096}]}"#;
    let (base, _server) = serve(json("200 OK", body), false);
    let got = windows(fetch_models(&spec(AiProvider::OpenaiCompatible, base)).await);
    assert_eq!(got, vec![("a".to_owned(), Some(8192))]);
}

#[tokio::test]
async fn a_listing_that_names_outputs_marks_the_models_that_write_no_text() {
    let body = r#"{"data":[
        {"id":"draw","architecture":{"output_modalities":["image"]}},
        {"id":"speak","output_modalities":["audio"]},
        {"id":"both","architecture":{"output_modalities":["image","text"]}},
        {"id":"embed-image-audio-by-name"},
        {"id":"empty","architecture":{"output_modalities":[]}},
        {"id":"odd","architecture":{"output_modalities":"image"}}]}"#;
    let (base, _server) = serve(json("200 OK", body), false);
    let listing = fetch_models(&spec(AiProvider::OpenaiCompatible, base)).await;
    let Listing::Listed(models) = listing else {
        panic!("a listing");
    };
    let chat: Vec<(&str, Option<bool>)> = models.iter().map(|m| (m.id.as_str(), m.chat)).collect();
    assert_eq!(
        chat,
        [
            ("draw", Some(false)),
            ("speak", Some(false)),
            ("both", None),
            ("embed-image-audio-by-name", None),
            ("empty", None),
            ("odd", None),
        ]
    );
}
