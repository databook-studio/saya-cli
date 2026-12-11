//! The pane layer's boundary: the re-exports the runtime and the panes above read.

// This `pub(crate)` surface is the pane layer's boundary: the runtime and the
// panes above read it. Nothing in the crate references it yet, so the
// re-exports read as unused in a lib build — they are the boundary, not dead
// code.
#[allow(unused_imports)]
pub(crate) use super::cards::{
    BODY_ROWS, Card, Choice, Family, Kind, approval, approval_waiting, cells, clarification,
};
#[allow(unused_imports)]
pub(crate) use super::cards_diff::{Ink, Row as CardRow};
#[allow(unused_imports)]
pub(crate) use super::changes::{
    ROWS as CHANGES_ROWS, TITLE as CHANGES_TITLE, rows as changes_rows,
};
#[allow(unused_imports)]
pub(crate) use super::composer::{
    COMPACT_IDLE_HINT, COMPACT_WIDTH, IDLE_HINT, QUEUED_HINT, Row, Run, State, hint, placeholder,
    state, title,
};
#[allow(unused_imports)]
pub(crate) use super::composer_frame::{fit, pad, rows};
#[allow(unused_imports)]
pub(crate) use super::empty::{Database, EmptyFacts, State as EmptyState, rows as empty_rows};
#[allow(unused_imports)]
pub(crate) use super::help::{
    Context, ROWS as HELP_ROWS, rows as help_rows, rows_scrolled as help_scrolled,
};
#[allow(unused_imports)]
pub(crate) use super::jobs::{
    CARD_FIRST, DETAIL_UNIT, Drawer, Job, Kind as JobKind, NO_JOBS, State as JobState, TITLE,
};
#[allow(unused_imports)]
pub(crate) use super::jobs_rows::{
    Placement as JobsPlacement, SHEET_ROWS, SIDE_FROM, SIDE_WIDTH, placement as jobs_placement,
    rows as jobs_rows, side_width,
};
#[allow(unused_imports)]
pub(crate) use super::mention::{
    HINT as MENTION_HINT, MAX_VISIBLE as MENTION_ROWS, TITLE as MENTION_TITLE,
    height as mention_height, rows as mention_rows,
};
#[allow(unused_imports)]
pub(crate) use super::meters::{Meters, cost_text};
#[allow(unused_imports)]
pub(crate) use super::mode_picker::{
    ModePicker, ROWS as MODE_PICKER_ROWS, rows as mode_picker_rows,
};
#[allow(unused_imports)]
pub(crate) use super::palette::{Palette, ROWS as PALETTE_ROWS};
#[allow(unused_imports)]
pub(crate) use super::palette_rows::rows as palette_rows;
#[allow(unused_imports)]
pub(crate) use super::pick_rows::{ROWS as PICK_ROWS, rows as pick_rows};
#[cfg(feature = "databases")]
#[allow(unused_imports)]
pub(crate) use super::result::refusal as refusal_words;
#[cfg(feature = "databases")]
#[allow(unused_imports)]
pub(crate) use super::result::rows as result_rows;
#[cfg(feature = "databases")]
#[allow(unused_imports)]
pub(crate) use super::result_table::{Key as TableKey, PREVIEW_ROWS, TableView, full_rows};
#[allow(unused_imports)]
pub(crate) use super::sessions::{Command as SessionCommand, Picker};
#[allow(unused_imports)]
pub(crate) use super::sessions_row::{Facts as RowFacts, SessionRow, State as SessionState};
#[allow(unused_imports)]
pub(crate) use super::sessions_rows::rows as sessions_rows;
#[allow(unused_imports)]
pub(crate) use super::status::{ActivityState, StatusFacts, status_line};
#[allow(unused_imports)]
pub(crate) use super::toast::{TICK, Toast, row as toast_row};
#[allow(unused_imports)]
pub(crate) use super::transcript::{TranscriptFacts, rows as transcript_rows};
#[allow(unused_imports)]
pub(crate) use super::trust::ROWS as TRUST_ROWS;
#[allow(unused_imports)]
pub(crate) use super::trust::rows as trust_rows;
