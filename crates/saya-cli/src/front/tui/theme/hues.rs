//! Which hue each token takes in each coloured theme.
//!
//! The hues themselves are defined once in
//! [`hue`](crate::interactive::tui::ui::theme::hue); this table only says which
//! constant a token reads in a theme. The `ansi` theme reads none of them: it
//! names the terminal's own 16 colours so the user's terminal theme decides.

use ratatui::style::Color;

use super::tokens::{Scheme, Token};
use crate::interactive::tui::ui::theme::hue;

/// The colour `token` paints in `scheme`; `None` when the theme paints no
/// colour for it (a ground the `ansi` theme leaves to the terminal, or the
/// no-colour column).
pub(super) fn hue_of(token: Token, scheme: Scheme) -> Option<Color> {
    let (dark, cb) = match scheme {
        Scheme::Dark => (true, false),
        Scheme::Light => (false, false),
        Scheme::DarkColourblind => (true, true),
        Scheme::LightColourblind => (false, true),
        Scheme::Ansi => return ansi(token),
        Scheme::NoColour => return None,
    };
    let pick = |on_dark: Color, on_light: Color| if dark { on_dark } else { on_light };
    // A status hue has a standard and a colour-blind form on each ground.
    let status = |standard: (Color, Color), blind: (Color, Color)| {
        let (on_dark, on_light) = if cb { blind } else { standard };
        pick(on_dark, on_light)
    };
    Some(match token {
        // The terminal's own text on the terminal's own ground: the one colour
        // that can never be a wrong guess about the background.
        Token::Fg | Token::User => pick(Color::Reset, hue::FOREGROUND_LIGHT),
        Token::Dim => pick(hue::DIM_DARK, hue::DIM_LIGHT),
        Token::Accent | Token::Focus => pick(hue::ACCENT_DARK, hue::ACCENT_LIGHT),
        Token::Code => pick(hue::CODE_DARK, hue::CODE_LIGHT),
        Token::Surface => pick(hue::SURFACE_DARK, hue::SURFACE_LIGHT),
        Token::Border => pick(hue::BORDER_DARK, hue::BORDER_LIGHT),
        Token::Info => status(
            (hue::INFO_DARK, hue::INFO_LIGHT),
            (hue::INFO_DARK_CB, hue::INFO_LIGHT_CB),
        ),
        Token::Ok => status(
            (hue::OK_DARK, hue::OK_LIGHT),
            (hue::OK_DARK_CB, hue::OK_LIGHT_CB),
        ),
        Token::Bad => status(
            (hue::BAD_DARK, hue::BAD_LIGHT),
            (hue::BAD_DARK_CB, hue::BAD_LIGHT_CB),
        ),
        Token::Warn => status(
            (hue::WARN_DARK, hue::WARN_LIGHT),
            (hue::WARN_DARK_CB, hue::WARN_LIGHT_CB),
        ),
        Token::DiffAdd => status(
            (hue::DIFF_ADD_DARK, hue::DIFF_ADD_LIGHT),
            (hue::DIFF_ADD_DARK_CB, hue::DIFF_ADD_LIGHT_CB),
        ),
        Token::DiffRemove => status(
            (hue::DIFF_REMOVE_DARK, hue::DIFF_REMOVE_LIGHT),
            (hue::DIFF_REMOVE_DARK_CB, hue::DIFF_REMOVE_LIGHT_CB),
        ),
    })
}

/// The `ansi` theme: named terminal colours only, never an RGB or indexed
/// value. Grounds are left to the terminal; the diff's `+`/`-` glyph and the
/// ok/bad foreground carry an added or removed line.
fn ansi(token: Token) -> Option<Color> {
    match token {
        // Bright black is the ground itself in some terminal themes, so dimmed
        // text is the terminal's own colour with the faint modifier instead.
        Token::Fg | Token::User | Token::Dim | Token::Border => Some(Color::Reset),
        Token::Accent | Token::Focus => Some(Color::Magenta),
        Token::Info => Some(Color::Blue),
        Token::Ok => Some(Color::Green),
        Token::Bad => Some(Color::Red),
        Token::Warn => Some(Color::Yellow),
        Token::Code => Some(Color::Cyan),
        Token::Surface | Token::DiffAdd | Token::DiffRemove => None,
    }
}
