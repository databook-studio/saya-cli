//! The `vertex` preset and its doctor lines: a cloud route whose host comes
//! from the location, so the row carries no base URL, and whose credentials
//! are application default credentials or a ready token.

use saya_config::{
    AiProvider, CloudRoute, ConfigFile, ConnectionsFile, ResolutionInput, ResolvedAi, preset,
    resolve,
};
use saya_types::SecretRef;

fn ai(toml: &str) -> ResolvedAi {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(toml).unwrap());
    resolve(input).unwrap().ai
}

#[test]
fn the_vertex_preset_is_a_cloud_row_on_the_gemini_wire_with_no_base_url() {
    let row = preset("vertex").expect("a vertex row");
    assert_eq!(row.cloud, Some(CloudRoute::Vertex));
    assert_eq!(row.protocol, AiProvider::Gemini);
    assert_eq!(row.base_url, "");
    let ai = ai("[ai]\nprovider = 'vertex'\n[ai.cloud]\nproject = 'p'\nlocation = 'global'\n");
    assert_eq!(ai.preset, Some("vertex"));
    assert_eq!(ai.base_url, None);
    assert_eq!(ai.model, row.model);
    let cloud = ai.cloud.unwrap();
    assert_eq!(cloud.project.as_deref(), Some("p"));
    assert_eq!(cloud.location.as_deref(), Some("global"));
}

#[test]
fn doctor_names_each_missing_vertex_setting() {
    let route = CloudRoute::Vertex;
    let none = route.problems(None, None).join("\n");
    assert!(none.contains("ai.cloud.project"), "{none}");
    assert!(none.contains("ai.cloud.location"), "{none}");
    assert!(!none.contains("base_url"), "{none}");

    let partial = ai("[ai.cloud]\nproject = 'p'\n").cloud.unwrap();
    let text = route.problems(None, Some(&partial)).join("\n");
    assert!(text.contains("ai.cloud.location") && !text.contains("ai.cloud.project"));

    let full = ai("[ai.cloud]\nproject = 'p'\nlocation = 'us-central1'\n")
        .cloud
        .unwrap();
    assert!(route.problems(None, Some(&full)).is_empty());
    let adc = ai("[ai.cloud]\nproject = 'p'\nlocation = 'l'\nauth = 'adc'\n")
        .cloud
        .unwrap();
    assert!(route.problems(None, Some(&adc)).is_empty());
}

#[test]
fn a_mode_vertex_cannot_use_is_named_with_the_one_it_can() {
    for mode in ["key", "entra", "aws"] {
        let cloud = ai(&format!(
            "[ai.cloud]\nproject = 'p'\nlocation = 'l'\nauth = '{mode}'\n"
        ))
        .cloud
        .unwrap();
        let problems = CloudRoute::Vertex.problems(None, Some(&cloud));
        assert_eq!(problems.len(), 1, "{mode}: {problems:?}");
        assert!(problems[0].contains("adc"), "{problems:?}");
    }
}

#[test]
fn doctor_names_the_credential_source_by_label_and_never_a_value() {
    let route = CloudRoute::Vertex;
    let lines = route.credential_lines(None, None).join("\n");
    assert!(
        lines.contains("Google Vertex AI") && lines.contains("adc"),
        "{lines}"
    );
    let cloud = ai(
        "[ai.cloud]\nproject = 'p'\nlocation = 'l'\ncredentials = { file = '/home/someone/t.txt' }\n",
    )
    .cloud
    .unwrap();
    let key = SecretRef::Env {
        env: "GOOGLE_OAUTH_ACCESS_TOKEN".into(),
    };
    let lines = route.credential_lines(Some(&key), Some(&cloud)).join("\n");
    assert!(
        lines.contains("ready token from file:[redacted path]"),
        "{lines}"
    );
    assert!(!lines.contains("someone"), "{lines}");
}
