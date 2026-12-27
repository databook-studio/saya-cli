/// The limits in force for one payer, in micro-USD. `None` is no limit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Limits {
    pub(super) chat: Option<u64>,
    pub(super) day: Option<u64>,
    pub(super) month: Option<u64>,
}

impl Limits {
    pub(super) fn any(&self) -> bool {
        self.chat.is_some() || self.day.is_some() || self.month.is_some()
    }
}
