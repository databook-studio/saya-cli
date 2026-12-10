//! `saya setup <route>`: the shell form of choosing a cloud route.

use clap::Parser;

use crate::cli::{Cli, Command};

#[test]
fn setup_takes_an_optional_cloud_route() {
    for name in ["azure", "bedrock", "vertex"] {
        let cli = Cli::try_parse_from(["saya", "setup", name]).expect("parses");
        let Command::Setup { route } = cli.command.expect("a command") else {
            panic!("expected setup");
        };
        assert_eq!(route.map(|route| route.name()), Some(name));
    }
    let bare = Cli::try_parse_from(["saya", "setup"]).expect("parses");
    assert!(matches!(bare.command, Some(Command::Setup { route: None })));
}

#[test]
fn setup_refuses_a_route_that_is_not_a_cloud_route() {
    for name in ["openai", "groq", "nope"] {
        assert!(
            Cli::try_parse_from(["saya", "setup", name]).is_err(),
            "{name}"
        );
    }
}
