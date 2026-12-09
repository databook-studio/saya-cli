//! The terminal events of a Responses stream: completion, truncation, failure.

use super::{State, pack, terminal_error};
use crate::providers::{openai_chunks::Usage, responses_events::Terminal};
use crate::{ProviderError, ProviderEvent, TokenUsage};

impl State {
    fn report_usage(&mut self, usage: Option<Usage>) {
        let Some(usage) = usage else { return };
        // Both totals or none: a missing side is unknown, not zero.
        let (Some(input), Some(output)) = (usage.prompt_tokens, usage.completion_tokens) else {
            return;
        };
        self.pending.push_back(ProviderEvent::Usage(TokenUsage {
            cached_input_tokens: usage.prompt_tokens_details.and_then(|d| d.cached_tokens),
            reasoning_tokens: usage
                .completion_tokens_details
                .and_then(|d| d.reasoning_tokens),
            ..TokenUsage::new(input, output)
        }));
    }

    pub(super) fn finish_with(&mut self, error: ProviderError) {
        self.deferred = Some(error);
        self.done = true;
    }

    pub(super) fn completed(&mut self, response: Terminal) -> Result<(), ProviderError> {
        if !self.content && self.tools.is_empty() {
            return Err(ProviderError::InvalidResponse);
        }
        self.report_usage(response.usage);
        // A dropped item is simply not replayed: the next request is valid
        // without it, and the reason is recorded in `replay_dropped`.
        let packed = pack(
            std::mem::take(&mut self.reasoning_items),
            self.reasoning_bytes
                .min(crate::MAX_REPLAYED_REASONING_BYTES),
        );
        self.replay_dropped.extend(packed.dropped);
        if let Some(signature) = packed.signature {
            self.pending
                .push_back(ProviderEvent::ReasoningSignature(signature));
        }
        let calls = std::mem::take(&mut self.tools).finish()?;
        if !calls.is_empty() {
            self.pending.push_back(ProviderEvent::ToolCalls(calls));
        }
        self.pending.push_back(ProviderEvent::Done);
        self.done = true;
        Ok(())
    }

    pub(super) fn incomplete(&mut self, response: Terminal) -> Result<(), ProviderError> {
        self.report_usage(response.usage);
        let reason = response.incomplete_details.and_then(|d| d.reason);
        let error = match reason.as_deref() {
            // Deterministic: raise the output cap. Typed, with the partial
            // output, and never retried upstream.
            Some("max_output_tokens") => ProviderError::output_truncated(
                std::mem::take(&mut self.text),
                self.tools.partial_json(),
            ),
            Some("content_filter") => {
                terminal_error("provider stopped the response (content filter)")
            }
            _ => ProviderError::InvalidResponse,
        };
        self.finish_with(error);
        Ok(())
    }
}
