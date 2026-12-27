use super::*;
use crate::spending::report::LimitReport;
use saya_store::{SpendingSum, UnpricedModel};

fn near(kind: LimitKind) -> Against {
    Against {
        kind,
        limit: 5_000_000,
        spent: 4_213_456,
        estimated: true,
    }
}

#[test]
fn an_amount_is_in_cents_unless_it_is_less_than_one() {
    assert_eq!(money(0), "$0");
    assert_eq!(money(1_234), "$0.001234");
    assert_eq!(money(500_000), "$0.50");
    assert_eq!(money(4_996_000), "$5.00");
    assert!(money(u64::MAX - 5_000).starts_with('$'));
}

#[test]
fn a_stop_names_its_limit_and_how_to_raise_it() {
    let said = reached(&near(LimitKind::Day));
    assert_eq!(
        said,
        "The spending limit for today ($5.00) is reached: $4.21 spent, partly an estimate; raise \
         it with `/usage --day <usd>` or `day_cost_usd` in `spending.toml`"
    );
    for kind in LimitKind::ALL {
        let plain = reached_plainly(kind, 1, 2);
        assert!(
            !plain.contains('`') && !plain.contains("limits."),
            "{plain}"
        );
    }
}

#[test]
fn a_model_name_cannot_carry_control_characters_into_a_line() {
    let said = notice(&SpendingNotice::Unpriced {
        provider: "p".into(),
        model: "a\u{1b}[31mb\nc".into(),
        reported: true,
    });
    assert!(!said.contains('\u{1b}') && !said.contains('\n'), "{said}");
}

#[test]
fn the_panel_states_the_three_sums_the_limits_and_what_they_leave_out() {
    let day = SpendingSum {
        calls: 5,
        unknown_calls: 2,
        reported_micros: 1_000_000,
        estimated_micros: 500_000,
    };
    let report = SpendingReport {
        settings: None,
        date: "2026-12-26".into(),
        today: day,
        month: day,
        chat: Some(SpendingSum::default()),
        limits: vec![LimitReport {
            kind: LimitKind::Day,
            limit: 1_500_000,
            spent: 1_500_000,
            standing: Standing::Reached,
        }],
        unpriced: vec![UnpricedModel {
            provider: "p".into(),
            model: "new-model".into(),
            calls: 2,
        }],
        trouble: Some(Trouble::Unsaved),
    };
    let panel = panel(&report);
    for line in [
        "  This chat: $0, no limit",
        "  Today: $1.50 ($0.50 estimated) of $1.50 — reached, no further request starts — not \
         counting 2 calls whose cost is not known",
        "  This month: $1.50 ($0.50 estimated), no limit",
        "  No known price: new-model",
        "  Note: what model calls cost could not be saved",
        "--day <usd|off>",
    ] {
        assert!(panel.contains(line), "missing {line:?} in\n{panel}");
    }
}
