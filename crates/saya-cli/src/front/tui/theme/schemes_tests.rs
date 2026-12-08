//! The six themes' token tables: hues per scheme, neutral chrome, the diff
//! grounds, the terminal-palette theme and the colour-blind pairs.

use crate::front::tui::theme::{
    FLOOR_BORDER, FLOOR_DIM, FLOOR_ON_SURFACE, FLOOR_TEXT, GROUND_DARK, GROUND_LIGHT, Scheme,
    Token, contrast_ratio, form, style,
};
use ratatui::style::{Color, Modifier};

const COLOURED: [Scheme; 5] = [
    Scheme::Dark,
    Scheme::Light,
    Scheme::Ansi,
    Scheme::DarkColourblind,
    Scheme::LightColourblind,
];
const RGB_SCHEMES: [Scheme; 4] = [
    Scheme::Dark,
    Scheme::Light,
    Scheme::DarkColourblind,
    Scheme::LightColourblind,
];

fn rgb(token: Token, scheme: Scheme) -> (u8, u8, u8) {
    let f = form(token, scheme);
    match f.fg.or(f.bg) {
        Some(Color::Rgb(r, g, b)) => (r, g, b),
        other => panic!("{} in {scheme:?} is {other:?}, not RGB", token.name()),
    }
}

fn colour(token: Token, scheme: Scheme) -> Color {
    let f = form(token, scheme);
    let Some(colour) = f.fg.or(f.bg) else {
        panic!("{} in {scheme:?} paints nothing", token.name());
    };
    colour
}

fn ground_of(scheme: Scheme) -> Color {
    match scheme {
        Scheme::Light | Scheme::LightColourblind => GROUND_LIGHT,
        _ => GROUND_DARK,
    }
}

#[test]
fn every_coloured_scheme_paints_every_token() {
    for scheme in COLOURED {
        for token in Token::ALL {
            let f = form(token, scheme);
            if token.is_ground() {
                assert!(f.fg.is_none(), "{} paints a fg in {scheme:?}", token.name());
                if scheme != Scheme::Ansi {
                    assert!(
                        f.bg.is_some(),
                        "{} has no ground in {scheme:?}",
                        token.name()
                    );
                }
            } else {
                assert!(
                    f.fg.is_some(),
                    "{} paints no fg in {scheme:?}",
                    token.name()
                );
            }
        }
    }
}

#[test]
fn dark_status_hues_are_the_legible_set() {
    assert_eq!(rgb(Token::Ok, Scheme::Dark), (110, 200, 120));
    assert_eq!(rgb(Token::Bad, Scheme::Dark), (240, 110, 120));
    assert_eq!(rgb(Token::Warn, Scheme::Dark), (240, 180, 80));
    assert_eq!(rgb(Token::Info, Scheme::Dark), (110, 170, 230));
}

#[test]
fn chrome_is_neutral_grey() {
    assert_eq!(rgb(Token::Surface, Scheme::Dark), (28, 28, 30));
    assert_eq!(rgb(Token::Surface, Scheme::Light), (240, 240, 242));
    assert_eq!(rgb(Token::Dim, Scheme::Dark), (150, 150, 150));
    assert_eq!(rgb(Token::Dim, Scheme::Light), (104, 104, 108));
    for scheme in RGB_SCHEMES {
        for token in [Token::Surface, Token::Dim, Token::Border] {
            let (r, g, b) = rgb(token, scheme);
            let spread = r.max(g).max(b) - r.min(g).min(b);
            assert!(
                spread <= 6,
                "{} in {scheme:?} is tinted: {r},{g},{b}",
                token.name()
            );
        }
        assert_ne!(colour(Token::Border, scheme), colour(Token::Dim, scheme));
        assert_ne!(colour(Token::Border, scheme), colour(Token::Accent, scheme));
        assert_eq!(colour(Token::Focus, scheme), colour(Token::Accent, scheme));
    }
}

#[test]
fn diff_grounds_are_deep_tints() {
    assert_eq!(rgb(Token::DiffAdd, Scheme::Dark), (24, 48, 32));
    assert_eq!(rgb(Token::DiffRemove, Scheme::Dark), (60, 26, 32));
    assert_eq!(rgb(Token::DiffAdd, Scheme::Light), (218, 238, 220));
    assert_eq!(rgb(Token::DiffRemove, Scheme::Light), (246, 216, 218));
}

#[test]
fn the_ansi_theme_uses_named_colours_only() {
    for token in Token::ALL {
        let f = form(token, Scheme::Ansi);
        for c in [f.fg, f.bg].into_iter().flatten() {
            assert!(
                !matches!(c, Color::Rgb(..) | Color::Indexed(_)),
                "{} paints {c:?} in the ansi theme",
                token.name()
            );
        }
        let s = style(token, Scheme::Ansi);
        for c in [s.fg, s.bg].into_iter().flatten() {
            assert!(!matches!(c, Color::Rgb(..) | Color::Indexed(_)));
        }
    }
    assert_eq!(colour(Token::Ok, Scheme::Ansi), Color::Green);
    assert_eq!(colour(Token::Bad, Scheme::Ansi), Color::Red);
    assert_eq!(colour(Token::Warn, Scheme::Ansi), Color::Yellow);
    // Bright black is the ground itself in some terminal themes, so a dimmed
    // caption or rule is the terminal's own text colour, faint.
    for token in [Token::Dim, Token::Border] {
        let f = form(token, Scheme::Ansi);
        assert_eq!(f.fg, Some(Color::Reset), "{}", token.name());
        assert!(f.modifiers.contains(Modifier::DIM), "{}", token.name());
    }
    assert!(
        form(Token::Surface, Scheme::Ansi).bg.is_none(),
        "the ansi theme paints no ground of its own"
    );
}

#[test]
fn colourblind_themes_pair_blue_with_orange() {
    for scheme in [Scheme::DarkColourblind, Scheme::LightColourblind] {
        let (r, g, b) = rgb(Token::Ok, scheme);
        assert!(b > r && b > g, "ok is blue-ish in {scheme:?}: {r},{g},{b}");
        let (r, g, b) = rgb(Token::Bad, scheme);
        assert!(
            r > g && g > b,
            "bad is orange-ish in {scheme:?}: {r},{g},{b}"
        );
        let (r, g, b) = rgb(Token::DiffAdd, scheme);
        assert!(b > r && b > g, "added ground is a blue tint in {scheme:?}");
        let (r, g, b) = rgb(Token::DiffRemove, scheme);
        assert!(
            r > g && g > b,
            "removed ground is an orange tint in {scheme:?}"
        );
    }
}

#[test]
fn every_foreground_meets_its_floor_on_its_ground() {
    for scheme in RGB_SCHEMES {
        let ground = ground_of(scheme);
        for token in Token::ALL {
            let f = form(token, scheme);
            let Some(fg) = f.fg else { continue };
            if fg == Color::Reset {
                continue;
            }
            let floor = match token {
                Token::Dim => FLOOR_DIM,
                Token::Border => FLOOR_BORDER,
                _ => FLOOR_TEXT,
            };
            let ratio = contrast_ratio(fg, ground).unwrap();
            assert!(
                ratio >= floor,
                "{} in {scheme:?}: {ratio:.2} < {floor}",
                token.name()
            );
        }
    }
}

#[test]
fn text_reads_on_the_surface_and_the_diff_grounds() {
    for scheme in RGB_SCHEMES {
        let surface = colour(Token::Surface, scheme);
        let add = colour(Token::DiffAdd, scheme);
        let remove = colour(Token::DiffRemove, scheme);
        for token in Token::ALL {
            if token.is_ground() || token == Token::Border {
                continue;
            }
            let Some(fg) = form(token, scheme).fg else {
                continue;
            };
            if fg == Color::Reset {
                continue;
            }
            let ratio = contrast_ratio(fg, surface).unwrap();
            assert!(
                ratio >= FLOOR_ON_SURFACE,
                "{} on surface in {scheme:?}",
                token.name()
            );
        }
        let ok = contrast_ratio(colour(Token::Ok, scheme), add).unwrap();
        assert!(
            ok >= FLOOR_TEXT,
            "ok on the added ground in {scheme:?}: {ok:.2}"
        );
        let bad = contrast_ratio(colour(Token::Bad, scheme), remove).unwrap();
        assert!(
            bad >= FLOOR_TEXT,
            "bad on the removed ground in {scheme:?}: {bad:.2}"
        );
    }
}

#[test]
fn each_launch_theme_selects_its_own_scheme() {
    use crate::front::tui::theme::scheme_for;
    use crate::interactive::tui::Theme;
    use std::collections::BTreeMap;
    let none = BTreeMap::new();
    for (theme, scheme) in [
        (Theme::Dark, Scheme::Dark),
        (Theme::Light, Scheme::Light),
        (Theme::Ansi, Scheme::Ansi),
        (Theme::DarkColorblind, Scheme::DarkColourblind),
        (Theme::LightColorblind, Scheme::LightColourblind),
    ] {
        assert_eq!(scheme_for(theme, &none), scheme, "{theme:?}");
    }
    let no_colour: BTreeMap<String, String> =
        [(String::from("NO_COLOR"), String::from("1"))].into();
    assert_eq!(scheme_for(Theme::Ansi, &no_colour), Scheme::NoColour);
}
