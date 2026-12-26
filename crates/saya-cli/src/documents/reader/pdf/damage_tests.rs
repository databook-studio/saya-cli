//! Files damaged at random: whatever is lost is refused or told. The dice are
//! loaded, so a failure repeats.

use super::fixtures::{Made, build, content, full_page, packed};
use super::streams::find;
use crate::documents::Document;
use crate::documents::reader::read;

struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % most.max(1)
    }
}

/// Four pages of text, each of its own words, all compressed.
fn whole() -> Made {
    (0..4u32).fold(build(&[""; 4], ""), |made, at| {
        let text = full_page(30).replace("quarterly", &format!("page{at}"));
        made.with(content(at), packed("", text.as_bytes()))
    })
}

fn all_starts(bytes: &[u8], wanted: &[u8]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = find(bytes, wanted, from) {
        found.push(at);
        from = at + wanted.len();
    }
    found
}

fn damage(bytes: &[u8], dice: &mut Dice, round: usize) -> Vec<u8> {
    let mut out = bytes.to_vec();
    match round % 4 {
        // Cut short.
        0 => out.truncate(out.len() / 5 + dice.below(out.len() * 3 / 4)),
        // The inside of one compressed part.
        1 => {
            let starts = all_starts(&out, b"FlateDecode");
            let start = starts[dice.below(starts.len())];
            let from = find(&out, b"stream\n", start).expect("data") + 7;
            let end = find(&out, b"endstream", from).expect("an end") - 1;
            let at = from + dice.below(end - from);
            for byte in out[at..end].iter_mut().take(8) {
                *byte = dice.below(256) as u8;
            }
        }
        // The start of one object.
        2 => {
            let starts = all_starts(&out, b" 0 obj");
            out[starts[dice.below(starts.len())] - 1] = b'z';
        }
        // A few bytes anywhere.
        _ => {
            for _ in 0..=dice.below(6) {
                let at = dice.below(out.len());
                out[at] = dice.below(256) as u8;
            }
        }
    }
    out
}

fn words(document: &Document) -> Vec<String> {
    let mut words: Vec<String> = (document.pages.iter())
        .flat_map(|page| page.split_whitespace().map(str::to_owned))
        .collect();
    words.sort();
    words
}

#[test]
fn what_damage_takes_is_refused_or_told() {
    let bytes = whole().bytes();
    let truth = read(bytes.clone()).expect("the whole file reads");
    assert_eq!(truth.notes, []);
    let truth = words(&truth);
    let mut dice = Dice(20_261_226);
    let (mut told, mut unharmed) = (0, 0);
    for round in 0..400 {
        let damaged = damage(&bytes, &mut dice, round);
        let Ok(Ok(read)) = std::panic::catch_unwind(|| read(damaged)) else {
            told += 1;
            continue;
        };
        if !read.notes.is_empty() {
            told += 1;
        } else {
            assert_eq!(
                words(&read),
                truth,
                "round {round} lost text without a word"
            );
            unharmed += 1;
        }
    }
    assert!(
        told > 200 && unharmed > 10,
        "{told} told, {unharmed} unharmed"
    );
}
