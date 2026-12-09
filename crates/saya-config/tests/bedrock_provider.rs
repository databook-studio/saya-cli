//! `provider = "bedrock"`: a wire protocol of its own, configured through
//! `[ai.cloud]` (region, profile) with the credentials read at build time.

use saya_config::{
    AiProvider, CloudAuth, ConfigFile, ConnectionsFile, ProviderName, ResolutionInput,
    accepted_names, default_model, model_info, resolve,
};

fn resolved(toml: &str) -> saya_config::ResolvedConfig {
    resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(ConfigFile::from_toml(toml).expect("fixture parses")),
    )
    .expect("fixture resolves")
}

#[test]
fn bedrock_is_a_wire_protocol_name() {
    assert_eq!(AiProvider::parse("bedrock"), Some(AiProvider::Bedrock));
    assert_eq!(AiProvider::Bedrock.as_str(), "bedrock");
    let name = ProviderName::parse("bedrock").expect("accepted");
    assert_eq!(name.protocol(), AiProvider::Bedrock);
    assert!(name.preset().is_none(), "a protocol name, not a preset");
    assert!(accepted_names().contains("bedrock"));
}

#[test]
fn bedrock_resolves_with_its_region_and_aws_auth() {
    let ai = resolved(
        "[ai]\nprovider = \"bedrock\"\n\n[ai.cloud]\nregion = \"eu-west-1\"\nprofile = \"work\"\nauth = \"aws\"\n",
    )
    .ai;
    assert_eq!(ai.provider, AiProvider::Bedrock);
    assert_eq!(ai.model, default_model(AiProvider::Bedrock));
    assert!(ai.base_url.is_none(), "the regional host is derived");
    let cloud = ai.cloud.expect("the cloud table is kept");
    assert_eq!(cloud.region.as_deref(), Some("eu-west-1"));
    assert_eq!(cloud.profile.as_deref(), Some("work"));
    assert_eq!(cloud.auth, Some(CloudAuth::Aws));
}

#[test]
fn the_bedrock_default_model_is_a_catalogue_row() {
    assert!(model_info(default_model(AiProvider::Bedrock)).is_some());
}
