use saya_agent::{PluginRegistry, RunContext, RunPlugin, RunSurface};

use super::super::plugin;
use super::fixtures::{Folders, text};

fn ctx(surface: RunSurface) -> RunContext {
    RunContext {
        surface,
        database_profiles: 0,
    }
}

fn one() -> (Folders, std::sync::Arc<dyn RunPlugin>) {
    let folders = Folders::new();
    folders.user("review", &text("review", "Review a diff", "BODY"));
    let plugin = plugin(&folders.loaded()).expect("a plugin");
    (folders, plugin)
}

#[test]
fn with_no_skills_there_is_no_plugin_at_all() {
    let folders = Folders::new();
    assert!(plugin(&folders.loaded()).is_none());
}

#[test]
fn the_plugin_serves_the_chat_and_the_job_root_surfaces_only() {
    let (_folders, plugin) = one();
    assert!(plugin.activate(&ctx(RunSurface::Chat)));
    assert!(plugin.activate(&ctx(RunSurface::Headless)));
    for other in [RunSurface::Background, RunSurface::Helper] {
        assert!(!plugin.activate(&ctx(other)), "{other:?}");
    }
}

#[test]
fn it_declares_and_delivers_the_one_skill_tool() {
    let (_folders, plugin) = one();
    assert_eq!(plugin.declared_tools(), ["skill"]);
    let definitions = plugin.definitions(&ctx(RunSurface::Chat));
    assert_eq!(definitions.len(), 1);
    let definition = &definitions[0];
    assert_eq!(definition.name, "skill");
    assert!(definition.read_only);
    assert!(!definition.effect.requires_approval);
    assert!(!definition.effect.external_side_effect);
    assert!(!definition.effect.database_data);
    assert_eq!(
        definition.parameters["required"],
        serde_json::json!(["name"])
    );
    assert!(definition.parameters["properties"]["file"].is_object());
    assert!(
        definition.completion.is_some(),
        "the step must not read as the generic database wording"
    );
    assert_eq!(definition.parameters["additionalProperties"], false);
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn the_tool_description_fits_the_cap_every_tool_is_held_to() {
    let (_folders, plugin) = one();
    let definitions = plugin.definitions(&ctx(RunSurface::Chat));
    let pairs: Vec<(String, String)> = definitions
        .into_iter()
        .map(|definition| (definition.name, definition.description))
        .collect();
    crate::perf_guard::assert_descriptions_within("the skills plugin", &pairs);
    assert!(
        pairs[0].1.len() < 300,
        "short on purpose: {}",
        pairs[0].1.len()
    );
}

#[test]
fn the_plugin_states_no_system_section_and_one_context_block() {
    let (_folders, plugin) = one();
    assert_eq!(plugin.system_section(&ctx(RunSurface::Chat)), None);
    let blocks = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(plugin.context(&ctx(RunSurface::Chat), "anything"));
    assert_eq!(blocks.len(), 1);
    assert!(blocks[0].body.contains("- review: Review a diff"));
    assert!(!blocks[0].body.contains("BODY"));
}

#[test]
fn the_registry_routes_the_tool_to_the_plugin_beside_other_plugins() {
    let (_folders, plugin) = one();
    let registry = PluginRegistry::new(vec![plugin], &[]).expect("no collision");
    let active = registry.active(&ctx(RunSurface::Chat));
    let names: Vec<_> = active.definitions().into_iter().map(|d| d.name).collect();
    assert_eq!(names, ["skill"]);
    assert!(active.route("skill").is_some());
    assert!(
        registry
            .active(&ctx(RunSurface::Helper))
            .route("skill")
            .is_none()
    );
}
