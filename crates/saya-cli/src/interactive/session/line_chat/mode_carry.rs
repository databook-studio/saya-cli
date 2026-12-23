// The mode a session has stated, carried across its runs (`line.rs`).
//
// A mode stated mid-session lives only in the run's cell, and composing the run
// that replaces it states the launch's consent over it. So the value in force
// is noted before a replacement is composed (a compaction, `/clear`, a model
// change) and stated again on the run that results. A session in `plan` states
// read-only on its first run.

/// The mode of the session's first run, stated read-only where the session
/// opens in `plan`.
fn first_mode(parts: &LineSession, run: &Run) -> ApprovalPolicy {
    let cell = run.mode_cell();
    if parts.plan
        && let Some(posture) =
            crate::interactive::session::permissions::mode::stated_posture(None, cell.get())
    {
        // Only a frozen cell refuses, and no session composes one.
        let _ = cell.set(posture);
        cell.set_planning(true);
    }
    cell.get()
}

impl Line {
    /// Notes the mode in force, before the run that replaces this one states
    /// its own.
    fn note_mode(&mut self) {
        if let Some(cell) = self.run.as_ref().map(Run::mode_cell) {
            self.stated = cell.get();
            self.planning = cell.planning();
        }
    }

    /// States the noted mode on the run that has just replaced the last.
    fn carry_mode(&mut self) {
        if let Some(cell) = self.run.as_ref().map(Run::mode_cell) {
            let _ = cell.set(self.stated);
            cell.set_planning(self.planning);
        }
    }
}
