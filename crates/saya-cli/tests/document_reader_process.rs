//! The reader as it really runs: the built program, as `saya document-text`.

use std::io::Write as _;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn run(arguments: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_saya"))
        .args(arguments)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program starts");
    // It may refuse before it has read everything.
    let _ = child.stdin.take().expect("a pipe").write_all(input);
    child.wait_with_output().expect("the program ends")
}

fn reader(arguments: &[&str], input: &[u8]) -> serde_json::Value {
    let out = run(arguments, input);
    assert!(out.status.success(), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    serde_json::from_slice(&out.stdout).expect("JSON")
}

#[test]
fn it_refuses_what_is_not_a_document() {
    assert_eq!(reader(&["document-text"], b"hello")["refused"], "otherKind");
}

/// Its own limits, asked of the running program: no environment, and on Unix
/// no way to open a file or a socket or to start a process.
#[test]
fn it_runs_with_nothing_to_reach() {
    let reach = reader(&["document-text", "--limits"], b"");
    #[cfg(unix)]
    {
        // Nothing of ours. macOS adds one of its own as a process starts.
        let seen = reach["environment"].as_array().expect("names");
        assert!(
            seen.iter().all(|name| name == "__CF_USER_TEXT_ENCODING"),
            "{seen:?}"
        );
        assert_eq!(reach["opensFiles"], false);
        assert_eq!(reach["opensSockets"], false);
        // The limit on processes does not hold for root.
        // SAFETY: a plain system call with no argument.
        if unsafe { libc::geteuid() } != 0 {
            assert_eq!(reach["startsProcesses"], false);
            #[cfg(target_os = "linux")]
            assert_eq!(reach["startsThreads"], false);
        }
    }
    #[cfg(not(unix))]
    assert!(reach["opensFiles"].is_boolean());
}

#[test]
fn the_program_reads_a_document() {
    let bytes = include_bytes!("../src/documents/reader/pdf/corpus/h01-plain.pdf");
    let truth = include_str!("../src/documents/reader/pdf/corpus/h01-plain.txt");
    let answer = reader(&["document-text"], bytes);
    let pages = answer["read"]["pages"].as_array().expect("pages");
    let text: Vec<&str> = pages.iter().filter_map(serde_json::Value::as_str).collect();
    let words = |text: &str| {
        text.split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(words(&text.join("\n")), words(truth));
    assert_eq!(answer["read"]["notes"], serde_json::json!([]));
}

/// Nested far past the reader's own stack: it may end, and it says nothing of
/// the file as it does.
#[test]
fn a_document_nested_without_end_ends_the_reader_quietly() {
    let deep = 100_000;
    let nested = format!("{}{} TJ", "[".repeat(deep), "]".repeat(deep));
    let mut file = b"%PDF-1.4\n1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n\
        2 0 obj\n<</Type/Pages/Kids[3 0 R]/Count 1>>\nendobj\n\
        3 0 obj\n<</Type/Page/Parent 2 0 R/Contents 4 0 R>>\nendobj\n"
        .to_vec();
    let length = nested.len();
    file.extend_from_slice(format!("4 0 obj\n<</Length {length}/X ").as_bytes());
    file.extend_from_slice(format!("{}{}", "[".repeat(deep), "]".repeat(deep)).as_bytes());
    file.extend_from_slice(format!(">>stream\n{nested}\nendstream\nendobj\n").as_bytes());
    file.extend_from_slice(b"trailer\n<</Root 1 0 R>>\n%%EOF\n");
    let started = Instant::now();
    let out = run(&["document-text"], &file);
    assert!(started.elapsed() < Duration::from_secs(20));
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!said.contains("[[["), "{said}");
}
