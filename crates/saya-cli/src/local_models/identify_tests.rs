use serde_json::json;

use super::ToolSupport;
use super::identify::{llama_cpp_identity, lm_studio_ids, ollama_ids, ollama_tools, openai_ids};

#[test]
fn each_shape_parser_refuses_a_foreign_body() {
    let foreign = json!({"data":[{"id":"x"}]});
    assert!(ollama_ids(&foreign).is_none());
    assert!(lm_studio_ids(&foreign).is_none(), "no type field");
    assert!(llama_cpp_identity(&foreign).is_none());
    assert!(openai_ids(&foreign, Some("vllm")).is_none(), "no owner");
    assert!(
        openai_ids(
            &json!({"data":[{"id":"x","owned_by":"other"}]}),
            Some("vllm")
        )
        .is_none()
    );
}

#[test]
fn a_non_string_id_or_name_is_refused() {
    assert!(ollama_ids(&json!({"models":[{"name":3}]})).is_none());
    assert!(openai_ids(&json!({"data":[{"id":null}]}), None).is_none());
}

#[test]
fn only_the_tools_capability_means_tools() {
    assert_eq!(
        ollama_tools(&json!({"capabilities":["tools"]})),
        ToolSupport::Yes
    );
    assert_eq!(
        ollama_tools(&json!({"capabilities":["completion","vision"]})),
        ToolSupport::No
    );
    assert_eq!(
        ollama_tools(&json!({"capabilities":"tools"})),
        ToolSupport::Unknown
    );
}

#[test]
fn a_discovery_request_is_built_without_a_proxy() {
    let window = super::identify::Window {
        connect: std::time::Duration::from_millis(1),
        total: std::time::Duration::from_millis(1),
    };
    assert!(super::identify::probe_fetch("http://127.0.0.1:1/x", None, window).no_proxy);
}
