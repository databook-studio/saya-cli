//! `[job.check]`: the user's own diagnostics command, run after a turn that
//! edited files. It is a program, so it lives in the protected `[job]` table
//! (a project layer cannot state it) and every bound is applied at resolve.
use crate::ConfigError;
use serde::Deserialize;
use std::{fmt, time::Duration};

const DEFAULT_TIMEOUT_SECONDS: u64 = 60;
const MAX_TIMEOUT_SECONDS: u64 = 300;
const DEFAULT_OUTPUT_BYTES: usize = 8192;
const MIN_OUTPUT_BYTES: usize = 256;
const MAX_OUTPUT_BYTES: usize = 32768;
const MAX_ARGV: usize = 64;
const MAX_ARG_BYTES: usize = 8192;
const MAX_ARGV_BYTES: usize = 32768;

/// Raw `[job.check]`: an argv array, never a shell string.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckFile {
    argv: Vec<String>,
    timeout_seconds: Option<u64>,
    max_output_bytes: Option<usize>,
}

impl CheckFile {
    pub(crate) fn argv_count(&self) -> usize {
        self.argv.len()
    }
}

impl fmt::Debug for CheckFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CheckFile")
            .field("argv_count", &self.argv.len())
            .finish_non_exhaustive()
    }
}

/// The validated check command and its bounds.
#[derive(Clone, PartialEq, Eq)]
pub struct ResolvedCheck {
    argv: Vec<String>,
    timeout: Duration,
    max_output_bytes: usize,
}

impl ResolvedCheck {
    pub fn program(&self) -> &str {
        &self.argv[0]
    }
    pub fn args(&self) -> &[String] {
        &self.argv[1..]
    }
    pub fn timeout(&self) -> Duration {
        self.timeout
    }
    pub fn max_output_bytes(&self) -> usize {
        self.max_output_bytes
    }
    /// Safe summary: the program name and counts, never the arguments.
    pub fn redacted_diagnostics(&self) -> serde_json::Value {
        serde_json::json!({
            "program": self.program(),
            "argv_count": self.argv.len() - 1,
            "timeout_seconds": self.timeout.as_secs(),
            "max_output_bytes": self.max_output_bytes,
        })
    }
}

impl fmt::Debug for ResolvedCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedCheck")
            .field("program", &self.program())
            .field("argv_count", &(self.argv.len() - 1))
            .field("timeout", &self.timeout)
            .field("max_output_bytes", &self.max_output_bytes)
            .finish()
    }
}

pub(super) fn resolve(file: Option<&CheckFile>) -> Result<Option<ResolvedCheck>, ConfigError> {
    let Some(file) = file else {
        return Ok(None);
    };
    let timeout = file.timeout_seconds.unwrap_or(DEFAULT_TIMEOUT_SECONDS);
    let cap = file.max_output_bytes.unwrap_or(DEFAULT_OUTPUT_BYTES);
    let program_ok = file
        .argv
        .first()
        .is_some_and(|program| saya_types::is_bare_name(program) && program.len() <= 128);
    if !program_ok
        || file.argv.len() > MAX_ARGV
        || file
            .argv
            .iter()
            .any(|arg| arg.len() > MAX_ARG_BYTES || arg.contains('\0'))
        || file.argv.iter().map(String::len).sum::<usize>() > MAX_ARGV_BYTES
        || !(1..=MAX_TIMEOUT_SECONDS).contains(&timeout)
        || !(MIN_OUTPUT_BYTES..=MAX_OUTPUT_BYTES).contains(&cap)
    {
        return Err(ConfigError::InvalidJobCheck);
    }
    Ok(Some(ResolvedCheck {
        argv: file.argv.clone(),
        timeout: Duration::from_secs(timeout),
        max_output_bytes: cap,
    }))
}
