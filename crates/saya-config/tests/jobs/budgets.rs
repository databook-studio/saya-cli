use super::*;

/// The four `[jobs]` ceilings are refused with the line to write instead: the
/// live `[limits.job]` ceiling, or, where a job has no equivalent, a statement
/// that the key is ignored. `[limits.run]` is ignored since 0.5.6 and is never
/// offered as a replacement.
#[test]
fn the_jobs_ceiling_keys_name_their_live_limits_job_replacement() {
    for (key, expected) in [
        (
            "wall_clock_seconds",
            "write limits.job.elapsed_seconds instead",
        ),
        ("turns", "write limits.job.logical_requests instead"),
        ("tool_calls", "write limits.job.tool_calls instead"),
        ("tokens_per_endpoint", "is ignored"),
    ] {
        let toml = if key == "tokens_per_endpoint" {
            format!("[jobs.{key}]\nollama = 1000\n")
        } else {
            format!("[jobs]\n{key} = 5\n")
        };
        let error = ConfigFile::from_toml(&toml).expect_err("a retired key is refused");
        let message = error.to_string();
        assert!(message.contains(expected), "{key}: {message}");
        assert!(!message.contains("limits.run"), "{key}: {message}");
    }
}

/// A ceiling written under `[job]` is refused naming the live replacement too,
/// and `fetch` there says the table is ignored with `saya start --fetch`.
#[test]
fn the_job_table_misplaced_keys_name_live_replacements() {
    for (key, expected) in [
        ("wall_clock_seconds", "limits.job.elapsed_seconds"),
        ("turns", "limits.job.logical_requests"),
        ("tool_calls", "limits.job.tool_calls"),
        ("tokens_per_endpoint", "ignored"),
        ("fetch", "saya start --fetch"),
    ] {
        let toml = if matches!(key, "tokens_per_endpoint" | "fetch") {
            format!("[job.{key}]\nollama = 1000\n")
        } else {
            format!("[job]\n{key} = 5\n")
        };
        let error = ConfigFile::from_toml(&toml).expect_err("a misplaced key is refused");
        let message = error.to_string();
        assert!(message.contains(expected), "{key}: {message}");
        assert!(!message.contains("limits.run"), "{key}: {message}");
        assert!(
            !message.contains("[jobs.fetch] instead"),
            "{key}: {message}"
        );
    }
}

/// `[jobs.fetch]` did not move: it is a download budget with concrete
/// defaults, not a run ceiling, so it keeps its section and its keys.
#[test]
fn jobs_fetch_is_not_retired_and_still_parses_where_it_is() {
    let config = ConfigFile::from_toml("[jobs.fetch]\nmax_file_bytes = 1024\n")
        .expect("[jobs.fetch] must still parse");
    assert_eq!(
        config.jobs.fetch.and_then(|fetch| fetch.max_file_bytes),
        Some(1024)
    );
}

/// `ConfigFile` is `deny_unknown_fields`, so an unknown key inside `[jobs]`
/// fails at parse time with the offending key named — a typo can never
/// silently fall back to a default.
#[test]
fn jobs_unknown_keys_are_rejected_naming_the_key() {
    let error = ConfigFile::from_toml("[jobs]\nfrobnicate = 1\n")
        .expect_err("an unknown [jobs] key must be rejected");
    let display = format!("{error}");
    assert!(
        display.contains("frobnicate"),
        "the parse error must name the unknown key, not just the section: {display}"
    );
}
