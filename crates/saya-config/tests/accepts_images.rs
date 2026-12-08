//! Which models take images: the bundled table's vendor-stated rows, and the
//! `[ai] accepts_images` override a gateway or local model states.

use saya_config::{ConfigFile, ConnectionsFile, ResolutionInput, accepts_images, resolve};

fn resolved(toml: &str) -> saya_config::ResolvedConfig {
    resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(ConfigFile::from_toml(toml).expect("parses")),
    )
    .expect("resolves")
}

#[test]
fn rows_whose_vendor_page_states_images_say_so() {
    for model in [
        "gpt-4o",
        "gpt-4.1",
        "gpt-5",
        "o3",
        "o4-mini",
        "claude-sonnet-5",
        "claude-opus-5",
    ] {
        assert_eq!(accepts_images(model), Some(true), "{model}");
    }
    for model in [
        "o3-mini",
        "glm-5",
        "glm-4.7",
        "llama3.1",
        "qwen3",
        "qwen2.5-coder",
    ] {
        assert_eq!(accepts_images(model), Some(false), "{model}");
    }
}

#[test]
fn an_unstated_or_unknown_model_stays_unknown() {
    assert_eq!(accepts_images("gemini-2.5-pro"), None);
    assert_eq!(accepts_images("gpt-5-nano"), None);
    assert_eq!(accepts_images("some-gateway-model"), None);
}

#[test]
fn the_declared_value_wins_over_the_table() {
    let on = resolved("[ai]\nmodel = 'glm-5'\naccepts_images = true\n");
    assert_eq!(on.ai.model_accepts_images(), Some(true));
    let off = resolved("[ai]\nmodel = 'gpt-4o'\naccepts_images = false\n");
    assert_eq!(off.ai.model_accepts_images(), Some(false));
    let gateway = resolved("[ai]\nmodel = 'my-local-vlm'\naccepts_images = true\n");
    assert_eq!(gateway.ai.model_accepts_images(), Some(true));
}

#[test]
fn undeclared_reads_the_table_and_unknown_stays_none() {
    assert_eq!(
        resolved("[ai]\nmodel = 'gpt-4o'\n")
            .ai
            .model_accepts_images(),
        Some(true)
    );
    assert_eq!(
        resolved("[ai]\nmodel = 'x-unknown'\n")
            .ai
            .model_accepts_images(),
        None
    );
}
