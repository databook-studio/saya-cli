use super::*;
use saya_store::{RedactedStep, STEPS_PER_TURN_MAX, STEPS_RECORD_MAX_BYTES, StepStatus};

fn step(n: usize, title: &str) -> RedactedStep {
    RedactedStep {
        id: format!("call-{n}"),
        kind: "execute".into(),
        title: title.into(),
        status: StepStatus::Completed,
        paths: Vec::new(),
        lines_added: None,
        lines_removed: None,
        command: Some(title.into()),
        rejected: false,
    }
}

fn save(root: &std::path::Path, turns: Vec<RedactedTurn>) -> RedactedSession {
    let store = FsSessionStore::new(root);
    block_on(async {
        store
            .save(RedactedSession {
                id: "kept".into(),
                turns,
                ..Default::default()
            })
            .await
            .unwrap();
        store.load("kept").await.unwrap().unwrap()
    })
}

fn turn_of(steps: Vec<RedactedStep>) -> RedactedTurn {
    RedactedTurn {
        user: "q".into(),
        assistant: "a".into(),
        steps,
        ..Default::default()
    }
}

#[test]
fn a_turn_keeps_its_newest_steps_and_says_how_many_went() {
    let root = temp_root("steps-turn");
    let steps = (1..=STEPS_PER_TURN_MAX + 3)
        .map(|n| step(n, "ls"))
        .collect();
    let loaded = save(&root, vec![turn_of(steps)]);
    let turn = &loaded.turns[0];
    assert_eq!(turn.steps.len(), STEPS_PER_TURN_MAX);
    assert_eq!(turn.steps[0].id, "call-4");
    assert_eq!(turn.steps_dropped, 3);
    std::fs::remove_dir_all(root).unwrap();
}

/// The record's steps have one byte bound: the oldest turn gives first.
#[test]
fn a_record_keeps_its_steps_within_the_byte_bound_oldest_first() {
    let root = temp_root("steps-record");
    let wide = "x".repeat(500);
    let turns: Vec<RedactedTurn> = (0..6)
        .map(|t| {
            turn_of(
                (0..STEPS_PER_TURN_MAX)
                    .map(|n| step(t * 1000 + n, &wide))
                    .collect(),
            )
        })
        .collect();
    let loaded = save(&root, turns);
    let held: usize = loaded
        .turns
        .iter()
        .flat_map(|turn| &turn.steps)
        .map(|step| serde_json::to_vec(step).unwrap().len())
        .sum();
    assert!(held <= STEPS_RECORD_MAX_BYTES, "{held}");
    assert!(loaded.turns[0].steps.is_empty());
    assert_eq!(loaded.turns[0].steps_dropped as usize, STEPS_PER_TURN_MAX);
    assert_eq!(loaded.turns[5].steps.len(), STEPS_PER_TURN_MAX);
    let total: usize = loaded
        .turns
        .iter()
        .map(|turn| turn.steps.len() + turn.steps_dropped as usize)
        .sum();
    assert_eq!(total, 6 * STEPS_PER_TURN_MAX);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_steps_text_is_redacted_and_bounded_at_the_save() {
    let root = temp_root("steps-redact");
    let mut one = step(1, "export API_KEY=sk-live-0123456789abcdef");
    one.title = "t".repeat(1000);
    one.paths = (0..20).map(|n| format!("file-{n}")).collect();
    let loaded = save(&root, vec![turn_of(vec![one])]);
    let kept = &loaded.turns[0].steps[0];
    assert!(!kept.command.as_deref().unwrap().contains("sk-live"));
    assert!(kept.title.chars().count() <= 200);
    assert!(kept.paths.len() <= 8);
    std::fs::remove_dir_all(root).unwrap();
}

/// A record written before steps existed re-saves without new keys.
#[test]
fn an_old_record_re_saves_byte_for_byte() {
    let root = temp_root("steps-old");
    let store = FsSessionStore::new(&root);
    let first = block_on(async {
        store
            .save(RedactedSession {
                id: "old".into(),
                turns: vec![RedactedTurn {
                    user: "q".into(),
                    assistant: "a".into(),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .await
            .unwrap();
        std::fs::read(root.join("old.json")).unwrap()
    });
    assert!(!String::from_utf8_lossy(&first).contains("steps"));
    block_on(async {
        let loaded = store.load("old").await.unwrap().unwrap();
        store.save(loaded).await.unwrap();
    });
    assert_eq!(std::fs::read(root.join("old.json")).unwrap(), first);
    std::fs::remove_dir_all(root).unwrap();
}
