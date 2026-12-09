//! The Responses API SSE stream as provider events.
//!
//! Frames are dispatched on the JSON `type` (see [`super::responses_events`]).
//! The stream ends at a terminal event (`response.completed`,
//! `response.incomplete`, `response.failed`, `error`); there is no `[DONE]`
//! sentinel, so a stream that closes before one is `StreamEnded`.

use super::{
    framing::{FrameCount, boundary},
    responses_events::{Event, Item},
    responses_replay::{ReasoningItem, ReplayDrop, pack},
    stall::ProgressClock,
    tool_assembly::ToolAssembly,
};
use crate::{CancellationToken, ProviderError, ProviderEvent, ProviderStream};
use futures_util::stream;
use reqwest::Response;
use std::{collections::VecDeque, time::Duration};

mod driver;
mod terminal;

pub(super) fn parse(
    response: Response,
    cancellation: CancellationToken,
    idle: Duration,
    request_timeout: Duration,
    stall: Duration,
) -> ProviderStream {
    let run = driver::Run {
        body: response.bytes_stream(),
        state: State {
            progress: ProgressClock::new(stall),
            ..State::default()
        },
        cancellation,
        idle,
        started: std::time::Instant::now(),
        request_timeout,
    };
    Box::pin(stream::unfold(run, driver::next))
}

#[derive(Default)]
pub(super) struct State {
    bytes: Vec<u8>,
    frames: FrameCount,
    pub(super) pending: VecDeque<ProviderEvent>,
    /// A failure or truncation held back until `pending` has drained.
    pub(super) deferred: Option<ProviderError>,
    pub(super) done: bool,
    tools: ToolAssembly,
    reasoning_items: Vec<ReasoningItem>,
    reasoning_bytes: usize,
    assembled_bytes: usize,
    content: bool,
    /// Why each reasoning item of the finished response was not replayed.
    /// Nothing reads it outside tests yet: the loop has no channel for a
    /// diagnostic about a dropped replay, so the reason is recorded here for a
    /// later, reviewed measurement of the replay bound.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) replay_dropped: Vec<ReplayDrop>,
    /// Visible text so far, kept for a truncation's partial answer.
    text: String,
    progress: ProgressClock,
}

fn size_error() -> ProviderError {
    ProviderError::Request("provider stream exceeded size limit".into())
}

fn terminal_error(message: &str) -> ProviderError {
    ProviderError::Request(message.into())
}

impl State {
    fn reserve(&mut self, bytes: usize) -> Result<(), ProviderError> {
        let next = self
            .assembled_bytes
            .checked_add(bytes)
            .filter(|next| next.saturating_add(self.tools.bytes()) <= crate::MAX_STREAM_BYTES)
            .ok_or_else(size_error)?;
        self.assembled_bytes = next;
        Ok(())
    }

    pub(super) fn visible_bytes(&self) -> usize {
        self.text.len().saturating_add(self.tools.bytes())
    }

    pub(super) fn push(&mut self, chunk: &[u8]) -> Result<(), ProviderError> {
        if self.bytes.len().saturating_add(chunk.len()) > crate::MAX_STREAM_BYTES {
            return Err(size_error());
        }
        self.bytes.extend_from_slice(chunk);
        let mut consumed = 0;
        while !self.done {
            let Some((end, skip)) = boundary(&self.bytes[consumed..]) else {
                break;
            };
            self.frames.admit(None)?;
            let frame_end = consumed + end;
            let data = data_of(&self.bytes[consumed..frame_end])?;
            consumed = frame_end + skip;
            if let Some(data) = data {
                let event: Event =
                    serde_json::from_str(&data).map_err(|_| ProviderError::InvalidResponse)?;
                self.apply(event)?;
            }
        }
        if self.done {
            self.bytes.clear();
        } else if consumed > 0 {
            self.bytes.drain(..consumed);
        }
        Ok(())
    }

    fn apply(&mut self, event: Event) -> Result<(), ProviderError> {
        match event {
            Event::TextDelta { delta } | Event::RefusalDelta { delta } => self.text_delta(delta),
            Event::ReasoningSummaryDelta { delta } | Event::ReasoningTextDelta { delta } => {
                self.reasoning_delta(delta)
            }
            Event::ItemAdded { output_index, item } => self.item_added(output_index, item),
            Event::ArgumentsDelta {
                output_index,
                delta,
            } => {
                self.tools.append_arguments(output_index, &delta)?;
                self.after_tool_bytes()?;
                self.progress.observe();
                Ok(())
            }
            Event::ArgumentsDone {
                output_index,
                arguments,
            } => self.final_arguments(output_index, &arguments),
            Event::ItemDone { output_index, item } => self.item_done(output_index, item),
            Event::Completed { response } => self.completed(response),
            Event::Incomplete { response } => self.incomplete(response),
            Event::Failed {} | Event::Error {} => {
                self.finish_with(terminal_error("provider reported a failed response"));
                Ok(())
            }
            Event::Other => Ok(()),
        }
    }

    fn text_delta(&mut self, delta: String) -> Result<(), ProviderError> {
        if delta.is_empty() {
            return Ok(());
        }
        self.reserve(delta.len())?;
        self.content = true;
        self.text.push_str(&delta);
        self.progress.observe();
        self.pending.push_back(ProviderEvent::TextDelta(delta));
        Ok(())
    }

    fn reasoning_delta(&mut self, delta: String) -> Result<(), ProviderError> {
        if delta.is_empty() {
            return Ok(());
        }
        self.reserve(delta.len())?;
        self.reasoning_bytes = self.reasoning_bytes.saturating_add(delta.len());
        self.progress.observe();
        self.pending.push_back(ProviderEvent::ReasoningDelta(delta));
        Ok(())
    }

    fn after_tool_bytes(&self) -> Result<(), ProviderError> {
        if self.assembled_bytes.saturating_add(self.tools.bytes()) > crate::MAX_STREAM_BYTES {
            return Err(size_error());
        }
        Ok(())
    }

    fn item_added(&mut self, index: usize, item: Item) -> Result<(), ProviderError> {
        if let Item::FunctionCall { call_id, name, .. } = item {
            self.tools.start(index, &call_id, &name)?;
            self.after_tool_bytes()?;
        }
        Ok(())
    }

    fn final_arguments(&mut self, index: usize, arguments: &str) -> Result<(), ProviderError> {
        self.tools.set_arguments(index, arguments)?;
        self.after_tool_bytes()
    }

    fn item_done(&mut self, index: usize, item: Item) -> Result<(), ProviderError> {
        match item {
            Item::FunctionCall {
                call_id,
                name,
                arguments,
            } => {
                if !self.tools.contains(index) {
                    self.tools.start(index, &call_id, &name)?;
                }
                if let Some(arguments) = arguments.filter(|arguments| !arguments.is_empty()) {
                    self.final_arguments(index, &arguments)?;
                }
            }
            Item::Reasoning {
                id,
                encrypted_content: Some(encrypted),
            } => {
                // Held, not yet bounded: the pack at completion applies the
                // replay bound; this only caps what a response may hold.
                self.reserve(id.len().saturating_add(encrypted.len()))?;
                self.reasoning_items.push(ReasoningItem { id, encrypted });
            }
            Item::Reasoning { .. } | Item::Other => {}
        }
        Ok(())
    }
}

/// The joined `data:` lines of one frame, or `None` for a comment or an empty
/// frame (a keep-alive).
fn data_of(frame: &[u8]) -> Result<Option<String>, ProviderError> {
    let frame = std::str::from_utf8(frame).map_err(|_| ProviderError::InvalidResponse)?;
    let mut data = String::new();
    let mut has_data = false;
    for value in frame.lines().filter_map(|line| line.strip_prefix("data:")) {
        if has_data {
            data.push('\n');
        }
        data.push_str(value.trim_start());
        has_data = true;
    }
    Ok((has_data && !data.is_empty()).then_some(data))
}

#[cfg(test)]
#[path = "responses_stream_tests.rs"]
mod tests;
