//! `[ui] theme` / `--theme`: the six accepted values and the refusal of the rest.

use saya_config::{ConfigFile, ConnectionsFile, ThemeChoice};

const VALUES: [(&str, ThemeChoice); 6] = [
    ("auto", ThemeChoice::Auto),
    ("dark", ThemeChoice::Dark),
    ("light", ThemeChoice::Light),
    ("ansi", ThemeChoice::Ansi),
    ("dark-colorblind", ThemeChoice::DarkColorblind),
    ("light-colorblind", ThemeChoice::LightColorblind),
];

#[test]
fn parse_accepts_each_documented_value() {
    for (text, choice) in VALUES {
        assert_eq!(ThemeChoice::parse(text), Some(choice), "parse({text})");
    }
}

#[test]
fn parse_refuses_an_unknown_value() {
    assert_eq!(ThemeChoice::parse("solarized"), None);
    assert_eq!(ThemeChoice::parse("dark_colorblind"), None);
    assert_eq!(ThemeChoice::parse(""), None);
}

#[test]
fn a_config_file_accepts_each_value_and_resolves_it() {
    for (text, choice) in VALUES {
        let config = ConfigFile::from_toml(&format!("[ui]\ntheme = '{text}'\n")).unwrap();
        let resolved = saya_config::resolve(
            saya_config::ResolutionInput::new(ConnectionsFile::default()).with_user(config),
        )
        .unwrap();
        assert_eq!(resolved.ui_theme, choice, "[ui] theme = {text}");
    }
}

#[test]
fn a_config_file_refuses_an_unknown_value_and_names_the_accepted_ones() {
    let error = ConfigFile::from_toml("[ui]\ntheme = 'solarized'\n")
        .expect_err("an unknown theme is refused")
        .to_string();
    for (text, _) in VALUES {
        assert!(error.contains(text), "the refusal lists `{text}`: {error}");
    }
}

#[test]
fn a_theme_is_shown_by_its_config_name() {
    for (text, choice) in VALUES {
        let shown = serde_json::to_string(&choice).unwrap();
        assert_eq!(shown, format!("\"{text}\""));
    }
}
