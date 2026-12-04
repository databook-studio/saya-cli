//! The one line the section adds when several connections are open: name the
//! connection in every database tool call, and ask when the question does not
//! say which. With one connection the section is unchanged.

use saya_config::MemoryMode;
use saya_types::SqlDialect;

use super::section_tests::{DummyConnector, section};
use crate::connection::{ConnectionEntry, ConnectionRegistry};

/// The line the section states with more than one connection.
const LINE: &str = "Several databases are connected: name the connection in every database tool \
                    call, and ask the user which one when the question does not say.";

/// A registry of SQLite connections, the first being the primary.
fn registry_of(names: &[&str]) -> ConnectionRegistry {
    let mut registry = ConnectionRegistry::new(names[0]);
    for name in names {
        let dialect = SqlDialect::Sqlite;
        registry.insert(
            *name,
            ConnectionEntry {
                connector: Box::new(DummyConnector { dialect }),
                dialect,
                profile_id: None,
            },
        );
    }
    registry
}

#[test]
fn two_connections_state_the_line_once() {
    let text = section(&registry_of(&["a", "b"]), MemoryMode::Off);
    assert_eq!(text.matches(LINE).count(), 1, "the line rides once: {text}");
    assert!(LINE.len() <= 200, "the line is {} bytes", LINE.len());
}

#[test]
fn the_line_is_one_line_directly_after_the_fact_lines() {
    let two = section(&registry_of(&["a", "b"]), MemoryMode::Off);
    let facts = "- Database `a` (sqlite).\n- Database `b` (sqlite).";
    assert!(
        two.contains(&format!("{facts}\n{LINE}\n\n")),
        "one added line follows the fact lines: {two}"
    );
    assert_eq!(LINE.lines().count(), 1);
}

#[test]
fn one_connection_states_no_line() {
    let text = section(&registry_of(&["a"]), MemoryMode::Assisted);
    assert!(!text.contains("name the connection"), "{text}");
}
