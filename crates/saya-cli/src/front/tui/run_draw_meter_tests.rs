//! The status row's usage segment as a whole frame paints it, at three widths
//! and in both themes: the segment narrows in its fixed order and the required
//! items stay.

use ratatui::Terminal;
use ratatui::backend::TestBackend;

use super::model::Model;
use super::msg::Msg;
use super::run_draw::{Facts, frame};
use super::theme::Scheme;
use super::update::update;
use super::view::Meters;

fn status_at(width: u16, scheme: Scheme) -> String {
    let facts = Facts {
        model: String::from("deepseek/deepseek-v4.1-flash"),
        scheme,
        ..Facts::default()
    };
    let mut model = Model {
        database: Some(String::from("demo")),
        ..Model::default()
    };
    update(
        &mut model,
        Msg::Meters(Meters {
            input_tokens: Some(29_440),
            window_tokens: Some(128_000),
            session_tokens: Some(41_200),
            estimated_micros: Some(120_000),
            ..Meters::default()
        }),
    );
    let mut terminal = Terminal::new(TestBackend::new(width, 24)).expect("backend");
    terminal
        .draw(|area| frame(&model, &facts, area))
        .expect("frame");
    format!("{}", terminal.backend())
        .lines()
        .map(|row| row.trim_matches('"').to_owned())
        .find(|row| row.contains("? help"))
        .expect("a status row")
}

/// Wide: all three parts. Mid: the token count is gone. Narrow: the whole
/// segment is gone, and the mode, model, database and help key stay.
#[test]
fn the_segment_narrows_at_three_widths_in_both_themes() {
    for scheme in [Scheme::Dark, Scheme::Light] {
        let wide = status_at(100, scheme);
        assert!(wide.contains("41k tok · 23% ctx · ~$0.12"), "{wide:?}");
        let mid = status_at(70, scheme);
        assert!(
            mid.contains("23% ctx · ~$0.12") && !mid.contains("tok"),
            "{mid:?}"
        );
        let narrow = status_at(50, scheme);
        assert!(
            !narrow.contains("ctx") && !narrow.contains('$'),
            "{narrow:?}"
        );
        assert!(narrow.contains("ask │ deepseek-v4.1-flash"), "{narrow:?}");
    }
}
