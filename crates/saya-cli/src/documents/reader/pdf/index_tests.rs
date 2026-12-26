use super::*;

const OBJECTS: &str = "%PDF-1.4\n1 0 obj\n<<>>\nendobj\n2 0 obj\n<<>>\nendobj\n";

fn file(table: &str, trailer: &str) -> Vec<u8> {
    format!(
        "{OBJECTS}{table}trailer\n<<{trailer}>>\nstartxref\n{}\n%%EOF",
        OBJECTS.len()
    )
    .into_bytes()
}

const BOTH: &str = "xref\n0 3\n0000000000 65535 f \n0000000009 00000 n \n0000000029 00000 n \n";

#[test]
fn a_table_whose_objects_are_all_there_is_sound() {
    assert!(!damaged(&file(BOTH, "/Size 3")));
}

/// Many writers get an offset wrong; the object is there all the same.
#[test]
fn a_wrong_offset_alone_is_no_loss() {
    assert!(!damaged(&file(
        &BOTH.replace("0000000029", "0000000031"),
        ""
    )));
}

#[test]
fn an_object_that_is_nowhere_is_damage_unless_it_was_given_up() {
    let three = BOTH.replace("0 3", "0 4") + "0000000400 00000 n \n";
    assert!(damaged(&file(&three, "")));
    for given_up in ["0000000400 00001 f", "0000000000 00000 n"] {
        let table = three.replace("0000000400 00000 n", given_up);
        assert!(!damaged(&file(&table, "")), "{given_up}");
    }
}

#[test]
fn a_file_without_an_end_or_with_an_end_that_leads_nowhere_is_damaged() {
    assert!(damaged(OBJECTS.as_bytes()));
    assert!(damaged(format!("{OBJECTS}startxref\n5\n%%EOF").as_bytes()));
    assert!(damaged(format!("{OBJECTS}startxref\nzz").as_bytes()));
}

#[test]
fn a_table_that_leads_back_to_itself_ends() {
    let itself = format!("/Prev {}", OBJECTS.len());
    assert!(!damaged(&file(BOTH, &itself)));
}
