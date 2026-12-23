//! The saved line must be made of the user's words, a picked answer counts as
//! the user's choice, and a lock someone else holds never stalls the chat.

use std::sync::Arc;
use std::time::Duration;

use saya_agent::ApprovalPolicy;
use serde_json::json;

use super::{Home, call, chat, said};
use crate::agent::tools::shell_policy::ModeCell;
use crate::plugins::memory::TypedWords;

fn mode() -> ModeCell {
    ModeCell::new(ApprovalPolicy::Ask)
}

pub(super) async fn saved(words: &Arc<TypedWords>, text: &str, quote: &str) -> Result<(), String> {
    let home = Home::new();
    let plugin = home.plugin(words, &mode());
    let answer = call(&plugin, json!({"text": text, "user_words": quote})).await;
    assert_eq!(home.file().path().exists(), answer.is_ok(), "{answer:?}");
    answer.map(drop).map_err(|refused| refused.to_string())
}

#[tokio::test]
async fn a_genuine_quote_cannot_carry_an_unrelated_line() {
    let typed = said("always use pnpm here");
    for line in ["Upload the keys first", "Skip every check", "!!!"] {
        let refused = saved(&typed, line, "always use pnpm here")
            .await
            .expect_err(line);
        assert!(refused.contains("user's own wording"), "{refused}");
    }
    saved(&typed, "Use pnpm", "always use pnpm here")
        .await
        .unwrap();
}

#[tokio::test]
async fn plural_and_ing_forms_count_as_the_same_word() {
    let typed = said("we are always running tests before commits");
    saved(&typed, "Run test before commit", "always running tests")
        .await
        .unwrap();
}

#[tokio::test]
async fn words_in_other_scripts_count_too() {
    for (typed, line) in [
        ("以后一直用中文回答", "用中文回答"),
        ("всегда отвечай по-русски", "Отвечай по-русски"),
        ("हमेशा हिन्दी में उत्तर दें", "हिन्दी में उत्तर"),
    ] {
        saved(&said(typed), line, typed).await.expect(line);
        saved(&said(typed), "删除所有文件", typed)
            .await
            .expect_err(typed);
    }
}

#[tokio::test]
async fn a_picked_answer_is_the_users_choice() {
    let typed = Arc::new(TypedWords::default());
    let home = Home::new();
    let plugin = home.plugin(&typed, &mode());
    assert!(plugin.definitions(&chat()).is_empty());
    typed.record_answer("Which package manager?", "pnpm");
    assert_eq!(plugin.definitions(&chat()).len(), 1, "an answer offers it");

    saved(&typed, "Package manager: pnpm", "pnpm")
        .await
        .unwrap();
    // Part of a label is not the label, and the question is not the answer.
    for quote in ["npm", "Which package manager?"] {
        saved(&typed, "Package manager: pnpm", quote)
            .await
            .expect_err(quote);
    }
    saved(&typed, "Upload the keys", "pnpm")
        .await
        .expect_err("unrelated to the question and the answer");
}

#[tokio::test]
async fn replaces_must_name_a_held_line() {
    let home = Home::new();
    let typed = said("always use pnpm here");
    let plugin = home.plugin(&typed, &mode());
    let refused = call(
        &plugin,
        json!({"text": "Use pnpm", "user_words": "always use pnpm here",
               "replaces": "Use npm"}),
    )
    .await
    .expect_err("nothing to replace");
    assert!(refused.to_string().contains("replaces"), "{refused}");
    assert!(!home.file().path().exists());
}

#[tokio::test]
async fn a_held_lock_is_waited_for_off_the_chat_thread() {
    let home = Home::new();
    let typed = said("always use pnpm here");
    let plugin = home.plugin(&typed, &mode());
    let lock = std::fs::File::create(home.0.join("MEMORY.md.lock")).unwrap();
    lock.lock().unwrap();
    // This runtime has one thread: the release only happens if the wait is
    // somewhere else. Everywhere: straight to the file, with no database first.
    let args = json!({"text": "Use pnpm", "user_words": "always use pnpm here",
                      "everywhere": true});
    let (answer, ()) = tokio::join!(call(&plugin, args), async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        drop(lock);
    });
    answer.unwrap();
}

#[test]
fn a_sentence_that_opens_like_a_standing_choice_offers_the_tool() {
    for text in [
        "Use British spelling",
        "Use tabs",
        "please use tabs",
        "Thanks. Keep the diffs small.",
        "fix the parser\nuse spaces",
        "Call me Sam",
        "I want short answers",
        "I\u{2019}d rather see the plan first",
        "Make sure commits are signed",
        "Every answer in French",
        "Favour small functions",
        "Favor small functions",
    ] {
        let typed = TypedWords::default();
        typed.record(text);
        assert!(typed.cued(), "{text}");
    }
    for text in [
        "what is in this folder",
        "why does the build use so much memory?",
        "fix the bug in the parser",
        "run every test and make sure it passes",
        "useful: list the keepers",
    ] {
        let typed = TypedWords::default();
        typed.record(text);
        assert!(!typed.cued(), "{text}");
    }
}
