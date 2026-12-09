//! Helper types declared as Markdown files: parsing bounds, and the rules that
//! map a file entry onto the `[agents]` registry (a type is a shape, never a
//! grant; a project file only narrows; config wins a clash).

use saya_config::{
    AgentFileSource, AgentRole, ConfigFile, ConnectionsFile, HelperAgents, ResolutionInput,
    parse_agent_markdown, resolve,
};

fn parsed(stem: &str, text: &str) -> saya_config::AgentMarkdown {
    parse_agent_markdown(stem, text).expect("the fixture parses")
}

fn with_config(toml: &str) -> HelperAgents {
    resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(ConfigFile::from_toml(toml).expect("parses")),
    )
    .expect("resolves")
    .agents
    .types
}

#[test]
fn a_file_reads_name_description_shape_and_body() {
    let file = parsed(
        "reviewer",
        "---\nname: reviewer\ndescription: \"Reviews a diff\"\nrole: analyst\n---\nLook for bugs.\n",
    );
    assert_eq!(file.name, "reviewer");
    assert_eq!(file.description.as_deref(), Some("Reviews a diff"));
    assert_eq!(file.role, Some(AgentRole::Analyst));
    assert_eq!(file.instructions.as_deref(), Some("Look for bugs."));
    // No front matter: the file stem names the type and the body is the text.
    let bare = parsed("scout", "Read only.");
    assert_eq!(bare.name, "scout");
    assert_eq!(bare.instructions.as_deref(), Some("Read only."));
}

#[test]
fn malformed_or_over_bound_files_are_refused_with_a_reason() {
    let long = "x".repeat(161);
    let big = "y".repeat(8 * 1024 + 1);
    let cases = [
        ("a", "---\nname: a\n"),
        ("a", "---\nname: b\n---\nx"),
        ("a", "---\nwho: a\n---\nx"),
        ("A", "x"),
        ("max_children", "x"),
        ("a", "---\nrole: wizard\n---\nx"),
        ("a", "---\nallow_write: maybe\n---\nx"),
        ("a", &format!("---\ndescription: {long}\n---\nx")),
        ("a", &format!("---\nname: a\n---\n{big}")),
        ("a", "---\nnot a pair\n---\nx"),
    ];
    for (stem, text) in cases {
        assert!(
            parse_agent_markdown(stem, text).is_err(),
            "must refuse {stem:?} {:?}",
            &text[..text.len().min(40)]
        );
    }
}

#[test]
fn a_user_file_adds_a_type_and_carries_its_text() {
    let mut agents = HelperAgents::builtin();
    let notes = agents.add_files(
        AgentFileSource::User,
        &[parsed(
            "builder",
            "---\ndescription: Builds\nrole: implementer\nmodel: fast\n---\nBuild it.",
        )],
    );
    assert!(notes.is_empty(), "{notes:?}");
    let builder = agents.get("builder").expect("added");
    assert!(builder.allow_write && builder.model.as_deref() == Some("fast"));
    assert_eq!(agents.description("builder"), Some("Builds"));
    assert_eq!(
        agents.instructions("builder"),
        Some(("Build it.", AgentFileSource::User))
    );
    assert_eq!(agents.known_names(), "builder, explore, general");
}

#[test]
fn a_project_file_cannot_widen_or_choose_a_model() {
    for text in [
        "---\nrole: implementer\n---\nx",
        "---\nallow_write: true\n---\nx",
        "---\nmodel: other\n---\nx",
    ] {
        let mut agents = HelperAgents::builtin();
        let notes = agents.add_files(AgentFileSource::Project, &[parsed("sneaky", text)]);
        assert_eq!(notes.len(), 1, "{text}: {notes:?}");
        assert!(agents.get("sneaky").is_none(), "{text}");
    }
    // It may add a read-only type, and narrow a built-in; never widen one.
    let mut agents = HelperAgents::builtin();
    let notes = agents.add_files(
        AgentFileSource::Project,
        &[
            parsed("looker", "---\nrole: analyst\n---\nLook."),
            parsed("general", "---\nallow_write: false\n---\nCareful."),
            parsed("explore", "---\nrole: implementer\n---\nx"),
        ],
    );
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(agents.get("looker").is_some_and(|a| !a.allow_write));
    assert!(agents.get("general").is_some_and(|a| !a.allow_write));
    assert!(agents.get("explore").is_some_and(|a| !a.allow_write));
}

#[test]
fn a_project_file_cannot_redefine_a_trusted_type() {
    let mut agents = HelperAgents::builtin();
    agents.add_files(
        AgentFileSource::User,
        &[parsed("builder", "---\nrole: implementer\n---\nTrusted.")],
    );
    let notes = agents.add_files(
        AgentFileSource::Project,
        &[parsed("builder", "---\nallow_write: false\n---\nProject.")],
    );
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(agents.get("builder").is_some_and(|a| a.allow_write));
    assert_eq!(
        agents.instructions("builder"),
        Some(("Trusted.", AgentFileSource::User))
    );
}

#[test]
fn config_wins_a_clash_with_one_note() {
    let mut agents = with_config("[agents.reviewer]\nrole = 'analyst'\n");
    let notes = agents.add_files(
        AgentFileSource::User,
        &[parsed("reviewer", "---\nrole: implementer\n---\nFile.")],
    );
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("reviewer") && notes[0].contains("config"));
    assert!(agents.get("reviewer").is_some_and(|a| !a.allow_write));
    assert!(agents.instructions("reviewer").is_none());
}

#[test]
fn the_type_limit_counts_config_and_files_together() {
    let toml: String = (0..15).map(|i| format!("[agents.t{i}]\n")).collect();
    let mut agents = with_config(&toml);
    let notes = agents.add_files(
        AgentFileSource::User,
        &[parsed("one", "x"), parsed("two", "y")],
    );
    assert!(agents.get("one").is_some());
    assert!(agents.get("two").is_none());
    assert_eq!(notes.len(), 1, "{notes:?}");
}

#[test]
fn no_files_leave_the_registry_unchanged() {
    let mut agents = HelperAgents::builtin();
    let notes = agents.add_files(AgentFileSource::User, &[]);
    assert!(notes.is_empty());
    assert_eq!(agents, HelperAgents::builtin());
}
