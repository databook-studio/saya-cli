//! What a sum means against the limits: the one comparison every surface's
//! stop and warning come from.

use saya_store::{SpendingSum, SpendingTotals};

use super::limits::Limits;

/// The share of a limit, in percent, from which the person is told.
pub(crate) const NEAR_PERCENT: u64 = 80;

/// Which limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LimitKind {
    Chat,
    Day,
    Month,
}

impl LimitKind {
    pub(crate) const ALL: [Self; 3] = [Self::Chat, Self::Day, Self::Month];

    /// The word a host reads.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Day => "day",
            Self::Month => "month",
        }
    }

    /// The configuration key that holds it.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Chat => "limits.session_cost_usd",
            Self::Day => "limits.day_cost_usd",
            Self::Month => "limits.month_cost_usd",
        }
    }

    pub(crate) fn of_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }

    pub(super) fn limit(self, limits: &Limits) -> Option<u64> {
        match self {
            Self::Chat => limits.chat,
            Self::Day => limits.day,
            Self::Month => limits.month,
        }
    }

    pub(super) fn sum(self, totals: &SpendingTotals) -> &SpendingSum {
        match self {
            Self::Chat => &totals.chat,
            Self::Day => &totals.day,
            Self::Month => &totals.month,
        }
    }
}

/// How far a sum is into a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    Below,
    Near,
    Reached,
}

pub(super) fn standing(spent: u64, limit: u64) -> Standing {
    // In 128 bits: neither side can wrap.
    let share = u128::from(spent) * 100;
    if spent >= limit {
        Standing::Reached
    } else if share >= u128::from(limit) * u128::from(NEAR_PERCENT) {
        Standing::Near
    } else {
        Standing::Below
    }
}

/// One limit and what was spent against it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Against {
    pub(crate) kind: LimitKind,
    pub(crate) limit: u64,
    pub(crate) spent: u64,
    /// Whether some of `spent` is an estimate.
    pub(crate) estimated: bool,
}

/// The limits at `wanted`, the chat's first.
pub(super) fn at(limits: &Limits, totals: &SpendingTotals, wanted: Standing) -> Vec<Against> {
    LimitKind::ALL
        .into_iter()
        .filter_map(|kind| {
            let (limit, sum) = (kind.limit(limits)?, kind.sum(totals));
            (standing(sum.micros(), limit) == wanted).then_some(Against {
                kind,
                limit,
                spent: sum.micros(),
                estimated: sum.estimated_micros > 0,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_warns_at_eighty_percent_and_stops_when_it_is_used_up() {
        assert_eq!(standing(0, 1_000_000), Standing::Below);
        assert_eq!(standing(799_999, 1_000_000), Standing::Below);
        assert_eq!(standing(800_000, 1_000_000), Standing::Near);
        assert_eq!(standing(999_999, 1_000_000), Standing::Near);
        assert_eq!(standing(1_000_000, 1_000_000), Standing::Reached);
        assert_eq!(standing(u64::MAX, u64::MAX - 1), Standing::Reached);
        assert_eq!(standing(u64::MAX - 1, u64::MAX), Standing::Near);
    }

    #[test]
    fn each_limit_is_compared_with_its_own_sum() {
        let sum = |reported, estimated| SpendingSum {
            reported_micros: reported,
            estimated_micros: estimated,
            ..SpendingSum::default()
        };
        let totals = SpendingTotals {
            chat: sum(1, 0),
            day: sum(50, 50),
            month: sum(100, 750),
        };
        let limits = Limits {
            chat: Some(100),
            day: Some(100),
            month: Some(1_000),
        };
        let reached = at(&limits, &totals, Standing::Reached);
        assert_eq!(reached.len(), 1);
        assert_eq!(reached[0].kind, LimitKind::Day);
        assert!(reached[0].estimated);
        let near = at(&limits, &totals, Standing::Near);
        assert_eq!(near[0].kind, LimitKind::Month);
        assert!(at(&Limits::default(), &totals, Standing::Reached).is_empty());
    }
}
