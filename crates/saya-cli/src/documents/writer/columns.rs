//! How wide the columns of a table are, and how large its letters can be, so
//! that no word is broken where a narrower column or a smaller letter would
//! keep it whole. All in points, and reckoned: this side has no font.

use unicode_width::UnicodeWidthStr as _;

use super::spans::{Span, words};

/// A longer word than this is broken, and a longer line asks for no more room.
const LONGEST_WORD: usize = 24;
const LONGEST_LINE: usize = 60;

pub(super) type Rows = [Vec<Vec<Span>>];

pub(super) fn count(rows: &Rows) -> usize {
    rows.iter().map(Vec::len).max().unwrap_or(1).max(1)
}

/// The width letters take, reckoned as wide as bold ones with some to spare.
fn width(letters: usize, size: usize) -> usize {
    (letters * size * 13).div_ceil(20)
}

/// The width of each column in a table `total` wide with letters of `size`,
/// `room` of each kept free. `None` when words would have to be broken.
pub(super) fn whole(rows: &Rows, total: usize, size: usize, room: usize) -> Option<Vec<usize>> {
    let (least, wanted) = needs(rows, size, room);
    let least_of_all: usize = least.iter().sum();
    let spare = total.checked_sub(least_of_all)?;
    let even = total / least.len();
    if wanted.iter().all(|wanted| *wanted <= even) {
        return Some(vec![even; least.len()]);
    }
    let more: Vec<usize> = (wanted.iter().zip(&least))
        .map(|(wanted, least)| wanted - least)
        .collect();
    let asked: usize = more.iter().sum::<usize>().max(1);
    let part = |(least, more): (&usize, &usize)| least + spare * more / asked;
    Some(least.iter().zip(&more).map(part).collect())
}

/// The same where some words have to be broken: each column its share.
pub(super) fn broken(rows: &Rows, total: usize, size: usize, room: usize) -> Vec<usize> {
    whole(rows, total, size, room).unwrap_or_else(|| {
        let (least, _) = needs(rows, size, room);
        let sum: usize = least.iter().sum::<usize>().max(1);
        least.iter().map(|least| least * total / sum).collect()
    })
}

/// What each column needs for its longest word, and wants for its longest line.
fn needs(rows: &Rows, size: usize, room: usize) -> (Vec<usize>, Vec<usize>) {
    let mut least = vec![width(2, size) + room; count(rows)];
    let mut wanted = least.clone();
    for row in rows {
        for (column, cell) in row.iter().enumerate() {
            let text = words(cell);
            let word = text.split_whitespace().map(|word| word.width()).max();
            let line = text.lines().map(|line| line.width()).max();
            let word = width(word.unwrap_or(0).min(LONGEST_WORD), size) + room;
            let line = width(line.unwrap_or(0).min(LONGEST_LINE), size) + room;
            least[column] = least[column].max(word);
            wanted[column] = wanted[column].max(line).max(least[column]);
        }
    }
    (least, wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(rows: &[&[&str]]) -> Vec<Vec<Vec<Span>>> {
        let row = |row: &&[&str]| row.iter().map(|cell| vec![Span::plain(cell)]).collect();
        rows.iter().map(row).collect()
    }

    #[test]
    fn short_columns_are_even_and_a_long_text_gets_the_room() {
        let short = rows(&[&["Year", "Sum"], &["2026", "1"]]);
        assert_eq!(whole(&short, 400, 12, 10), Some(vec![200, 200]));
        let long = rows(&[&["No", &"words and more ".repeat(20)]]);
        let widths = whole(&long, 400, 12, 10).unwrap();
        assert!(widths[0] < 60 && widths[1] > 330, "{widths:?}");
        assert!(widths.iter().sum::<usize>() <= 400);
    }

    #[test]
    fn words_that_do_not_fit_ask_for_smaller_letters() {
        let wide = rows(&[&["Column"; 10]]);
        assert_eq!(whole(&wide, 500, 20, 10), None);
        assert!(whole(&wide, 500, 10, 10).is_some());
        assert!(broken(&wide, 500, 20, 10).iter().sum::<usize>() <= 500);
        assert_eq!(broken(&rows(&[&[]]), 100, 10, 5), [100]);
    }
}
