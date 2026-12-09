use super::*;

fn item(id: &str, encrypted: &str) -> ReasoningItem {
    ReasoningItem {
        id: id.into(),
        encrypted: encrypted.into(),
    }
}

#[test]
fn items_round_trip_through_the_signature_in_order() {
    let items = vec![
        item("rs_test_1", "ENC_TEST_PLACEHOLDER"),
        item("rs_test_2", "ENC2"),
    ];
    let packed = pack(items.clone(), 10);
    assert!(packed.dropped.is_empty());
    let signature = packed.signature.expect("fits");
    assert_eq!(
        signature,
        r#"[{"i":"rs_test_1","e":"ENC_TEST_PLACEHOLDER"},{"i":"rs_test_2","e":"ENC2"}]"#
    );
    assert_eq!(unpack(&signature).unwrap(), items);
}

#[test]
fn a_foreign_or_malformed_signature_is_not_replayable() {
    for signature in [
        "EqMBCkgIARABGAIiQMZ3q9a0Zm9yZWlnbg==",
        "{}",
        "[]",
        r#"[{"i":"rs_1"}]"#,
        r#"[{"i":"rs_1","e":"x","extra":1}]"#,
        r#"[{"i":"","e":"x"}]"#,
        r#"[{"i":"rs 1","e":"x"}]"#,
        r#"[{"i":"rs_1","e":""}]"#,
        "",
    ] {
        assert_eq!(
            unpack(signature).unwrap_err(),
            ReplayDrop::Unparseable,
            "{signature:?}"
        );
    }
}

#[test]
fn an_over_long_stored_signature_is_not_replayable() {
    let big = format!(
        r#"[{{"i":"rs_1","e":"{}"}}]"#,
        "A".repeat(MAX_REPLAYED_REASONING_BYTES)
    );
    assert_eq!(unpack(&big).unwrap_err(), ReplayDrop::OverBound);
}

#[test]
fn a_blob_over_the_bound_is_dropped_with_a_recorded_reason_and_the_bound_holds() {
    let packed = pack(
        vec![item("rs_big", &"A".repeat(MAX_REPLAYED_REASONING_BYTES))],
        0,
    );
    assert_eq!(packed.signature, None);
    assert_eq!(packed.dropped, vec![ReplayDrop::OverBound]);
    assert!(!ReplayDrop::OverBound.reason().is_empty());
}

#[test]
fn the_summary_text_shares_the_bound_with_the_signature() {
    let blob = "A".repeat(1000);
    let text_len = MAX_REPLAYED_REASONING_BYTES - 500;
    assert_eq!(pack(vec![item("rs_1", &blob)], text_len).signature, None);
    let kept = pack(vec![item("rs_1", &blob)], 0)
        .signature
        .expect("fits alone");
    assert!(kept.len() + text_len > MAX_REPLAYED_REASONING_BYTES);
}

#[test]
fn only_the_items_that_do_not_fit_are_dropped() {
    let items = vec![
        item("rs_1", "small"),
        item("rs_2", &"A".repeat(MAX_REPLAYED_REASONING_BYTES)),
        item("rs_3", "tail"),
    ];
    let packed = pack(items, 0);
    assert_eq!(packed.dropped, vec![ReplayDrop::OverBound]);
    let kept = unpack(&packed.signature.unwrap()).unwrap();
    assert_eq!(
        kept.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
        ["rs_1", "rs_3"]
    );
    assert!(packed_len_within_bound(&kept));
}

fn packed_len_within_bound(items: &[ReasoningItem]) -> bool {
    serde_json::to_string(items).unwrap().len() <= MAX_REPLAYED_REASONING_BYTES
}

#[test]
fn the_item_count_is_bounded() {
    let items: Vec<_> = (0..MAX_REPLAY_ITEMS + 3)
        .map(|n| item(&format!("rs_{n}"), "e"))
        .collect();
    let packed = pack(items, 0);
    assert_eq!(packed.dropped, vec![ReplayDrop::TooManyItems; 3]);
    assert_eq!(
        unpack(&packed.signature.unwrap()).unwrap().len(),
        MAX_REPLAY_ITEMS
    );
}

#[test]
fn malformed_items_are_dropped_not_sent() {
    let packed = pack(vec![item("", "e"), item("rs_ok", "e")], 0);
    assert_eq!(packed.dropped, vec![ReplayDrop::Unparseable]);
    assert_eq!(unpack(&packed.signature.unwrap()).unwrap().len(), 1);
}
