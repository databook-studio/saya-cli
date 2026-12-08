//! A background result that is read after the working files were rewound says
//! so in its header, so the model does not trust what it saw before the rewind.
//! Results queued after the rewind, and runs that never rewound, are untouched.
use saya_agent::*;

fn result(agent: &str) -> BackgroundResult {
    BackgroundResult {
        agent: agent.to_owned(),
        kind: "explore".to_owned(),
        outcome: BackgroundOutcome::Done,
        body: format!("{agent} found it"),
    }
}

fn headers(queue: &BackgroundResults) -> Vec<String> {
    let mut messages = Vec::new();
    queue.set_turn(3);
    queue.deliver(&mut messages);
    messages
        .iter()
        .map(|message| {
            message
                .content
                .lines()
                .next()
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

#[test]
fn a_result_queued_before_a_rewind_says_the_files_were_rewound() {
    let queue = BackgroundResults::default();
    queue.push(result("helper-1"));
    queue.mark_rewound();
    queue.push(result("helper-2"));
    assert_eq!(
        headers(&queue),
        vec![
            "[background helper helper-1 \u{b7} explore \u{b7} done \u{b7} read at turn 3 \u{b7} files were rewound since this ran]",
            "[background helper helper-2 \u{b7} explore \u{b7} done \u{b7} read at turn 3]",
        ]
    );
}

#[test]
fn a_queue_that_never_saw_a_rewind_reads_exactly_as_before() {
    let queue = BackgroundResults::default();
    queue.push(result("helper-1"));
    assert_eq!(
        headers(&queue),
        vec!["[background helper helper-1 \u{b7} explore \u{b7} done \u{b7} read at turn 3]"]
    );
}

#[test]
fn the_mark_follows_its_entry_as_earlier_ones_are_confirmed() {
    let queue = BackgroundResults::default();
    queue.push(result("helper-1"));
    queue.push(result("helper-2"));
    // The first is delivered and confirmed; the rewind then comes, marking
    // only the one still queued.
    let mut messages = Vec::new();
    queue.deliver(&mut messages);
    assert_eq!(queue.confirm(), 2);
    queue.push(result("helper-3"));
    queue.mark_rewound();
    queue.push(result("helper-4"));
    let seen = headers(&queue);
    assert!(
        seen[0].contains("helper-3") && seen[0].ends_with("files were rewound since this ran]")
    );
    assert!(seen[1].contains("helper-4") && !seen[1].contains("rewound"));
}

#[test]
fn a_cleared_queue_forgets_the_mark() {
    let queue = BackgroundResults::default();
    queue.push(result("helper-1"));
    queue.mark_rewound();
    queue.clear();
    queue.push(result("helper-2"));
    assert!(!headers(&queue)[0].contains("rewound"));
}
