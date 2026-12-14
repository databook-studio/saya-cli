//! Phase switching over a session state: which endpoint a phase runs on, what
//! the user's own choices do, and what happens when a role cannot serve.

use saya_config::{
    ConfigFile, ConnectionsFile, MapSecretResolver, ResolutionInput, ResolvedConfig, resolve,
};

use super::{Phase, enter, open, settle_headless, view};
use crate::agent::turn_config::effective_ai;
use crate::interactive::session::state::SessionState;
use crate::slash::SlashCommand;

const POOL: &str = "[ai]\nprovider = 'openai'\nmodel = 'main'\napi_key = { env = 'MAIN_KEY' }\n\n\
[[ai.endpoints]]\nname = 'planner'\nprovider = 'anthropic'\nmodel = 'deep'\n\
api_key = { env = 'PLAN_KEY' }\n\n\
[[ai.endpoints]]\nname = 'builder'\nprovider = 'openai'\nmodel = 'quick'\n\
api_key = { env = 'BUILD_KEY' }\n\n\
[[ai.endpoints]]\nname = 'fast'\nprovider = 'openai'\nmodel = 'tiny'\n";

fn config(roles: &str) -> ResolvedConfig {
    let file = ConfigFile::from_toml(&format!("{POOL}\n{roles}")).expect("parses");
    resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(file)).expect("resolves")
}

fn keys(present: &[&str]) -> MapSecretResolver {
    MapSecretResolver::new(
        present
            .iter()
            .map(|name| ((*name).to_owned(), "x".to_owned())),
    )
}

/// A session as launch leaves it: on `[ai]`.
fn opened(resolved: &ResolvedConfig) -> SessionState {
    let mut state = SessionState::new("s1", None, resolved.ai.model.clone());
    state.provider = resolved.ai.provider.as_str().into();
    state.provider_endpoint = resolved.ai.base_url.clone();
    state.provider_endpoint_bound = true;
    state
}

const ALL_KEYS: [&str; 3] = ["MAIN_KEY", "PLAN_KEY", "BUILD_KEY"];

#[test]
fn without_roles_a_mode_switch_changes_nothing() {
    let resolved = config("");
    let mut state = opened(&resolved);
    let before = state.clone();
    assert_eq!(
        enter(&mut state, Phase::Plan, &resolved, &keys(&ALL_KEYS)),
        None
    );
    assert_eq!(
        open(&mut state, Phase::Build, &resolved, &keys(&ALL_KEYS)),
        None
    );
    assert_eq!(state, before);
}

#[test]
fn the_session_opens_on_build_and_plan_switches_to_the_plan_endpoint() {
    let resolved = config("[ai.roles]\nplan = 'planner'\nbuild = 'builder'\n");
    let resolver = keys(&ALL_KEYS);
    let mut state = opened(&resolved);
    let opened_on = open(&mut state, Phase::Build, &resolved, &resolver).expect("a build role");
    assert_eq!(
        (opened_on.profile.as_deref(), opened_on.model.as_str()),
        (Some("builder"), "quick")
    );
    assert_eq!(state.model, "quick");
    let planning = enter(&mut state, Phase::Plan, &resolved, &resolver).expect("a switch");
    assert_eq!(planning.phase, Phase::Plan);
    assert_eq!(planning.profile.as_deref(), Some("planner"));
    assert_eq!(
        (state.provider.as_str(), state.model.as_str()),
        ("anthropic", "deep")
    );
    let back = enter(&mut state, Phase::Build, &resolved, &resolver).expect("a switch");
    assert_eq!(back.profile.as_deref(), Some("builder"));
    assert_eq!(
        (state.provider.as_str(), state.model.as_str()),
        ("openai", "quick")
    );
    assert_eq!(
        enter(&mut state, Phase::Build, &resolved, &resolver),
        None,
        "already there"
    );
}

#[test]
fn the_endpoint_key_rides_the_request_not_the_main_one() {
    let resolved = config("[ai.roles]\nplan = 'planner'\n");
    let mut state = opened(&resolved);
    enter(&mut state, Phase::Plan, &resolved, &keys(&ALL_KEYS)).expect("a switch");
    let ai = effective_ai(&resolved.ai, &state.prompt_overrides());
    assert_eq!(ai.provider.as_str(), "anthropic");
    assert_eq!(ai.model, "deep");
    assert_eq!(
        ai.api_key,
        Some(saya_config::SecretRef::Env {
            env: "PLAN_KEY".into()
        })
    );
}

#[test]
fn a_phase_without_a_role_returns_to_the_configured_ai_block() {
    let resolved = config("[ai.roles]\nplan = 'planner'\n");
    let resolver = keys(&ALL_KEYS);
    let mut state = opened(&resolved);
    enter(&mut state, Phase::Plan, &resolved, &resolver).expect("a switch");
    let back = enter(&mut state, Phase::Build, &resolved, &resolver).expect("a switch");
    assert_eq!(back.profile, None);
    assert_eq!(
        (state.provider.as_str(), state.model.as_str()),
        ("openai", "main")
    );
    assert_eq!(
        effective_ai(&resolved.ai, &state.prompt_overrides()).api_key,
        resolved.ai.api_key
    );
}

#[test]
fn a_model_chosen_in_a_phase_is_that_phases_override_for_the_session() {
    let resolved = config("[ai.roles]\nplan = 'planner'\nbuild = 'builder'\n");
    let resolver = keys(&ALL_KEYS);
    let mut state = opened(&resolved);
    open(&mut state, Phase::Build, &resolved, &resolver);
    enter(&mut state, Phase::Plan, &resolved, &resolver);
    state.model = "hand-picked".into();
    enter(&mut state, Phase::Build, &resolved, &resolver);
    assert_eq!(state.model, "quick", "build is untouched by plan's choice");
    let planning = enter(&mut state, Phase::Plan, &resolved, &resolver).expect("a switch");
    assert_eq!(planning.model, "hand-picked");
    let seen = view(&state, &resolved);
    assert!(seen.plan.overridden && !seen.build.overridden);
    assert_eq!(seen.active, Phase::Plan);
    assert_eq!(
        seen.plan.profile.as_deref(),
        Some("planner"),
        "the model moved, the endpoint did not"
    );
}

#[test]
fn an_unusable_role_endpoint_keeps_the_model_and_says_why_without_a_key() {
    let resolved = config("[ai.roles]\nplan = 'planner'\n");
    let mut state = opened(&resolved);
    let planning =
        enter(&mut state, Phase::Plan, &resolved, &keys(&["MAIN_KEY"])).expect("a switch");
    let problem = planning.problem.as_deref().expect("a problem");
    assert!(problem.contains("PLAN_KEY"), "{problem}");
    assert_eq!(
        (state.provider.as_str(), state.model.as_str()),
        ("openai", "main")
    );
    assert_eq!(planning.phase, Phase::Plan);
    // Leaving a phase that never applied records no choice.
    enter(&mut state, Phase::Build, &resolved, &keys(&ALL_KEYS));
    assert!(!view(&state, &resolved).plan.overridden);
}

#[test]
fn a_provider_the_user_states_by_hand_drops_the_endpoints_key() {
    let resolved = config("[ai.roles]\nplan = 'planner'\n");
    let mut state = opened(&resolved);
    enter(&mut state, Phase::Plan, &resolved, &keys(&ALL_KEYS));
    let said = state.apply(SlashCommand::Provider(Some("openai".into())), &[]);
    assert!(matches!(
        said,
        crate::interactive::session::commands::SessionAction::Message(_)
    ));
    let ai = effective_ai(&resolved.ai, &state.prompt_overrides());
    assert_ne!(
        ai.api_key,
        Some(saya_config::SecretRef::Env {
            env: "PLAN_KEY".into()
        }),
        "the planner's key must not follow a hand-stated route"
    );
    assert_eq!(state.phase.live, None);
}

#[test]
fn the_view_reports_each_phase_and_the_side_role() {
    let resolved = config("[ai.roles]\nplan = 'planner'\nside = 'fast'\n");
    let state = opened(&resolved);
    let seen = view(&state, &resolved);
    assert_eq!(seen.plan.profile.as_deref(), Some("planner"));
    assert_eq!(seen.plan.model, "deep");
    assert_eq!(seen.build.profile, None);
    assert_eq!(seen.build.model, "main");
    assert_eq!(
        seen.side.as_ref().map(|side| side.model.as_str()),
        Some("tiny")
    );
}

#[test]
fn a_headless_run_starts_on_its_phases_endpoint() {
    let roles = "[ai.roles]\nplan = 'planner'\nbuild = 'builder'\n";
    for (phase, model, key) in [
        (Phase::Build, "quick", "BUILD_KEY"),
        (Phase::Plan, "deep", "PLAN_KEY"),
    ] {
        let mut resolved = config(roles);
        assert_eq!(
            settle_headless(&mut resolved, phase, &keys(&ALL_KEYS)),
            None
        );
        assert_eq!(resolved.ai.model, model);
        assert_eq!(
            resolved.ai.api_key,
            Some(saya_config::SecretRef::Env { env: key.into() })
        );
        assert_eq!(
            resolved.endpoints["orchestrator"].model, model,
            "the run's own endpoint follows"
        );
    }
}

#[test]
fn a_headless_run_whose_endpoint_cannot_serve_stays_on_the_ai_block_and_says_why() {
    let mut resolved = config("[ai.roles]\nbuild = 'builder'\n");
    let problem =
        settle_headless(&mut resolved, Phase::Build, &keys(&["MAIN_KEY"])).expect("a problem");
    assert!(problem.contains("BUILD_KEY"), "{problem}");
    assert_eq!(resolved.ai.model, "main");
}

#[test]
fn a_headless_run_without_a_role_for_its_phase_changes_nothing() {
    let mut resolved = config("[ai.roles]\nplan = 'planner'\n");
    let before = resolved.clone().ai;
    assert_eq!(
        settle_headless(&mut resolved, Phase::Build, &keys(&ALL_KEYS)),
        None
    );
    assert_eq!(resolved.ai, before);
}

#[test]
fn escalate_moves_the_active_phase_to_the_escalate_endpoint_for_the_session() {
    let resolved = config("[ai.roles]\nbuild = 'builder'\nescalate = 'planner'\n");
    let mut state = opened(&resolved);
    open(&mut state, Phase::Build, &resolved, &keys(&ALL_KEYS));
    let switch = super::escalate(&mut state, &resolved, &keys(&ALL_KEYS)).expect("it moves");
    assert_eq!(switch.profile.as_deref(), Some("planner"));
    assert_eq!(switch.model, "deep");
    assert_eq!(state.model, "deep");
    assert_eq!(view(&state, &resolved).build.overridden, true);
}

#[test]
fn escalate_without_a_role_or_a_usable_endpoint_is_refused_with_the_one_sentence() {
    let resolved = config("");
    let mut state = opened(&resolved);
    let refused = super::escalate(&mut state, &resolved, &keys(&ALL_KEYS)).unwrap_err();
    assert_eq!(refused, super::NO_ESCALATE_ROLE);
    let resolved = config("[ai.roles]\nescalate = 'planner'\n");
    let mut state = opened(&resolved);
    let refused = super::escalate(&mut state, &resolved, &keys(&["MAIN_KEY"])).unwrap_err();
    assert!(refused.contains("PLAN_KEY"), "{refused}");
    assert_eq!(state.model, "main", "a refusal moves nothing");
}
