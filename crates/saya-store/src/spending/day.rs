/// A calendar day as the record keys it (`2026-12-26`): the day the
/// computer's own calendar showed when the call ended.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpendingDay(String);

impl SpendingDay {
    /// The day of these calendar numbers. A year the four digits cannot hold is
    /// clamped, so days always sort as text.
    pub fn new(year: i32, month: u32, day: u32) -> Self {
        let (year, month, day) = (year.clamp(0, 9999), month.clamp(1, 12), day.clamp(1, 31));
        Self(format!("{year:04}-{month:02}-{day:02}"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `2026-12`.
    pub fn month(&self) -> &str {
        &self.0[..7]
    }

    pub(super) fn month_first(&self) -> String {
        format!("{}-01", self.month())
    }

    pub(super) fn month_last(&self) -> String {
        format!("{}-31", self.month())
    }
}
