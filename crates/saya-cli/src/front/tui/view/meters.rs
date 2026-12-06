//! The two figures the status row shows about the session's spend and headroom:
//! how full the last request left the model's window, and what the session has
//! cost as far as the provider said.
//!
//! Both are conditional by construction. A window the launch does not know is
//! `None`, and no meter appears; a provider that reports no cost leaves `None`,
//! and no money appears. A reported zero is not absence: a session that has
//! spent nothing yet and was told so reads `$0`.

/// What the row knows about the last request and the session's spend.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Meters {
    /// Input tokens the last answering request sent, when a call reported them.
    pub(crate) input_tokens: Option<u64>,
    /// The model's context window in tokens, when the launch knows it.
    pub(crate) window_tokens: Option<u64>,
    /// The session's provider-reported cost so far, in micro-USD. `None` when no
    /// call reported one — unknown, never a reported zero.
    pub(crate) cost_micros: Option<u64>,
    /// Prompt plus completion tokens the session has used, when a call
    /// reported any.
    pub(crate) session_tokens: Option<u64>,
    /// The session's estimated cost from list or configured prices, in
    /// micro-USD, when no call reported a cost and the model's price is known.
    pub(crate) estimated_micros: Option<u64>,
}

impl Meters {
    /// The share of the window the last request used, when both are known.
    pub(crate) fn context_percent(self) -> Option<u64> {
        saya_agent::context_utilisation_percent(self.input_tokens, self.window_tokens)
    }

    /// The segment's parts in the order they read: the session's tokens, the
    /// share of the window, and the cost. A part nobody knows is absent.
    fn parts(self) -> [Option<String>; 3] {
        let cost = match (self.cost_micros, self.estimated_micros) {
            (Some(micros), _) => Some(cost_text(micros)),
            (None, Some(micros)) => Some(format!("~{}", cost_text(micros))),
            (None, None) => None,
        };
        [
            self.session_tokens
                .map(|tokens| format!("{} tok", tokens_text(tokens))),
            self.context_percent()
                .map(|percent| format!("{percent}% ctx")),
            cost,
        ]
    }

    /// The one segment the row shows, or `None` when it has nothing to say: the
    /// figures in the order they matter, joined by the row's own separator.
    pub(crate) fn segment(self) -> Option<String> {
        join(self.parts().into_iter().flatten())
    }
}

fn join(parts: impl Iterator<Item = String>) -> Option<String> {
    let parts: Vec<String> = parts.collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// A token count in the row's short form: raw below a thousand, then `k` and
/// `M`, with one decimal only while the value is under ten.
pub(crate) fn tokens_text(tokens: u64) -> String {
    let (div, suffix) = match tokens {
        0..=999 => return tokens.to_string(),
        1_000..=999_499 => (1_000, "k"),
        _ => (1_000_000, "M"),
    };
    if tokens * 10 / div < 100 {
        let tenths = (tokens * 10 + div / 2) / div;
        return match tenths % 10 {
            0 => format!("{}{suffix}", tenths / 10),
            fraction => format!("{}.{fraction}{suffix}", tenths / 10),
        };
    }
    format!("{}{suffix}", (tokens + div / 2) / div)
}

/// The segment's narrower forms, widest first: the token count goes first, then
/// the window share, so the cost is the last part standing. A form equal to the
/// one before it is not a form.
pub(crate) fn tiers(meters: Meters) -> Vec<String> {
    let [_, share, cost] = meters.parts();
    let mut forms: Vec<String> = Vec::new();
    for kept in [vec![share.clone(), cost.clone()], vec![cost]] {
        if let Some(text) = join(kept.into_iter().flatten()) {
            let previous = forms.last().cloned().or_else(|| meters.segment());
            if previous.as_deref() != Some(&text) {
                forms.push(text);
            }
        }
    }
    forms
}

/// A reported cost, as money — the session's own reading of the figure, so the
/// row and `/status` cannot word it differently.
pub(crate) fn cost_text(micros: u64) -> String {
    crate::interactive::cost_text(micros)
}

#[cfg(test)]
#[path = "meters_tests.rs"]
mod tests;
