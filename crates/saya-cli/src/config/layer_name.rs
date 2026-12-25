//! The short name of the configuration layer a setting came from, as hosts and
//! the terminal state it.

use saya_config::SettingSource;

/// The name of the layer that wins.
pub(crate) fn layer(source: &SettingSource) -> &'static str {
    match source {
        SettingSource::Default | SettingSource::WindowDerived => "default",
        SettingSource::UserFile => "user",
        SettingSource::ProjectFile => "project",
        SettingSource::EnvFile { .. }
        | SettingSource::Env { .. }
        | SettingSource::AutoEnv { .. } => "env",
        SettingSource::Cli { .. } | SettingSource::Prompt => "cli",
    }
}
