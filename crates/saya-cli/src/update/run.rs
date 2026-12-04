//! `saya update`: look up the latest release, verify it, replace this binary.
use super::{
    UpdateError, archive,
    fetch::{self, base_url},
    install_kind::{self, InstallKind},
    release::{self, target_triple},
    replace, version,
};
use crate::render::RenderFormat;
use std::{path::PathBuf, time::Duration};

/// Ceiling on the release archive a download may be.
const ARCHIVE_MAX_BYTES: usize = 200 * 1024 * 1024;

pub(crate) struct Context {
    pub base: String,
    pub triple: &'static str,
    pub current: String,
    pub exe: PathBuf,
    pub timeout: Duration,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    UpToDate {
        version: String,
    },
    Available {
        version: String,
        command: Option<&'static str>,
    },
    PackageManaged {
        command: &'static str,
    },
    Updated {
        from: String,
        to: String,
    },
}

/// The whole operation. Nothing is replaced unless the archive's digest matches
/// the release manifest and its `saya` entry is a regular file.
pub(crate) async fn perform(ctx: &Context, check_only: bool) -> Result<Outcome, UpdateError> {
    let kind = install_kind::classify(&ctx.exe);
    let command = install_kind::upgrade_command(kind);
    if let (Some(command), false) = (command, check_only) {
        return Ok(Outcome::PackageManaged { command });
    }
    let asset = fetch::latest_asset(&ctx.base, ctx.triple, ctx.timeout).await?;
    if !version::is_newer(&asset.version, &ctx.current) {
        return Ok(Outcome::UpToDate {
            version: ctx.current.clone(),
        });
    }
    if check_only {
        return Ok(Outcome::Available {
            version: asset.version,
            command,
        });
    }
    let bytes = fetch::get(
        &format!("{}/{}", ctx.base, asset.name),
        ARCHIVE_MAX_BYTES,
        ctx.timeout,
    )
    .await?;
    let actual = release::sha256_hex(&bytes);
    if actual != asset.sha256 {
        return Err(UpdateError::Checksum {
            name: asset.name,
            expected: asset.sha256,
            actual,
        });
    }
    let binary = archive::extract_binary(&asset.name, &bytes)?;
    debug_assert!(kind == InstallKind::Standalone);
    replace::replace(&ctx.exe, &binary, cfg!(windows))?;
    Ok(Outcome::Updated {
        from: ctx.current.clone(),
        to: asset.version,
    })
}

/// `saya update [--check]`: the CLI adapter over `perform`.
pub(crate) fn run_update(
    check_only: bool,
    format: RenderFormat,
) -> Result<i32, Box<dyn std::error::Error>> {
    let context = || -> Result<Context, UpdateError> {
        Ok(Context {
            base: base_url()?,
            triple: target_triple().ok_or(UpdateError::UnsupportedPlatform)?,
            current: env!("CARGO_PKG_VERSION").to_owned(),
            exe: std::env::current_exe()
                .and_then(std::fs::canonicalize)
                .map_err(|error| {
                    UpdateError::Replace(format!("cannot locate this binary: {error}"))
                })?,
            timeout: Duration::from_secs(60),
        })
    };
    let outcome = context().and_then(|ctx| {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| UpdateError::Network(error.to_string()))?
            .block_on(perform(&ctx, check_only))
    });
    match outcome {
        Ok(outcome) => crate::commands::result(describe(&outcome), format),
        Err(error) => {
            crate::commands::failure_message(2, format!("update failed: {error}"), format)
        }
    }
}

fn describe(outcome: &Outcome) -> String {
    match outcome {
        Outcome::UpToDate { version } => format!("saya {version} is up to date."),
        Outcome::Available { version, command } => {
            let how = command.map_or("run `saya update`".to_owned(), |command| {
                format!("run `{command}`")
            });
            format!("saya {version} is available; {how} to upgrade.")
        }
        Outcome::PackageManaged { command } => format!(
            "this saya is managed by a package manager, so it is not replaced here; run `{command}` to upgrade."
        ),
        Outcome::Updated { from, to } => format!("updated saya {from} -> {to}; checksum verified."),
    }
}
