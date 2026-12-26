//! What Markdown becomes, and what stays the text it is.

use super::super::spans::words;
use super::*;

/// One line for each piece, with its marks.
fn told(text: &str) -> Vec<String> {
    let line = |spans: &[Span]| -> String {
        let mark = |span: &Span| {
            let mut text = span.text.clone();
            for (on, sign) in [
                (span.look.bold, "B"),
                (span.look.slanted, "I"),
                (span.look.struck, "S"),
                (span.look.code, "C"),
            ] {
                if on {
                    text = format!("{sign}<{text}>");
                }
            }
            match &span.link {
                Some(link) => format!("{text}@{link}"),
                None => text,
            }
        };
        spans.iter().map(mark).collect()
    };
    let piece = |block: &Block| match block {
        Block::Heading(level, spans) => format!("h{level} {}", line(spans)),
        Block::Paragraph(spans) => format!("p {}", line(spans)),
        Block::Quote(spans) => format!("q {}", line(spans)),
        Block::Item(item) => format!("li{} {:?} {}", item.level, item.number, line(&item.spans)),
        Block::Code(lines) => format!("code {lines:?}"),
        Block::Table(rows, named) => {
            let rows: Vec<Vec<String>> = rows
                .iter()
                .map(|row| row.iter().map(|cell| words(cell)).collect())
                .collect();
            format!("table {named} {rows:?}")
        }
        Block::Rule => "rule".to_owned(),
    };
    blocks(text).iter().map(piece).collect()
}

#[test]
fn a_text_becomes_its_pieces() {
    let text = "# One #\n\nfirst line\ngoes on  \nbroken\n\nTitle\n===\n\n- a\n  - inner\n    text\n- b\n\n\
        3. third\n4) fourth\n\n> said\n> so\n\n---\n\n| a | b\\|c |\n|---|:-:|\n| 1 |\n\n```rust\n# no heading\n\n  x\n```\n\
        - [x] done\nlast";
    assert_eq!(
        told(text),
        [
            "h1 One",
            "p first line goes on\nbroken",
            "h1 Title",
            "li0 None a",
            "li1 None inner text",
            "li0 None b",
            "li0 Some(3) third",
            "li0 Some(4) fourth",
            "q said so",
            "rule",
            "table true [[\"a\", \"b|c\"], [\"1\"]]",
            "code [\"# no heading\", \"\", \"  x\"]",
            "li0 None ☒ done last",
        ]
    );
}

#[test]
fn marks_within_a_line() {
    for (text, expected) in [
        ("a **b *c*** d", "p a B<b >I<B<c>> d"),
        (
            "**bold** and *it* and ~~no~~",
            "p B<bold> and I<it> and S<no>",
        ),
        ("`a*b*` x", "p C<a*b*> x"),
        (
            "snake_case_name and __init__ here",
            "p snake_case_name and B<init> here",
        ),
        ("2 * 3 * 4 = 24, 5*6", "p 2 * 3 * 4 = 24, 5*6"),
        ("\\*not\\* **open", "p *not* **open"),
        (
            "[**t**](https://a.example/x) end",
            "p B<t>@https://a.example/x end",
        ),
        (
            "see https://a.example/b_c_d. Yes",
            "p see https://a.example/b_c_d@https://a.example/b_c_d. Yes",
        ),
        (
            "[f](file:///etc/hosts) [j](javascript:x)",
            "p f (file:///etc/hosts) j (javascript:x)",
        ),
        ("[here](#part)", "p here"),
        ("![a cat](cat.png)", "p [picture: a cat (cat.png)]"),
        ("```x``` y ``a`b``", "p C<x> y C<a`b>"),
        ("![](cat.png)", "p [picture: cat.png]"),
        ("![](data:image/png;base64,AAAA)", "p [picture]"),
        ("a < b & c > d", "p a < b & c > d"),
        ("<mailto:a@b.example>", "p a@b.example@mailto:a@b.example"),
        ("[x] and (y)", "p [x] and (y)"),
        ("é**ü**é", "p éB<ü>é"),
    ] {
        assert_eq!(told(text), [expected], "{text}");
    }
}

#[test]
fn marks_without_an_end_cost_little() {
    let started = std::time::Instant::now();
    for hostile in ["[", "**a ", "`", "_a", "![", "<http://", "~~x", "> ", "* "] {
        blocks(&hostile.repeat(200_000 / hostile.len()));
    }
    assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
}

proptest::proptest! {
    /// Nothing that was typed is dropped, whatever it looks like.
    #[test]
    fn every_letter_stays(text in "[a-z*_`~\\[\\]()!#>|\\\\ \n-]{0,60}") {
        // The word behind these names a language.
        proptest::prop_assume!(!text.contains("```") && !text.contains("~~~"));
        let kept: String = told(&text).concat();
        for letter in text.chars().filter(char::is_ascii_lowercase) {
            proptest::prop_assert!(kept.contains(letter), "{text:?} -> {kept:?}");
        }
    }
}
