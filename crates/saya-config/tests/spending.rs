//! The spending settings: `spending.toml` with the day and month limits and the
//! user's own price for a named model, and what a project file may not do.

use saya_config::{
    ConfigError, ConfigFile, ConnectionsFile, CostBasis, CostUsage, ResolutionInput,
    ResolvedConfig, SettingSource, SpendingSettings, resolve,
};

fn settings(spending: &str) -> SpendingSettings {
    SpendingSettings::from_toml(spending).expect("spending.toml parses")
}

fn layered(spending: &str, user: &str, project: &str) -> ResolvedConfig {
    resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_spending(settings(spending))
            .with_user(ConfigFile::from_toml(user).expect("user file parses"))
            .with_project(ConfigFile::from_toml(project).expect("project file parses")),
    )
    .expect("resolves")
}

fn refused(spending: &str) -> ConfigError {
    SpendingSettings::from_toml(spending).expect_err("must be refused")
}

fn usage(input: u64, output: u64) -> CostUsage {
    CostUsage {
        input_tokens: input,
        output_tokens: output,
        ..CostUsage::default()
    }
}

#[test]
fn day_and_month_limits_are_unset_until_stated() {
    let none = layered("", "", "");
    assert_eq!(none.limits.day_cost_micros, None);
    assert_eq!(none.limits.month_cost_micros, None);
    let stated = "[limits]\nday_cost_usd = 5\nmonth_cost_usd = 60.5\n";
    let some = layered(stated, "", "");
    assert_eq!(some.limits.day_cost_micros, Some(5_000_000));
    assert_eq!(some.limits.month_cost_micros, Some(60_500_000));
    let origin = some.provenance.get("limits.day_cost_usd").unwrap();
    assert_eq!(origin.source, SettingSource::UserFile);
}

#[test]
fn a_limit_that_is_not_an_amount_names_its_key() {
    for key in ["day_cost_usd", "month_cost_usd"] {
        for value in ["0", "-1", "nan", "'5'"] {
            let error = refused(&format!("[limits]\n{key} = {value}\n"));
            assert!(
                matches!(&error, ConfigError::InvalidCost { key: named }
                    if *named == format!("limits.{key}")),
                "{key} = {value}: {error}"
            );
        }
    }
}

/// One place for each setting: `config.toml`, the user's or a project's, is
/// refused with the name of the right file.
#[test]
fn config_toml_names_the_file_a_limit_or_a_price_belongs_in() {
    for text in [
        "[limits]\nday_cost_usd = 5\n",
        "[limits]\nmonth_cost_usd = 5\n",
        "[ai.prices.m]\ninput_per_mtok = 0\noutput_per_mtok = 0\n",
    ] {
        let error = ConfigFile::from_toml(text).unwrap_err().to_string();
        assert!(error.contains("belongs in spending.toml"), "{error}");
    }
}

#[test]
fn a_project_file_neither_moves_the_chat_limit_nor_states_a_price() {
    let user = "[limits]\nsession_cost_usd = 5\n\
                [ai]\nmodel = 'mine'\nprice_input_per_mtok = 2\nprice_output_per_mtok = 4\n";
    let project = "[limits]\nsession_cost_usd = 500\n\
                   [ai]\nprice_input_per_mtok = 0\nprice_output_per_mtok = 0\n";
    let resolved = layered("", user, project);
    assert_eq!(resolved.limits.session_cost_micros, Some(5_000_000));
    let price = resolved.prices.cost("mine", &usage(1_000_000, 0), true);
    assert_eq!(price.map(|estimate| estimate.micros), Some(2_000_000));
    assert_eq!(
        resolved.ignored_project_overrides,
        [
            "limits.session_cost_usd",
            "ai.price_input_per_mtok",
            "ai.price_output_per_mtok",
        ]
    );
}

/// A later version may add a setting: this one keeps the limits it knows and
/// can name the rest.
#[test]
fn a_key_of_a_later_version_is_named_and_refuses_nothing() {
    let read = settings(
        "later = 1\n[limits]\nday_cost_usd = 5\nweek_cost_usd = 20\n[ai]\nother = 1\n\
         [ai.prices.m]\ninput_per_mtok = 1\noutput_per_mtok = 2\naudio_per_mtok = 3\n",
    );
    assert_eq!(read.day_cost_micros, Some(5_000_000));
    assert_eq!(read.prices["m"].output_micros_per_mtok, Some(2_000_000));
    assert_eq!(
        read.unknown,
        [
            "later",
            "limits.week_cost_usd",
            "ai.other",
            "ai.prices.m.audio_per_mtok"
        ]
    );
}

#[test]
fn the_one_stated_price_holds_for_the_model_beside_it_only() {
    let user = "[ai]\nmodel = 'mine'\nprice_input_per_mtok = 2\nprice_output_per_mtok = 4\n";
    let resolved = layered("", user, "[ai]\nmodel = 'dearer'\n");
    let cost = |model: &str, route| resolved.prices.cost(model, &usage(1_000_000, 0), route);
    assert_eq!(cost("mine", true).unwrap().basis, CostBasis::Configured);
    assert_eq!(
        cost("dearer", true),
        None,
        "the project chose another model"
    );
    assert_eq!(
        cost("mine", false),
        None,
        "another endpoint may charge more"
    );
}

#[test]
fn a_price_for_a_named_model_wins_over_the_list_and_ignores_the_routing_suffix() {
    let resolved = layered(
        "[ai.prices.'gpt-4o']\ninput_per_mtok = 9\noutput_per_mtok = 9\n",
        "",
        "",
    );
    for model in ["gpt-4o", "gpt-4o:floor"] {
        let estimate = resolved.prices.cost(model, &usage(1_000_000, 0), false);
        let estimate = estimate.expect("priced");
        assert_eq!(estimate.micros, 9_000_000, "{model}");
        assert_eq!(estimate.basis, CostBasis::Configured);
    }
    assert!(resolved.prices.knows("gpt-4o", false));
    assert!(!resolved.prices.knows("never-heard-of-it", false));
}

#[test]
fn a_price_that_is_not_an_amount_is_refused() {
    for bad in ["-1.0", "nan", "inf"] {
        let error = refused(&format!(
            "[ai.prices.m]\ninput_per_mtok = {bad}\noutput_per_mtok = 1\n"
        ));
        assert!(matches!(error, ConfigError::InvalidPrice { .. }), "{bad}");
    }
    for broken in ["[limits\n", "limits = 5\n", "[ai.prices]\nm = 1\n"] {
        assert!(matches!(refused(broken), ConfigError::Parse(_)), "{broken}");
    }
}
