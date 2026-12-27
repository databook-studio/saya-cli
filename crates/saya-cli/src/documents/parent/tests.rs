//! A reader that hangs, floods, grows, dies or talks nonsense, played by
//! `/bin/sh`.

use std::time::{Duration, Instant};

use super::{Reader, Stop};
use crate::documents::Refusal;

fn shell(script: &str) -> Reader {
    Reader {
        program: "/bin/sh".into(),
        arguments: vec!["-c".into(), script.into()],
        time: Duration::from_secs(5),
        answer_bytes: 64 * 1024,
        memory_bytes: 128 * 1024 * 1024,
    }
}

fn read(reader: &Reader) -> Result<Vec<String>, Refusal> {
    reader
        .read(b"%PDF-".to_vec(), &Stop::default())
        .map(|document| document.pages)
}

/// The words of an answer that read `pages`.
fn answer(pages: &str) -> String {
    format!(r#"{{"read":{{"pages":[{pages}],"notes":[]}}}}"#)
}

#[test]
fn an_answer_is_taken() {
    let reader = shell(&format!("echo '{}'", answer(r#""one","two""#)));
    assert_eq!(read(&reader).unwrap(), ["one", "two"]);
}

#[test]
fn a_refusal_is_passed_on() {
    let reader = shell(r#"echo '{"refused":"password"}'"#);
    assert_eq!(read(&reader), Err(Refusal::Password));
}

#[test]
fn a_reader_that_hangs_is_killed_at_the_deadline() {
    let mut reader = shell("exec sleep 30");
    reader.time = Duration::from_millis(300);
    let started = Instant::now();
    assert_eq!(read(&reader), Err(Refusal::Slow));
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_reader_that_floods_is_cut_off() {
    let started = Instant::now();
    assert_eq!(read(&shell("exec yes")), Err(Refusal::TooMuchText));
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_reader_that_dies_or_talks_nonsense_is_a_broken_file() {
    for script in ["kill -ABRT $$", "exit 3", "echo nonsense", "true"] {
        assert_eq!(read(&shell(script)), Err(Refusal::Broken), "{script}");
    }
}

/// The parent does not believe the child about its own bounds.
#[test]
fn more_pages_than_the_limit_from_the_child_are_refused() {
    let pages = vec!["\"a\""; crate::documents::limits::MAX_PAGES + 1].join(",");
    let reader = shell(&format!("echo '{}'", answer(&pages)));
    assert_eq!(read(&reader), Err(Refusal::TooMuchText));
}

#[test]
fn a_reader_that_never_reads_its_input_does_not_block_us() {
    let mut reader = shell("exec sleep 30");
    reader.time = Duration::from_millis(300);
    let started = Instant::now();
    assert_eq!(
        reader.read(vec![0; 8 << 20], &Stop::default()),
        Err(Refusal::Slow)
    );
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn the_reader_starts_with_no_environment_of_ours() {
    let reader = shell(&format!(
        r#"if [ -z "$HOME$USER$CARGO_HOME$SSH_AUTH_SOCK" ]; then echo '{}'; fi"#,
        answer(r#""clean""#)
    ));
    assert_eq!(read(&reader).unwrap(), ["clean"]);
}

#[cfg(target_os = "macos")]
#[test]
fn a_reader_that_grows_past_its_memory_is_killed() {
    let mut reader = shell(r#"exec /usr/bin/perl -e '$x = "a" x (400 << 20); sleep 30'"#);
    reader.memory_bytes = 64 * 1024 * 1024;
    let started = Instant::now();
    assert_eq!(read(&reader), Err(Refusal::Swells));
    assert!(started.elapsed() < Duration::from_secs(4));
}

/// The sandbox the reader runs under, checked by trying.
#[cfg(target_os = "macos")]
#[test]
fn the_reader_can_write_no_file() {
    let target = std::env::temp_dir().join(format!("saya-pdf-{}", std::process::id()));
    let script = format!(
        "echo x > '{}' 2>/dev/null; echo '{}'",
        target.display(),
        answer(r#""x""#)
    );
    assert_eq!(read(&shell(&script)).unwrap(), ["x"]);
    assert!(!target.exists());
}

/// Starting a process is refused, which ends this shell before it answers.
#[cfg(target_os = "macos")]
#[test]
fn the_reader_can_start_no_process() {
    let script = format!("/bin/ls >/dev/null 2>&1; echo '{}'", answer(r#""x""#));
    assert_eq!(read(&shell(&script)), Err(Refusal::Broken));
}

#[test]
fn a_read_that_is_stopped_ends_at_once() {
    let reader = shell("exec sleep 30");
    let stop = Stop::default();
    let asked = stop.clone();
    let started = Instant::now();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        asked.now();
    });
    assert_eq!(reader.read(Vec::new(), &stop), Err(Refusal::Stopped));
    assert!(started.elapsed() < Duration::from_secs(4));
}

/// A note names a page there is, and there are only so many.
#[test]
fn notes_that_make_no_sense_are_refused() {
    let one = r#"{"page":9,"loss":"picture"}"#;
    let many = vec![r#"{"page":1,"loss":{"letters":2}}"#; 3_000].join(",");
    for notes in [one, many.as_str()] {
        let mut reader = shell(&format!(
            r#"echo '{{"read":{{"pages":["a"],"notes":[{notes}]}}}}'"#
        ));
        reader.answer_bytes = 1024 * 1024;
        assert_eq!(read(&reader), Err(Refusal::Broken));
    }
}

/// Several at once each keep to their own bounds and end.
#[test]
fn several_readers_at_once_all_end() {
    let threads: Vec<_> = (0..4)
        .map(|_| {
            std::thread::spawn(|| {
                let mut reader = shell("exec sleep 30");
                reader.time = Duration::from_millis(300);
                read(&reader)
            })
        })
        .collect();
    for thread in threads {
        assert_eq!(thread.join().unwrap(), Err(Refusal::Slow));
    }
}
