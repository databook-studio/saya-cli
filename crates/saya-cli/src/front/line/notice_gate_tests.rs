//! A notice never lands inside an answer line the stream is still writing.

use super::{LineGate, text};
use crate::render::Rendered;

/// Everything printed, in order, tagged by stream.
#[derive(Default)]
struct Page(Vec<String>);

impl Page {
    fn print(&mut self) -> impl FnMut(&Rendered) + '_ {
        |rendered| {
            if !rendered.stdout.is_empty() {
                self.0.push(format!("out:{}", rendered.stdout));
            }
            if !rendered.stderr.is_empty() {
                self.0.push(format!("err:{}", rendered.stderr));
            }
        }
    }
}

fn note(words: &str) -> Rendered {
    Rendered {
        stdout: String::new(),
        stderr: format!("{words}\n"),
    }
}

#[test]
fn a_notice_with_no_line_open_prints_at_once() {
    let (gate, mut page) = (LineGate::default(), Page::default());
    gate.notice_with(note("helper-1 finished"), &mut page.print());
    assert_eq!(page.0, ["err:helper-1 finished\n"]);
}

#[test]
fn a_notice_between_two_deltas_waits_for_the_line_to_end() {
    let (gate, mut page) = (LineGate::default(), Page::default());
    gate.stream_with(&text("changing "), &mut page.print());
    gate.notice_with(note("helper-1 finished"), &mut page.print());
    gate.notice_with(note("second"), &mut page.print());
    gate.stream_with(&text("the return statement.\n"), &mut page.print());
    assert_eq!(
        page.0,
        [
            "out:changing ",
            "out:the return statement.\n",
            "err:helper-1 finished\n",
            "err:second\n",
        ],
        "the answer's fragments stay adjacent; notices keep their order"
    );
}

#[test]
fn a_line_closing_piece_prints_the_waiting_notices_before_its_own_words() {
    let (gate, mut page) = (LineGate::default(), Page::default());
    gate.stream_with(&text("changing"), &mut page.print());
    gate.notice_with(note("helper-1 finished"), &mut page.print());
    let delivered = Rendered {
        stdout: "\n".to_owned(),
        stderr: "sent 1 background helper result to the model\n".to_owned(),
    };
    gate.stream_with(&delivered, &mut page.print());
    assert_eq!(
        page.0,
        [
            "out:changing",
            "out:\n",
            "err:helper-1 finished\n",
            "err:sent 1 background helper result to the model\n",
        ]
    );
}

#[test]
fn finishing_the_turn_closes_the_line_and_prints_what_waited() {
    let (gate, mut page) = (LineGate::default(), Page::default());
    gate.stream_with(&text("done"), &mut page.print());
    gate.notice_with(note("helper-1 finished"), &mut page.print());
    gate.finish_with(&mut page.print());
    assert_eq!(page.0, ["out:done", "out:\n", "err:helper-1 finished\n"]);
    gate.notice_with(note("later"), &mut page.print());
    assert_eq!(page.0.last().unwrap(), "err:later\n", "the line is closed");
}

#[test]
fn the_waiting_notices_are_bounded() {
    let (gate, mut page) = (LineGate::default(), Page::default());
    gate.stream_with(&text("open"), &mut page.print());
    for index in 0..(super::HELD_MAX + 10) {
        gate.notice_with(note(&index.to_string()), &mut page.print());
    }
    gate.finish_with(&mut page.print());
    assert_eq!(page.0.len(), 2 + super::HELD_MAX);
}
