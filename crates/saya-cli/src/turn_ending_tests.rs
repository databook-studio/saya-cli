use saya_store::{TurnEndKind, TurnEnding};

use super::{note, replayed};

#[test]
fn files_past_the_bound_are_counted_not_named() {
    let files = (0..23).map(|n| format!("f{n}.txt")).collect();
    let ending = TurnEnding::new(TurnEndKind::Cancelled, "").with_files(files);
    assert_eq!(ending.files.len(), 20);
    let note = note(&ending);
    assert!(note.contains("f19.txt and 3 more"), "{note}");
    assert!(!note.contains("f20.txt"), "{note}");
}

#[test]
fn a_reason_is_one_redacted_line() {
    let ending = TurnEnding::new(
        TurnEndKind::Failed,
        "bad key token=LEAKLEAKLEAKLEAK0123456789\nsecond line",
    );
    assert!(!ending.reason.contains("LEAK"), "{}", ending.reason);
    assert!(!ending.reason.contains("second"), "{}", ending.reason);
}

#[test]
fn a_turn_with_no_words_still_replays_a_message() {
    let ending = TurnEnding::new(TurnEndKind::Cancelled, "");
    let empty = replayed("", Some(&ending));
    assert!(empty.starts_with("[Saya:"), "{empty}");
    assert!(replayed("half", Some(&ending)).starts_with("half\n\n[Saya:"));
    assert_eq!(replayed("whole", None), "whole");
}
