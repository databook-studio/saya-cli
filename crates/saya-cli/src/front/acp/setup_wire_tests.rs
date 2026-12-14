//! The wire tests of the setup methods and their recorded transcripts, under
//! one module so the shared fixtures are named once.

pub(super) use super::{fixture, setup_probe_tests, setup_tests, test_client, transcript_tests};

#[path = "setup_models_tests.rs"]
mod setup_models_tests;

#[path = "setup_local_tests.rs"]
mod setup_local_tests;

#[path = "setup_check_tests.rs"]
mod setup_check_tests;

#[path = "r5_transcript_tests.rs"]
mod r5_transcript_tests;

#[path = "r6_transcript_tests.rs"]
mod r6_transcript_tests;
