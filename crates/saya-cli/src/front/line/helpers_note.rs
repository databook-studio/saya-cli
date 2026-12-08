//! What the line surface says about background helpers when a turn is stopped:
//! the turn ended, the helpers did not, and `/work` lists them.

/// The line after a cancelled turn when `running` background helpers still
/// work, or nothing when none does.
pub(super) fn still_running(running: usize) -> Option<String> {
    (running > 0).then(|| {
        format!(
            "turn stopped \u{2014} {running} background {} still running (/work)",
            if running == 1 { "helper" } else { "helpers" }
        )
    })
}

#[cfg(test)]
mod tests {
    use super::still_running;

    #[test]
    fn it_names_how_many_still_run_and_the_command_that_lists_them() {
        assert_eq!(still_running(0), None);
        assert_eq!(
            still_running(1).as_deref(),
            Some("turn stopped \u{2014} 1 background helper still running (/work)")
        );
        assert_eq!(
            still_running(3).as_deref(),
            Some("turn stopped \u{2014} 3 background helpers still running (/work)")
        );
    }
}
