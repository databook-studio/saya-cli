//! The getting-started walkthrough is the first thing a new user runs, so its
//! commands and setup shapes are executable claims. It must carry a path from
//! install to a first task, a first database question and a resumed session,
//! name the provider setups the guided setup offers, and use the built-in
//! sample database that runs anywhere. The README's highlights and capability
//! table must still name what Saya ships.

const README: &str = include_str!("../../../../README.md");
const GETTING_STARTED: &str = include_str!("../../../../docs/getting-started.md");

#[test]
fn getting_started_reaches_a_first_task_a_first_question_and_a_resume() {
    for claim in [
        "saya --version",
        "saya setup",
        "saya config doctor",
        "saya demo",
        "--profile",
        "/connect",
        "/sql",
        "saya --continue",
        "saya sessions list",
        "saya --resume",
        "/mode",
        "Shift+Tab",
    ] {
        assert!(
            GETTING_STARTED.contains(claim),
            "getting started must show `{claim}`"
        );
    }
}

#[test]
fn getting_started_names_the_supported_provider_setups() {
    for claim in [
        "ollama",
        "openai_compatible",
        "anthropic",
        "gemini",
        "openrouter",
        "keyring",
    ] {
        assert!(
            GETTING_STARTED.contains(claim),
            "getting started must name the `{claim}` provider setup"
        );
    }
}

#[test]
fn the_readme_try_it_runs_without_a_database_of_your_own() {
    let start = README
        .find("## Try it")
        .expect("the README has a `## Try it` section");
    let section = &README[start..];
    let section = &section[..section[3..]
        .find("\n## ")
        .map_or(section.len(), |end| end + 3)];
    for claim in ["saya setup", "saya demo", "docs/getting-started.md"] {
        assert!(
            section.contains(claim),
            "the README's Try it must show `{claim}`:\n{section}"
        );
    }
}

/// Each capability Saya ships is named in the README's own words, so a stale
/// feature list is caught here.
#[test]
fn readme_names_the_shipped_surface() {
    let readme = README.to_lowercase();
    for claim in [
        "jobs",
        "shell",
        "mcp",
        "hooks",
        "fetch a page",
        "search the web",
        "permission modes",
        "rewind",
        "/diff",
        "memory",
        "read-only",
    ] {
        assert!(readme.contains(claim), "the README must name `{claim}`");
    }
}
