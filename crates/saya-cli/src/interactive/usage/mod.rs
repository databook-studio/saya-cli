//! Session-wide token usage, and the per-call totals it folds.
//!
//! Both surfaces read [`SessionUsage`]: the line front folds a turn's answering
//! and extraction totals into it, and `/usage` renders it. It lived on the old
//! TUI's `App` until X1 deleted that app; the accumulator is the session's, so
//! it lives beside the session now.

mod per_model;
mod totals;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "per_model_tests.rs"]
mod per_model_tests;

pub(crate) use totals::UsageTotals;

use saya_agent::TokenUsage;

/// A reported cost, as money: dollars with up to four decimals and the trailing
/// zeros a reader does not need. `$0.03` for three cents, `$0.0125` for a tenth
/// of a cent, `$0` for nothing. One function, because the status row's meter and
/// `/status`'s cost line are the same figure stated twice.
pub(crate) fn cost_text(micros: u64) -> String {
    let whole = micros / 1_000_000;
    let fraction = micros % 1_000_000;
    if fraction == 0 {
        return format!("${whole}");
    }
    let digits = format!("{fraction:06}");
    format!("${whole}.{}", digits.trim_end_matches('0'))
}

/// The context-share line: the last request against the window it was sent
/// to. An unmeasured request or an unknown window is said as such — never a
/// percentage over a denominator nobody knows. A request whose tokens the
/// provider did not report says so, rather than claiming none was sent.
fn context_line(input_tokens: Option<u64>, window_tokens: Option<u64>, requested: bool) -> String {
    match (input_tokens, window_tokens) {
        (None, _) if requested => "not reported by the provider".into(),
        (None, _) => "no request yet".into(),
        (Some(_), None) => "unknown (the model's window is not known)".into(),
        (Some(input), Some(window)) => {
            match saya_agent::context_utilisation_percent(Some(input), Some(window)) {
                Some(percent) => format!("{percent}% of {window} tokens"),
                None => "unknown (the model's window is not known)".into(),
            }
        }
    }
}

/// The ceiling line: none, the ceiling and the spend, or the ceiling and why
/// an unreported spend cannot reach it.
fn ceiling_line(spend_micros: Option<u64>, ceiling_micros: Option<u64>) -> String {
    let Some(ceiling) = ceiling_micros else {
        return "none (set one with /usage --limit <usd>)".into();
    };
    match spend_micros {
        Some(spent) => format!("{} — {} spent", cost_text(ceiling), cost_text(spent)),
        None => format!(
            "{} — spend is not reported by the provider, so the ceiling cannot stop a turn",
            cost_text(ceiling)
        ),
    }
}

/// Session-wide token usage accumulator. Sums every field `TokenUsage`
/// accounts for, kept in two labelled totals: the answering call and the
/// post-turn extraction (learning) call. The `Option` fields are
/// tracked with a "was this ever reported?" flag so a cache hit rate over
/// unreported data renders as **unknown**, never 0% — absent is not zero.
///
/// In-memory only: the `SessionState` field carrying this is `#[serde(skip)]`,
/// so it never enters a persisted session file. `/clear` resets it, matching
/// the conversation reset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SessionUsage {
    pub(crate) answering: UsageTotals,
    pub(crate) learning: UsageTotals,
    /// Answering requests this session made, counted at each settled turn
    /// whether or not the provider reported usage for it. The panel's header
    /// counts these, never `answering.turns`: a provider that completes
    /// requests without reporting tokens still answered them.
    pub(crate) answering_requests: u32,
    /// Whether any extraction call reported usage. A provider that reported
    /// nothing (`None`) leaves this false so the learning section is omitted
    /// entirely — absent is not zero, and the section would otherwise show a
    /// misleading row of zeros.
    pub(crate) learning_reported: bool,
    /// The answering tokens by the model that spent them, which the cost
    /// estimate prices one model at a time.
    per_model: per_model::PerModel,
}

/// The one sentence a turn boundary says when the session's provider-reported
/// spend has reached its ceiling, or `None` when the next request may start.
///
/// Only reported spend can trip a ceiling. A provider that reports no cost
/// leaves the spend unknown (`None`), and an unknown spend never stops a turn:
/// the panel says so, and this function returns nothing.
pub(crate) fn ceiling_stop(
    spend_micros: Option<u64>,
    ceiling_micros: Option<u64>,
) -> Option<String> {
    let (spent, ceiling) = (spend_micros?, ceiling_micros?);
    (spent >= ceiling).then(|| {
        format!(
            "Session cost ceiling reached: the provider reports {} spent against the {} ceiling \
             — raise it with `/usage --limit <usd>`, or start a new session.",
            cost_text(spent),
            cost_text(ceiling)
        )
    })
}

impl SessionUsage {
    /// The one bounded `/usage` panel: this session's requests, prompt,
    /// cached and completion tokens, the reported cost (or that the provider
    /// reported none), the context share, and the ceiling in force.
    #[cfg(test)]
    pub(crate) fn panel(&self, window_tokens: Option<u64>, ceiling_micros: Option<u64>) -> String {
        self.panel_with_estimate(window_tokens, ceiling_micros, None)
    }

    /// The session's cost as an estimate from the catalogue's prices, for a
    /// session whose provider reported none: the sum of each model's own
    /// estimate. `None` when a cost was reported (the panel states that one),
    /// when no usage was reported, or when any model's price is unknown — an
    /// unknown price is never a zero.
    pub(crate) fn estimated_cost(
        &self,
        prices: &saya_config::PriceOverrides,
    ) -> Option<saya_config::Estimate> {
        if self.cost_micros().is_some() || self.answering.turns == 0 {
            return None;
        }
        self.per_model.estimate(prices)
    }

    /// [`Self::panel`] with the estimate that stands in for an unreported cost.
    pub(crate) fn panel_with_estimate(
        &self,
        window_tokens: Option<u64>,
        ceiling_micros: Option<u64>,
        estimate: Option<&saya_config::Estimate>,
    ) -> String {
        let requests = self.answering_requests;
        let header = if requests == 0 {
            "Session usage — no requests yet".to_owned()
        } else {
            format!(
                "Session usage — {requests} request{}",
                if requests == 1 { "" } else { "s" }
            )
        };
        // A request the provider answered without reporting tokens is not a
        // request of zero tokens: absent is not zero, so the line names why.
        let reported = self.answering.turns > 0;
        let not_reported = || "not reported by the provider".to_owned();
        let prompt = if reported {
            self.answering.input_tokens.to_string()
        } else {
            not_reported()
        };
        let completion = if reported {
            self.answering.output_tokens.to_string()
        } else {
            not_reported()
        };
        let cached = if self.answering.reported_cached {
            self.answering.cached_input_tokens.to_string()
        } else if reported {
            "not reported".to_owned()
        } else {
            not_reported()
        };
        let cost = match (self.cost_micros(), estimate) {
            (Some(micros), _) => cost_text(micros),
            (None, Some(estimate)) => {
                format!("~{} — {}", cost_text(estimate.micros), estimate.label())
            }
            (None, None) => not_reported(),
        };
        format!(
            "{header}\n\
             \x20 Prompt tokens: {prompt}\n\
             \x20 Cached tokens: {cached}\n\
             \x20 Completion tokens: {completion}\n\
             \x20 Cost: {cost}\n\
             \x20 Context: {context}\n\
             \x20 Ceiling: {ceiling}",
            context = context_line(self.last_input_tokens(), window_tokens, requests > 0),
            ceiling = ceiling_line(self.cost_micros(), ceiling_micros),
        )
    }

    /// Counts one answering request at its settlement, whether or not the
    /// provider reported usage for it: the panel's request count is this, not
    /// the reported-usage turn count.
    pub(crate) fn count_request(&mut self) {
        self.answering_requests = self.answering_requests.saturating_add(1);
    }

    /// Folds one answering turn's usage into the answering total. A silent
    /// provider produces an all-zero `TokenUsage`, which the accumulator skips
    /// so a usage-less turn adds nothing.
    pub(crate) fn record(&mut self, model: &str, usage: &TokenUsage) {
        if usage.input_tokens == 0 && usage.output_tokens == 0 {
            return;
        }
        self.record_call(model, usage);
    }

    /// Folds one answering call the user paid for, even a zero one, onto the
    /// model it ran on.
    pub(crate) fn record_call(&mut self, model: &str, usage: &TokenUsage) {
        self.answering.record_call(usage);
        self.per_model.add(model, usage);
    }

    /// Input tokens the last answering call reported: what the last request
    /// sent, which is what the context meter measures against the window.
    pub(crate) fn last_input_tokens(&self) -> Option<u64> {
        self.answering.last_input_tokens
    }

    /// Prompt plus completion tokens the answering calls reported, the figure
    /// the status row states beside `/usage`'s two lines. `None` until a call
    /// reported tokens.
    pub(crate) fn total_tokens(&self) -> Option<u64> {
        (self.answering.turns > 0)
            .then(|| self.answering.input_tokens + self.answering.output_tokens)
    }

    /// What the provider reported this session has cost so far, in micro-USD.
    /// `None` until a call reports a cost — a reported zero is `Some(0)`.
    pub(crate) fn cost_micros(&self) -> Option<u64> {
        self.answering.cost_micros
    }

    /// States what the turn's last answering request sent and what the provider
    /// priced it at. Two figures of a call, never the session's sums: the meter
    /// divides one request by the window it was sent to, and the spend adds up
    /// only across costs a provider actually reported.
    pub(crate) fn note_request(&mut self, input_tokens: Option<u64>, cost_micros: Option<u64>) {
        if input_tokens.is_some() {
            self.answering.last_input_tokens = input_tokens;
        }
        if let Some(cost) = cost_micros {
            let spent = self.answering.cost_micros.unwrap_or(0);
            self.answering.cost_micros = Some(spent.saturating_add(cost));
        }
    }
    /// Folds one extraction call's usage into the learning total. `None` (the
    /// provider reported nothing) skips entirely — absent is not zero, and
    /// must stay distinguishable from a reported zero, which is recorded as a
    /// counted call with zero tokens.
    pub(crate) fn record_learning(&mut self, usage: Option<TokenUsage>) {
        if let Some(usage) = usage {
            self.learning_reported = true;
            self.learning.record_call(&usage);
        }
    }

    /// Renders the session usage breakdown for `/usage`. The answering section
    /// is shown whenever there were answering turns; the learning section
    /// appears only when an extraction call reported usage, so a session with
    /// learning disabled renders exactly what it did before the learning total
    /// existed. Each section states the hit-rate formula so a rate over a
    /// merged denominator is never implied.
    pub(crate) fn render(&self) -> String {
        let answering_empty = self.answering.turns == 0;
        let learning_empty = !self.learning_reported;
        if answering_empty && learning_empty {
            return "No token usage reported yet this session.".into();
        }
        let mut out = String::new();
        if !answering_empty {
            out.push_str(&self.answering.render_section("Session token usage"));
        }
        if !learning_empty {
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            out.push_str(&self.learning.render_section("Learning call"));
        }
        out
    }
}
