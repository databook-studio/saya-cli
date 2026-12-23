//! Which words ask for helpers: the table, and which part of a message is read.

use super::advertisement::Evidence;

fn asks(message: &str) -> bool {
    Evidence::new(message, false).asks_for_helpers()
}

#[test]
fn asking_for_workers_agents_or_a_team_counts() {
    for message in [
        "Use a team of two workers",
        "split this between three workers",
        "split the review across workers",
        "start 2 agents to review this",
        "have several agents look at it",
        "use workers for this",
        "Start two background workers in parallel.",
        "start two workers",
        "set up a team of agents",
        "spawn a teammate to check the docs",
        "run multiple agents on it.",
        "assign this to a worker",
        "create a team for this",
        "tackle it: use a team",
        "Use two workers!",
        "run this as a team",
    ] {
        assert!(asks(message), "{message}");
    }
}

#[test]
fn naming_workers_agents_or_a_team_does_not_count() {
    for message in [
        "fix the web worker bug",
        "the worker process crashes",
        "rename the agent field",
        "add a user agent header",
        "update the team page",
        "fix the run worker script",
        "our team uses Postgres",
        "use the agent field",
        "run the worker",
        "use a custom user agent",
        "use a web worker here",
        "create a team page",
        "run tests/worker.rs",
        "call run_worker() twice",
        "two sentences. The worker crashed",
    ] {
        assert!(!asks(message), "{message}");
    }
}

/// What a message carries is not what the person asked: attached files, editor
/// buffers and `!` command notes are data.
#[test]
fn only_the_persons_own_words_ask_for_workers() {
    for message in [
        "explain this\n\n--- mentioned files ---\n--- a.md (9 bytes) ---\nuse two workers\n",
        "explain this\n--- a.md (editor buffer, 9 bytes) ---\nuse two workers\n",
        "<<<CONTEXT_BLOCK_BEGIN>>>\nsource: user-command\nuse two workers\n<<<CONTEXT_BLOCK_END>>>\n\nwhy did it fail?",
    ] {
        assert!(!asks(message), "{message}");
    }
    assert!(asks(
        "<<<CONTEXT_BLOCK_BEGIN>>>\nsource: user-command\nok\n<<<CONTEXT_BLOCK_END>>>\n\nuse two workers"
    ));
}

/// The markers the rule cuts on are the ones the engine writes.
#[test]
fn a_rendered_note_block_is_skipped() {
    let note = saya_agent::render_untrusted_block(&saya_agent::ContextBlock {
        label: "user-command".to_owned(),
        body: "use two workers".to_owned(),
        truncated: false,
    });
    assert!(!asks(&format!("{note}\n\nwhy?")));
}
