//! A message that starts with a path is sent as typed, from the composer, from
//! the palette `/` opens, and as a steer.

use super::model::Model;
use super::msg::Cmd;
use super::update::update;
use super::update_fixture::{enter, typed};

const LINE: &str = "/usr/bin/env what does this do?";

#[test]
fn a_path_message_typed_into_the_composer_is_sent() {
    let mut model = Model::default();
    model.insert(LINE);
    assert_eq!(update(&mut model, enter()), vec![Cmd::Send(LINE.into())]);
}

#[test]
fn a_path_message_typed_through_the_palette_is_sent() {
    let mut model = Model::default();
    // `/` on an empty composer opens the palette, as the keyboard does.
    typed(&mut model, LINE);
    assert!(model.palette().is_some());
    assert_eq!(update(&mut model, enter()), vec![Cmd::Send(LINE.into())]);
}
