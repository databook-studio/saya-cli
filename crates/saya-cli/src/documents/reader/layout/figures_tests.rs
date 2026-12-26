//! Numbers in lines read from the right: cells, percent signs, money, signs.
//! Each line is given as the page shows it, from left to right.

use super::Glyph;

/// The cells of a row from the left, 40 apart; letters are 5 wide, 10 high.
fn row(y: f32, cells: &[&str]) -> Vec<Glyph> {
    let mut x = 0.0;
    let mut glyphs = Vec::new();
    for cell in cells {
        for letter in cell.chars() {
            glyphs.push(Glyph {
                x,
                y,
                end: x + 5.0,
                size: 10.0,
                angle: 0,
                over: false,
                text: letter.to_string(),
            });
            x += 5.0;
        }
        x += 40.0;
    }
    glyphs
}

/// What is read of rows of cells as the page shows them. Right-to-left words
/// are written here as they are read, and shown from their end.
fn read(rows: &[&[&str]]) -> String {
    let glyphs: Vec<Glyph> = rows
        .iter()
        .enumerate()
        .flat_map(|(n, cells)| row(700.0 - 20.0 * n as f32, cells))
        .collect();
    super::text(&glyphs).trim_end().to_owned()
}

/// The word as it is shown: its last letter on the left.
fn shown(word: &str) -> String {
    word.chars().rev().collect()
}

#[test]
fn number_cells_of_a_row_are_read_from_the_right() {
    let item = shown("كرسي مكتبي");
    assert_eq!(
        read(&[&["4,080", "340", "12", &item]]),
        "كرسي مكتبي 12 340 4,080"
    );
    // A cell of Latin words is a cell too.
    assert_eq!(read(&[&["7", "Oak desk", &item]]), "كرسي مكتبي Oak desk 7");
}

#[test]
fn a_number_and_numbers_with_spaces_between_stay_as_they_are() {
    let line = format!("12 340 {}", shown("عدد"));
    assert_eq!(read(&[&[&line]]), "عدد 12 340");
    // Arabic signs between digits are part of the number.
    let line = format!("١٬٢٣٤٫٥ {}", shown("عدد"));
    assert_eq!(read(&[&[&line]]), "عدد ١٬٢٣٤٫٥");
}

/// A row without a word follows the page it stands on.
#[test]
fn a_row_of_numbers_alone_follows_its_page() {
    let head = [shown("المجموع"), shown("السعر"), shown("الكمية")];
    let head: Vec<&str> = head.iter().map(String::as_str).collect();
    let page = read(&[&head, &["900", "300", "3"]]);
    assert_eq!(page, "الكمية السعر المجموع\n3 300 900");
    assert_eq!(
        read(&[&["Total", "Price"], &["900", "300"]]),
        "Total Price\n900 300"
    );
}

#[test]
fn a_percent_or_money_sign_stands_where_the_direction_rules_put_it() {
    let hebrew = |figure: &str| format!("{} {figure} {}", shown("שולמו"), shown("מתוכם"));
    assert_eq!(read(&[&[&hebrew("12%")]]), "מתוכם 12% שולמו");
    assert_eq!(read(&[&[&hebrew("$50")]]), "מתוכם $50 שולמו");
    assert_eq!(read(&[&[&hebrew("50₪")]]), "מתוכם 50₪ שולמו");
    // After an Arabic letter the same rules show the sign on the other side.
    let arabic = |figure: &str| format!("{} {figure} {}", shown("من"), shown("نسبة"));
    assert_eq!(read(&[&[&arabic("%38")]]), "نسبة 38% من");
    assert_eq!(read(&[&[&arabic("€50")]]), "نسبة 50€ من");
    assert_eq!(read(&[&[&arabic("٪٣٨")]]), "نسبة ٣٨٪ من");
    // After a Latin word it stays with its number.
    let mixed = format!("Excel 38% {}", shown("في برنامج"));
    assert_eq!(read(&[&[&mixed]]), "في برنامج Excel 38%");
}

#[test]
fn a_cell_with_one_figure_keeps_its_signs() {
    let item = shown("الربح");
    for (cell, read_as) in [
        ("38%", "38%"),
        ("%38", "38%"),
        ("$50", "$50"),
        ("-5", "-5"),
        ("5-", "-5"),
        ("-5%", "-5%"),
        ("%5-", "-5%"),
        ("-$50", "-$50"),
        ("(5)", "(5)"),
        ("10-20", "10-20"),
    ] {
        assert_eq!(
            read(&[&["7", cell, &item]]),
            format!("الربح {read_as} 7"),
            "{cell}"
        );
    }
}

/// The number of a list: "1-" before its text.
#[test]
fn the_dash_after_the_number_of_a_list_stays_after_it() {
    let text = shown("المقدمة");
    assert_eq!(read(&[&[&format!("{text} -1")]]), "1- المقدمة");
    assert_eq!(read(&[&[&text, "-1"]]), "1- المقدمة");
}

#[test]
fn a_number_inside_arabic_words_of_an_english_line_is_not_turned() {
    let line = format!(
        "the invoice number is {} 125 {} today",
        shown("من"),
        shown("رقم")
    );
    assert_eq!(read(&[&[&line]]), "the invoice number is رقم 125 من today");
}
