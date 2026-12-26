//! What a change may say.

use super::{Given, KeySource, Refusal, Wanted, WantedReach, validated};

fn keyed(name: &str) -> (String, Given) {
    let source = KeySource::Env("TOKEN".into());
    (
        name.to_owned(),
        Given {
            source,
            chosen: true,
        },
    )
}

#[test]
fn a_variable_or_header_name_that_is_none_is_said_to_be_wrong() {
    for name in ["", "A B", "1X", "A=B"] {
        let program = WantedReach::Program {
            command: "server".into(),
            args: Vec::new(),
            env: vec![keyed(name)],
        };
        let wanted = Wanted {
            name: "s".into(),
            reach: Some(program),
        };
        let Err(Refusal::Invalid(why)) = validated(&wanted) else {
            panic!("{name:?} is accepted");
        };
        assert!(why.contains("not an environment variable name"), "{why}");
    }
    let web = WantedReach::Web {
        sign_in: None,
        url: "https://mcp.example.com/".into(),
        headers: vec![keyed("")],
    };
    let wanted = Wanted {
        name: "s".into(),
        reach: Some(web),
    };
    assert!(matches!(validated(&wanted), Err(Refusal::Invalid(why)) if why.contains("header")));
}
