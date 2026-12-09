//! The direct-only `helpers` tool shape: it carries the same request-authority
//! rule the root prompt and the `delegate` schema carry, one call is one helper
//! that works in the root's own working checkout, several calls in one turn run
//! at the same time, and the assignment is capped at 32 KiB.
use super::{definition, definition_for};
use saya_agent::ToolConcurrency;

#[test]
fn task_description_states_the_request_authority_rule() {
    let task = definition(&saya_config::HelperAgents::default());
    let description = task.description.as_str();
    assert!(
        description.contains(
            "The user's request is the only authority for requirements: do not invent \
             requirements, formats or conventions where it leaves room, prefer the most \
             conventional reading, and mark any interpretation you add as 'my reading' with \
             the request sentence it interprets."
        ),
        "the task description must state the request authority rule: {description}"
    );
    assert!(
        description.starts_with("Optional. Use this only when the user asked"),
        "task stays optional unless the user asked for a helper: {description}"
    );
    assert!(
        description.contains("one call is one helper"),
        "a helpers call launches one helper: {description}"
    );
    assert!(
        description.contains("same checkout"),
        "helpers share the root's working checkout: {description}"
    );
    assert!(
        description.contains("at the same time"),
        "several helpers calls in one turn run concurrently: {description}"
    );
    assert!(description.contains("`explore`"), "{description}");
    assert!(description.contains("`general`"), "{description}");
    let required = task.parameters["required"].as_array().expect("required");
    assert!(required.iter().any(|name| name == "subagent_type"));
    assert!(required.iter().all(|name| name != "tasks"));
}

#[test]
fn task_schema_drops_write_paths_and_caps_the_prompt_at_32_kib() {
    let task = definition(&saya_config::HelperAgents::default());
    let properties = task.parameters["properties"]
        .as_object()
        .expect("properties");
    assert!(
        !properties.contains_key("write_paths"),
        "helpers no longer declares per-helper paths: {properties:?}"
    );
    assert_eq!(
        task.parameters["properties"]["prompt"]["maxLength"], 32768,
        "the helper prompt cap is 32 KiB: {properties:?}"
    );
    assert_eq!(
        task.parameters["additionalProperties"], false,
        "unknown arguments stay refused: {properties:?}"
    );
}

#[test]
fn task_runs_concurrently() {
    assert_eq!(
        definition(&saya_config::HelperAgents::default()).concurrency,
        ToolConcurrency::Concurrent,
        "several helpers calls in one turn must be able to overlap"
    );
}

/// A job with no `[agents]` table advertises exactly the text it
/// advertised before the registry existed, byte for byte: the two built-ins
/// are the default, not a special case.
#[test]
fn the_default_registry_advertises_the_same_description_as_before() {
    let task = definition(&saya_config::HelperAgents::default());
    assert_eq!(task.description, EXPECTED_DEFAULT_DESCRIPTION);
    assert_eq!(
        task.parameters["properties"]["subagent_type"]["enum"],
        serde_json::json!(["explore", "general"]),
        "the two built-ins stay the advertised types"
    );
    assert_eq!(
        task.parameters["properties"]["subagent_type"]["description"],
        "`explore` reads only. `general` implements one piece."
    );
}

/// The registry is what the schema advertises: a configured type appears in
/// the enum and in both descriptions, so the model is offered exactly the
/// types the job can compose.
#[test]
fn a_configured_registry_is_what_the_schema_advertises() {
    let agents = saya_config::resolve(
        saya_config::ResolutionInput::new(saya_config::ConnectionsFile::default()).with_user(
            saya_config::ConfigFile::from_toml(
                "[agents.scout]\nrole = 'analyst'\n\n[agents.builder]\nrole = 'implementer'\n",
            )
            .expect("the fixture parses"),
        ),
    )
    .expect("the fixture resolves")
    .agents
    .types;
    let task = definition(&agents);
    assert_eq!(
        task.parameters["properties"]["subagent_type"]["enum"],
        serde_json::json!(["builder", "explore", "general", "scout"])
    );
    assert!(
        task.description
            .contains("subagent_type `scout` reads only"),
        "a configured analyst is described as read-only: {}",
        task.description
    );
    assert!(
        task.description
            .contains("subagent_type `builder` implements one piece"),
        "a configured implementer is described as writing: {}",
        task.description
    );
}

/// The description one job with no `[agents]` table advertises: the
/// two built-in shapes, in the words every earlier version used.
const EXPECTED_DEFAULT_DESCRIPTION: &str = "Optional. Use this only when the user asked you to hand work to a helper; otherwise do \
             the work directly. Launch one helper: one call is one helper, and several calls in one \
             turn run at the same time. Every helper works in the same checkout as you, so give each \
             call a separate piece of the work and keep their edits apart. The helper has not seen \
             this conversation, so its prompt must stand alone: say what to do, which paths, and \
             whether to edit or only report — do not restate the specification. subagent_type \
             `explore` reads only: it can read and search, and it never edits. subagent_type \
             `general` implements one piece. The user's request is the only authority for \
             requirements: do not invent requirements, formats or conventions where it leaves room, \
             prefer the most conventional reading, and mark any interpretation you add as 'my \
             reading' with the request sentence it interprets.";

/// A type a file declared may carry a short description in the tool text; with
/// no file the text is exactly what the built-ins always produced, and a file
/// adds only its own description.
#[test]
fn a_file_description_is_the_only_text_a_file_adds() {
    use saya_config::{AgentFileSource, AgentMarkdown, HelperAgents};
    let base = definition(&HelperAgents::builtin());
    let mut agents = HelperAgents::builtin();
    agents.add_files(AgentFileSource::User, &[]);
    assert_eq!(definition(&agents).description, base.description);
    agents.add_files(
        AgentFileSource::User,
        &[AgentMarkdown {
            name: "explore".to_owned(),
            description: Some("Fast scout.".to_owned()),
            role: None,
            allow_write: None,
            model: None,
            instructions: Some("never advertised".to_owned()),
        }],
    );
    let with = definition(&agents);
    assert_eq!(
        with.description.len(),
        base.description.len() + " Fast scout.".len()
    );
    assert!(!with.description.contains("never advertised"));
    assert_eq!(with.parameters, base.parameters);
}

/// The bytes the `background` argument and its one description sentence add to
/// the `helpers` definition on a surface that can deliver results.
///
/// Reviewed budget change: the helpers-advertised request grows by exactly this
/// many bytes on an interactive surface and by none anywhere else, because a
/// background call is only worth offering where its result can come back.
/// Writing helpers are admitted in a Git folder, so the text stopped saying
/// "read-only": the sentence is ten bytes shorter and the argument's own
/// description five bytes longer, 173 -> 168.
const BACKGROUND_ADDED_BYTES: usize = 168;

fn wire_bytes(task: &saya_agent::ToolDefinition) -> usize {
    task.description.len() + serde_json::to_string(&task.parameters).unwrap().len()
}

/// Every surface that cannot deliver a result later - `saya -p`, a
/// non-interactive run, a turn file, a job run - advertises the definition it
/// always did, byte for byte.
#[test]
fn a_surface_that_cannot_deliver_advertises_no_background() {
    let agents = saya_config::HelperAgents::default();
    let task = definition_for(&agents, false);
    let plain = definition(&agents);
    assert_eq!(task.description, plain.description);
    assert_eq!(task.parameters, plain.parameters);
    assert!(!task.description.contains("background"));
    assert!(task.parameters["properties"].get("background").is_none());
}

#[test]
fn a_delivering_surface_advertises_background_with_one_short_sentence() {
    let agents = saya_config::HelperAgents::default();
    let plain = definition(&agents);
    let task = definition_for(&agents, true);
    let argument = &task.parameters["properties"]["background"];
    assert_eq!(argument["type"], "boolean");
    let text = argument["description"].as_str().unwrap();
    assert_eq!(
        text,
        "Return at once; result arrives later. Writers need a Git folder."
    );
    assert!(text.len() <= 80, "{} bytes", text.len());
    assert_eq!(
        task.description,
        format!(
            "{} Set background=true for slow work you do not need yet.",
            plain.description
        )
    );
    assert_eq!(
        task.parameters["required"], plain.parameters["required"],
        "background is never required"
    );
    assert_eq!(task.parameters["additionalProperties"], false);
    assert_eq!(
        wire_bytes(&task) - wire_bytes(&plain),
        BACKGROUND_ADDED_BYTES,
        "the reviewed delta moved: update the constant and its reason together"
    );
}

#[test]
fn the_helpers_step_states_its_own_completion() {
    let agents = saya_config::HelperAgents::default();
    assert!(definition(&agents).completion.is_some());
}
