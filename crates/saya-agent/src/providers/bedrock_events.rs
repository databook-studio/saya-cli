//! ConverseStream events as Saya's provider events.
//!
//! The stream orders `messageStop` before `metadata`, and the usage lives in
//! the metadata, so the terminal events (tool calls, signature, `Done`) are
//! held until the metadata arrives or the body ends, which keeps usage ahead
//! of them as on the other providers.

use super::{
    bedrock_eventstream::{Decoder, Frame},
    bedrock_stop::{check_stop, exception_error},
    framing::FrameCount,
    stall::ProgressClock,
    tool_assembly::ToolAssembly,
};
use crate::{ProviderError, ProviderEvent, TokenUsage};
use serde_json::Value;
use std::{collections::VecDeque, time::Duration};

pub(super) struct State {
    decoder: Decoder,
    frames: FrameCount,
    pub(super) pending: VecDeque<ProviderEvent>,
    tools: ToolAssembly,
    text: String,
    usage: TokenUsage,
    usage_reported: bool,
    assembled_bytes: usize,
    stop_reason: Option<String>,
    stopped: bool,
    pub(super) done: bool,
    signature: Option<String>,
    reasoning_blocks: u8,
    last_reasoning_block: Option<usize>,
    pub(super) progress: ProgressClock,
}

impl State {
    pub(super) fn new(stall: Duration) -> Self {
        Self {
            decoder: Decoder::new(),
            frames: FrameCount::default(),
            pending: VecDeque::new(),
            tools: ToolAssembly::default(),
            text: String::new(),
            usage: TokenUsage::default(),
            usage_reported: false,
            assembled_bytes: 0,
            stop_reason: None,
            stopped: false,
            done: false,
            signature: None,
            reasoning_blocks: 0,
            last_reasoning_block: None,
            progress: ProgressClock::new(stall),
        }
    }

    /// Bytes of visible output so far, for the deadline cut's estimate.
    pub(super) fn visible_bytes(&self) -> usize {
        self.text.len().saturating_add(self.tools.bytes())
    }

    /// The stop frame has arrived: only the metadata may still follow.
    pub(super) fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// Takes a chunk off the wire and applies every complete frame in it.
    pub(super) fn push(&mut self, chunk: &[u8]) -> Result<(), ProviderError> {
        self.decoder.push(chunk)?;
        while !self.done {
            let Some(frame) = self.decoder.next_frame()? else {
                break;
            };
            self.apply(frame)?;
        }
        Ok(())
    }

    /// The body ended. After the stop frame that is the normal end; before it
    /// the response is incomplete.
    pub(super) fn end(&mut self) -> Result<(), ProviderError> {
        if self.done {
            return Ok(());
        }
        if self.stopped {
            return self.terminal();
        }
        if self.decoder.is_empty() {
            Err(ProviderError::StreamEnded)
        } else {
            Err(ProviderError::InvalidResponse)
        }
    }

    fn apply(&mut self, frame: Frame) -> Result<(), ProviderError> {
        self.frames
            .admit(self.usage_reported.then_some(self.usage))?;
        match frame.message_type.as_deref() {
            Some("exception") => return Err(exception_error(frame.exception_type.as_deref())),
            Some("error") => return Err(ProviderError::Request("Bedrock stream error".into())),
            _ => {}
        }
        let kind = frame.event_type.as_deref().unwrap_or_default();
        if !matches!(
            kind,
            "contentBlockStart" | "contentBlockDelta" | "messageStop" | "metadata"
        ) {
            return Ok(());
        }
        let json: Value =
            serde_json::from_slice(&frame.payload).map_err(|_| ProviderError::InvalidResponse)?;
        match kind {
            "contentBlockStart" => self.start(&json),
            "contentBlockDelta" => self.delta(&json),
            "messageStop" => {
                let reason = json["stopReason"]
                    .as_str()
                    .ok_or(ProviderError::InvalidResponse)?;
                self.stop_reason = Some(reason.to_owned());
                self.stopped = true;
                Ok(())
            }
            _ => {
                self.metadata(&json["usage"]);
                if self.stopped {
                    self.terminal()
                } else {
                    Ok(())
                }
            }
        }
    }

    fn start(&mut self, json: &Value) -> Result<(), ProviderError> {
        let tool = &json["start"]["toolUse"];
        if tool.is_object() {
            self.tools.start(
                index(json)?,
                tool["toolUseId"].as_str().unwrap_or(""),
                tool["name"].as_str().unwrap_or(""),
            )?;
            return self.tool_bytes();
        }
        Ok(())
    }

    fn delta(&mut self, json: &Value) -> Result<(), ProviderError> {
        let block = index(json)?;
        let delta = &json["delta"];
        if let Some(text) = delta["text"].as_str() {
            self.reserve(text.len())?;
            if !text.is_empty() {
                self.progress.observe();
                self.text.push_str(text);
                self.pending
                    .push_back(ProviderEvent::TextDelta(text.into()));
            }
        } else if let Some(input) = delta["toolUse"]["input"].as_str() {
            self.tools.append_arguments(block, input)?;
            if !input.is_empty() {
                self.progress.observe();
            }
            self.tool_bytes()?;
        } else if delta["reasoningContent"].is_object() {
            self.reasoning(block, &delta["reasoningContent"])?;
        }
        Ok(())
    }

    fn reasoning(&mut self, block: usize, content: &Value) -> Result<(), ProviderError> {
        let text = content["text"].as_str();
        let signature = content["signature"].as_str();
        if text.is_none() && signature.is_none() {
            return Ok(()); // redacted reasoning cannot be replayed or shown
        }
        if self.last_reasoning_block != Some(block) {
            self.last_reasoning_block = Some(block);
            self.reasoning_blocks = self.reasoning_blocks.saturating_add(1);
        }
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            self.reserve(text.len())?;
            self.progress.observe();
            self.pending
                .push_back(ProviderEvent::ReasoningDelta(text.into()));
        }
        // One signed block can be replayed; a second makes it ambiguous.
        if let Some(signature) = signature.filter(|value| !value.is_empty())
            && self.reasoning_blocks <= 1
        {
            self.reserve(signature.len())?;
            self.signature
                .get_or_insert_with(String::new)
                .push_str(signature);
        }
        Ok(())
    }

    /// Bedrock's `inputTokens` excludes cache reads and writes, so the input
    /// total is their saturating sum, as on the Anthropic route.
    fn metadata(&mut self, usage: &Value) {
        let field = |name: &str| usage[name].as_u64();
        let (input, output) = (field("inputTokens"), field("outputTokens"));
        let (read, write) = (
            field("cacheReadInputTokens"),
            field("cacheWriteInputTokens"),
        );
        if input.is_none() && output.is_none() && read.is_none() && write.is_none() {
            return;
        }
        self.usage = TokenUsage::new(
            input
                .unwrap_or(0)
                .saturating_add(read.unwrap_or(0))
                .saturating_add(write.unwrap_or(0)),
            output.unwrap_or(0),
        )
        .with_cached_input(read)
        .with_cache_creation(write);
        self.usage_reported = true;
        self.pending.push_back(ProviderEvent::Usage(self.usage));
    }

    /// The response is complete: report its calls, signature and end.
    fn terminal(&mut self) -> Result<(), ProviderError> {
        self.done = true;
        check_stop(
            self.stop_reason.as_deref().unwrap_or_default(),
            std::mem::take(&mut self.text),
            self.tools.partial_json(),
        )?;
        let calls = std::mem::take(&mut self.tools).finish_anthropic()?;
        if !calls.is_empty() {
            self.pending.push_back(ProviderEvent::ToolCalls(calls));
        }
        if self.reasoning_blocks == 1
            && let Some(signature) = self.signature.take()
        {
            self.pending
                .push_back(ProviderEvent::ReasoningSignature(signature));
        }
        self.pending.push_back(ProviderEvent::Done);
        Ok(())
    }

    fn reserve(&mut self, bytes: usize) -> Result<(), ProviderError> {
        let next = self.assembled_bytes.saturating_add(bytes);
        if next.saturating_add(self.tools.bytes()) > crate::MAX_STREAM_BYTES {
            return Err(ProviderError::Request(
                "provider stream exceeded size limit".into(),
            ));
        }
        self.assembled_bytes = next;
        Ok(())
    }

    fn tool_bytes(&self) -> Result<(), ProviderError> {
        if self.assembled_bytes.saturating_add(self.tools.bytes()) > crate::MAX_STREAM_BYTES {
            return Err(ProviderError::ToolCollectionLimit);
        }
        Ok(())
    }
}

fn index(json: &Value) -> Result<usize, ProviderError> {
    json["contentBlockIndex"]
        .as_u64()
        .and_then(|index| usize::try_from(index).ok())
        .ok_or(ProviderError::InvalidResponse)
}
