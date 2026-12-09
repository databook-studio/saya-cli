//! The configured diagnostics command (`[job.check]`), run through the one
//! workspace shell's host lane. See [`run_check`].

mod run;
#[cfg(all(test, unix))]
mod tests;

pub use run::{CheckError, CheckReport, CheckSpec, run_check};
