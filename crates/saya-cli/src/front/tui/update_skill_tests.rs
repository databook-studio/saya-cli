//! Skills and own commands in the pure update: a `/name` line is sent as a
//! message, and the palette offers the skills.

use super::invocables::{Invocables, SkillRow};
use super::model::Model;
use super::msg::Cmd;
use super::update::update;
use super::update_fixture::{ctrl_k, enter, typed};

fn model() -> Model {
    let mut model = Model::default();
    model.set_invocables(Invocables {
        commands: vec!["commit".into()],
        skills: vec![SkillRow::new("deploy", "ship it")],
    });
    model
}

#[test]
fn a_skill_or_own_command_line_is_sent_as_typed() {
    for line in ["/deploy to staging", "/commit the fix"] {
        let mut model = model();
        model.insert(line);
        assert_eq!(update(&mut model, enter()), vec![Cmd::Send(line.into())]);
    }
}

#[test]
fn the_palette_offers_a_skill_and_leaves_its_name_to_finish() {
    let mut model = model();
    update(&mut model, ctrl_k());
    typed(&mut model, "deplo");
    let entry = model.palette().unwrap().selected_entry().unwrap();
    assert_eq!(entry.name, "deploy");
    assert!(update(&mut model, enter()).is_empty());
    assert_eq!(model.composer(), "/deploy ");
}
