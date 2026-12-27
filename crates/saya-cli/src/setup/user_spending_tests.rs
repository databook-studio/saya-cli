use super::*;
use crate::spending::test_support::scratch;

const FILE: &str = "# mine\n[ai]\nprovider = \"openai\" # keep\nmodel = \"m\"\n\n\
                    [limits]\nsession_cost_usd = 3\n\n[run]\nmax_rows = 5\n";

fn price(input: f64, output: f64) -> Option<ModelPriceFile> {
    Some(ModelPriceFile {
        input_per_mtok: Some(input),
        output_per_mtok: Some(output),
        cached_input_per_mtok: None,
    })
}

/// A home with `files`, after `changes`: its `config.toml` and `spending.toml`.
fn after(files: [&str; 2], changes: &[SpendingChange]) -> [String; 2] {
    let dir = scratch("user-file");
    let paths = ["config.toml", "spending.toml"].map(|name| dir.join(name));
    for (path, text) in paths.iter().zip(files) {
        std::fs::write(path, text).unwrap();
    }
    for change in changes {
        assert_eq!(change.invalid(), None);
        write(&dir, change.clone()).unwrap();
    }
    paths.map(|path| std::fs::read_to_string(path).unwrap())
}

const SPENDING: &str = "# limits\n[limits]\nmonth_cost_usd = 50 # keep\n";

#[test]
fn a_limit_is_set_changed_and_removed_and_every_other_line_stays() {
    let set = SpendingChange::Limit(LimitKind::Day, Some(5.0));
    let [config, spending] = after([FILE, SPENDING], std::slice::from_ref(&set));
    assert_eq!(config, FILE);
    assert_eq!(spending.replace("day_cost_usd = 5.0\n", ""), SPENDING);
    let gone = SpendingChange::Limit(LimitKind::Day, None);
    assert_eq!(after([FILE, SPENDING], &[set, gone]), [FILE, SPENDING]);
}

/// The chat's limit stays where every version reads it.
#[test]
fn the_chat_limit_is_written_to_config_toml() {
    let raised = SpendingChange::Limit(LimitKind::Chat, Some(9.5));
    let [config, spending] = after([FILE, SPENDING], &[raised]);
    assert!(config.contains("session_cost_usd = 9.5\n"), "{config}");
    assert_eq!(spending, SPENDING);
}

#[test]
fn a_first_limit_makes_the_file_and_no_config_toml() {
    let dir = scratch("first-limit");
    write(&dir, SpendingChange::Limit(LimitKind::Month, Some(5.0))).unwrap();
    let text = std::fs::read_to_string(dir.join("spending.toml")).unwrap();
    assert_eq!(text, "[limits]\nmonth_cost_usd = 5.0\n");
    assert!(!dir.join("config.toml").exists());
}

fn own_price(text: &str, model: &str) -> Option<saya_config::PriceOverrides> {
    let settings = SpendingSettings::from_toml(text).unwrap();
    settings.prices.get(model).copied()
}

const ONE_AND_TWO: Option<saya_config::PriceOverrides> = Some(saya_config::PriceOverrides {
    input_micros_per_mtok: Some(1_000_000),
    output_micros_per_mtok: Some(2_000_000),
    cached_input_micros_per_mtok: None,
});

#[test]
fn a_price_is_set_under_its_model_and_leaves_nothing_behind() {
    let model = "org/new:free \"x\"";
    let set = SpendingChange::Price(model.into(), price(1.0, 2.0));
    let gone = SpendingChange::Price(model.into(), None);
    let [config, text] = after([FILE, SPENDING], std::slice::from_ref(&set));
    assert_eq!(config, FILE);
    assert_eq!(own_price(&text, model), ONE_AND_TWO);
    let [_, text] = after([FILE, SPENDING], &[set, gone]);
    assert_eq!(own_price(&text, model), None, "{text}");
    assert!(text.starts_with(SPENDING), "{text}");
}

#[test]
fn a_price_the_person_wrote_in_another_spelling_is_edited_in_place() {
    let own = "[ai.prices.'big']\ninput_per_mtok = 9\noutput_per_mtok = 9\n";
    let change = SpendingChange::Price("big".into(), price(1.0, 2.0));
    let [_, text] = after([FILE, own], &[change]);
    assert_eq!(text.matches("ai.prices").count(), 1, "{text}");
    assert_eq!(own_price(&text, "big"), ONE_AND_TWO);
}

#[test]
fn what_is_no_amount_or_no_model_is_refused_in_words() {
    for usd in [0.0, -1.0, f64::NAN, f64::INFINITY, 1_000_001.0] {
        assert!(
            SpendingChange::Limit(LimitKind::Day, Some(usd))
                .invalid()
                .is_some()
        );
    }
    for model in ["", "a\nb", &"x".repeat(201)] {
        assert!(
            SpendingChange::Price(model.into(), None)
                .invalid()
                .is_some()
        );
    }
    assert!(
        SpendingChange::Price("m".into(), price(-1.0, 1.0))
            .invalid()
            .is_some()
    );
    let half = ModelPriceFile {
        input_per_mtok: Some(1.0),
        ..ModelPriceFile::default()
    };
    assert!(
        SpendingChange::Price("m".into(), Some(half))
            .invalid()
            .is_some()
    );
    assert_eq!(
        SpendingChange::Price("m".into(), price(0.0, 0.0)).invalid(),
        None
    );
}

/// An inline table cannot be edited line by line, and a broken file says
/// nothing for sure: refused, never guessed at.
#[test]
fn a_file_that_cannot_be_edited_with_certainty_is_left_alone() {
    for text in [
        "limits = { day_cost_usd = 1 }\n",
        "[limits\nday_cost_usd = 1\n",
    ] {
        let dir = scratch("inline");
        std::fs::write(dir.join("spending.toml"), text).unwrap();
        let change = SpendingChange::Limit(LimitKind::Day, Some(2.0));
        let refused = write(&dir, change).unwrap_err().to_string();
        assert!(refused.contains("spending.toml"), "{refused}");
        let left = std::fs::read_to_string(dir.join("spending.toml")).unwrap();
        assert_eq!(left, text);
    }
}
