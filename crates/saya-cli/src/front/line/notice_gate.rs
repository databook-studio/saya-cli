//! Keeps the session's notices out of the answer a line surface is streaming.
//!
//! The answer's text deltas reach stdout with no newline until the model ends
//! a line, while a notice (a background helper finished, a message replaced)
//! arrives from another task at any moment. Printed at once it lands inside the
//! sentence being written. The gate remembers whether the stream's line is
//! open: a notice that arrives then waits, in arrival order, and is printed as
//! soon as the line ends — on a fresh line, never between two fragments of the
//! answer. With no line open a notice prints immediately.

use std::io::Write;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::render::Rendered;

/// The most notices held behind one open line; a runaway source cannot grow it.
const HELD_MAX: usize = 64;

#[derive(Default)]
struct State {
    /// The stream has printed text without ending its line.
    open: bool,
    held: Vec<Rendered>,
}

/// One turn's stream line, shared by the sink that prints the answer and the
/// front that prints the session's notices.
#[derive(Default)]
pub(crate) struct LineGate {
    state: Mutex<State>,
}

impl LineGate {
    /// Prints one piece of the stream through the terminal.
    pub(crate) fn stream(&self, rendered: &Rendered) {
        self.stream_with(rendered, &mut print_rendered);
    }

    /// Prints one notice now, or once the open line ends.
    pub(crate) fn notice(&self, rendered: Rendered) {
        self.notice_with(rendered, &mut print_rendered);
    }

    /// The turn ended: closes an open line and prints what waited behind it.
    pub(crate) fn finish(&self) {
        self.finish_with(&mut print_rendered);
    }

    pub(super) fn stream_with(&self, rendered: &Rendered, print: &mut dyn FnMut(&Rendered)) {
        let mut state = self.lock();
        // A piece that opens by closing the line comes first, so the notices
        // that waited read before what this piece says after the break.
        let rest = match rendered.stdout.strip_prefix('\n') {
            Some(rest) if state.open => {
                print(&text("\n"));
                state.open = false;
                state.release(print);
                Rendered {
                    stdout: rest.to_owned(),
                    stderr: rendered.stderr.clone(),
                }
            }
            _ => Rendered {
                stdout: rendered.stdout.clone(),
                stderr: rendered.stderr.clone(),
            },
        };
        print(&rest);
        if !rest.stdout.is_empty() {
            state.open = !rest.stdout.ends_with('\n');
        }
        if !state.open {
            state.release(print);
        }
    }

    pub(super) fn notice_with(&self, rendered: Rendered, print: &mut dyn FnMut(&Rendered)) {
        let mut state = self.lock();
        if !state.open {
            print(&rendered);
        } else if state.held.len() < HELD_MAX {
            state.held.push(rendered);
        }
    }

    pub(super) fn finish_with(&self, print: &mut dyn FnMut(&Rendered)) {
        let mut state = self.lock();
        if state.open {
            print(&text("\n"));
            state.open = false;
        }
        state.release(print);
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn release(&mut self, print: &mut dyn FnMut(&Rendered)) {
        for rendered in self.held.drain(..) {
            print(&rendered);
        }
    }
}

fn text(stdout: &str) -> Rendered {
    Rendered {
        stdout: stdout.to_owned(),
        stderr: String::new(),
    }
}

/// Writes what a render produced to the process's own streams.
pub(crate) fn print_rendered(rendered: &Rendered) {
    print!("{}", rendered.stdout);
    eprint!("{}", rendered.stderr);
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
}

#[cfg(test)]
#[path = "notice_gate_tests.rs"]
mod tests;
