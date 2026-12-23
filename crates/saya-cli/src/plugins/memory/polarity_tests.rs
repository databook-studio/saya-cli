//! A saved line never says the opposite of what the user said: an answer is
//! part of its line, and a no stays a no.

use std::sync::Arc;

use super::said;
use super::wording_tests::saved;
use crate::plugins::memory::TypedWords;

fn answered(question: &str, answer: &str) -> Arc<TypedWords> {
    let typed = Arc::new(TypedWords::default());
    typed.record_answer(question, answer);
    typed
}

#[tokio::test]
async fn the_line_of_an_answered_question_holds_the_answer() {
    let no = answered("Use tabs?", "No");
    saved(&no, "Use tabs: no", "No").await.unwrap();
    saved(&no, "Use tabs", "No")
        .await
        .expect_err("the no is gone");
    let picked = answered("Which package manager, npm or pnpm?", "pnpm");
    saved(&picked, "Package manager: npm", "pnpm")
        .await
        .expect_err("the other option");
}

#[tokio::test]
async fn a_long_typed_answer_is_measured_without_the_question() {
    let typed = answered(
        "Should releases go out on Friday afternoons?",
        "ship them early in the week",
    );
    let quote = "ship them early in the week";
    saved(&typed, "Ship releases early in the week", quote)
        .await
        .unwrap();
    saved(&typed, "Releases go out Friday afternoons", quote)
        .await
        .expect_err("only the question's words");
}

#[tokio::test]
async fn a_yes_or_no_is_kept_within_its_sentence() {
    let never = said("never use npm");
    let refused = saved(&never, "Use npm", "never use npm")
        .await
        .expect_err("the opposite");
    assert!(refused.contains("yes or no"), "{refused}");
    // Quoting past the no does not lose it.
    let never = said("please never ever use npm");
    saved(&never, "Use npm", "ever use npm")
        .await
        .expect_err("cut");
    saved(&said("never use npm"), "Never use npm", "never use npm")
        .await
        .unwrap();
    saved(
        &said("always use tabs"),
        "Never use tabs",
        "always use tabs",
    )
    .await
    .expect_err("a no the user did not say");
    let not = said("Use pnpm, not npm");
    saved(&not, "Use pnpm, not npm", "use pnpm, not npm")
        .await
        .unwrap();
    for phrase in [
        "don't force push",
        "do not force push",
        "avoid force push",
        "stop using force push",
        "work without force push",
        "merge instead of force push",
    ] {
        saved(&said(phrase), "Force push", phrase)
            .await
            .expect_err(phrase);
    }
}

#[tokio::test]
async fn a_no_in_another_sentence_does_not_count() {
    for text in [
        "Never mind the lint. Always use tabs here",
        "don't touch that\nalways use tabs here",
        "it is not urgent; always use tabs here",
    ] {
        saved(&said(text), "Use tabs", "always use tabs here")
            .await
            .expect(text);
    }
}

#[test]
fn a_question_about_what_i_use_offers_nothing() {
    for text in ["how do I use this?", "which one should I use here"] {
        let typed = TypedWords::default();
        typed.record(text);
        assert!(!typed.cued(), "{text}");
    }
    let typed = TypedWords::default();
    typed.record("here I use tabs");
    assert!(typed.cued());
}
