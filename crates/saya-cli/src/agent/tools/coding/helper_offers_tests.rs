//! The `helpers` definition with and without the profiles and skills a session
//! offers: with nothing to offer it is byte for byte the definition it always
//! was, and with them it grows by exactly the stated lines and arguments.

use super::task_tool::{definition_for, definition_with};
use crate::commands::coding::{HelperOffers, MAX_HELPER_SKILLS};
use serde_json::json;

fn agents() -> saya_config::HelperAgents {
    saya_config::HelperAgents::default()
}

fn bytes(definition: &saya_agent::ToolDefinition) -> String {
    format!("{}\n{}", definition.description, definition.parameters)
}

#[test]
fn no_offers_leave_the_definition_byte_identical_to_the_baseline() {
    let baseline: serde_json::Value =
        serde_json::from_str(include_str!("helpers_definition_baseline.json")).unwrap();
    for (key, background) in [("plain", false), ("background", true)] {
        let now = definition_with(&agents(), background, &HelperOffers::default());
        assert_eq!(bytes(&now), baseline[key].as_str().unwrap(), "{key}");
        assert_eq!(bytes(&now), bytes(&definition_for(&agents(), background)));
    }
}

fn profiles() -> HelperOffers {
    use crate::commands::coding::ProfileOffer;
    HelperOffers {
        profiles: vec![
            ProfileOffer {
                name: "alpha".into(),
                provider: "openai".into(),
                model: "gpt-x".into(),
                description: Some("cheap".into()),
            },
            ProfileOffer {
                name: "beta".into(),
                provider: "anthropic".into(),
                model: "deep".into(),
                description: None,
            },
        ],
        skills: Vec::new(),
    }
}

#[test]
fn profiles_add_an_enum_and_one_line_each() {
    let plain = definition_for(&agents(), true);
    let with = definition_with(&agents(), true, &profiles());
    assert_eq!(
        with.parameters["properties"]["profile"]["enum"],
        json!(["alpha", "beta"])
    );
    assert!(with.parameters["properties"].get("skills").is_none());
    assert!(with.description.starts_with(&plain.description));
    let added = &with.description[plain.description.len()..];
    assert_eq!(
        added,
        "\n`alpha`: openai/gpt-x \u{2014} cheap\n`beta`: anthropic/deep"
    );
}

#[test]
fn skills_add_a_bounded_array_only_when_offered() {
    let offers = HelperOffers {
        skills: vec!["review".into(), "docs".into()],
        ..HelperOffers::default()
    };
    let with = definition_with(&agents(), false, &offers);
    let skills = &with.parameters["properties"]["skills"];
    assert_eq!(skills["maxItems"], MAX_HELPER_SKILLS);
    assert_eq!(skills["items"]["enum"], json!(["review", "docs"]));
    assert!(with.parameters["properties"].get("profile").is_none());
    assert_eq!(
        with.description,
        definition_for(&agents(), false).description
    );
}

#[test]
fn the_added_bytes_are_bounded() {
    let plain = bytes(&definition_for(&agents(), true)).len();
    let mut offers = profiles();
    offers.skills = vec!["review".into(), "docs".into()];
    let both = bytes(&definition_with(&agents(), true, &offers)).len();
    let profiles_only = bytes(&definition_with(&agents(), true, &profiles())).len();
    eprintln!("MEASURED plain={plain} profiles={profiles_only} profiles+skills={both}");
    assert!(profiles_only - plain < 600, "{}", profiles_only - plain);
    assert!(both - plain < 900, "{}", both - plain);
}
