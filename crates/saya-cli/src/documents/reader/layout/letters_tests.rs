use super::letters::plain;

fn read(pages: &[&str]) -> Vec<String> {
    let mut pages: Vec<String> = pages.iter().map(ToString::to_string).collect();
    plain(&mut pages);
    pages
}

#[test]
fn shapes_become_the_letters_a_search_looks_for() {
    for (shapes, letters) in [
        // The word for peace: seen, lam-alef as one shape, meem.
        ("\u{feb3}\u{fefc}\u{fee1}", "سلام"),
        ("\u{fef5}\u{fef7}\u{fef9}", "لآلألإ"),
        ("\u{fdf2} \u{fdf3}", "الله اكبر"),
        ("\u{fdfa}", "صلى الله عليه وسلم"),
        // A vowel sign on its line, and two in one shape.
        ("\u{fe91}\u{fe77}\u{fc60}", "ب\u{64e}\u{64e}\u{651}"),
        // Hebrew: a wide letter, one with its point, two letters in one.
        ("\u{fb25}\u{fb2a}\u{fb4f}", "לש\u{5c1}אל"),
        // The first shape and the last of the table.
        ("\u{fb1d}\u{fefc}", "י\u{5b4}لا"),
        // Not a shape of a letter: stays.
        ("\u{fd3e}7\u{fd3f} fi é 漢", "\u{fd3e}7\u{fd3f} fi é 漢"),
    ] {
        assert_eq!(read(&[shapes]), [letters]);
    }
}

/// No shape is left for the reader to know, but the few that are no letter.
#[test]
fn every_joined_shape_has_letters() {
    for shape in ('\u{fe70}'..='\u{fefc}').chain('\u{fb50}'..='\u{fbb1}') {
        let read = read(&[&shape.to_string()]);
        let known = read[0].chars().all(|c| c < '\u{fb00}');
        assert!(
            known || matches!(shape, '\u{fe73}' | '\u{fe75}'),
            "{shape:?}"
        );
    }
}

/// "In it is a new city and its people": yeh and heh by their Persian and Urdu
/// names, as shapes and, for the first shape of heh, as a letter.
const ARABIC: &str = "\u{fed3}\u{fbfe}\u{fbad}\u{627} \u{fee3}\u{62f}\u{fbff}\u{fee8}\u{fe94} \
                      \u{62c}\u{62f}\u{fbff}\u{62f}\u{629} \u{648}\u{627}\u{6be}\u{fee0}\u{fbab}\u{627}";

#[test]
fn shapes_arabic_shares_are_arabic_letters_in_an_arabic_text() {
    assert_eq!(read(&[ARABIC]), ["فيها مدينة جديدة واهلها"]);
    // The last shape of yeh has no dots there, so it is an alef maksura; the
    // first shape of keheh is that of kaf.
    let page = format!("{ARABIC} \u{fee3}\u{fee8}\u{fbfd} \u{fb90}\u{fe98}\u{fe90}");
    assert_eq!(read(&[&page]), ["فيها مدينة جديدة واهلها منى كتب"]);
}

/// "This big book is in Iran" in Persian, and "my house" in Urdu.
#[test]
fn the_same_shapes_stay_in_a_persian_or_urdu_text() {
    let persian = "\u{fbfe}\u{fb8f} \u{fb90}\u{fe98}\u{fe8e}\u{fe8f} \u{fe91}\u{feb0}\u{631}\u{fb92} \u{fbfd}";
    assert_eq!(read(&[persian]), ["یک کتاب بزرگ ی"]);
    let urdu =
        "\u{fee3}\u{fbff}\u{fead}\u{fe8d} \u{fb94}\u{fbad}\u{fead} \u{fbfe}\u{fba9}\u{627}\u{fb9f}";
    assert_eq!(read(&[urdu]), ["میرا گھر یہاں"]);
}

/// Persian has one heh, and a file may name it by the second one of Urdu.
#[test]
fn heh_is_plain_in_a_persian_text_and_stays_in_an_urdu_one() {
    let persian = "\u{62c}\u{644}\u{633}\u{fbab} \u{6be}\u{641}\u{62a}\u{fbab} گزارش";
    assert_eq!(read(&[persian]), ["جلسه هفته گزارش"]);
    // Yeh keeps its Persian letter there.
    assert_eq!(read(&["چه \u{fbab}\u{fbfd}"]), ["چه هی"]);
    for urdu in [
        "گ\u{fbad}ر میں",
        "گ\u{fbad}ر ٹ",
        "گ\u{fbad}ر ڈ",
        "گ\u{fbad}ر ڑ",
        "گ\u{fbad}ر ے",
    ] {
        assert!(read(&[urdu])[0].starts_with("گھر"), "{urdu}");
    }
    // A page with too few letters to tell, in an Urdu document.
    assert!(read(&["گ\u{fbad}ر", "یہ لوگ ہیں"])[0].starts_with("گھر"));
    // A Persian page in a document that has an Urdu one as well.
    let long = format!("{persian} پدر گفت که چرا کتاب بزرگ پیش پنجره است");
    assert!(read(&[&long, "یہ لوگ ہیں"])[0].starts_with("جلسه هفته"));
}

#[test]
fn what_no_other_letter_tells_stays_as_the_file_says() {
    assert_eq!(read(&["\u{fbfe}\u{648}\u{645}"]), ["یوم"]);
    // Both kinds of letter on one page.
    let both = format!("{ARABIC} گ پ چ");
    assert!(read(&[&both])[0].starts_with("فیها"));
    let both = format!("{ARABIC} گ پ چ ٹ");
    assert!(read(&[&both])[0].starts_with("فیھا"));
}

#[test]
fn a_page_without_a_sign_of_its_own_follows_the_document() {
    let day = "\u{fbfe}\u{648}\u{645}";
    assert_eq!(read(&[ARABIC, day])[1], "يوم");
    // Pages of both languages: each by its own letters, the third unknown.
    let read = read(&[ARABIC, "پدر چه گفت \u{fbfe}\u{fb91}", day]);
    assert_eq!(read[1..], ["پدر چه گفت یک", "یوم"]);
}

/// A Persian name in a long Arabic text keeps its letters.
#[test]
fn a_foreign_word_in_an_arabic_text_stays() {
    let page = format!(
        "{} \u{fb94}\u{fbff}\u{fef2}",
        format!("{ARABIC} ").repeat(12)
    );
    let read = read(&[&page]);
    assert!(read[0].starts_with("فيها مدينة"));
    assert!(read[0].ends_with("گیي"), "{}", read[0]);
}
