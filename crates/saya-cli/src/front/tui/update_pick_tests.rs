//! The `/model` and `/provider` picker through the pure update: what opens it,
//! what narrows it, and what `↵` hands the runtime — the typed command.

use ratatui::crossterm::event::KeyCode;

use super::model::Model;
use super::msg::{Cmd, Msg};
use super::update::update;
use super::update_fixture::press;
use crate::chat::pick::{PickEntry, PickKind, PickList};
use crate::slash::SlashCommand;

fn list(kind: PickKind, values: &[&str]) -> Msg {
    Msg::Pick(PickList {
        kind,
        entries: values
            .iter()
            .map(|value| PickEntry {
                value: (*value).to_owned(),
                detail: "window unknown · price unknown".to_owned(),
                current: false,
            })
            .collect(),
        note: None,
    })
}

fn type_into(model: &mut Model, text: &str) {
    for character in text.chars() {
        update(model, press(KeyCode::Char(character)));
    }
}

#[test]
fn the_answer_opens_the_picker_and_states_no_command() {
    let mut model = Model::default();
    let cmds = update(&mut model, list(PickKind::Model, &["a", "b"]));
    assert!(cmds.is_empty(), "{cmds:?}");
    assert!(model.overlay_open());
    assert_eq!(model.pick_pane().expect("open").visible().len(), 2);
}

#[test]
fn enter_applies_the_selected_model_as_the_typed_command_and_closes() {
    let mut model = Model::default();
    update(&mut model, list(PickKind::Model, &["glm-5.2", "glm-5.3"]));
    update(&mut model, press(KeyCode::Down));
    let cmds = update(&mut model, press(KeyCode::Enter));
    assert_eq!(
        cmds,
        vec![Cmd::Op(SlashCommand::Model(Some("glm-5.3".into())))]
    );
    assert!(!model.overlay_open());
}

#[test]
fn enter_applies_the_selected_provider_as_the_typed_command() {
    let mut model = Model::default();
    update(&mut model, list(PickKind::Provider, &["openai", "groq"]));
    type_into(&mut model, "gro");
    let cmds = update(&mut model, press(KeyCode::Enter));
    assert_eq!(
        cmds,
        vec![Cmd::Op(SlashCommand::Provider(Some("groq".into())))]
    );
}

#[test]
fn typed_characters_narrow_the_list_and_never_reach_the_composer() {
    let mut model = Model::default();
    update(&mut model, list(PickKind::Model, &["alpha", "beta"]));
    type_into(&mut model, "be");
    assert_eq!(model.pick_pane().unwrap().visible().len(), 1);
    update(&mut model, press(KeyCode::Backspace));
    assert_eq!(model.pick_pane().unwrap().visible().len(), 1);
    update(&mut model, press(KeyCode::Backspace));
    assert_eq!(model.pick_pane().unwrap().visible().len(), 2);
    update(&mut model, press(KeyCode::Esc));
    assert!(!model.overlay_open());
    assert!(model.composer().is_empty(), "the draft is untouched");
}

#[test]
fn escape_closes_the_picker_and_states_nothing() {
    let mut model = Model::default();
    update(&mut model, list(PickKind::Model, &["a"]));
    let cmds = update(&mut model, press(KeyCode::Esc));
    assert!(cmds.is_empty() && !model.overlay_open());
}

#[test]
fn enter_on_a_provider_filter_with_no_match_keeps_the_pane_open() {
    let mut model = Model::default();
    update(&mut model, list(PickKind::Provider, &["groq"]));
    type_into(&mut model, "zz");
    let cmds = update(&mut model, press(KeyCode::Enter));
    assert!(cmds.is_empty() && model.overlay_open());
}

#[test]
fn enter_on_a_model_filter_with_no_match_applies_the_typed_name() {
    let mut model = Model::default();
    update(&mut model, list(PickKind::Model, &["a"]));
    type_into(&mut model, "my/model");
    let cmds = update(&mut model, press(KeyCode::Enter));
    assert_eq!(
        cmds,
        vec![Cmd::Op(SlashCommand::Model(Some("my/model".into())))]
    );
}
