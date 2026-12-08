use super::*;
use saya_store::RedactedSteer;

fn saved_with(steers: Vec<RedactedSteer>, assistant: &str) -> RedactedSession {
    RedactedSession {
        id: "steered".into(),
        turns: vec![RedactedTurn {
            user: "q".into(),
            assistant: assistant.into(),
            steers,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A steer is a message of the record: redacted like the rest and bounded.
#[test]
fn a_saved_steer_is_redacted_and_bounded() {
    let root = temp_root("steers-redact");
    let store = FsSessionStore::new(&root);
    let long = "x".repeat(10_000);
    block_on(store.save(saved_with(
        vec![
            RedactedSteer {
                text: "use password=steer-secret now".into(),
                after: 1,
            },
            RedactedSteer {
                text: long,
                after: 1,
            },
        ],
        "an answer",
    )))
    .unwrap();
    let saved = std::fs::read_to_string(root.join("steered.json")).unwrap();
    assert!(!saved.contains("steer-secret"), "{saved}");
    let loaded = block_on(store.load("steered")).unwrap().unwrap();
    let steers = &loaded.turns[0].steers;
    assert_eq!(steers.len(), 2);
    assert!(
        steers[1].text.len() <= 2_048 + 4,
        "{}",
        steers[1].text.len()
    );
    let _ = std::fs::remove_dir_all(root);
}

/// A record written before steering existed loads with none, and a turn with
/// none writes no key: the shape stays additive.
#[test]
fn a_record_without_steers_loads_and_saves_without_the_key() {
    let root = temp_root("steers-compat");
    let store = FsSessionStore::new(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("old.json"),
        r#"{"version":2,"id":"old","provider":"anthropic","model":"m","turns":[{"user":"q","assistant":"a"}],"messages":[]}"#,
    )
    .unwrap();
    let loaded = block_on(store.load("old")).unwrap().unwrap();
    assert!(loaded.turns[0].steers.is_empty());
    assert!(loaded.provider_preset.is_none());
    block_on(store.save(loaded)).unwrap();
    let saved = std::fs::read_to_string(root.join("old.json")).unwrap();
    assert!(!saved.contains("steers"), "{saved}");
    assert!(!saved.contains("provider_preset"), "{saved}");
    let _ = std::fs::remove_dir_all(root);
}

/// The offset follows the redaction: the steer still points at the end of the
/// text it followed when an earlier secret changed the text's length.
#[test]
fn a_steer_offset_follows_the_redacted_answer() {
    let root = temp_root("steers-offset");
    let store = FsSessionStore::new(&root);
    let first = "key password=hunter2hunter2hunter2 done";
    block_on(store.save(saved_with(
        vec![RedactedSteer {
            text: "more".into(),
            after: first.len(),
        }],
        &format!("{first}\n\nsecond"),
    )))
    .unwrap();
    let loaded = block_on(store.load("steered")).unwrap().unwrap();
    let turn = &loaded.turns[0];
    let at = turn.steers[0].after;
    assert!(turn.assistant.is_char_boundary(at));
    assert!(
        turn.assistant[at..].trim_start().starts_with("second"),
        "{turn:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}
