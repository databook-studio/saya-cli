//! The wire tests of the setup methods and their recorded transcripts, under
//! one module so the shared fixtures are named once.

pub(super) use super::{
    fixture, scrub, setup_probe_tests, setup_tests, test_client, transcript_tests,
};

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

#[path = "r6e2_transcript_tests.rs"]
mod r6e2_transcript_tests;

#[path = "setup_settings_tests.rs"]
mod setup_settings_tests;

#[path = "setup_plan_v2_tests.rs"]
mod setup_plan_v2_tests;

#[path = "options_profile_tests.rs"]
mod options_profile_tests;
#[path = "options_provider_tests.rs"]
mod options_provider_tests;

#[path = "setup_profiles_tests.rs"]
mod setup_profiles_tests;

#[path = "setup_profiles_url_tests.rs"]
mod setup_profiles_url_tests;

#[path = "phase_models_tests.rs"]
mod phase_models_tests;

#[path = "phase_models_choice_tests.rs"]
mod phase_models_choice_tests;

#[path = "r7_transcript_tests.rs"]
mod r7_transcript_tests;

#[path = "setup_review_roles_tests.rs"]
mod setup_review_roles_tests;

#[path = "route_wire_tests.rs"]
mod route_wire_tests;

#[path = "route_escalation_tests.rs"]
mod route_escalation_tests;
