//! `[memory] choices`: on unless the user turns it off, and never a project
//! file's to change, trusted or not.

use saya_config::{ConfigFile, ConnectionsFile, ResolutionInput, resolve};

fn file(toml: &str) -> ConfigFile {
    ConfigFile::from_toml(toml).expect("fixture parses")
}

#[test]
fn choices_are_on_by_default_and_only_the_user_can_change_them() {
    let empty = ResolutionInput::new(ConnectionsFile::default());
    assert!(resolve(empty).unwrap().memory.choices);
    for trusted in [false, true] {
        for project in ["[memory]\nchoices = false\n", "[memory]\nchoices = true\n"] {
            for (user, expected) in [("", true), ("[memory]\nchoices = false\n", false)] {
                let mut input = ResolutionInput::new(ConnectionsFile::default())
                    .with_user(file(user))
                    .with_project(file(project));
                input = input.with_cli(saya_config::CliOverrides {
                    trust_project_config: trusted,
                    ..Default::default()
                });
                let resolved = resolve(input).unwrap();
                assert_eq!(
                    resolved.memory.choices, expected,
                    "{trusted} {user:?} {project:?}"
                );
            }
        }
    }
}
