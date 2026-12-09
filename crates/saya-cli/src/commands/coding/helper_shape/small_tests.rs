//! A helper type's `model: small` is the configured `[ai] small_model`.

use super::helper_shape;
use saya_config::{ConfigFile, ConnectionsFile, ResolutionInput, ResolvedConfig, resolve};

fn config(toml: &str) -> ResolvedConfig {
    resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(ConfigFile::from_toml(toml).expect("the fixture parses")),
    )
    .expect("the fixture resolves")
}

#[test]
fn a_type_that_says_small_asks_for_the_small_model() {
    let config = config(
        "[ai]\nmodel = 'big'\nsmall_model = 'tiny'\n\
         [agents.scout]\nrole = 'analyst'\nmodel = 'small'\n",
    );
    let shape = helper_shape(&config.agents.types, &config.ai, "scout").unwrap();
    assert_eq!(shape.model.as_deref(), Some("tiny"));
    assert!(!shape.write, "the model choice changes no permission");
}

#[test]
fn small_without_a_small_model_and_an_unnamed_model_keep_the_main_model() {
    let config = config("[ai]\nmodel = 'big'\n[agents.scout]\nrole = 'analyst'\nmodel = 'small'\n");
    let scout = helper_shape(&config.agents.types, &config.ai, "scout").unwrap();
    assert_eq!(scout.model, None);
    let with_small = self::config("[ai]\nsmall_model = 'tiny'\n");
    let explore = helper_shape(&with_small.agents.types, &with_small.ai, "explore").unwrap();
    assert_eq!(
        explore.model, None,
        "a helper spawned without a model keeps main"
    );
}

#[test]
fn a_named_model_is_still_the_types_own_choice() {
    let config = config("[ai]\nsmall_model = 'tiny'\n[agents.general]\nmodel = 'other'\n");
    let shape = helper_shape(&config.agents.types, &config.ai, "general").unwrap();
    assert_eq!(shape.model.as_deref(), Some("other"));
}
