use super::Glyph;
use super::script::impossible_joins;

/// The letters of `text` side by side from `x`, each half as wide as high.
fn run(x: f32, y: f32, size: f32, text: &str) -> Vec<Glyph> {
    text.chars()
        .enumerate()
        .map(|(at, letter)| {
            let x = x + at as f32 * size * 0.5;
            Glyph {
                x,
                y,
                end: x + size * 0.5,
                size,
                angle: 0,
                over: false,
                text: letter.to_string(),
            }
        })
        .collect()
}

fn page(runs: Vec<Vec<Glyph>>) -> String {
    super::text(&runs.concat())
}

#[test]
fn pieces_of_a_line_drawn_apart_are_one_line() {
    let text = page(vec![
        run(0.0, 700.0, 10.0, "first"),
        run(0.0, 600.0, 10.0, "last"),
        run(30.0, 700.0, 10.0, "word"),
    ]);
    assert_eq!(text, "first word\nlast\n");
}

#[test]
fn a_raised_figure_stays_on_its_line() {
    let text = page(vec![
        run(0.0, 700.0, 10.0, "mass"),
        run(20.0, 704.0, 6.0, "2"),
        run(24.0, 700.0, 10.0, "s"),
    ]);
    assert_eq!(text, "mass2s\n");
}

#[test]
fn letters_drawn_twice_in_one_place_are_read_once() {
    let word = run(0.0, 700.0, 10.0, "bold");
    let mut twice = Vec::new();
    for glyph in word {
        twice.extend([glyph.clone(), glyph]);
    }
    assert_eq!(page(vec![twice]), "bold\n");
}

/// Rows drawn across two columns are read one column after the other.
#[test]
fn two_columns_drawn_row_by_row_are_read_one_by_one() {
    let left = "the left column holds these words";
    let right = "and the right column holds others";
    let rows = (0..8)
        .flat_map(|row| {
            let y = 700.0 - 12.0 * row as f32;
            [run(0.0, y, 10.0, left), run(300.0, y, 10.0, right)]
        })
        .collect();
    let expected = format!("{left}\n").repeat(8) + &format!("{right}\n").repeat(8);
    assert_eq!(page(rows), expected);
}

#[test]
fn a_number_in_right_to_left_text_keeps_its_order() {
    // Drawn from the left: the line's end first.
    let shown = "123 \u{5dd}\u{5d5}\u{5dc}\u{5e9}";
    let text = page(vec![run(0.0, 700.0, 10.0, shown)]);
    assert_eq!(text, "\u{5e9}\u{5dc}\u{5d5}\u{5dd} 123\n");
}

/// What lies over the page joins the line beside it, not the text's order.
#[test]
fn a_field_over_the_page_joins_its_line() {
    let mut field = run(40.0, 700.0, 10.0, "Robin");
    field.iter_mut().for_each(|glyph| glyph.over = true);
    let text = page(vec![
        run(0.0, 700.0, 10.0, "Name:"),
        run(0.0, 650.0, 10.0, "Place:"),
        field,
    ]);
    assert_eq!(text, "Name: Robin\nPlace:\n");
}

/// No order, size or place of glyphs drops or doubles one.
#[test]
fn every_letter_comes_out_once_wherever_it_stands() {
    let mut state = 7u32;
    let mut next = |most: u32| {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (state >> 16) % most
    };
    for _ in 0..200 {
        let glyphs: Vec<Glyph> = (0..60)
            .map(|at| {
                let x = next(600) as f32;
                let size = 1.0 + next(30) as f32;
                Glyph {
                    x,
                    y: next(800) as f32,
                    end: x + size * 0.5,
                    size,
                    angle: next(3) as i32,
                    over: next(9) == 0,
                    text: char::from_u32(0x4e00 + at).expect("a letter").to_string(),
                }
            })
            .collect();
        let mut out: Vec<char> = super::text(&glyphs)
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        out.sort_unstable();
        let expected: Vec<char> = (0..60)
            .filter_map(|at| char::from_u32(0x4e00 + at))
            .collect();
        assert_eq!(out, expected);
    }
}

#[test]
fn arabic_shapes_that_cannot_meet_are_counted() {
    // Alef never joins the next letter; the second shape is joined to it.
    assert_eq!(impossible_joins("\u{627}\u{fe8e}"), 1);
    assert_eq!(impossible_joins("\u{628}\u{fe8e}"), 0);
    assert_eq!(impossible_joins("\u{627}\u{fe8d}"), 0);
}
