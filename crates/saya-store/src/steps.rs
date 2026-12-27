//! What a turn did, as the session record keeps it: one bounded line per tool
//! call, as the host saw it. Never a call's arguments, its output, a file's
//! content, SQL or a diff.

use serde::{Deserialize, Serialize};

use crate::RedactedTurn;
use crate::redaction::redact;

/// The most steps one turn keeps, and the most bytes all of a record's steps
/// take. Past either the oldest go first and the turn counts them.
pub const STEPS_PER_TURN_MAX: usize = 100;
pub const STEPS_RECORD_MAX_BYTES: usize = 256 * 1024;

const ID_MAX: usize = 64;
const KIND_MAX: usize = 32;
const TITLE_MAX_CHARS: usize = 200;
const PATHS_MAX: usize = 8;
const PATH_MAX_BYTES: usize = 200;
const COMMAND_MAX_BYTES: usize = 600;

/// How a step ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Completed,
    Failed,
    /// The turn ended before the call did.
    #[default]
    Unfinished,
}

/// One tool call of a turn.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedStep {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub status: StepStatus,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines_added: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines_removed: Option<u32>,
    /// A shell step's command as the approval showed it, redacted and cut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// A person was asked about the call and said no. Additive, and absent
    /// when nobody did.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rejected: bool,
}

impl RedactedStep {
    fn prepare(&mut self) {
        clip(&mut self.id, ID_MAX);
        clip(&mut self.kind, KIND_MAX);
        self.title = redact(&self.title).chars().take(TITLE_MAX_CHARS).collect();
        self.paths.truncate(PATHS_MAX);
        for path in &mut self.paths {
            *path = redact(path);
            clip(path, PATH_MAX_BYTES);
        }
        if let Some(command) = &mut self.command {
            *command = redact(command);
            clip(command, COMMAND_MAX_BYTES);
        }
    }
}

fn clip(text: &mut String, max: usize) {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

fn drop_oldest(turn: &mut RedactedTurn, count: usize) {
    turn.steps.drain(..count);
    turn.steps_dropped = turn
        .steps_dropped
        .saturating_add(u32::try_from(count).unwrap_or(u32::MAX));
}

/// Redacts every step and applies both bounds, newest steps kept.
pub(crate) fn bound_steps(turns: &mut [RedactedTurn]) {
    let mut left = STEPS_RECORD_MAX_BYTES;
    for turn in turns.iter_mut().rev() {
        let over = turn.steps.len().saturating_sub(STEPS_PER_TURN_MAX);
        if over > 0 {
            drop_oldest(turn, over);
        }
        let mut kept = 0;
        for step in turn.steps.iter_mut().rev() {
            step.prepare();
            let size = serde_json::to_vec(step).map_or(usize::MAX, |bytes| bytes.len());
            if size > left {
                left = 0;
                break;
            }
            left -= size;
            kept += 1;
        }
        let over = turn.steps.len() - kept;
        if over > 0 {
            drop_oldest(turn, over);
        }
    }
}
