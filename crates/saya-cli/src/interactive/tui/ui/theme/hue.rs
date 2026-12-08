//! The raw hues the two palettes are made of, defined once.
//!
//! [`palette`](crate::interactive::tui::ui::theme::palette) paints the current
//! TUI from these; the new TUI's semantic tokens
//! ([`tokens`](crate::front::tui::theme::tokens)) read the same constants, so a
//! hue has one definition and a hard-coded colour anywhere else stays the bug
//! centralisation exists to prevent. Nothing here reads or writes the process
//! globals the palette resolves at session start: these are data, and a caller
//! that needs the colour switch asks `palette`.

use ratatui::style::Color;

/// saya's signature accent (iris violet): brand, assistant, focus, borders.
pub(crate) const ACCENT_DARK: Color = Color::Rgb(157, 139, 245);
/// The deeper light-terminal iris, so the accent still reads on white.
pub(crate) const ACCENT_LIGHT: Color = Color::Rgb(109, 78, 200);
/// User turns: a cool secondary so the accent stays saya's.
pub(crate) const INFO_DARK: Color = Color::Rgb(110, 170, 230);
/// The light-terminal counterpart of [`INFO_DARK`].
pub(crate) const INFO_LIGHT: Color = Color::Rgb(44, 108, 176);
/// Secondary/de-emphasised text: captions, footers, NULLs, tool lines.
pub(crate) const DIM_DARK: Color = Color::Rgb(150, 150, 150);
/// The light-terminal counterpart of [`DIM_DARK`].
pub(crate) const DIM_LIGHT: Color = Color::Rgb(104, 104, 108);
/// Status: success / safe.
pub(crate) const OK_DARK: Color = Color::Rgb(110, 200, 120);
/// The light-terminal counterpart of [`OK_DARK`].
pub(crate) const OK_LIGHT: Color = Color::Rgb(40, 110, 50);
/// Status: error / danger, and the bypass chip's ground.
pub(crate) const BAD_DARK: Color = Color::Rgb(240, 110, 120);
/// The light-terminal counterpart of [`BAD_DARK`].
pub(crate) const BAD_LIGHT: Color = Color::Rgb(170, 45, 40);
/// Status: caution (caveats, paused).
pub(crate) const WARN_DARK: Color = Color::Rgb(240, 180, 80);
/// The light-terminal counterpart of [`WARN_DARK`].
pub(crate) const WARN_LIGHT: Color = Color::Rgb(140, 80, 10);
/// Inline `code` and SQL.
pub(crate) const CODE_DARK: Color = Color::Rgb(127, 181, 214);
/// The light-terminal counterpart of [`CODE_DARK`].
pub(crate) const CODE_LIGHT: Color = Color::Rgb(46, 109, 158);
/// The status line's and a card's ground (neutral dark grey).
pub(crate) const SURFACE_DARK: Color = Color::Rgb(28, 28, 30);
/// The light-terminal counterpart of [`SURFACE_DARK`].
pub(crate) const SURFACE_LIGHT: Color = Color::Rgb(240, 240, 242);
/// Primary foreground on a known-light terminal. The dark palette's foreground
/// is the terminal's own text colour (`Color::Reset`), deliberately not a fixed
/// white: a wrong dark/light guess can then never paint the answer invisible.
pub(crate) const FOREGROUND_LIGHT: Color = Color::Rgb(40, 38, 42);

/// Rules and box edges: a neutral grey that reads on the ground without
/// competing with the accent, which stays for focus and titles.
pub(crate) const BORDER_DARK: Color = Color::Rgb(104, 104, 108);
/// The light-terminal counterpart of [`BORDER_DARK`].
pub(crate) const BORDER_LIGHT: Color = Color::Rgb(136, 136, 142);
/// The ground of a diff line the change adds (deep green).
pub(crate) const DIFF_ADD_DARK: Color = Color::Rgb(24, 48, 32);
/// The ground of a diff line the change takes away (deep red).
pub(crate) const DIFF_REMOVE_DARK: Color = Color::Rgb(60, 26, 32);
/// The light-terminal counterpart of [`DIFF_ADD_DARK`] (pale green).
pub(crate) const DIFF_ADD_LIGHT: Color = Color::Rgb(218, 238, 220);
/// The light-terminal counterpart of [`DIFF_REMOVE_DARK`] (pale red).
pub(crate) const DIFF_REMOVE_LIGHT: Color = Color::Rgb(246, 216, 218);

// The colour-blind themes tell "good" from "bad" by blue against orange, never
// by red against green alone, and `info` moves to a red-purple so it stays
// apart from both.

/// Colour-blind dark: success (sky blue).
pub(crate) const OK_DARK_CB: Color = Color::Rgb(100, 180, 255);
/// Colour-blind dark: error (orange).
pub(crate) const BAD_DARK_CB: Color = Color::Rgb(255, 150, 60);
/// Colour-blind dark: caution (yellow).
pub(crate) const WARN_DARK_CB: Color = Color::Rgb(240, 228, 66);
/// Colour-blind dark: information (red-purple).
pub(crate) const INFO_DARK_CB: Color = Color::Rgb(204, 121, 167);
/// Colour-blind dark: the added-line ground (blue tint).
pub(crate) const DIFF_ADD_DARK_CB: Color = Color::Rgb(20, 40, 64);
/// Colour-blind dark: the removed-line ground (orange tint).
pub(crate) const DIFF_REMOVE_DARK_CB: Color = Color::Rgb(64, 40, 16);
/// Colour-blind light: success (deep blue).
pub(crate) const OK_LIGHT_CB: Color = Color::Rgb(0, 90, 160);
/// Colour-blind light: error (burnt orange).
pub(crate) const BAD_LIGHT_CB: Color = Color::Rgb(170, 70, 0);
/// Colour-blind light: caution (olive).
pub(crate) const WARN_LIGHT_CB: Color = Color::Rgb(110, 90, 0);
/// Colour-blind light: information (red-purple).
pub(crate) const INFO_LIGHT_CB: Color = Color::Rgb(150, 50, 110);
/// Colour-blind light: the added-line ground (blue tint).
pub(crate) const DIFF_ADD_LIGHT_CB: Color = Color::Rgb(214, 230, 246);
/// Colour-blind light: the removed-line ground (orange tint).
pub(crate) const DIFF_REMOVE_LIGHT_CB: Color = Color::Rgb(250, 230, 208);
