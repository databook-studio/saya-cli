//! The sentences about what of a document was not read.

use super::*;

fn on(page: usize, loss: Loss) -> Note {
    Note {
        page: Some(page),
        loss,
    }
}

#[test]
fn each_loss_names_its_page() {
    let notes = [
        on(7, Loss::Picture),
        on(4, Loss::Letters(12)),
        on(9, Loss::Fields(1)),
    ];
    assert_eq!(
        sentences(&notes, Unit::Page),
        [
            "page 4: 12 letters could not be read",
            "page 7: this page is a picture, and its text was not read",
            "page 9: 1 form field could not be read",
        ]
    );
}

#[test]
fn pages_in_a_row_with_one_loss_are_told_together() {
    let mut notes: Vec<Note> = (2..=9).map(|page| on(page, Loss::Picture)).collect();
    notes.push(on(3, Loss::Letters(1)));
    assert_eq!(
        sentences(&notes, Unit::Page),
        [
            "pages 2-9: each is a picture, and its text was not read",
            "page 3: 1 letter could not be read",
        ]
    );
}

/// One sentence for all of them, first, so that no list pushes it out.
#[test]
fn right_to_left_pages_are_told_once_and_before_the_rest() {
    let mut notes: Vec<Note> = (1..=60).map(|p| on(p, Loss::Letters(p))).collect();
    for page in [9, 2, 3, 4, 60] {
        notes.push(on(page, Loss::RightToLeft));
    }
    let told = sentences(&notes, Unit::Page);
    let of_order = "right-to-left text, where the order of words, numbers and \
                    table cells may be wrong; check the document";
    assert_eq!(told[0], format!("pages 2-4, 9, 60: {of_order}"));
    assert_eq!(told.len(), MAX_SENTENCES);
    assert_eq!(told.iter().filter(|t| t.contains("order")).count(), 1);
    assert_eq!(
        sentences(&[on(5, Loss::RightToLeft)], Unit::Page),
        [format!("page 5: {of_order}")]
    );
    let scattered: Vec<Note> = (1..=300)
        .step_by(2)
        .map(|p| on(p, Loss::RightToLeft))
        .collect();
    let told = sentences(&scattered, Unit::Page);
    assert!(told[0].contains(", 23 and 138 more pages: "), "{told:?}");
}

#[test]
fn a_long_list_says_how_much_it_leaves_out() {
    let notes: Vec<Note> = (1..=60).map(|p| on(p, Loss::Letters(p))).collect();
    let told = sentences(&notes, Unit::Page);
    assert_eq!(told.len(), MAX_SENTENCES);
    assert_eq!(told[19], "41 more places could not be read in full");
}
