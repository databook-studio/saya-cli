//! The limits a loaded configuration carries, and that nothing in the folder
//! decides whether they are followed.

use super::*;
use crate::spending::test_support::scratch;

/// The default holds nothing to a limit, so a loaded one is never it.
#[test]
fn every_loaded_configuration_is_metered() {
    let home = scratch("loaded");
    let options = GlobalOptions::default();
    let loaded = load_with_sources(&options, &home, &home, BTreeMap::new());
    assert!(loaded.unwrap().spending.is_on());
    assert!(of_user().is_on());
}

/// The record is where the configuration's own environment puts the state,
/// and nowhere when it names no place: never this process's home instead.
#[tokio::test]
async fn the_record_is_kept_only_where_the_loaded_environment_says() {
    use crate::spending::test_support::{Answers, resolved};
    let home = scratch("placed");
    let state = home.join("data/state.sqlite3");
    let named = [("SAYA_STATE_DB".to_owned(), state.display().to_string())];
    for (env, kept) in [(BTreeMap::new(), false), (BTreeMap::from(named), true)] {
        let options = GlobalOptions::default();
        let spending = load_with_sources(&options, &home, &home, env)
            .unwrap()
            .spending;
        let by = crate::spending::PaidBy::Chat("placed".into());
        let provider = spending
            .payer(by, crate::spending::SpendCall::Main)
            .meter(Box::new(Answers::costing(3)), &resolved("").ai);
        let request = saya_agent::ChatRequest::new("m", Vec::new());
        provider.complete(request).await.unwrap();
        let report = spending.report(Some("placed")).unwrap();
        assert_eq!(report.chat.unwrap().micros(), 3, "it counts either way");
        assert_eq!(report.trouble.is_none(), kept);
        assert_eq!(home.join("data/spending.sqlite3").exists(), kept);
        assert!(!record_path().exists());
    }
}

struct Chat {
    home: PathBuf,
    folder: PathBuf,
    spending: Spending,
}

/// A loaded configuration with a limit for each, in a folder with `project` as
/// its file.
fn chat(label: &str, options: &GlobalOptions, project: &str) -> Chat {
    let (home, folder) = (scratch(label), scratch(&format!("{label}-folder")));
    std::fs::create_dir(folder.join(".saya")).unwrap();
    std::fs::write(folder.join(".saya/config.toml"), project).unwrap();
    std::fs::write(home.join("config.toml"), "[limits]\nsession_cost_usd = 3\n").unwrap();
    std::fs::write(home.join("spending.toml"), "[limits]\nday_cost_usd = 5\n").unwrap();
    let loaded = load_with_sources(options, &folder, &home, BTreeMap::new()).unwrap();
    Chat {
        home,
        folder,
        spending: loaded.spending,
    }
}

impl Chat {
    /// The limits in force, in US cents: the chat's, then the day's.
    fn cents(&self) -> Vec<u64> {
        let report = self.spending.report(None).unwrap();
        let limits = report.limits.iter();
        limits.map(|limit| limit.limit / 10_000).collect()
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.home.join(file), text).unwrap();
    }
}

#[test]
fn a_limit_follows_the_users_files_whatever_the_projects_file_becomes() {
    let chat = chat("layers", &GlobalOptions::default(), "");
    let project = chat.folder.join(".saya/config.toml");
    assert_eq!(chat.cents(), [300, 500]);
    // More for a chat, a limit in a place that takes none, no TOML at all.
    let forms = [
        "[limits]\nsession_cost_usd = 900\n",
        "[limits]\nday_cost_usd = 900\n",
        "[limits\n",
    ];
    for (step, text) in (1..).zip(forms) {
        std::fs::write(&project, text).unwrap();
        chat.write(
            "config.toml",
            &format!("[limits]\nsession_cost_usd = {step}.25\n"),
        );
        chat.write(
            "spending.toml",
            &format!("[limits]\nday_cost_usd = {step}.5\n"),
        );
        assert_eq!(chat.cents(), [step * 100 + 25, step * 100 + 50], "{text}");
    }
    let connections = chat.folder.join(".saya/connections.toml");
    std::fs::write(connections, "[profiles\n").unwrap();
    chat.write(
        "config.toml",
        "default_profile = 'gone'\n[limits]\nsession_cost_usd = 7\n",
    );
    assert_eq!(chat.cents(), [700, 350]);
}

/// A change is followed once the file can be read, however often it was looked
/// at while it could not.
#[test]
fn a_change_seen_while_the_file_is_broken_is_followed_when_it_is_whole() {
    let chat = chat("half-saved", &GlobalOptions::default(), "");
    let file = chat.home.join("config.toml");
    let whole = "[limits]\nsession_cost_usd = 4\n";
    std::fs::write(&file, "[limits]\nsession_cost_usd = ?\n").unwrap();
    let written = std::fs::metadata(&file).unwrap().modified().unwrap();
    assert_eq!(chat.cents(), [300, 500]);
    assert_eq!(chat.cents(), [300, 500]);
    // In place, with the same size and time: nothing but the failed read says
    // that there is something to follow.
    std::fs::write(&file, whole).unwrap();
    let opened = std::fs::File::options().write(true).open(&file).unwrap();
    opened.set_modified(written).unwrap();
    assert_eq!(chat.cents(), [400, 500]);
}

/// The person may trust the project's file; broken, it still holds up nothing.
#[test]
fn a_trusted_project_file_that_breaks_leaves_the_users_own_limits() {
    let options = GlobalOptions {
        trust_project_config: true,
        ..GlobalOptions::default()
    };
    let chat = chat("trusted", &options, "[limits]\nsession_cost_usd = 2\n");
    assert_eq!(chat.cents(), [200, 500]);
    let project = chat.folder.join(".saya/config.toml");
    std::fs::write(&project, "[limits]\nsession_cost_usd = 1\n").unwrap();
    assert_eq!(chat.cents(), [100, 500]);
    std::fs::write(&project, "[limits\n").unwrap();
    assert_eq!(chat.cents(), [300, 500]);
}
