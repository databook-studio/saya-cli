use saya_store::{MemoryError, MemoryScope};

use super::support::{Home, ROOT, project, texts};

#[test]
fn a_missing_file_reads_empty_and_the_first_add_writes_the_header() {
    let home = Home::new("new");
    assert!(home.file().items().unwrap().is_empty());
    home.file()
        .add(&MemoryScope::Everywhere, "Use British spelling", None)
        .unwrap();
    assert_eq!(
        home.read(),
        "# Memory\nChoices SAYA remembers for you. Edit or delete any line.\n\n\
         ## Everywhere\n- Use British spelling\n"
    );
}

#[test]
fn what_the_parser_does_not_understand_survives_byte_for_byte() {
    let home = Home::new("preserve");
    let before = format!(
        "# Memory\nmy own notes\n\n<!-- - hidden\n- also hidden -->\n## Everywhere\n- one\n\
         \x20\x20continued\n```\n- fenced\n```\n\n## Shopping\n- milk\n\n## {ROOT}\n### sub\n- two\n\ntrailing"
    );
    home.write(&before);
    let file = home.file();
    assert_eq!(texts(&file, &MemoryScope::Everywhere), ["one"]);
    assert_eq!(texts(&file, &project()), ["two"]);
    file.add(&project(), "three", None).unwrap();
    assert_eq!(home.read(), before.replace("- two\n", "- two\n- three\n"));
    file.add(&MemoryScope::Everywhere, "four", None).unwrap();
    assert!(home.read().contains("- one\n  continued\n- four\n"));
}

#[test]
fn crlf_and_a_missing_final_newline_work() {
    let home = Home::new("crlf");
    home.write("# Memory\r\n\r\n## Everywhere\r\n- one");
    let file = home.file();
    assert_eq!(texts(&file, &MemoryScope::Everywhere), ["one"]);
    file.add(&MemoryScope::Everywhere, "two", None).unwrap();
    assert_eq!(
        home.read(),
        "# Memory\r\n\r\n## Everywhere\r\n- one\r\n- two\r\n"
    );
    file.add(&project(), "three", None).unwrap();
    assert!(
        home.read()
            .ends_with(&format!("- two\r\n\r\n## {ROOT}\r\n- three\r\n"))
    );
}

#[test]
fn ids_are_derived_from_section_and_text_and_duplicates_collapse() {
    let home = Home::new("ids");
    home.write(&format!(
        "## Everywhere\n- same\n- same\n## {ROOT}\n- same\n"
    ));
    let items = home.file().items().unwrap();
    assert_eq!(items.len(), 2);
    assert_ne!(items[0].id, items[1].id);
    assert!(items[0].id.as_str().starts_with("pp-"));
    assert_eq!(items[0].id.as_str().len(), 35);
    let again = home.file().items().unwrap();
    assert_eq!(items, again);
    assert!(home.file().forget(&items[0].id).unwrap());
    assert_eq!(home.read(), format!("## {ROOT}\n- same\n"));
    assert!(!home.file().forget(&items[0].id).unwrap());
}

#[test]
fn a_held_choice_is_a_quiet_success_and_replaces_swaps_in_one_write() {
    let home = Home::new("replace");
    let file = home.file();
    let first = file.add(&project(), "Use npm", None).unwrap();
    assert!(first.added);
    let again = file.add(&project(), "Use npm", None).unwrap();
    assert!(!again.added);
    assert_eq!(again.item.id, first.item.id);
    file.add(&project(), "Tabs", None).unwrap();
    let swapped = file
        .add(&project(), "Use pnpm, not npm", Some("Use npm"))
        .unwrap();
    assert!(swapped.replaced);
    assert_eq!(texts(&file, &project()), ["Use pnpm, not npm", "Tabs"]);
    // A line that is not held cannot be replaced, and nothing is written.
    let before = home.read();
    assert!(matches!(
        file.add(&project(), "Short commits", Some("nothing")),
        Err(MemoryError::NotHeld)
    ));
    assert_eq!(home.read(), before);
}

#[test]
fn edit_and_forget_all_keep_to_one_scope() {
    let home = Home::new("edit");
    let file = home.file();
    let one = file.add(&project(), "one", None).unwrap().item;
    file.add(&MemoryScope::Everywhere, "global", None).unwrap();
    let edited = file.edit(&one.id, "uno").unwrap();
    assert_eq!(edited.scope, project());
    assert_eq!(texts(&file, &project()), ["uno"]);
    assert!(matches!(
        file.edit(&one.id, "x"),
        Err(MemoryError::NotFound)
    ));
    assert_eq!(file.forget_all(&project()).unwrap(), 1);
    assert_eq!(texts(&file, &MemoryScope::Everywhere), ["global"]);
}

#[test]
fn bad_lines_are_skipped_and_bad_text_is_refused() {
    let home = Home::new("screen");
    let long = "x".repeat(1025);
    home.write(&format!(
        "## Everywhere\n- {long}\n- password=hunter2hunter2\n- bad \u{1b}[31m\n- \n- fine\n"
    ));
    let file = home.file();
    assert_eq!(texts(&file, &MemoryScope::Everywhere), ["fine"]);
    for bad in [
        long.as_str(),
        "  ",
        "a\nb",
        "api_key=sk-abcdefghijklmnopqrstuvwx",
    ] {
        assert!(
            matches!(
                file.add(&MemoryScope::Everywhere, bad, None),
                Err(MemoryError::TextNotAccepted)
            ),
            "{bad:?} was accepted"
        );
    }
}

#[test]
fn each_section_is_bounded_by_count_and_bytes() {
    let home = Home::new("bounds");
    let many: String = (0..70).map(|n| format!("- item {n}\n")).collect();
    home.write(&format!("## Everywhere\n{many}"));
    let file = home.file();
    assert_eq!(texts(&file, &MemoryScope::Everywhere).len(), 64);
    assert!(matches!(
        file.add(&MemoryScope::Everywhere, "more", None),
        Err(MemoryError::TooMany)
    ));
    for n in 0..16 {
        file.add(&project(), &format!("{n:02}{}", "y".repeat(1020)), None)
            .unwrap();
    }
    assert!(matches!(
        file.add(&project(), &"z".repeat(100), None),
        Err(MemoryError::TooMuchText)
    ));
}
