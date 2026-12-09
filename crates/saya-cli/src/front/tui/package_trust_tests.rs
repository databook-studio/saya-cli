//! The package trust card: a project lock names a package the user has not
//! trusted; the surface asks once, `y` fetches and trusts the pinned commit,
//! `n` leaves it unloaded. Nothing runs and nothing is granted either way.

use std::sync::{Arc, Mutex, PoisonError};

use ratatui::crossterm::event::KeyCode;
use tokio::sync::mpsc;

use super::model::Model;
use super::msg::{Cmd, Msg};
use super::run::{FRAME, Runtime};
use super::run_cmd;
use super::run_draw::Facts;
use super::run_fixture::{FakeScreen, Recorded, key};
use super::run_fixture_port::{Call, FakeClock, FakePort};
use super::update::update;
use super::view::package_trust;
use crate::front::tui::theme::Charset;
use crate::plugins::packages::lock::Entry;
use crate::plugins::packages::registry::Pending;

fn entry(name: &str) -> Pending {
    Pending {
        entry: raw(name),
        project: "/projects/a".into(),
    }
}

fn raw(name: &str) -> Entry {
    Entry {
        name: name.into(),
        url: "https://example.com/team/prompts.git".into(),
        reference: None,
        commit: "0123456789abcdef0123456789abcdef01234567".into(),
        digest: "a".repeat(64),
    }
}

fn last(recorded: &Arc<Mutex<Recorded>>) -> String {
    recorded
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .last_frame()
        .to_owned()
}

#[test]
fn the_card_names_the_package_url_and_short_commit_and_the_two_keys() {
    let text: String =
        package_trust::rows(&raw("team-prompts"), 80, package_trust::ROWS, Charset::Utf8)
            .iter()
            .map(|row| row.text())
            .collect::<Vec<_>>()
            .join("\n");
    for needle in [
        "team-prompts",
        "https://example.com/team/prompts.git",
        "0123456",
        "[y]",
        "[n]",
        "grants nothing",
    ] {
        assert!(text.contains(needle), "{needle} in {text}");
    }
    assert!(
        !text.contains("0123456789abcdef"),
        "the commit is shortened"
    );
}

#[test]
fn the_card_is_exactly_its_height_and_never_wider_than_its_width() {
    for (width, height) in [(80, 8), (40, 8), (20, 8), (12, 8), (80, 3), (80, 1)] {
        let rows = package_trust::rows(&raw("a"), width, height, Charset::Ascii);
        assert_eq!(rows.len(), height, "{width}x{height}");
        for row in &rows {
            assert!(
                row.text().chars().count() <= width.max(12),
                "{width}: {:?}",
                row.text()
            );
        }
    }
    assert!(package_trust::rows(&raw("a"), 80, 0, Charset::Utf8).is_empty());
}

#[test]
fn y_states_one_trust_package_command_and_n_states_none() {
    let mut model = Model::default();
    model.open_package_trust(vec![entry("one")]);
    assert!(model.overlay_open());
    let cmds = update(&mut model, key(KeyCode::Char('y')));
    assert_eq!(cmds, vec![Cmd::TrustPackage(entry("one"))]);
    assert!(!model.overlay_open());
    let port = FakePort::new();
    for cmd in cmds {
        run_cmd::perform(&port, cmd);
    }
    assert_eq!(port.calls(), vec![Call::TrustPackage(entry("one"))]);

    for decline in [KeyCode::Char('n'), KeyCode::Esc] {
        let mut model = Model::default();
        model.open_package_trust(vec![entry("one")]);
        assert!(update(&mut model, key(decline)).is_empty());
        assert!(!model.overlay_open());
    }
}

#[test]
fn other_keys_leave_the_card_open() {
    let mut model = Model::default();
    model.open_package_trust(vec![entry("one")]);
    assert!(update(&mut model, key(KeyCode::Char('x'))).is_empty());
    assert!(model.overlay_open());
}

#[test]
fn several_pending_packages_are_asked_one_after_another() {
    let mut model = Model::default();
    model.open_package_trust(vec![entry("one"), entry("two")]);
    assert!(update(&mut model, key(KeyCode::Char('n'))).is_empty());
    assert!(model.overlay_open(), "the second card opens");
    let cmds = update(&mut model, key(KeyCode::Char('y')));
    assert_eq!(cmds, vec![Cmd::TrustPackage(entry("two"))]);
    assert!(!model.overlay_open());
}

#[test]
fn no_pending_package_opens_nothing() {
    let mut model = Model::default();
    model.open_package_trust(Vec::new());
    assert!(!model.overlay_open());
}

#[tokio::test]
async fn the_runtime_opens_the_card_and_y_reaches_the_port() {
    let (sender, queue) = mpsc::unbounded_channel();
    let screen = FakeScreen::new(100, 30);
    let recorded = screen.recorded();
    let clock = FakeClock::new();
    let port = Arc::new(FakePort::new());
    let mut runtime = Runtime::new(
        Model::default(),
        queue,
        screen,
        clock.clone(),
        Arc::clone(&port),
    )
    .with_facts(Facts {
        packages: vec![entry("team-prompts")],
        ..Facts::default()
    });
    sender
        .send(Msg::Resize {
            width: 100,
            height: 30,
        })
        .expect("the loop reads");
    clock.advance(FRAME);
    runtime.step().await.expect("one turn");
    let painted = last(&recorded);
    assert!(
        painted.contains("team-prompts") && painted.contains("[y]"),
        "{painted}"
    );
    sender
        .send(key(KeyCode::Char('y')))
        .expect("the loop reads");
    clock.advance(FRAME);
    runtime.step().await.expect("one turn");
    assert_eq!(
        port.calls(),
        vec![Call::TrustPackage(entry("team-prompts"))]
    );
}

#[tokio::test]
async fn an_untrusted_workspace_asks_its_own_question_first_and_no_package_card() {
    let (sender, queue) = mpsc::unbounded_channel();
    let screen = FakeScreen::new(100, 30);
    let recorded = screen.recorded();
    let clock = FakeClock::new();
    let port = Arc::new(FakePort::new());
    let mut runtime = Runtime::new(Model::default(), queue, screen, clock.clone(), port)
        .with_facts(Facts {
            untrusted: true,
            packages: vec![entry("team-prompts")],
            ..Facts::default()
        });
    sender
        .send(Msg::Resize {
            width: 100,
            height: 30,
        })
        .expect("the loop reads");
    clock.advance(FRAME);
    runtime.step().await.expect("one turn");
    let painted = last(&recorded);
    assert!(
        painted.contains("trust this folder?") && !painted.contains("team-prompts"),
        "{painted}"
    );
}
