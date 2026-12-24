//! A key and the place it is sent come from the same trust level: a project
//! file cannot choose the company, the protocol or the endpoint.

use saya_config::{CliOverrides, ConfigFile, ConnectionsFile, ResolutionInput, resolve};

const USER: &str = "[ai]\nprovider = 'openai'\nmodel = 'main'\napi_key = { env = 'MY_KEY' }\n\n\
[[ai.endpoints]]\nname = 'mine'\nprovider = 'openai'\napi = 'responses'\n\n\
[[ai.endpoints]]\nname = 'other'\nprovider = 'anthropic'\n\n\
[ai.roles]\nplan = 'mine'\n";

fn resolved(project: &str, trust: bool) -> saya_config::ResolvedConfig {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(USER).unwrap())
        .with_project(ConfigFile::from_toml(project).unwrap())
        .with_cli(CliOverrides {
            trust_project_config: trust,
            ..Default::default()
        });
    resolve(input).unwrap()
}

#[test]
fn a_project_cannot_choose_where_requests_go() {
    let plain = resolved("", false);
    let cases = [
        ("[ai]\nprovider = 'openrouter'\n", "ai.provider"),
        ("[ai]\napi = 'responses'\n", "ai.api"),
        (
            "[[ai.endpoints]]\nname = 'mine'\nprovider = 'openrouter'\n",
            "ai.endpoints[\"mine\"].provider",
        ),
        (
            "[[ai.endpoints]]\nname = 'mine'\napi = 'chat'\n",
            "ai.endpoints[\"mine\"].api",
        ),
        ("[ai.roles]\nplan = 'other'\n", "ai.roles"),
        ("[ai.roles]\nfallback = ['other']\n", "ai.roles"),
        ("[ai.roles]\nside = 'ghost'\n", "ai.roles"),
    ];
    for (project, name) in cases {
        let config = resolved(project, false);
        assert_eq!(config.ai.provider, plain.ai.provider, "{project}");
        assert_eq!(config.ai.base_url, plain.ai.base_url, "{project}");
        assert_eq!(config.ai.api, plain.ai.api, "{project}");
        assert_eq!(config.endpoints, plain.endpoints, "{project}");
        assert_eq!(config.roles, plain.roles, "{project}");
        assert_eq!(config.ignored_project_overrides, [name], "{project}");
    }
}

#[test]
fn a_project_may_still_name_a_model_and_a_trusted_one_may_choose() {
    let model = resolved("[ai]\nmodel = 'quick'\n", false);
    assert_eq!(model.ai.model, "quick");
    assert!(model.ignored_project_overrides.is_empty());
    let trusted = resolved("[ai]\nprovider = 'openrouter'\n", true);
    assert_ne!(trusted.ai.base_url, model.ai.base_url);
    assert!(trusted.ignored_project_overrides.is_empty());
}
