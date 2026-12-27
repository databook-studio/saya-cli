//! What a call used whose answer ended before the provider said it.
//!
//! Most providers say so with the last event only, so an answer that is stopped
//! or cut has no figures. What is certain is that the whole request was read:
//! its size gives the input, and the text that arrived gives the output. All of
//! the input is taken at the full price, because nobody said what was cached.
//! Reasoning the provider keeps to itself cannot be seen and is left out.

use std::io::Write;

use saya_agent::{ChatRequest, ProviderEvent, TokenUsage};

/// A token is taken to be 3.5 bytes, as the agent loop takes it for a cut answer.
const HALF_BYTES_PER_TOKEN: u64 = 7;
/// What one picture is taken to be: about the most a large one counts.
const IMAGE_TOKENS: u64 = 1_600;

pub(super) fn tokens(bytes: u64) -> u64 {
    bytes.saturating_mul(2).div_ceil(HALF_BYTES_PER_TOKEN)
}

/// Counts what is written to it.
struct Size(u64);

impl Write for Size {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.saturating_add(bytes.len() as u64);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The input tokens of `request`: at least one.
pub(super) fn input_tokens(request: &ChatRequest) -> u64 {
    let mut size = Size(0);
    // Writing to a counter cannot fail.
    let _ = serde_json::to_writer(&mut size, &(&request.messages, &request.tools));
    let mut images = 0_u64;
    for message in &request.messages {
        images += message.images.len() as u64;
        // Sent, though it is not part of a serialized message.
        size.0 += message.reasoning.as_ref().map_or(0, String::len) as u64;
    }
    tokens(size.0).saturating_add(images.saturating_mul(IMAGE_TOKENS))
}

/// What of an answer has arrived.
#[derive(Debug, Default)]
pub(super) struct Arrived {
    /// The newest figures the provider reported: they are cumulative.
    usage: Option<TokenUsage>,
    /// The bytes of the answer that came after those figures.
    bytes: u64,
}

impl Arrived {
    pub(super) fn take_in(&mut self, event: &ProviderEvent) {
        let more = match event {
            ProviderEvent::Usage(usage) => {
                self.usage = Some(*usage);
                self.bytes = 0;
                0
            }
            ProviderEvent::TextDelta(text) | ProviderEvent::ReasoningDelta(text) => text.len(),
            ProviderEvent::ToolCalls(calls) => (calls.iter())
                .map(|call| call.name.len() + call.arguments.to_string().len())
                .sum(),
            _ => 0,
        };
        self.bytes = self.bytes.saturating_add(more as u64);
    }

    pub(super) fn reported(&self) -> Option<TokenUsage> {
        self.usage
    }

    /// What the call used, when it ended here. What the provider reported
    /// stands, a cost above all; figures that came with the first event say
    /// nothing of the text after them, which is added. `told` is the output
    /// tokens whoever ended the answer says had arrived.
    pub(super) fn estimated(&self, input: u64, told: u64) -> TokenUsage {
        let output = tokens(self.bytes);
        match self.usage {
            Some(usage) if usage.cost_micros.is_some() => usage,
            Some(mut usage) => {
                usage.output_tokens = usage.output_tokens.saturating_add(output);
                if usage.input_tokens == 0 {
                    usage.input_tokens = input;
                }
                usage
            }
            None => TokenUsage::new(input, output.max(told)),
        }
    }
}
