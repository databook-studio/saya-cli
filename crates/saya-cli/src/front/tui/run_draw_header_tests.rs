//! The session header on the composed frame: the database's word names what the
//! launch knows — its dialect, and its table count only once one is known.

use ratatui::Terminal;
use ratatui::backend::TestBackend;

use super::model::Model;
use super::run_draw::{Facts, frame};
use super::view::Database;

fn header_of(model: &Model, facts: &Facts) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).expect("the test backend");
    terminal
        .draw(|area| frame(model, facts, area))
        .expect("the frame is painted");
    format!("{}", terminal.backend())
        .lines()
        .map(|row| row.trim_matches('"').to_owned())
        .find(|row| row.contains("Saya ·"))
        .expect("the empty state's header row")
}

fn connected_to_demo() -> Model {
    Model {
        database: Some(String::from("demo")),
        ..Model::default()
    }
}

#[test]
fn a_known_dialect_is_named_and_an_unknown_count_is_not_a_zero() {
    let facts = Facts {
        workspace: Some(String::from("~/shop")),
        database: Some(Database {
            name: String::from("demo"),
            dialect: String::from("sqlite"),
            tables: None,
        }),
        ..Facts::default()
    };
    let header = header_of(&connected_to_demo(), &facts);
    assert!(header.contains("demo (sqlite)"), "{header}");
    assert!(!header.contains("0 tables"), "{header}");
    assert!(!header.contains("(,"), "{header}");
}

#[test]
fn a_known_count_follows_the_dialect() {
    let facts = Facts {
        workspace: Some(String::from("~/shop")),
        database: Some(Database {
            name: String::from("demo"),
            dialect: String::from("sqlite"),
            tables: Some(12),
        }),
        ..Facts::default()
    };
    let header = header_of(&connected_to_demo(), &facts);
    assert!(header.contains("demo (sqlite, 12 tables)"), "{header}");
}

#[test]
fn a_database_with_no_launch_facts_is_named_alone() {
    let facts = Facts {
        workspace: Some(String::from("~/shop")),
        ..Facts::default()
    };
    let header = header_of(&connected_to_demo(), &facts);
    assert!(header.trim_end().ends_with("demo"), "{header}");
    assert!(!header.contains('('), "{header}");
}
