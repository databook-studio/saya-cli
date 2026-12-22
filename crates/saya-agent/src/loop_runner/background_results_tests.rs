use super::*;

fn delivered(results: &BackgroundResults) -> Vec<String> {
    let mut messages = Vec::new();
    results.deliver(&mut messages);
    messages
        .into_iter()
        .map(|message| message.content)
        .collect()
}

#[test]
fn a_note_is_delivered_verbatim_once_a_request_carries_it() {
    let results = BackgroundResults::default();
    results.push_note("From helper-1: found it".to_owned());
    assert!(results.has_unread());
    assert_eq!(delivered(&results), ["From helper-1: found it"]);
    assert_eq!(results.confirm(), 1);
    assert!(results.is_empty());
}

#[test]
fn notes_and_results_share_the_one_bound() {
    let results = BackgroundResults::default();
    for number in 0..=MAX_BACKGROUND_RESULTS {
        results.push_note(format!("note {number}"));
    }
    let texts = delivered(&results);
    assert_eq!(texts.len(), MAX_BACKGROUND_RESULTS + 1);
    assert!(texts[0].contains("dropped"), "{texts:?}");
    assert_eq!(
        texts.last().unwrap(),
        &format!("note {MAX_BACKGROUND_RESULTS}")
    );
}
