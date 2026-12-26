//! The one check before a request, and what the person is told about its sums.

use saya_agent::SpendingStop;
use saya_config::SPENDING_FILE;

use super::calendar::today;
use super::judge::{self, Standing};
use super::ledger::Answer;
use super::notice::{SpendingNotice, Trouble};
use super::settings::SettingsProblem;
use super::{Payer, words};

impl Payer {
    /// The limit that keeps the next request from starting, if one does. The
    /// sums are read afresh, so what another process spent counts; what is in
    /// flight does not yet.
    pub(crate) async fn stop(&self) -> Option<SpendingStop> {
        let inner = self.spending.0.as_ref()?;
        if let Some(problem) = inner.policy.current().problem.as_ref() {
            self.say_settings(problem);
            if problem.blocks() {
                let stop = SpendingStop {
                    limit: SPENDING_FILE.to_owned(),
                    message: words::settings(problem),
                    ..SpendingStop::default()
                };
                return Some(self.kept(stop));
            }
        }
        let limits = self.spending.limits(&self.by);
        if !limits.any() {
            return None;
        }
        let answer = inner.ledger.totals(today(), self.by.chat()).await;
        self.say(&answer, None);
        let reached = judge::at(&limits, &answer.totals, Standing::Reached);
        let stop = reached.first().map(|reached| SpendingStop {
            limit: reached.kind.key().to_owned(),
            limit_micros: reached.limit,
            spent_micros: reached.spent,
            message: words::reached(reached),
        })?;
        Some(self.kept(stop))
    }

    /// `stop`, remembered for the helper it ends.
    fn kept(&self, stop: SpendingStop) -> SpendingStop {
        if let (Some(worker), Some(inner)) = (&self.worker, &self.spending.0) {
            inner.ledger.stops.keep(worker, &stop);
        }
        stop
    }

    /// What is wrong with the person's file, with or without a limit: it may
    /// have stated one.
    fn say_settings(&self, problem: &SettingsProblem) {
        if let Some(inner) = &self.spending.0 {
            let notice = SpendingNotice::Settings(problem.clone());
            let occasion = format!("settings {problem:?}");
            inner.ledger.voices.say(self.by.chat(), &occasion, &notice);
        }
    }

    /// Tells the person, once each, what the sums say.
    pub(super) fn say(&self, answer: &Answer, unpriced: Option<SpendingNotice>) {
        let Some(ledger) = self.spending.0.as_ref().map(|inner| &inner.ledger) else {
            return;
        };
        let limits = self.spending.limits(&self.by);
        let chat = self.by.chat();
        // A call that is not written down is always said; what cannot be read
        // matters only to a limit.
        if let Some(trouble) = answer.trouble
            && (limits.any() || trouble != Trouble::Unread)
        {
            let notice = SpendingNotice::Trouble(trouble);
            ledger.voices.say(chat, trouble.as_str(), &notice);
        }
        if !limits.any() {
            return;
        }
        if let Some(notice) = unpriced {
            let occasion = format!("unpriced {notice:?}");
            ledger.voices.say(chat, &occasion, &notice);
        }
        let day = today();
        for near in judge::at(&limits, &answer.totals, Standing::Near) {
            let occasion = format!(
                "near {} {} {}",
                near.kind.as_str(),
                near.limit,
                day.as_str()
            );
            ledger
                .voices
                .say(chat, &occasion, &SpendingNotice::Near(near));
        }
    }
}
