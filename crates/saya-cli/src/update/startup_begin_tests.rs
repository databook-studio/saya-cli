use super::{
    install_kind::InstallKind,
    startup::{Cache, Startup, allowed, begin},
    support::{archives::*, server::FakeRelease, temp_dir},
};
use std::path::PathBuf;

fn startup(server: &FakeRelease, cache_file: PathBuf, now: u64) -> Startup {
    Startup {
        cache_file,
        now,
        current: "0.5.2".to_owned(),
        base: server.url(),
        triple: host_triple(),
        kind: InstallKind::Standalone,
    }
}

fn cache_of(path: &std::path::Path) -> Cache {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn the_first_start_checks_in_the_background_and_announces_on_the_next() {
    let dir = temp_dir("begin");
    let file = dir.path().join("update-check.json");
    let server = FakeRelease::start(release_files("0.9.9", b"BIN", false));

    let first = begin(startup(&server, file.clone(), 1000));
    assert_eq!(
        first.line, None,
        "the first start has nothing: it never waits for the network"
    );
    first.refresh.expect("a refresh").join().unwrap();
    assert_eq!(cache_of(&file).latest.as_deref(), Some("0.9.9"));
    assert_eq!(cache_of(&file).checked_at, 1000);

    let second = begin(startup(&server, file.clone(), 2000));
    assert!(
        second.refresh.is_none(),
        "a check within 24 h is not repeated"
    );
    let line = second.line.clone().expect("a line");
    assert!(
        line.contains("0.9.9") && line.contains("saya update"),
        "{line}"
    );
    assert_eq!(line.lines().count(), 1);
    assert_eq!(
        cache_of(&file).notified,
        None,
        "not announced until handed to a surface"
    );
    second.acknowledge();
    assert_eq!(cache_of(&file).notified.as_deref(), Some("0.9.9"));
    assert_eq!(
        server.hits(),
        vec!["/SHA256SUMS".to_owned()],
        "exactly one request in total"
    );

    assert_eq!(
        begin(startup(&server, file, 3000)).line,
        None,
        "the line is shown once"
    );
}

#[test]
fn a_line_that_never_reached_a_surface_is_offered_again() {
    let dir = temp_dir("begin-unacked");
    let file = dir.path().join("update-check.json");
    let server = FakeRelease::start(release_files("0.9.9", b"BIN", false));
    begin(startup(&server, file.clone(), 1000))
        .refresh
        .unwrap()
        .join()
        .unwrap();
    assert!(begin(startup(&server, file.clone(), 2000)).line.is_some());
    assert!(
        begin(startup(&server, file, 3000)).line.is_some(),
        "no acknowledgement, no loss"
    );
}

#[test]
fn a_refresh_after_an_acknowledged_line_keeps_it_acknowledged() {
    let dir = temp_dir("begin-merge");
    let file = dir.path().join("update-check.json");
    let server = FakeRelease::start(release_files("0.9.9", b"BIN", false));
    begin(startup(&server, file.clone(), 1000))
        .refresh
        .unwrap()
        .join()
        .unwrap();
    let day_later = begin(startup(&server, file.clone(), 1000 + 86_400));
    day_later.acknowledge();
    day_later.refresh.expect("due").join().unwrap();
    assert_eq!(begin(startup(&server, file, 1000 + 86_500)).line, None);
}

#[test]
fn a_day_later_the_check_runs_again() {
    let dir = temp_dir("begin-day");
    let file = dir.path().join("update-check.json");
    let server = FakeRelease::start(release_files("0.9.9", b"BIN", false));
    begin(startup(&server, file.clone(), 1000))
        .refresh
        .unwrap()
        .join()
        .unwrap();
    begin(startup(&server, file, 1000 + 86_400))
        .refresh
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(server.hits().len(), 2);
}

#[test]
fn an_unreachable_endpoint_never_blocks_and_is_not_retried_today() {
    let dir = temp_dir("begin-down");
    let file = dir.path().join("update-check.json");
    let server = FakeRelease::start(Default::default());
    begin(startup(&server, file.clone(), 1000))
        .refresh
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(cache_of(&file).latest, None);
    assert!(begin(startup(&server, file, 1500)).refresh.is_none());
    assert_eq!(server.hits().len(), 1);
}

#[test]
fn the_config_key_and_the_environment_variable_each_turn_it_off() {
    assert!(allowed(true, None));
    assert!(!allowed(false, None));
    assert!(!allowed(true, Some("1")));
}
