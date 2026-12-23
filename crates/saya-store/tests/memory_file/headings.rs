//! A section left empty by Saya loses its heading, unless the person wrote
//! something under it.

use saya_store::MemoryScope;

use super::support::{Home, ROOT, project};

const HEAD: &str = "# Memory\nChoices SAYA remembers for you. Edit or delete any line.\n";

#[test]
fn forgetting_the_last_choice_removes_its_heading_and_the_blank_before_it() {
    let home = Home::new("empty-section");
    let file = home.file();
    file.add(&MemoryScope::Everywhere, "global", None).unwrap();
    let mine = file.add(&project(), "mine", None).unwrap().item;
    assert!(file.forget(&mine.id).unwrap());
    assert_eq!(home.read(), format!("{HEAD}\n## Everywhere\n- global\n"));

    home.write(&format!(
        "{HEAD}\n## {ROOT}\n- mine\n\n## Everywhere\n- global\n"
    ));
    assert_eq!(file.forget_all(&project()).unwrap(), 1);
    assert_eq!(home.read(), format!("{HEAD}\n## Everywhere\n- global\n"));
}

#[test]
fn a_heading_with_the_persons_own_words_under_it_stays() {
    for own in ["notes to self", "<!-- keep -->", "### sub", "  continued"] {
        let home = Home::new("own-words");
        home.write(&format!("{HEAD}\n## {ROOT}\n- mine\n{own}\n"));
        let file = home.file();
        let id = file.items().unwrap()[0].id.clone();
        assert!(file.forget(&id).unwrap());
        assert_eq!(home.read(), format!("{HEAD}\n## {ROOT}\n{own}\n"), "{own}");
    }
}

#[test]
fn a_heading_the_person_left_empty_is_not_touched() {
    let home = Home::new("left-empty");
    home.write("## /elsewhere\n\n## Everywhere\n- one\n- two\n");
    let file = home.file();
    let id = file.items().unwrap()[0].id.clone();
    assert!(file.forget(&id).unwrap());
    assert_eq!(home.read(), "## /elsewhere\n\n## Everywhere\n- two\n");
}

#[test]
fn replacing_into_a_held_line_removes_a_repeated_heading_it_emptied() {
    let home = Home::new("replace-empties");
    home.write(&format!("## {ROOT}\n- new\n\n## {ROOT}\n- old\n"));
    home.file().add(&project(), "new", Some("old")).unwrap();
    assert_eq!(home.read(), format!("## {ROOT}\n- new\n"));
}
