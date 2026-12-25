//! The line front's one question: today's terminal approval prompt.
//!
//! The operator states a call as its own facts — the command and where it runs,
//! the query and its connection — sanitised and bounded before it reaches this
//! far. This puts them on stderr with the same answers line every prompt of the
//! crate states, reads one typed answer, and maps it with the same
//! [`terminal_choice`] the per-call decider uses: one vocabulary, one wording,
//! so a script that answers `s` means the same thing on both surfaces.
//!
//! A surface with nobody to ask — a pipe, a front with no terminal — denies
//! without waiting, which is what the terminal prompt itself does when stdin is
//! not a terminal.
//!
//! The wait is the one the terminal approval's own decider makes, measured the
//! same way: one `approval_wait` sample per answered question, and none for a
//! mode that answered without asking.

use std::sync::Arc;

use saya_agent::CancellationToken;

use crate::agent::tools::consent::Answer;
use crate::chat::Question;
use crate::grant_token::{always_answer_suffix, session_answers_line};
use crate::local_metrics::LocalMetrics;
use crate::prompt_approval::terminal_choice;

/// Puts one call to the person at the terminal and returns their answer, with
/// the wait the metrics section reports.
pub(super) async fn put(
    can_prompt: bool,
    turn: &CancellationToken,
    question: &Question,
    metrics: Option<&Arc<LocalMetrics>>,
) -> Answer {
    if !can_prompt {
        return Answer::Deny;
    }
    eprint!(
        "{}\n{}{} ",
        question.facts,
        session_answers_line(question.grant.as_deref()),
        always_answer_suffix(question.always.as_deref())
    );
    let _ = std::io::Write::flush(&mut std::io::stderr());
    let Ok(Some(answer)) = crate::prompt_approval_metrics::wait_and_record(metrics, turn).await
    else {
        saya_agent::nobody_answered();
        return Answer::Deny;
    };
    // The turn may have stopped while the answer was being typed: the call it
    // was about must not run on it.
    if turn.is_cancelled() {
        return Answer::Deny;
    }
    answer_of(&answer, question)
}

/// The typed answer as the operator's [`Answer`]. `p` is the always-allow
/// answer, and only where the prompt offered it: typed against a prompt that
/// offered none it is an unrecognised word, which denies.
fn answer_of(answer: &str, question: &Question) -> Answer {
    if answer.trim().eq_ignore_ascii_case("p") {
        return if question.always.is_some() {
            Answer::Always
        } else {
            Answer::Deny
        };
    }
    match terminal_choice(answer, question.grant.as_deref()) {
        saya_agent::ApprovalChoice::AllowOnce => Answer::Once,
        saya_agent::ApprovalChoice::AllowSession { .. } => Answer::Session,
        saya_agent::ApprovalChoice::Deny => Answer::Deny,
    }
}

#[cfg(test)]
mod tests {
    use super::answer_of;
    use crate::agent::tools::consent::Answer;
    use crate::chat::Question;

    fn question(always: Option<&str>) -> Question {
        Question {
            why: None,
            grant: Some("shell:cargo test".to_owned()),
            always: always.map(|prefix| vec![prefix.to_owned()]),
            ..Default::default()
        }
    }

    #[test]
    fn p_is_always_allow_only_where_it_was_offered() {
        assert_eq!(
            answer_of("p", &question(Some("cargo test"))),
            Answer::Always
        );
        assert_eq!(
            answer_of(" P ", &question(Some("cargo test"))),
            Answer::Always
        );
        assert_eq!(answer_of("p", &question(None)), Answer::Deny);
    }

    #[test]
    fn the_other_answers_keep_their_meaning() {
        let offered = question(Some("cargo test"));
        assert_eq!(answer_of("y", &offered), Answer::Once);
        assert_eq!(answer_of("s", &offered), Answer::Session);
        assert_eq!(answer_of("d", &offered), Answer::Deny);
        assert_eq!(answer_of("always", &offered), Answer::Deny);
    }
}
