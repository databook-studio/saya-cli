//! Flow steps (g)/(h): the write confirmation has already passed; this module
//! builds the reload check, commits, and reports what was written with the
//! next step.

use crate::config::runtime::{RuntimeConfig, load_with_sources};
use crate::render::RenderFormat;

use super::commit;
use super::draft::SetupDraft;
use super::flow_options::{FlowOptions, Reload};
use super::pending_key::PendingKey;
use super::plan::SetupPlan;
use super::prompt::Prompter;

/// Commits `setup_plan` with the real (or injected) reload check and prints
/// the report: what was written, `configuration valid.` when the reload
/// passed, and the next step (`saya` or `saya --profile <name>`).
pub(crate) fn write_files(
    options: &mut FlowOptions,
    prompter: &mut Prompter<'_>,
    draft: &SetupDraft,
    pending_key: Option<&PendingKey>,
    setup_plan: &SetupPlan,
    format: RenderFormat,
) -> Result<i32, Box<dyn std::error::Error>> {
    if let Some(key) = pending_key
        && let Err(error) = options.keys.set(key.name(), key.value())
    {
        return crate::commands::failure_message(2, key_store_failure(error), format);
    }
    let reload = build_reload(options, draft);
    let report = match commit(&options.user_dir, setup_plan, reload) {
        Ok(report) => report,
        Err(error) => return crate::commands::failure_message(2, error.to_string(), format),
    };
    if report.written.is_empty() {
        prompter.say("No files needed writing; see the notes above.")?;
    } else {
        for file in &report.written {
            prompter.say(&format!("Wrote {}", options.user_dir.join(file).display()))?;
        }
        prompter.say("configuration valid.")?;
    }
    let next = match &draft.profile {
        Some(profile) => format!("saya --profile {}", profile.name),
        None => "saya".to_owned(),
    };
    prompter.say(&format!("Next: run `{next}` and ask a question."))?;
    if draft.profile.is_none() && draft.provider.is_some() {
        prompter.say("A job needs no database. Select installed MCP/LSP profiles in this trusted user configuration, then run `saya job doctor --probe` from the project. Jobs still require explicit write scopes and fresh approval.")?;
    }
    Ok(0)
}

/// Fixed phrases only: neither the key nor store-supplied text is shown.
fn key_store_failure(error: saya_config::KeyStoreError) -> String {
    let reason = match error {
        saya_config::KeyStoreError::Unavailable => {
            saya_config::ConfigError::KeyringUnavailable.to_string()
        }
        saya_config::KeyStoreError::Failed(reason) => reason.to_owned(),
        saya_config::KeyStoreError::Missing => "the OS key store has no such entry".to_owned(),
    };
    format!("the key was not stored and no files were written: {reason}")
}

/// The reload check: the real one loads the written configuration the way a
/// following command would, over the flow's directories and environment.
fn build_reload(options: &mut FlowOptions, draft: &SetupDraft) -> Reload {
    options.reload.take().unwrap_or_else(|| {
        let env = options.env.clone();
        let user_dir = options.user_dir.clone();
        let cwd = options.cwd.clone();
        let mut cli_options = options.options.clone();
        // The reload verifies the next step the flow prints: when a profile
        // was drafted, `saya --profile <name>` must resolve — an append that
        // leaves two profiles without a default still loads under the new
        // profile.
        cli_options.profile = draft.profile.as_ref().map(|profile| profile.name.clone());
        Box::new(move || {
            load_with_sources(&cli_options, &cwd, &user_dir, env.clone())
                .map(|_: RuntimeConfig| ())
                .map_err(|error| error.to_string())
        })
    })
}
