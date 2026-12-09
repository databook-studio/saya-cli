use super::super::listing::context_block;
use super::super::{LISTED_DESCRIPTION_BYTES, MAX_LISTING_BYTES, MAX_SKILLS, list_text};
use super::fixtures::{Folders, text};

#[test]
fn no_skills_state_no_block() {
    let folders = Folders::new();
    assert!(context_block(&folders.load()).is_none());
}

#[test]
fn the_block_carries_names_and_descriptions_and_never_a_body() {
    let folders = Folders::new();
    folders.user(
        "review",
        &text("review", "Review a diff", "SECRET-BODY-ONE"),
    );
    folders.project("deploy", &text("deploy", "Ship it", "SECRET-BODY-TWO"));
    let block = context_block(&folders.load()).expect("a block");
    assert_eq!(block.label, "skills");
    assert!(
        block.body.contains("- review: Review a diff"),
        "{}",
        block.body
    );
    assert!(block.body.contains("- deploy: Ship it"), "{}", block.body);
    assert!(block.body.contains("`skill`"), "it says how to load one");
    assert!(!block.body.contains("SECRET-BODY"));
    assert!(!block.truncated);
}

#[test]
fn a_long_description_is_cut_in_the_listing_at_a_character_boundary() {
    let folders = Folders::new();
    let long = "é".repeat(400);
    folders.user("wordy", &text("wordy", &long, "body"));
    let block = context_block(&folders.load()).unwrap();
    let line = block
        .body
        .lines()
        .find(|l| l.starts_with("- wordy"))
        .unwrap();
    let kept = line.trim_start_matches("- wordy: ");
    assert!(kept.ends_with('…'), "{line}");
    assert!(
        kept.len() <= LISTED_DESCRIPTION_BYTES + '…'.len_utf8(),
        "{} bytes",
        kept.len()
    );
}

#[test]
fn the_block_is_bounded_however_many_skills_there_are() {
    let folders = Folders::new();
    let long = "d".repeat(1000);
    for index in 0..MAX_SKILLS {
        let name = format!("skill-with-a-rather-long-name-{index:03}");
        folders.project(&name, &text(&name, &long, "body"));
    }
    let block = context_block(&folders.load()).unwrap();
    assert!(
        block.body.len() <= MAX_LISTING_BYTES,
        "{} bytes",
        block.body.len()
    );
    assert!(block.body.contains("more not listed"), "{}", block.body);
    assert!(block.body.contains("/skills"), "{}", block.body);
}

#[test]
fn slash_skills_lists_each_skill_with_its_source_and_says_what_was_skipped() {
    let folders = Folders::new();
    folders.user("review", &text("review", "Review a diff", "body"));
    folders.project("deploy", &text("deploy", &"w".repeat(300), "body"));
    folders.project("broken", "no front matter");
    let words = list_text(&folders.load());
    assert!(
        words.contains("review") && words.contains("user"),
        "{words}"
    );
    assert!(
        words.contains("deploy") && words.contains("project"),
        "{words}"
    );
    assert!(
        !words.contains(&"w".repeat(300)),
        "descriptions are cut: {words}"
    );
    assert!(
        words.contains("broken"),
        "the skipped file is named: {words}"
    );
}

#[test]
fn slash_skills_with_none_says_where_they_go() {
    let folders = Folders::new();
    let words = list_text(&folders.load());
    assert!(words.contains("No skills"), "{words}");
    assert!(words.contains(".saya/skills"), "{words}");
    assert!(words.contains("SKILL.md"), "{words}");
}
