//! The theme choice, pinned: the `auto` heuristic's one rule, and the terminal
//! answer that overrides it ([`super::detect`]'s own tests).

use super::palette::{Theme, accent_in, code_in, foreground_in, resolve_theme};
use ratatui::style::Color;
use saya_config::ThemeChoice;

/// `auto` honours `COLORFGBG` when the terminal publishes it — a light
/// background (index ≥ 7) selects the light ground — and falls back to dark
/// when the value is absent or unparseable, never guessing.
#[test]
fn resolve_theme_auto_honours_colorfgbg_background_and_falls_back_to_dark() {
    // A light background (>= 7) selects the light palette.
    assert_eq!(resolve_theme(ThemeChoice::Auto, Some("15;7")), Theme::Light);
    assert_eq!(resolve_theme(ThemeChoice::Auto, Some("0;15")), Theme::Light);
    // A dark background (0–6) keeps the dark palette.
    assert_eq!(resolve_theme(ThemeChoice::Auto, Some("15;0")), Theme::Dark);
    assert_eq!(resolve_theme(ThemeChoice::Auto, Some("12;6")), Theme::Dark);
    // Absent or unparseable falls back to dark rather than guessing.
    assert_eq!(resolve_theme(ThemeChoice::Auto, None), Theme::Dark);
    assert_eq!(
        resolve_theme(ThemeChoice::Auto, Some("default;default")),
        Theme::Dark
    );
    assert_eq!(
        resolve_theme(ThemeChoice::Auto, Some("garbage")),
        Theme::Dark
    );
    // Explicit choices ignore the environment.
    assert_eq!(resolve_theme(ThemeChoice::Light, None), Theme::Light);
    assert_eq!(resolve_theme(ThemeChoice::Dark, Some("15;7")), Theme::Dark);
}

/// The four forced themes ignore the environment, `COLORFGBG` included.
#[test]
fn the_forced_themes_ignore_the_environment() {
    for env in [None, Some("15;7"), Some("0;15"), Some("15;0")] {
        assert_eq!(resolve_theme(ThemeChoice::Ansi, env), Theme::Ansi);
        assert_eq!(
            resolve_theme(ThemeChoice::DarkColorblind, env),
            Theme::DarkColorblind
        );
        assert_eq!(
            resolve_theme(ThemeChoice::LightColorblind, env),
            Theme::LightColorblind
        );
    }
}

/// The answer body's accessors follow the theme: the terminal-palette theme
/// names terminal colours, never an RGB value.
#[test]
fn the_answer_body_follows_the_theme() {
    for theme in [
        Theme::Dark,
        Theme::Light,
        Theme::DarkColorblind,
        Theme::LightColorblind,
    ] {
        assert!(matches!(accent_in(theme), Color::Rgb(..)), "{theme:?}");
        assert!(matches!(code_in(theme), Color::Rgb(..)), "{theme:?}");
    }
    assert_eq!(accent_in(Theme::Ansi), Color::Magenta);
    assert_eq!(code_in(Theme::Ansi), Color::Cyan);
    assert_eq!(foreground_in(Theme::Ansi), Color::Reset);
    assert_eq!(foreground_in(Theme::Dark), Color::Reset);
    assert!(matches!(
        foreground_in(Theme::LightColorblind),
        Color::Rgb(..)
    ));
}
