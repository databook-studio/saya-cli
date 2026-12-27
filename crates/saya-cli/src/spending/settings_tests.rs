//! What of `spending.toml` is in force while the file is broken, or not all of
//! it is known.

use std::path::PathBuf;

use super::*;
use crate::spending::test_support::scratch;

fn file(label: &str, text: &str) -> PathBuf {
    let path = scratch(label).join("spending.toml");
    std::fs::write(&path, text).unwrap();
    path
}

fn day(settings: &Settings) -> Option<u64> {
    settings.stated.day_cost_micros
}

#[test]
fn a_file_that_breaks_keeps_its_last_limits_for_every_chat_and_says_so() {
    let path = file("breaks", "[limits]\nday_cost_usd = 5\n");
    assert_eq!(read(&path).problem, None);
    for broken in ["[limits\n", "[limits]\nday_cost_usd = 0\n"] {
        std::fs::write(&path, broken).unwrap();
        let settings = read(&path);
        assert_eq!(day(&settings), Some(5_000_000), "{broken}");
        let problem = settings.problem.unwrap();
        assert!(matches!(
            &problem,
            SettingsProblem::Unread { held: true, .. }
        ));
        assert!(!problem.blocks());
    }
    std::fs::write(&path, "[limits]\nday_cost_usd = 6\n").unwrap();
    let settings = read(&path);
    assert_eq!((day(&settings), settings.problem), (Some(6_000_000), None));
    // Taking the file away takes its limits away.
    std::fs::remove_file(&path).unwrap();
    let settings = read(&path);
    assert_eq!((day(&settings), settings.problem), (None, None));
}

#[test]
fn a_file_that_was_never_readable_is_not_taken_for_no_limit() {
    let path = file("never", "day_cost_usd = \n");
    assert!(read(&path).problem.unwrap().blocks());
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(
        read(&path).problem.unwrap().blocks(),
        "a folder in its place"
    );
    std::fs::remove_dir(&path).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("nowhere", &path).unwrap();
        assert!(read(&path).problem.unwrap().blocks(), "a link to nothing");
        std::fs::remove_file(&path).unwrap();
    }
    assert_eq!(read(&path).problem, None);
}

#[test]
fn a_setting_of_a_later_version_is_named_and_the_others_hold() {
    let path = file("later", "[limits]\nday_cost_usd = 5\nweek_cost_usd = 9\n");
    let settings = read(&path);
    assert_eq!(day(&settings), Some(5_000_000));
    let unknown = SettingsProblem::Unknown(vec!["limits.week_cost_usd".into()]);
    assert_eq!(settings.problem, Some(unknown));
}
