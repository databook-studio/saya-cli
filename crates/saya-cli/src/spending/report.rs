//! What a surface may show of the record: the sums, the limits, and where they
//! do not work.

use saya_store::{SpendingSum, UnpricedModel};

use super::calendar::today;
use super::judge::{LimitKind, Standing, standing};
use super::notice::Trouble;
use super::settings::SettingsProblem;
use super::{PaidBy, Spending};

pub(crate) type SumReport = SpendingSum;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LimitReport {
    pub(crate) kind: LimitKind,
    pub(crate) limit: u64,
    pub(crate) spent: u64,
    pub(crate) standing: Standing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpendingReport {
    /// The local day the sums are of.
    pub(crate) date: String,
    pub(crate) today: SumReport,
    pub(crate) month: SumReport,
    /// Of the chat that was asked about.
    pub(crate) chat: Option<SumReport>,
    pub(crate) limits: Vec<LimitReport>,
    /// Models used this month whose cost is not known.
    pub(crate) unpriced: Vec<UnpricedModel>,
    pub(crate) trouble: Option<Trouble>,
    /// What is wrong with the file the limits are in.
    pub(crate) settings: Option<SettingsProblem>,
}

impl Spending {
    /// The file and the limits in force, a line each, as `config doctor` lists
    /// them, and what is wrong with the file.
    pub(crate) fn described(&self) -> Vec<String> {
        let Some(inner) = self.0.as_ref() else {
            return Vec::new();
        };
        let (file, policy) = (inner.policy.file(), inner.policy.current());
        let found = match file.exists() {
            true => file.display().to_string(),
            false => "not found".to_owned(),
        };
        let mut lines = vec![format!("spending file: {found}")];
        for (kind, limit) in LimitKind::ALL
            .into_iter()
            .zip([policy.chat, policy.day, policy.month])
        {
            let limit = limit.map_or_else(|| "no limit".to_owned(), super::words::money);
            lines.push(format!("{}: {limit}", kind.key()));
        }
        lines.extend((policy.problem.as_ref()).map(|found| {
            let words = super::words::settings(found);
            format!("warning: {words}")
        }));
        lines
    }

    /// The state of the record and the limits, for `chat` when one is named.
    /// Waits on the disk for a bounded time.
    pub(crate) fn report(&self, chat: Option<&str>) -> Option<SpendingReport> {
        let inner = self.0.as_ref()?;
        let day = today();
        let answer = inner.ledger.read(day.clone(), chat);
        let by = chat.map_or(PaidBy::Nobody, |chat| PaidBy::Chat(chat.to_owned()));
        let mut limits = self.limits(&by);
        if chat.is_none() {
            // Asked about no chat, the report still states what each may cost.
            limits.chat = inner.policy.current().chat;
        }
        let limits = LimitKind::ALL.into_iter().filter_map(|kind| {
            let limit = kind.limit(&limits)?;
            let spent = kind.sum(&answer.totals).micros();
            Some(LimitReport {
                kind,
                limit,
                spent,
                standing: standing(spent, limit),
            })
        });
        Some(SpendingReport {
            date: day.as_str().to_owned(),
            today: answer.totals.day,
            month: answer.totals.month,
            chat: chat.map(|_| answer.totals.chat),
            limits: limits.collect(),
            unpriced: answer.unpriced,
            trouble: answer.trouble,
            settings: inner.policy.current().problem.clone(),
        })
    }
}
