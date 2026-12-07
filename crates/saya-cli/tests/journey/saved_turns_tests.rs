//! What a saved session records: the model's settled turns, so a resume has a
//! conversation to show and the saved-session listing counts something real.

use crate::harness::Round;
use crate::piped::{Piped, complete_events};
use crate::support::*;

/// One model turn, then a clean exit: the record on disk holds that turn.
#[test]
fn a_model_turn_is_in_the_saved_record() {
    let env = env("f2-saved-turn");
    std::fs::create_dir_all(env.root.join("cfg")).unwrap();
    project_files(&env);
    let scripted = script(vec![Box::new(|_| Round::Text("hello back"))]);
    let mut piped = Piped::spawn(&env, &scripted, &[]);
    piped.line("say hello");
    complete_events(&piped, 1);
    exit_ok(piped);

    let saved = saved_record(&env, &single_session_id(&env));
    let turns = saved["turns"].as_array().expect("turns are saved");
    assert_eq!(turns.len(), 1, "one settled model turn: {saved}");
    assert_eq!(turns[0]["user"].as_str(), Some("say hello"));
    assert_eq!(turns[0]["assistant"].as_str(), Some("hello back"));
    cleanup(&env);
}
