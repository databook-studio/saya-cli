use super::{UrlStyle, VertexPublisher, encode_component};

const AZURE_ROOT: &str = "https://res.openai.azure.com";

fn azure(version: Option<&str>) -> UrlStyle {
    UrlStyle::Azure {
        api_version: version.map(str::to_owned),
    }
}

#[test]
fn the_default_style_is_base_slash_suffix_and_falls_back_to_the_default_base() {
    let style = UrlStyle::Default;
    assert_eq!(
        style.endpoint(None, "https://api.openai.com/v1", "m", "chat/completions"),
        "https://api.openai.com/v1/chat/completions"
    );
    assert_eq!(
        style.endpoint(Some("http://x:1/v1/"), "unused", "m", "chat/completions"),
        "http://x:1/v1/chat/completions"
    );
}

#[test]
fn an_azure_version_addresses_the_deployment_with_an_api_version_query() {
    let style = azure(Some("2024-10-21"));
    assert_eq!(
        style.endpoint(Some(AZURE_ROOT), "", "gpt-4o", "chat/completions"),
        "https://res.openai.azure.com/openai/deployments/gpt-4o/chat/completions?api-version=2024-10-21"
    );
    assert_eq!(
        style.endpoint(
            Some("https://res.openai.azure.com/"),
            "",
            "gpt-4.1",
            "responses"
        ),
        "https://res.openai.azure.com/openai/deployments/gpt-4.1/responses?api-version=2024-10-21"
    );
}

#[test]
fn an_azure_deployment_name_and_version_are_encoded_into_their_slot() {
    let url =
        azure(Some("v 1&x=2")).endpoint(Some(AZURE_ROOT), "", "my dep/x?y#z", "chat/completions");
    assert!(
        url.ends_with(
            "/openai/deployments/my%20dep%2Fx%3Fy%23z/chat/completions?api-version=v%201%26x%3D2"
        ),
        "{url}"
    );
}

#[test]
fn azure_without_a_version_is_the_versionless_surface() {
    assert_eq!(
        azure(None).endpoint(Some(AZURE_ROOT), "", "gpt-4o", "chat/completions"),
        "https://res.openai.azure.com/openai/v1/chat/completions"
    );
    assert_eq!(
        azure(None).endpoint(Some(AZURE_ROOT), "", "gpt-4o", "responses"),
        "https://res.openai.azure.com/openai/v1/responses"
    );
}

#[test]
fn azure_needs_a_base_and_the_default_style_does_not() {
    assert!(azure(None).validate(None).is_err());
    assert!(azure(None).validate(Some("  ")).is_err());
    assert!(azure(None).validate(Some(AZURE_ROOT)).is_ok());
    assert!(UrlStyle::Default.validate(None).is_ok());
}

#[test]
fn encoding_keeps_unreserved_characters_and_escapes_the_rest_as_utf8_bytes() {
    assert_eq!(encode_component("aZ09-._~"), "aZ09-._~");
    assert_eq!(encode_component("a b/é"), "a%20b%2F%C3%A9");
    assert_eq!(encode_component(""), "");
}

fn vertex(location: &str, publisher: VertexPublisher) -> UrlStyle {
    UrlStyle::Vertex {
        project: "my-proj".into(),
        location: location.into(),
        publisher,
    }
}

#[test]
fn a_vertex_route_addresses_the_publisher_model_in_the_regional_host() {
    let style = vertex("us-central1", VertexPublisher::Google);
    assert_eq!(
        style
            .model_endpoint(None, "gemini-2.5-flash", "generateContent")
            .unwrap(),
        "https://us-central1-aiplatform.googleapis.com/v1/projects/my-proj/locations/us-central1/publishers/google/models/gemini-2.5-flash:generateContent"
    );
    let style = vertex("europe-west4", VertexPublisher::Anthropic);
    assert_eq!(
        style
            .model_endpoint(None, "claude-sonnet-4@20250514", "streamRawPredict")
            .unwrap(),
        "https://europe-west4-aiplatform.googleapis.com/v1/projects/my-proj/locations/europe-west4/publishers/anthropic/models/claude-sonnet-4@20250514:streamRawPredict"
    );
}

#[test]
fn the_global_location_uses_the_bare_host() {
    let style = vertex("global", VertexPublisher::Google);
    assert_eq!(
        style.model_endpoint(None, "m", "generateContent").unwrap(),
        "https://aiplatform.googleapis.com/v1/projects/my-proj/locations/global/publishers/google/models/m:generateContent"
    );
}

#[test]
fn a_stated_base_replaces_only_the_host_and_other_styles_have_no_model_endpoint() {
    let style = vertex("us-east5", VertexPublisher::Google);
    assert_eq!(
        style
            .model_endpoint(Some("http://127.0.0.1:9/"), "m", "generateContent")
            .unwrap(),
        "http://127.0.0.1:9/v1/projects/my-proj/locations/us-east5/publishers/google/models/m:generateContent"
    );
    assert_eq!(UrlStyle::Default.model_endpoint(None, "m", "x"), None);
}

#[test]
fn a_vertex_route_needs_a_project_and_a_location() {
    for (project, location) in [("", "us-central1"), ("p", " ")] {
        let style = UrlStyle::Vertex {
            project: project.into(),
            location: location.into(),
            publisher: VertexPublisher::Google,
        };
        assert!(style.validate(None).is_err(), "{project:?} {location:?}");
    }
    assert!(
        vertex("us-central1", VertexPublisher::Google)
            .validate(None)
            .is_ok()
    );
}
